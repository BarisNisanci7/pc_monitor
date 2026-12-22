//! Installed-game discovery: Steam, Epic, GOG, Xbox/Game Pass and manual executables.

use crate::util::{load_json, safe_name, save_json_backed};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use winreg::RegKey;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub name: String,
    pub source: String,
    pub install_dir: String,
    pub exe: Option<String>,
    #[serde(default)]
    pub running: bool,
}

/// Quoted tokens of one VDF/ACF line: `"key"   "value"` -> ["key", "value"].
fn vdf_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut inside = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if inside {
                    out.push(std::mem::take(&mut cur));
                }
                inside = !inside;
            }
            '\\' if inside => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            _ if inside => cur.push(c),
            _ => {}
        }
    }
    out
}

/// Steam programs that run in the background all day. They are not games, and must not start
/// game mode: Wallpaper Engine, Lossless Scaling, Soundpad, Borderless Gaming, DisplayFusion.
const STEAM_BACKGROUND_APPS: [&str; 5] = ["431960", "993090", "629520", "388080", "227260"];

fn steam_root() -> Option<PathBuf> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .and_then(|k| k.get_value::<String, _>("SteamPath"))
        .ok();
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\WOW6432Node\Valve\Steam")
        .and_then(|k| k.get_value::<String, _>("InstallPath"))
        .ok();
    // HKLM keeps the original casing; HKCU's SteamPath is lower-cased with forward slashes.
    hklm.into_iter().chain(hkcu).map(PathBuf::from).find(|p| p.is_dir())
}

fn scan_steam(out: &mut Vec<Game>) {
    let Some(root) = steam_root() else { return };
    let root = PathBuf::from(root.to_string_lossy().replace('/', "\\"));
    let mut libs = vec![root.clone()];
    if let Ok(text) = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        for line in text.lines() {
            let t = vdf_tokens(line);
            if t.len() >= 2 && t[0].eq_ignore_ascii_case("path") {
                let p = PathBuf::from(t[1].replace('/', "\\"));
                let norm = |x: &Path| x.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
                if !libs.iter().any(|l| norm(l) == norm(&p)) {
                    libs.push(p);
                }
            }
        }
    }
    for lib in libs {
        let apps = lib.join("steamapps");
        let Ok(rd) = fs::read_dir(&apps) else { continue };
        for entry in rd.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Ok(text) = fs::read_to_string(entry.path()) else { continue };
            let (mut appid, mut name, mut dir) = (String::new(), String::new(), String::new());
            for line in text.lines() {
                let t = vdf_tokens(line);
                if t.len() < 2 {
                    continue;
                }
                match t[0].to_lowercase().as_str() {
                    "appid" if appid.is_empty() => appid = t[1].clone(),
                    "name" if name.is_empty() => name = t[1].clone(),
                    "installdir" if dir.is_empty() => dir = t[1].clone(),
                    _ => {}
                }
            }
            let lname = name.to_lowercase();
            if appid.is_empty()
                || dir.is_empty()
                || appid == "228980"
                || STEAM_BACKGROUND_APPS.contains(&appid.as_str())
                || lname.contains("redistributable")
                || lname.starts_with("proton")
                || lname.contains("steam linux runtime")
                || lname.contains("steamvr")
            {
                continue;
            }
            let install = apps.join("common").join(&dir);
            if !install.is_dir() || out.iter().any(|g| g.id == format!("steam-{appid}")) {
                continue;
            }
            out.push(Game {
                id: format!("steam-{appid}"),
                name,
                source: "steam".into(),
                install_dir: install.to_string_lossy().to_string(),
                exe: None,
                running: false,
            });
        }
    }
}

fn scan_epic(out: &mut Vec<Game>) {
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    let dir = Path::new(&base).join(r"Epic\EpicGamesLauncher\Data\Manifests");
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if entry.path().extension().and_then(|e| e.to_str()) != Some("item") {
            continue;
        }
        let Some(v) = load_json::<serde_json::Value>(&entry.path()) else { continue };
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        if v.get("bIsIncompleteInstall").and_then(|b| b.as_bool()).unwrap_or(false) {
            continue;
        }
        let install = s("InstallLocation");
        if install.is_empty() || !Path::new(&install).is_dir() {
            continue;
        }
        let app = s("AppName");
        let exe = s("LaunchExecutable");
        out.push(Game {
            id: format!("epic-{}", safe_name(&app)),
            name: s("DisplayName"),
            source: "epic".into(),
            exe: if exe.is_empty() {
                None
            } else {
                Some(Path::new(&install).join(exe).to_string_lossy().to_string())
            },
            install_dir: install,
            running: false,
        });
    }
}

fn scan_gog(out: &mut Vec<Game>) {
    for path in [r"SOFTWARE\WOW6432Node\GOG.com\Games", r"SOFTWARE\GOG.com\Games"] {
        let Ok(root) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path) else { continue };
        for id in root.enum_keys().flatten() {
            let Ok(k) = root.open_subkey(&id) else { continue };
            let get = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
            if !get("dependsOn").is_empty() {
                continue; // DLC entry
            }
            let install = get("path");
            if install.is_empty() || !Path::new(&install).is_dir() {
                continue;
            }
            let gid = format!("gog-{}", safe_name(&id));
            if out.iter().any(|g| g.id == gid) {
                continue;
            }
            let exe = get("exe");
            out.push(Game {
                id: gid,
                name: get("gameName"),
                source: "gog".into(),
                install_dir: install,
                exe: if exe.is_empty() { None } else { Some(exe) },
                running: false,
            });
        }
    }
}

fn scan_xbox(out: &mut Vec<Game>) {
    for disk in sysinfo::Disks::new_with_refreshed_list().iter() {
        let root = disk.mount_point().join("XboxGames");
        let Ok(rd) = fs::read_dir(&root) else { continue };
        for entry in rd.flatten() {
            if !entry.path().is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let content = entry.path().join("Content");
            let install = if content.is_dir() { content } else { entry.path() };
            let id = format!("xbox-{}", safe_name(&name));
            if out.iter().any(|g| g.id == id) {
                continue;
            }
            out.push(Game {
                id,
                name,
                source: "xbox".into(),
                install_dir: install.to_string_lossy().to_string(),
                exe: None,
                running: false,
            });
        }
    }
}

pub fn manual_path(data_dir: &Path) -> PathBuf {
    data_dir.join("manual_games.json")
}

pub fn load_manual(data_dir: &Path) -> Vec<Game> {
    load_json(&manual_path(data_dir)).unwrap_or_default()
}

pub fn save_manual(data_dir: &Path, games: &[Game]) -> Result<(), String> {
    let manual: Vec<&Game> = games.iter().filter(|g| g.source == "manual").collect();
    save_json_backed(&manual_path(data_dir), &manual)
}

pub fn make_manual(exe_path: &str, name: Option<String>) -> Result<Game, String> {
    let exe = Path::new(exe_path);
    if !exe.is_file() {
        return Err(format!("Dosya bulunamadı: {exe_path}"));
    }
    let stem = exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut hash: u32 = 2166136261;
    for b in exe_path.to_lowercase().bytes() {
        hash = (hash ^ b as u32).wrapping_mul(16777619);
    }
    Ok(Game {
        id: format!("manual-{}-{hash:08x}", safe_name(&stem)),
        name: name.filter(|n| !n.trim().is_empty()).unwrap_or(stem),
        source: "manual".into(),
        install_dir: exe.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        exe: Some(exe_path.to_string()),
        running: false,
    })
}

/// Scans every launcher; a launcher that is missing or unreadable simply contributes nothing.
pub fn scan_all(data_dir: &Path) -> Vec<Game> {
    let mut out = Vec::new();
    scan_steam(&mut out);
    scan_epic(&mut out);
    scan_gog(&mut out);
    scan_xbox(&mut out);
    out.retain(|g| !g.name.trim().is_empty());
    out.sort_by_key(|g| g.name.to_lowercase());
    out.extend(load_manual(data_dir));
    out
}
