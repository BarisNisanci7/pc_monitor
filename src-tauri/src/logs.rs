//! Mod-loader log analysis: turns common failure lines into readable findings.

use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LogFinding {
    pub file: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub line: String,
    pub line_no: u32,
}

struct Rule {
    any: &'static [&'static str],
    severity: &'static str,
    title: &'static str,
    detail: &'static str,
}

const RULES: &[Rule] = &[
    Rule {
        any: &["missing dependencies", "missing dependency", "could not load file or assembly", "filenotfoundexception", "dependency not found", "requires the following", "error 126", "the specified module could not be found"],
        severity: "error",
        title: "Eksik bağımlılık",
        detail: "Bir mod ihtiyaç duyduğu başka bir modu / kütüphaneyi bulamıyor. Satırda adı geçen bağımlılığı kurun (ör. RED4ext, ArchiveXL, TweakXL, Codeware, BepInEx eklentisi veya VC++ Redistributable).",
    },
    Rule {
        any: &["version mismatch", "incompatible", "is not compatible", "unsupported game version", "unsupported runtime", "requires version", "was built for", "requires game version", "outdated", "error 193"],
        severity: "error",
        title: "Sürüm uyumsuzluğu",
        detail: "Mod, oyunun ya da mod yükleyicinin farklı bir sürümü için derlenmiş. Modu ve yükleyiciyi oyun sürümüne uygun sürüme güncelleyin.",
    },
    Rule {
        any: &["compilation failed", "redscript compilation", "unresolved reference", "unresolved type", "unresolved method", "unresolved import", "could not resolve"],
        severity: "error",
        title: "Script derleme hatası",
        detail: "Script'ler derlenemedi; genellikle eksik bir bağımlılık veya aynı sınıfı/metodu değiştiren iki mod yüzünden olur. Hatanın geçtiği dosyanın ait olduğu modu güncelleyin ya da kaldırın.",
    },
    Rule {
        any: &["conflict", "already registered", "already exists", "duplicate", "overridden by", "was already", "is already defined", "multiple definitions"],
        severity: "warning",
        title: "Mod çakışması",
        detail: "İki mod aynı kaydı / dosyayı / metodu değiştiriyor. Yalnızca biri etkili olur; yükleme sırasını düzenleyin veya modlardan birini kaldırın.",
    },
    Rule {
        any: &["access violation", "exception_access_violation", "unhandled exception", "fatal error", "crashed", "stack overflow", "nullreferenceexception"],
        severity: "error",
        title: "Çökme / işlenmeyen hata",
        detail: "Oyun veya bir eklenti çöktü. Hemen üstündeki satırlarda adı geçen son yüklenen mod büyük olasılıkla sorumlu.",
    },
    Rule {
        any: &["access is denied", "permission denied", "unauthorizedaccessexception", "sharing violation"],
        severity: "warning",
        title: "Dosya erişim hatası",
        detail: "Bir dosyaya yazılamadı/okunamadı. Oyun klasörü korumalı bir konumda olabilir ya da dosya başka bir program tarafından kilitli.",
    },
    Rule {
        any: &["out of memory", "bad allocation", "out of video memory", "failed to allocate"],
        severity: "error",
        title: "Bellek yetersizliği",
        detail: "RAM veya VRAM tükendi. Doku kalitesini / doku modlarını azaltın, arka plan uygulamalarını kapatın.",
    },
    Rule {
        any: &["failed to load", "could not be loaded", "couldn't load", "failed to initialize", "failed to hook", "hook failed", "sigscan failed", "pattern not found"],
        severity: "error",
        title: "Eklenti yüklenemedi",
        detail: "Bir eklenti başlatılamadı; çoğunlukla oyun güncellemesinden sonra eski kalan eklentilerde görülür. Eklentiyi güncelleyin.",
    },
];

fn classify(line: &str) -> Option<&'static Rule> {
    let lower = line.to_lowercase();
    RULES.iter().find(|r| r.any.iter().any(|p| lower.contains(p)))
}

fn generic_error(line: &str) -> bool {
    let l = line.to_lowercase();
    l.contains("[error") || l.contains(" error:") || l.contains("[err]") || l.contains("[fatal") || l.contains("exception:")
}

/// Reads at most the last 1.5 MB of a log.
fn read_tail(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    const MAX: u64 = 1_500_000;
    if len > MAX {
        f.seek(SeekFrom::Start(len - MAX)).ok()?;
    }
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    // BepInEx / Unity logs are UTF-8; some loaders write UTF-16.
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let wide: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some(String::from_utf16_lossy(&wide))
    } else {
        Some(String::from_utf8_lossy(&bytes).to_string())
    }
}

fn newest_logs(dir: &Path, limit: usize) -> Vec<PathBuf> {
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let p = e.path();
            p.is_file() && matches!(p.extension().and_then(|x| x.to_str()), Some("log") | Some("txt"))
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().take(limit).map(|x| x.1).collect()
}

fn candidates(game_dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let fixed = [
        r"BepInEx\LogOutput.log",
        r"BepInEx\ErrorLog.log",
        r"MelonLoader\Latest.log",
        r"bin\x64\plugins\cyber_engine_tweaks\cyber_engine_tweaks.log",
        r"r6\logs\redscript_rCURRENT.log",
        r"r6\logs\input_loader.log",
        r"red4ext\plugins\ArchiveXL\ArchiveXL.log",
        r"red4ext\plugins\TweakXL\TweakXL.log",
        r"red4ext\plugins\Codeware\Codeware.log",
        r"SMAPI-latest.txt",
        r"ReShade.log",
        r"dxvk.log",
    ];
    for f in fixed {
        let p = game_dir.join(f);
        if p.is_file() {
            out.push(p);
        }
    }
    for d in [r"red4ext\logs", r"r6\logs", r"logs", r"Logs", r"BepInEx"] {
        out.extend(newest_logs(&game_dir.join(d), 3));
    }
    out.extend(newest_logs(game_dir, 4));
    // Anything named like a crash log a few levels down.
    for e in walkdir::WalkDir::new(game_dir).max_depth(3).follow_links(false).into_iter().flatten() {
        if out.len() > 40 {
            break;
        }
        let name = e.file_name().to_string_lossy().to_lowercase();
        if e.file_type().is_file() && (name.contains("crash") || name.contains("error")) && (name.ends_with(".log") || name.ends_with(".txt")) {
            out.push(e.into_path());
        }
    }
    let mut seen = HashSet::new();
    out.retain(|p| seen.insert(p.to_string_lossy().to_lowercase()));
    out
}

pub fn analyze(game_dir: &Path) -> Vec<LogFinding> {
    let mut findings = Vec::new();
    for path in candidates(game_dir) {
        let Some(text) = read_tail(&path) else { continue };
        let file = path.strip_prefix(game_dir).unwrap_or(&path).to_string_lossy().to_string();
        let mut seen: HashSet<String> = HashSet::new();
        let mut generic = 0;
        for (i, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.len() > 2000 {
                continue;
            }
            let (severity, title, detail) = if let Some(r) = classify(line) {
                (r.severity, r.title, r.detail)
            } else if generic_error(line) && generic < 15 {
                generic += 1;
                ("warning", "Hata satırı", "Günlükte hata olarak işaretlenmiş bir satır. Tek başına sorun olmayabilir; çökme yaşıyorsanız ilgili modu kontrol edin.")
            } else {
                continue;
            };
            // Same message repeated every frame should appear once.
            let key: String = line.chars().filter(|c| !c.is_ascii_digit()).take(160).collect();
            if !seen.insert(format!("{title}|{key}")) {
                continue;
            }
            findings.push(LogFinding {
                file: file.clone(),
                severity: severity.into(),
                title: title.into(),
                detail: detail.into(),
                line: line.chars().take(400).collect(),
                line_no: i as u32 + 1,
            });
            if findings.len() >= 200 {
                return findings;
            }
        }
    }
    findings.sort_by_key(|f| if f.severity == "error" { 0 } else { 1 });
    findings
}
