//! Mod / configuration profile manager.
//!
//! A profile is an overlay tree stored outside the game folder. Activating it links the
//! tree into the game folder (junctions for new directories, hardlinks for files, with
//! symlink and copy fallbacks); any vanilla file it shadows is renamed to `*.pcm-vanilla`
//! and renamed back when the profile is deactivated. Nothing is ever deleted from the game.

use crate::games::Game;
use crate::util::{copy_tree, load_json, now_ms, safe_name, save_json, tree_stats};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const BACKUP_SUFFIX: &str = ".pcm-vanilla";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProfileMeta {
    pub id: String,
    pub name: String,
    pub description: String,
    pub created_at: u64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub created_at: u64,
    pub file_count: u64,
    pub size_mb: f64,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProfileList {
    pub profiles: Vec<Profile>,
    pub active_id: Option<String>,
    pub has_snapshot: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct LinkRec {
    rel: String,
    /// junction | hardlink | symlink | copy
    kind: String,
    backup: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
struct LinkState {
    active_id: Option<String>,
    links: Vec<LinkRec>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ActivationReport {
    pub linked_dirs: u32,
    pub linked_files: u32,
    pub copied_files: u32,
    pub backed_up: u32,
    pub restored: u32,
    pub warnings: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct CaptureReport {
    pub moved: u32,
    pub changed: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct Snapshot {
    files: HashMap<String, (u64, u64)>,
}

fn game_root(data_dir: &Path, game_id: &str) -> PathBuf {
    data_dir.join("profiles").join(safe_name(game_id))
}
fn profile_dir(data_dir: &Path, game_id: &str, profile_id: &str) -> PathBuf {
    game_root(data_dir, game_id).join(safe_name(profile_id))
}
fn files_dir(data_dir: &Path, game_id: &str, profile_id: &str) -> PathBuf {
    profile_dir(data_dir, game_id, profile_id).join("files")
}
fn state_path(data_dir: &Path, game_id: &str) -> PathBuf {
    game_root(data_dir, game_id).join("state.json")
}
fn snapshot_path(data_dir: &Path, game_id: &str) -> PathBuf {
    game_root(data_dir, game_id).join("snapshot.json")
}
fn load_state(data_dir: &Path, game_id: &str) -> LinkState {
    load_json(&state_path(data_dir, game_id)).unwrap_or_default()
}

fn stamp(path: &Path) -> (u64, u64) {
    fs::metadata(path)
        .map(|m| {
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            (m.len(), mtime)
        })
        .unwrap_or((0, 0))
}

fn backup_path(target: &Path) -> PathBuf {
    let mut s = target.as_os_str().to_os_string();
    s.push(BACKUP_SUFFIX);
    PathBuf::from(s)
}

fn game_dir(game: &Game) -> Result<PathBuf, String> {
    let dir = PathBuf::from(&game.install_dir);
    if !dir.is_dir() {
        return Err(format!("Oyun klasörü bulunamadı: {}", game.install_dir));
    }
    if game.running {
        return Err("Oyun çalışırken profil değiştirilemez. Önce oyunu kapatın.".into());
    }
    Ok(dir)
}

pub fn list(data_dir: &Path, game_id: &str) -> ProfileList {
    let root = game_root(data_dir, game_id);
    let mut profiles = Vec::new();
    if let Ok(rd) = fs::read_dir(&root) {
        for entry in rd.flatten() {
            let Some(meta) = load_json::<ProfileMeta>(&entry.path().join("profile.json")) else { continue };
            let (files, bytes) = tree_stats(&entry.path().join("files"));
            profiles.push(Profile {
                id: meta.id,
                name: meta.name,
                description: meta.description,
                created_at: meta.created_at,
                file_count: files,
                size_mb: bytes as f64 / 1048576.0,
            });
        }
    }
    profiles.sort_by_key(|p| p.created_at);
    ProfileList {
        profiles,
        active_id: load_state(data_dir, game_id).active_id,
        has_snapshot: snapshot_path(data_dir, game_id).is_file(),
    }
}

pub fn create(data_dir: &Path, game_id: &str, name: &str, description: &str) -> Result<Profile, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Profil adı boş olamaz".into());
    }
    let id = format!("p{}", now_ms());
    let dir = profile_dir(data_dir, game_id, &id);
    fs::create_dir_all(dir.join("files")).map_err(|e| e.to_string())?;
    let meta = ProfileMeta { id: id.clone(), name: name.into(), description: description.into(), created_at: now_ms() };
    save_json(&dir.join("profile.json"), &meta)?;
    Ok(Profile { id, name: meta.name, description: meta.description, created_at: meta.created_at, file_count: 0, size_mb: 0.0 })
}

pub fn delete(data_dir: &Path, game_id: &str, profile_id: &str) -> Result<(), String> {
    if load_state(data_dir, game_id).active_id.as_deref() == Some(profile_id) {
        return Err("Etkin profil silinemez. Önce Vanilla'ya geçin.".into());
    }
    let dir = profile_dir(data_dir, game_id, profile_id);
    if dir.is_dir() {
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn open_folder(data_dir: &Path, game_id: &str, profile_id: &str) -> Result<(), String> {
    let dir = files_dir(data_dir, game_id, profile_id);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::util::open_in_explorer(&dir)
}

/// Removes every link of the active profile and puts shadowed vanilla files back.
fn deactivate(game: &Path, store: Option<&Path>, state: &mut LinkState, report: &mut ActivationReport) {
    for rec in state.links.drain(..).rev().collect::<Vec<_>>() {
        let target = game.join(&rec.rel);
        let removed = match rec.kind.as_str() {
            "junction" => {
                if junction::exists(&target).unwrap_or(false) {
                    junction::delete(&target).and_then(|_| fs::remove_dir(&target)).map_err(|e| e.to_string())
                } else if target.exists() {
                    Err("beklenen junction bulunamadı, dokunulmadı".to_string())
                } else {
                    Ok(())
                }
            }
            _ => {
                if target.is_file() {
                    // Keep edits the game made to a copied / re-created file.
                    if let Some(src) = store.map(|s| s.join(&rec.rel)) {
                        if src.is_file() && stamp(&src) != stamp(&target) {
                            let _ = fs::copy(&target, &src);
                        }
                    }
                    fs::remove_file(&target).map_err(|e| e.to_string())
                } else {
                    Ok(())
                }
            }
        };
        if let Err(e) = removed {
            report.warnings.push(format!("{}: {e}", rec.rel));
            continue;
        }
        if rec.backup {
            let bak = backup_path(&target);
            if bak.exists() {
                match fs::rename(&bak, &target) {
                    Ok(()) => report.restored += 1,
                    Err(e) => report.warnings.push(format!("{}: orijinal geri yüklenemedi: {e}", rec.rel)),
                }
            }
        }
    }
    state.active_id = None;
}

fn link_tree(src: &Path, dst: &Path, rel: &str, state: &mut LinkState, report: &mut ActivationReport) {
    let Ok(rd) = fs::read_dir(src) else { return };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let s = entry.path();
        let d = dst.join(&name);
        let r = if rel.is_empty() { name.clone() } else { format!("{rel}\\{name}") };
        if s.is_dir() {
            if d.is_dir() && !junction::exists(&d).unwrap_or(false) {
                link_tree(&s, &d, &r, state, report); // merge into an existing game folder
                continue;
            }
            let mut backup = false;
            if d.exists() {
                let bak = backup_path(&d);
                if bak.exists() || fs::rename(&d, &bak).is_err() {
                    report.warnings.push(format!("{r}: mevcut öğe yedeklenemedi, atlandı"));
                    continue;
                }
                backup = true;
                report.backed_up += 1;
            }
            match junction::create(&s, &d) {
                Ok(()) => {
                    report.linked_dirs += 1;
                    state.links.push(LinkRec { rel: r, kind: "junction".into(), backup });
                }
                Err(e) => {
                    report.warnings.push(format!("{r}: klasör bağlanamadı: {e}"));
                    if backup {
                        let _ = fs::rename(backup_path(&d), &d);
                    }
                }
            }
        } else {
            let mut backup = false;
            if d.exists() {
                let bak = backup_path(&d);
                if bak.exists() || fs::rename(&d, &bak).is_err() {
                    report.warnings.push(format!("{r}: orijinal dosya yedeklenemedi, atlandı"));
                    continue;
                }
                backup = true;
                report.backed_up += 1;
            }
            let kind = if fs::hard_link(&s, &d).is_ok() {
                report.linked_files += 1;
                Some("hardlink")
            } else if std::os::windows::fs::symlink_file(&s, &d).is_ok() {
                report.linked_files += 1;
                Some("symlink")
            } else if fs::copy(&s, &d).is_ok() {
                report.copied_files += 1;
                Some("copy")
            } else {
                None
            };
            match kind {
                Some(k) => state.links.push(LinkRec { rel: r, kind: k.into(), backup }),
                None => {
                    report.warnings.push(format!("{r}: dosya yerleştirilemedi"));
                    if backup {
                        let _ = fs::rename(backup_path(&d), &d);
                    }
                }
            }
        }
    }
}

/// `profile_id = None` switches back to vanilla.
pub fn activate(data_dir: &Path, game: &Game, profile_id: Option<&str>) -> Result<ActivationReport, String> {
    let dir = game_dir(game)?;
    if let Some(id) = profile_id {
        if !files_dir(data_dir, &game.id, id).is_dir() {
            return Err("Profil bulunamadı".into());
        }
    }
    let mut report = ActivationReport::default();
    let mut state = load_state(data_dir, &game.id);
    let old_store = state.active_id.as_ref().map(|id| files_dir(data_dir, &game.id, id));
    deactivate(&dir, old_store.as_deref(), &mut state, &mut report);
    // Persist the vanilla state before linking so a crash mid-way stays recoverable.
    save_json(&state_path(data_dir, &game.id), &state)?;
    if let Some(id) = profile_id {
        let store = files_dir(data_dir, &game.id, id);
        state.active_id = Some(id.to_string());
        link_tree(&store, &dir, "", &mut state, &mut report);
        save_json(&state_path(data_dir, &game.id), &state)?;
        if report.copied_files > 0 {
            report.warnings.push(format!(
                "{} dosya bağlanamadığı için kopyalandı (farklı sürücü veya izin kısıtı).",
                report.copied_files
            ));
        }
    }
    Ok(report)
}

/// Copies a file or folder into the profile under `target_rel` (relative to the game folder).
pub fn import(
    data_dir: &Path,
    game: &Game,
    profile_id: &str,
    source: &str,
    target_rel: &str,
) -> Result<u64, String> {
    let src = PathBuf::from(source);
    if !src.exists() {
        return Err(format!("Kaynak bulunamadı: {source}"));
    }
    let rel = target_rel.trim().trim_matches(|c| c == '\\' || c == '/');
    if rel.split(|c| c == '\\' || c == '/').any(|p| p == "..") || Path::new(rel).is_absolute() {
        return Err("Hedef yol oyun klasörüne göreli olmalı".into());
    }
    let store = files_dir(data_dir, &game.id, profile_id);
    if !store.is_dir() {
        return Err("Profil bulunamadı".into());
    }
    let was_active = load_state(data_dir, &game.id).active_id.as_deref() == Some(profile_id);
    if was_active {
        activate(data_dir, game, None)?;
    }
    let base = if rel.is_empty() { store.clone() } else { store.join(rel) };
    let dst = if src.is_file() {
        base.join(src.file_name().ok_or("Geçersiz dosya adı")?)
    } else {
        base
    };
    let (files, _) = copy_tree(&src, &dst, u64::MAX)?;
    if was_active {
        activate(data_dir, game, Some(profile_id))?;
    }
    Ok(files)
}

fn walk_game(dir: &Path) -> impl Iterator<Item = walkdir::DirEntry> {
    walkdir::WalkDir::new(dir)
        .follow_links(false)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
}

/// Records the vanilla file list so later additions can be captured into a profile.
pub fn take_snapshot(data_dir: &Path, game: &Game) -> Result<u64, String> {
    let dir = game_dir(game)?;
    if load_state(data_dir, &game.id).active_id.is_some() {
        return Err("Anlık görüntü için önce Vanilla'ya geçin".into());
    }
    let mut snap = Snapshot::default();
    for e in walk_game(&dir) {
        if let Ok(rel) = e.path().strip_prefix(&dir) {
            snap.files.insert(rel.to_string_lossy().to_lowercase(), stamp(e.path()));
        }
    }
    let count = snap.files.len() as u64;
    save_json(&snapshot_path(data_dir, &game.id), &snap)?;
    Ok(count)
}

/// Moves every file that is not part of the vanilla snapshot into the profile.
pub fn capture(data_dir: &Path, game: &Game, profile_id: &str) -> Result<CaptureReport, String> {
    let dir = game_dir(game)?;
    if load_state(data_dir, &game.id).active_id.is_some() {
        return Err("Değişiklikleri yakalamak için önce Vanilla'ya geçin".into());
    }
    let snap: Snapshot = load_json(&snapshot_path(data_dir, &game.id))
        .ok_or("Önce temiz (vanilla) kurulumun anlık görüntüsünü alın")?;
    let store = files_dir(data_dir, &game.id, profile_id);
    if !store.is_dir() {
        return Err("Profil bulunamadı".into());
    }
    let mut report = CaptureReport::default();
    let entries: Vec<PathBuf> = walk_game(&dir).map(|e| e.into_path()).collect();
    for path in entries {
        let Ok(rel) = path.strip_prefix(&dir) else { continue };
        let rel_s = rel.to_string_lossy().to_string();
        if rel_s.ends_with(BACKUP_SUFFIX) {
            continue;
        }
        match snap.files.get(&rel_s.to_lowercase()) {
            Some(old) => {
                if *old != stamp(&path) && report.changed.len() < 500 {
                    report.changed.push(rel_s);
                }
            }
            None => {
                let dst = store.join(rel);
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let moved = fs::rename(&path, &dst).is_ok()
                    || (fs::copy(&path, &dst).is_ok() && fs::remove_file(&path).is_ok());
                if moved {
                    report.moved += 1;
                }
            }
        }
    }
    // Drop directories the move left empty (deepest first).
    let dirs: Vec<PathBuf> = walkdir::WalkDir::new(&dir)
        .contents_first(true)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_dir() && e.path() != dir)
        .map(|e| e.into_path())
        .collect();
    for d in dirs {
        let _ = fs::remove_dir(&d); // fails (harmlessly) unless empty
    }
    Ok(report)
}

// ---------- Config backups ----------

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct GameMeta {
    config_paths: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct BackupEntry {
    original: String,
    stored: String,
    is_dir: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct BackupManifest {
    id: String,
    label: String,
    created_at: u64,
    file_count: u64,
    size_kb: u64,
    entries: Vec<BackupEntry>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ConfigBackup {
    pub id: String,
    pub label: String,
    pub created_at: u64,
    pub file_count: u64,
    pub size_kb: u64,
}

impl From<&BackupManifest> for ConfigBackup {
    fn from(m: &BackupManifest) -> Self {
        Self { id: m.id.clone(), label: m.label.clone(), created_at: m.created_at, file_count: m.file_count, size_kb: m.size_kb }
    }
}

fn meta_path(data_dir: &Path, game_id: &str) -> PathBuf {
    data_dir.join("game_meta").join(format!("{}.json", safe_name(game_id)))
}
fn backups_root(data_dir: &Path, game_id: &str) -> PathBuf {
    data_dir.join("config-backups").join(safe_name(game_id))
}

pub fn get_config_paths(data_dir: &Path, game_id: &str) -> Vec<String> {
    load_json::<GameMeta>(&meta_path(data_dir, game_id)).unwrap_or_default().config_paths
}

pub fn set_config_paths(data_dir: &Path, game_id: &str, paths: Vec<String>) -> Result<(), String> {
    save_json(&meta_path(data_dir, game_id), &GameMeta { config_paths: paths })
}

fn simplify(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

pub fn suggest_config_paths(data_dir: &Path, game: &Game) -> Vec<String> {
    let existing = get_config_paths(data_dir, &game.id);
    let mut out: Vec<String> = Vec::new();
    let key = simplify(&game.name);
    // Per-user folders named after the game.
    if key.len() >= 4 {
        let home = std::env::var("USERPROFILE").unwrap_or_default();
        let roots = [
            format!(r"{home}\Documents\My Games"),
            format!(r"{home}\Documents"),
            format!(r"{home}\Saved Games"),
            std::env::var("LOCALAPPDATA").unwrap_or_default(),
            std::env::var("APPDATA").unwrap_or_default(),
        ];
        for root in roots.iter().filter(|r| !r.is_empty()) {
            let Ok(rd) = fs::read_dir(root) else { continue };
            for e in rd.flatten() {
                let n = simplify(&e.file_name().to_string_lossy());
                if e.path().is_dir() && n.len() >= 4 && (n.contains(&key) || key.contains(&n)) {
                    out.push(e.path().to_string_lossy().to_string());
                }
            }
        }
    }
    // Config-looking files inside the game folder.
    let exts = ["ini", "cfg", "json", "xml", "toml", "yaml", "yml"];
    let mut found = 0;
    for e in walkdir::WalkDir::new(&game.install_dir).max_depth(4).follow_links(false).into_iter().flatten() {
        if found >= 40 {
            break;
        }
        if !e.file_type().is_file() {
            continue;
        }
        let ext = e.path().extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        if exts.contains(&ext.as_str()) && size < 2 * 1024 * 1024 {
            let lower = e.path().to_string_lossy().to_lowercase();
            if lower.contains("config") || lower.contains("settings") || lower.contains("user") || ext == "ini" || ext == "cfg" {
                out.push(e.path().to_string_lossy().to_string());
                found += 1;
            }
        }
    }
    out.retain(|p| !existing.iter().any(|x| x.eq_ignore_ascii_case(p)));
    out.dedup();
    out
}

pub fn backup_configs(data_dir: &Path, game_id: &str, label: &str) -> Result<ConfigBackup, String> {
    let paths = get_config_paths(data_dir, game_id);
    if paths.is_empty() {
        return Err("Önce yedeklenecek config yollarını ekleyin".into());
    }
    let id = format!("b{}", now_ms());
    let dir = backups_root(data_dir, game_id).join(&id);
    let mut m = BackupManifest {
        id: id.clone(),
        label: if label.trim().is_empty() { "Yedek".into() } else { label.trim().into() },
        created_at: now_ms(),
        file_count: 0,
        size_kb: 0,
        entries: vec![],
    };
    let mut bytes = 0;
    for (i, p) in paths.iter().enumerate() {
        let src = Path::new(p);
        if !src.exists() {
            continue;
        }
        let stored = format!("{i}");
        let (files, b) = copy_tree(src, &dir.join(&stored), 64 * 1024 * 1024)?;
        m.file_count += files;
        bytes += b;
        m.entries.push(BackupEntry { original: p.clone(), stored, is_dir: src.is_dir() });
    }
    if m.entries.is_empty() {
        let _ = fs::remove_dir_all(&dir);
        return Err("Config yollarının hiçbiri bulunamadı".into());
    }
    m.size_kb = bytes / 1024;
    save_json(&dir.join("manifest.json"), &m)?;
    Ok((&m).into())
}

pub fn list_config_backups(data_dir: &Path, game_id: &str) -> Vec<ConfigBackup> {
    let mut out: Vec<ConfigBackup> = Vec::new();
    if let Ok(rd) = fs::read_dir(backups_root(data_dir, game_id)) {
        for e in rd.flatten() {
            if let Some(m) = load_json::<BackupManifest>(&e.path().join("manifest.json")) {
                out.push((&m).into());
            }
        }
    }
    out.sort_by_key(|b| std::cmp::Reverse(b.created_at));
    out
}

pub fn restore_config_backup(data_dir: &Path, game_id: &str, backup_id: &str) -> Result<u64, String> {
    let dir = backups_root(data_dir, game_id).join(safe_name(backup_id));
    let m: BackupManifest = load_json(&dir.join("manifest.json")).ok_or("Yedek bulunamadı")?;
    // Safety net: keep what is about to be overwritten.
    let _ = backup_configs(data_dir, game_id, "Geri yükleme öncesi otomatik yedek");
    let mut files = 0;
    for e in &m.entries {
        let (n, _) = copy_tree(&dir.join(&e.stored), Path::new(&e.original), u64::MAX)?;
        files += n;
    }
    Ok(files)
}

pub fn delete_config_backup(data_dir: &Path, game_id: &str, backup_id: &str) -> Result<(), String> {
    let dir = backups_root(data_dir, game_id).join(safe_name(backup_id));
    if dir.is_dir() {
        fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}
