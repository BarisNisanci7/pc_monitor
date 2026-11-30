# PC Monitor

Windows 10/11 için sistem monitörü, oyun optimizasyonu, mod profil yöneticisi ve telemetri paneli.
Tauri v2 (Rust) + React/TypeScript/Tailwind; yükseltilmiş sensör/fan/FPS işleri için küçük bir .NET Framework 4.8 yardımcı süreci (`PcmBridge.exe`).

## Çalıştırma

```powershell
pnpm install
pnpm bridge        # C# yardımcı süreci src-tauri/resources/bridge içine derler
pnpm tauri dev     # geliştirme
pnpm tauri build   # kurulum paketi: src-tauri/target/release/bundle/nsis
```

Testler (gerçek donanım + geçici klasör üzerinde): `cargo test --lib -- --test-threads=1` (`src-tauri` içinde).

## Yapı

| Yol | İçerik |
| --- | --- |
| `src-tauri/src/hardware.rs` | CPU topolojisi (CCD / P-E çekirdek maskeleri), GPU, monitör, disk algılama |
| `src-tauri/src/telemetry.rs` | 1 Hz örnekleme döngüsü, fan eğrileri, FPS seçimi, tepsi ipucu |
| `src-tauri/src/gpu.rs` | NVML (NVIDIA) ve PDH (AMD/Intel) GPU telemetrisi |
| `src-tauri/src/games.rs`, `optimizer.rs` | Steam/Epic/GOG/Xbox tarama, oyun modu (güç planı, öncelik, affinity) ve geri yükleme |
| `src-tauri/src/profiles.rs`, `logs.rs` | Junction/hardlink profil geçişi, config yedekleri, mod log analizi |
| `src-tauri/src/benchmark.rs` | Süreli kayıt, FPS istatistikleri, JSON/CSV çıktısı |
| `src-tauri/src/bridge.rs` + `bridge/` | LibreHardwareMonitor sensörleri, fan kontrolü, ETW kare süreleri |
| `src-tauri/src/automation.rs` | Hazır fan profilleri, klavye RGB modları, sıcaklık uyarıları |
| `src-tauri/src/overlay.rs` | Oyun içi gösterge (OSD): şeffaf, üstte duran, tıklama geçiren pencere (`#/overlay`) |
| `src/` | Arayüz; `#/panel` ikinci monitör paneli |

## Yönetici izni gerektirenler

Uygulamanın kendisi standart kullanıcıyla çalışır. "Gelişmiş sensörleri başlat" yardımcı süreci UAC ile yükseltir; şunlar yalnızca o zaman gelir:

- FPS / %1 low (ETW: DXGI ve D3D9 present olayları),
- anakart fan kontrolü ve CPU çekirdek sıcaklıkları (LibreHardwareMonitor 0.9.6; MSR/SuperIO erişimi için [PawnIO](https://pawnio.eu) sürücüsü kurulu olmalı),
- Uniwill/Tongfang kasalı dizüstülerde (Monster, XMG, TUXEDO...) EC sıcaklık ve fan devri; fan *kontrolü* deneyseldir ve Ayarlar'dan ayrıca açılır.

Veriler `%APPDATA%\com.pcmonitor.app` altında tutulur (ayarlar, profiller, yedekler, benchmark sonuçları).
