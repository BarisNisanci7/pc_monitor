# PC Monitor

Windows 10/11 için sistem monitörü, oyun optimizasyonu, mod profil yöneticisi ve telemetri paneli.

Tauri v2 (Rust) + React / TypeScript / Tailwind ile yazıldı. Yönetici yetkisi isteyen sensör, fan ve FPS işleri küçük bir .NET Framework 4.8 yardımcı sürecinde (`PcmBridge.exe`) çalışır; uygulamanın kendisi standart kullanıcıyla açılır.

![Genel Bakış ekranı](docs/genel-bakis.png)

## Özellikler

**İzleme**

- **Genel Bakış** — CPU, GPU, RAM ve VRAM için canlı göstergeler, son 90 saniyenin grafiği, çekirdek yükleri, fanlar ve en çok kaynak kullanan işlemler.
- **Donanım** — sistem, işlemci topolojisi (P-Core / E-Core, çift CCD / V-Cache), ekran kartları, monitörler ve diskler.
- **Sensörler & Fanlar** — LibreHardwareMonitor sensörleri, hazır fan profilleri (Sessiz, Dengeli, Performans, Maksimum) ve fan başına manuel hız ya da sıcaklık eğrisi. İşlemci güç limitleri, salt okunur: AMD Ryzen 9000'de Precision Boost (PPT / TDC / EDC / sıcaklık, SMU güç tablosundan), Intel'de PL1 / PL2, TjMax ve frekansı o an sınırlayan neden (RAPL MSR'lerinden).
- **Telemetri** — ikinci monitöre sürüklenip tam ekran yapılabilen canlı izleme paneli.
- **Aydınlatma** — Gigabyte / AORUS anakart ve kasa RGB'si (RGB Fusion 2, USB), MSI anakart ve kasa RGB'si (Mystic Light, USB) ile Uniwill ve Clevo dizüstü klavye RGB'si: sabit renk, gökkuşağı, sıcaklığa göre renk.

**Oyun**

- **Oyunlar** — Steam, Epic, GOG ve Xbox kütüphanelerini tarar. Oyun başladığında güç planını, işlem önceliğini ve çekirdek benzeşimini ayarlar, oyun kapanınca geri alır.
- **İşlemler** — çalışan işlemlerin öncelik sınıfını ve CPU benzeşimini değiştirme.
- **Mod Profilleri** — junction / hardlink ile anında profil geçişi, config yedekleri ve mod log analizi.
- **Benchmark** — süreli kayıt, FPS istatistikleri, iki sonucu karşılaştırma, JSON / CSV çıktısı.
- **Oyun İçi Gösterge** — oyunun üzerinde duran, tıklamaları geçiren, öğeleri seçilebilen gösterge (OSD).

Ayrıca: sistem tepsisinde çalışma, Windows ile başlatma, sıcaklık eşiği bildirimleri.

## Kurulum

[Releases](https://github.com/BarisNisanci7/pc_monitor/releases) sayfasından `PC Monitor_x.y.z_x64-setup.exe` dosyasını indirip çalıştırın. Yönetici izni gerekmez; uygulama kullanıcı klasörüne kurulur.

- **WebView2** Windows 11'de hazırdır; eksikse kurulum onu otomatik indirir.
- **.NET Framework 4.8** (gelişmiş sensörler, fan, FPS, RGB için) Windows 10 1903 ve sonrasında hazırdır; eksikse kurulum uyarır ve indirme sayfasını açmayı önerir.
- **PawnIO** sürücüsü (CPU çekirdek sıcaklıkları, anakart fanları) kurulu değilse kurulum sonunda sorulur. Kabul edilirse resmi sürüm [github.com/namazso/PawnIO.Setup](https://github.com/namazso/PawnIO.Setup)'tan indirilir, SHA256 özeti doğrulanır ve kurulur (UAC onayı ister). PawnIO, PC Monitor ile birlikte dağıtılmaz; [pawnio.eu](https://pawnio.eu)'dan ayrıca da kurulabilir.

Kurulum dosyası imzasız olduğu için Windows SmartScreen uyarı verebilir: **Ek bilgi → Yine de çalıştır**.

## Gereksinimler (derlemek için)

- Windows 10 veya 11 (x64)
- [Node.js](https://nodejs.org) ve [pnpm](https://pnpm.io)
- [Rust](https://rustup.rs) ve Visual Studio C++ Build Tools
- .NET SDK (yardımcı süreci derlemek için; hedef .NET Framework 4.8)

## Çalıştırma

```powershell
pnpm install
pnpm bridge        # C# yardımcı süreci src-tauri/resources/bridge içine derler
pnpm tauri dev     # geliştirme
pnpm tauri build   # kurulum paketi: src-tauri/target/release/bundle/nsis
```

Yardımcı sürecin derleme çıktıları depoda tutulmaz; yeni bir klonda `pnpm tauri dev` veya `pnpm tauri build` öncesinde `pnpm bridge` çalıştırılmalıdır.

Testler (gerçek donanım + geçici klasör üzerinde): `cargo test --lib -- --test-threads=1` (`src-tauri` içinde).

## Yönetici izni gerektirenler

"Gelişmiş sensörleri başlat" yardımcı süreci UAC ile yükseltir; şunlar yalnızca o zaman gelir:

- FPS / %1 low (ETW: DXGI ve D3D9 present olayları),
- anakart fan kontrolü ve CPU çekirdek sıcaklıkları (LibreHardwareMonitor 0.9.6; MSR/SuperIO erişimi için [PawnIO](https://pawnio.eu) sürücüsü kurulu olmalı),
- Uniwill/Tongfang kasalı dizüstülerde (Monster, XMG, TUXEDO...) EC sıcaklık ve fan devri, klavye aydınlatması.
- Clevo kasalı dizüstülerde (Monster Abra, XMG, Sager, System76...) fan hızı ve sıcaklık, fan kontrolü ve bölgeli RGB klavye. Üreticinin Control Center sürücüsündeki `InsydeDCHU.dll` kullanılır (PC Monitor ile dağıtılmaz); sürücü kurulu değilse bu bölüm devreye girmez.

Yardımcı süreç çalışmadan da uygulama temel telemetriyle (kullanım, bellek, GPU) çalışır.

> **Uyarı:** Dizüstü EC fan *kontrolü* deneyseldir ve Ayarlar'dan ayrıca açılır. Gömülü denetleyiciye doğrudan yazar ve üretici tarafından desteklenmez; yanlış fan hızı aşırı ısınmaya yol açabilir. Bilgisayarı yeniden başlatmak EC'yi fabrika davranışına döndürür.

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
| `bridge/PawnIo/` | Yardımcı sürece gömülü PawnIO modülü `IntelMCHBAR.bin` (Intel MMIO güç limiti okuma). [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) 0.2.12 resmi sürümünden, değiştirilmeden; LGPL-2.1 (`bridge/PawnIo/COPYING`) |
| `bridge/ClevoDchu.cs` | Clevo DCHU arayüzü: fan bilgisi ve hızı, klavye aydınlatması (komut numaraları Linux tuxedo-drivers ile aynı) |
| `src-tauri/src/automation.rs` | Hazır fan profilleri, klavye RGB modları, sıcaklık uyarıları |
| `src-tauri/src/overlay.rs` | Oyun içi gösterge: şeffaf, üstte duran, tıklama geçiren pencere (`#/overlay`) |
| `src/pages/` | Arayüz sayfaları (yukarıdaki her özellik için bir dosya) |
| `src/components/` | Ortak bileşenler (`ui.tsx`), grafikler (`charts.tsx`), ikinci monitör paneli (`#/panel`) ve gösterge |
| `src/index.css` | Tema: renkler, yazı tipleri, animasyonlar |
| `diag/` | Uniwill EC ve yardımcı süreç için tanı betikleri |

## Veriler

Ayarlar, profiller, yedekler ve benchmark sonuçları `%APPDATA%\com.pcmonitor.app` altında tutulur.
