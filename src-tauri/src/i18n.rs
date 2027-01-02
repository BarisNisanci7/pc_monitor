//! The few texts the Rust side shows by itself (tray menu, Windows notifications) in the
//! chosen UI language. Everything else reaches the user through the web UI, which
//! translates backend messages itself (src/lib/i18n.ts, tb()).

use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

/// "tr" or "en"; anything else counts as Turkish.
pub fn set(lang: &str) {
    EN.store(lang == "en", Ordering::Relaxed);
}

pub fn en() -> bool {
    EN.load(Ordering::Relaxed)
}

pub fn valid(lang: &str) -> bool {
    matches!(lang, "tr" | "en")
}

/// English for a fixed Turkish text; the Turkish text itself when Turkish is on or no
/// translation exists.
pub fn tr<'a>(s: &'a str) -> &'a str {
    if !en() {
        return s;
    }
    match s {
        "PC Monitor'ü göster" => "Show PC Monitor",
        "Telemetri paneli" => "Telemetry panel",
        "Benchmark başlat / durdur" => "Start / stop benchmark",
        "Oyun içi göstergeyi aç / kapat" => "Toggle in-game overlay",
        "Çıkış" => "Quit",
        "Fan profili" => "Fan profile",
        "Hızlı profil" => "Quick profile",
        "Turbo soğutma (2 dakika)" => "Turbo cooling (2 minutes)",
        "Işıkları kapat" => "Lights off",
        "Monitör parlaklığı" => "Monitor brightness",
        "Otomatik" => "Automatic",
        "Sessiz" => "Silent",
        "Dengeli" => "Balanced",
        "Performans" => "Performance",
        "Maksimum" => "Maximum",
        "Özel" => "Custom",
        "İşlemci" => "CPU",
        "Ekran kartı" => "GPU",
        "PC Monitor — yüksek sıcaklık" => "PC Monitor — high temperature",
        "PC Monitor — işlemci kısılıyor" => "PC Monitor — CPU is throttling",
        "PC Monitor — fan durdu" => "PC Monitor — fan stopped",
        "PC Monitor — kritik sıcaklık" => "PC Monitor — critical temperature",
        "CPU Fanı" => "CPU Fan",
        "GPU Fanı" => "GPU Fan",
        "PC Monitor — oyun özeti" => "PC Monitor — game summary",
        "PC Monitor — soğutma zayıflıyor" => "PC Monitor — cooling is getting weaker",
        "PC Monitor — donanım hatası" => "PC Monitor — hardware error",
        "PC Monitor — yeni uygulama internette" => "PC Monitor — new app online",
        "PC Monitor — gösterge görünmüyor" => "PC Monitor — overlay is hidden",
        "Pencere açılamadı; nedeni hata kaydında" => "The window could not be opened; the error log says why",
        "PC Monitor arka planda çalışmaya devam ediyor. Simgesi saatin yanında; tamamen kapatmak için sağ tıklayıp Çıkış'ı seçin." => {
            "PC Monitor keeps running in the background. Its icon is next to the clock; to close it completely, right-click it and choose Quit."
        }
        "Sensör köprüsü çalışmıyor" => "The sensor bridge is not running",
        "Denetlenebilen fan bulunamadı" => "No fan that can be controlled was found",
        "Önce Aydınlatma sayfasından bir ışık seçin" => "Pick a light on the Lighting page first",
        "Işıklar zaten kapalı; açmak için Aydınlatma sayfasından bir ışık seçin" => "The lights are already off; pick a light on the Lighting page to turn them on",
        _ => s,
    }
}
