//! Smart game mode: detects a running game, applies power plan / priority / core steering,
//! and restores everything when the game exits.

use crate::state::{AppState, ProcSnap};
use crate::util::{load_json, now_ms, path_is_under, save_json};
use crate::winproc;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::path::Path;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub t: u64,
    pub level: String,
    pub msg: String,
}

struct Touched {
    name: String,
    start_time: u64,
    prev_priority: Option<u32>,
    prev_affinity: Option<usize>,
}

struct Session {
    game_id: String,
    game_name: String,
    pids: Vec<u32>,
    started_at: u64,
    actions: Vec<String>,
    prev_power: Option<String>,
    /// Windows' notification switch before the session muted it.
    prev_toasts: Option<u32>,
    touched: HashMap<u32, Touched>,
    missing_ticks: u32,
}

impl Session {
    /// Writes what a crash would have to undo; removes the journal when nothing is held.
    fn write_journal(&self, data_dir: &Path) {
        let path = journal_path(data_dir);
        if self.prev_power.is_none() && self.prev_toasts.is_none() {
            let _ = std::fs::remove_file(path);
        } else {
            let _ = save_json(&path, &Journal { prev_power: self.prev_power.clone(), prev_toasts: self.prev_toasts });
        }
    }
}

#[derive(Default)]
pub struct Optimizer {
    session: Option<Session>,
    log: VecDeque<LogEntry>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub game_id: String,
    pub game_name: String,
    pub pids: Vec<u32>,
    pub started_at: u64,
    pub actions: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct OptimizerState {
    pub enabled: bool,
    pub session: Option<SessionView>,
    pub log: Vec<LogEntry>,
}

/// Journal written while a session holds a power plan or muted notifications, so a crash can be undone.
#[derive(Serialize, Deserialize)]
struct Journal {
    #[serde(default)]
    prev_power: Option<String>,
    #[serde(default)]
    prev_toasts: Option<u32>,
}

fn journal_path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("optimizer_journal.json")
}

/// Restores what a session that never got to clean up left behind (power plan, notifications).
pub fn recover(data_dir: &Path) {
    let path = journal_path(data_dir);
    if let Some(j) = load_json::<Journal>(&path) {
        if let Some(plan) = &j.prev_power {
            let _ = winproc::set_power_plan(plan);
        }
        if let Some(t) = j.prev_toasts {
            let _ = crate::toasts::set(t);
        }
        let _ = std::fs::remove_file(path);
    }
}

/// Helper executables that live in a game folder but are not the game.
fn is_helper(name: &str) -> bool {
    let n = name.to_lowercase();
    ["crash", "report", "unins", "vc_redist", "vcredist", "dxsetup", "easyanticheat", "battleye",
        "beservice", "setup", "installer", "dotnet", "cefsharp", "webhelper", "redprelauncher"]
        .iter()
        .any(|k| n.contains(k))
}

impl Optimizer {
    fn push_log(&mut self, level: &str, msg: String) {
        self.log.push_back(LogEntry { t: now_ms(), level: level.into(), msg });
        while self.log.len() > 200 {
            self.log.pop_front();
        }
    }

    pub fn view(&self, enabled: bool) -> OptimizerState {
        OptimizerState {
            enabled,
            session: self.session.as_ref().map(|s| SessionView {
                game_id: s.game_id.clone(),
                game_name: s.game_name.clone(),
                pids: s.pids.clone(),
                started_at: s.started_at,
                actions: s.actions.clone(),
            }),
            log: self.log.iter().cloned().collect(),
        }
    }

    pub fn active_game(&self) -> Option<(String, String, u32)> {
        self.session
            .as_ref()
            .and_then(|s| s.pids.first().map(|p| (s.game_id.clone(), s.game_name.clone(), *p)))
    }

    fn touch(
        &mut self,
        p: &ProcSnap,
        priority: Option<u32>,
        affinity: Option<u64>,
        what: &str,
    ) {
        let Some(session) = self.session.as_mut() else { return };
        if session.touched.contains_key(&p.pid) {
            return;
        }
        let prev_priority = winproc::get_priority(p.pid);
        let prev_affinity = winproc::get_affinity(p.pid).map(|a| a.0);
        let mut done = Vec::new();
        let mut errors = Vec::new();
        if let Some(class) = priority {
            if prev_priority != Some(class) {
                match winproc::set_priority(p.pid, class) {
                    Ok(()) => done.push(format!("öncelik → {}", winproc::priority_name(class).unwrap_or("?"))),
                    Err(e) => errors.push(e),
                }
            }
        }
        if let Some(mask) = affinity {
            match winproc::set_affinity(p.pid, mask as usize) {
                Ok(()) => done.push(format!("çekirdek maskesi → 0x{mask:x}")),
                Err(e) => errors.push(e),
            }
        }
        session.touched.insert(
            p.pid,
            Touched {
                name: p.name.clone(),
                start_time: p.start_time,
                prev_priority,
                prev_affinity,
            },
        );
        if !done.is_empty() {
            let line = format!("{what} {} (PID {}): {}", p.name, p.pid, done.join(", "));
            session.actions.push(line.clone());
            self.push_log("info", line);
        }
        for e in errors {
            // Anti-cheat protected or elevated processes refuse this; that is expected.
            self.push_log("warn", format!("{} (PID {}): {e}", p.name, p.pid));
        }
    }

    fn end_session(&mut self, procs: &[ProcSnap], data_dir: &Path) {
        let Some(session) = self.session.take() else { return };
        let mut restored = 0;
        for (pid, t) in &session.touched {
            // Only touch a PID that still belongs to the same process instance.
            let alive = procs.iter().any(|p| p.pid == *pid && p.start_time == t.start_time);
            if !alive || session.pids.contains(pid) {
                continue;
            }
            if let Some(c) = t.prev_priority {
                let _ = winproc::set_priority(*pid, c);
            }
            if let Some(a) = t.prev_affinity {
                let _ = winproc::set_affinity(*pid, a);
            }
            restored += 1;
            let _ = &t.name;
        }
        if let Some(prev) = &session.prev_power {
            match winproc::set_power_plan(prev) {
                Ok(()) => self.push_log("info", "Güç planı eski haline döndürüldü".into()),
                Err(e) => self.push_log("error", e),
            }
        }
        if let Some(prev) = session.prev_toasts {
            match crate::toasts::set(prev) {
                Ok(()) => self.push_log("info", "Bildirimler yeniden açıldı".into()),
                Err(e) => self.push_log("error", e),
            }
        }
        let _ = std::fs::remove_file(journal_path(data_dir));
        self.push_log(
            "info",
            format!("{} oturumu bitti — {restored} işlem eski ayarlarına döndürüldü", session.game_name),
        );
    }

    /// While a game session holds its own power plan, a plan wanted by someone else (the
    /// power-source switch) becomes the one restored when the game ends, instead of being
    /// applied now. Returns false when no session holds the plan (apply it directly).
    pub fn defer_power_plan(&mut self, plan: &str, game_plan_set: bool, data_dir: &Path) -> bool {
        let Some(session) = self.session.as_mut() else { return false };
        if !game_plan_set {
            return false;
        }
        session.prev_power = Some(plan.to_string());
        session.write_journal(data_dir);
        true
    }

    /// The plan outside the game: what comes back when the session ends, else the one in use.
    pub fn usual_power_plan(&self, in_use: Option<String>) -> Option<String> {
        self.session.as_ref().and_then(|s| s.prev_power.clone()).or(in_use)
    }

    pub fn log(&mut self, level: &str, msg: String) {
        self.push_log(level, msg);
    }

    /// Restores everything immediately (app exit, or the session moving to another game).
    pub fn shutdown(&mut self, procs: &[ProcSnap], data_dir: &Path) {
        if let Some(s) = self.session.as_mut() {
            // On exit the game's own priority/affinity is restored too.
            s.pids.clear();
        }
        self.end_session(procs, data_dir);
    }
}

/// The game a session should belong to: the one in front; else the one that already has the
/// session; else the one started last. Something from the library that merely runs in the
/// background never keeps the session from the game being played.
fn pick<'a>(
    running: &'a [(String, String, Vec<u32>)],
    current: Option<&str>,
    foreground: Option<u32>,
    procs: &[ProcSnap],
) -> Option<&'a (String, String, Vec<u32>)> {
    let started = |pids: &[u32]| procs.iter().filter(|p| pids.contains(&p.pid)).map(|p| p.start_time).max();
    running
        .iter()
        .find(|r| foreground.is_some_and(|f| r.2.contains(&f)))
        .or_else(|| match current {
            // Its own absence is handled by the session's grace period.
            Some(id) => running.iter().find(|r| r.0 == id),
            None => running.iter().max_by_key(|r| started(&r.2)),
        })
}

/// Called every couple of seconds from the telemetry thread. Returns true when the
/// set of running games or the session changed (so the UI should be notified).
pub fn tick(state: &AppState, procs: &[ProcSnap]) -> bool {
    tick_with(state, procs, winproc::foreground_pid())
}

pub(crate) fn tick_with(state: &AppState, procs: &[ProcSnap], foreground: Option<u32>) -> bool {
    let settings = state.settings.lock().unwrap().clone();
    let mut changed = false;

    // 1. Which games are running?
    let mut running: Vec<(String, String, Vec<u32>)> = Vec::new();
    {
        let mut games = state.games.lock().unwrap();
        for g in games.iter_mut() {
            let dir = Path::new(&g.install_dir);
            let pids: Vec<u32> = procs
                .iter()
                .filter(|p| {
                    let Some(exe) = &p.exe else { return false };
                    if g.source == "manual" {
                        g.exe.as_deref().map(|e| e.eq_ignore_ascii_case(&exe.to_string_lossy())).unwrap_or(false)
                    } else {
                        path_is_under(exe, dir) && !is_helper(&p.name)
                    }
                })
                .map(|p| p.pid)
                .collect();
            let is_running = !pids.is_empty();
            if g.running != is_running {
                g.running = is_running;
                changed = true;
            }
            if is_running {
                running.push((g.id.clone(), g.name.clone(), pids));
            }
        }
    }

    let mut opt = state.optimizer.lock().unwrap();

    // 2. Session lifecycle.
    let mut current = opt.session.as_ref().map(|s| s.game_id.clone());
    let wanted = pick(&running, current.as_deref(), foreground, procs).cloned();
    if let (Some(id), Some((next, name, _))) = (&current, &wanted) {
        if id != next && settings.auto_optimize {
            opt.push_log("info", format!("Oyun modu {name} oyununa geçiyor"));
            // The old one may still be running: its own priority and cores are restored too.
            opt.shutdown(procs, &state.data_dir);
            current = None;
            changed = true;
        }
    }
    match current {
        None => {
            if settings.auto_optimize {
                if let Some((id, name, pids)) = wanted {
                    let mut session = Session {
                        game_id: id,
                        game_name: name.clone(),
                        pids,
                        started_at: now_ms(),
                        actions: vec![],
                        prev_power: None,
                        prev_toasts: None,
                        touched: HashMap::new(),
                        missing_ticks: 0,
                    };
                    opt.push_log("info", format!("{name} algılandı — oyun modu uygulanıyor"));
                    if settings.power_plan_on_game != "none" {
                        let active = winproc::active_power_plan();
                        if active.as_deref() != Some(settings.power_plan_on_game.as_str()) {
                            match winproc::set_power_plan(&settings.power_plan_on_game) {
                                Ok(()) => {
                                    session.prev_power = active;
                                    session.write_journal(&state.data_dir);
                                    let plan = winproc::list_power_plans()
                                        .into_iter()
                                        .find(|p| p.active)
                                        .map(|p| p.name)
                                        .unwrap_or_default();
                                    session.actions.push(format!("Güç planı → {plan}"));
                                    opt.push_log("info", format!("Güç planı → {plan}"));
                                }
                                Err(e) => opt.push_log("error", e),
                            }
                        }
                    }
                    if settings.mute_notifications_in_game {
                        let current = crate::toasts::get();
                        // Already off: nothing to do, and nothing to turn back on later.
                        if current != 0 {
                            match crate::toasts::set(0) {
                                Ok(()) => {
                                    session.prev_toasts = Some(current);
                                    session.write_journal(&state.data_dir);
                                    session.actions.push("Bildirimler susturuldu".into());
                                    opt.push_log("info", "Bildirimler susturuldu".into());
                                }
                                Err(e) => opt.push_log("error", e),
                            }
                        }
                    }
                    opt.session = Some(session);
                    changed = true;
                }
            }
        }
        Some(id) => {
            let pids = running.iter().find(|r| r.0 == id).map(|r| r.2.clone()).unwrap_or_default();
            let session = opt.session.as_mut().unwrap();
            if pids.is_empty() {
                session.missing_ticks += 1;
                // Launcher → game hand-offs leave short gaps; wait before tearing down.
                if session.missing_ticks >= 3 || !settings.auto_optimize {
                    opt.end_session(procs, &state.data_dir);
                    changed = true;
                }
            } else {
                session.missing_ticks = 0;
                if session.pids != pids {
                    session.pids = pids;
                    changed = true;
                }
                if !settings.auto_optimize {
                    opt.end_session(procs, &state.data_dir);
                    changed = true;
                }
            }
        }
    }

    // 3. Apply to game + background processes that appeared since the last tick.
    if let Some(session) = opt.session.as_ref() {
        let game_pids = session.pids.clone();
        let before = session.actions.len();
        let cpu = &state.hardware.cpu;
        let game_prio = winproc::priority_from_name(&settings.game_priority).filter(|c| *c != 0x20);
        let game_mask = if settings.pin_game_to_preferred { cpu.game_mask_raw } else { None };
        let bg_prio = winproc::priority_from_name(&settings.background_priority).filter(|c| *c != 0x20);
        let bg_mask = if settings.pin_background { cpu.background_mask_raw } else { None };
        for p in procs {
            if game_pids.contains(&p.pid) {
                opt.touch(p, game_prio, game_mask, "Oyun");
            } else if settings.background_apps.iter().any(|a| a.eq_ignore_ascii_case(&p.name)) {
                opt.touch(p, bg_prio, bg_mask, "Arka plan");
            }
        }
        if opt.session.as_ref().map(|s| s.actions.len()) != Some(before) {
            changed = true;
        }
    }
    changed
}
