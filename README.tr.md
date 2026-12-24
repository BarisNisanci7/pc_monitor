<div align="center">

# PC Monitor

**Windows 10/11 için sistem monitörü, fan ve RGB kontrolü ve oyun optimizasyonu, tek ve hafif bir uygulamada.**

[![Son sürüm](https://img.shields.io/github/v/release/BarisNisanci7/pc_monitor?label=indir&color=2ea043)](https://github.com/BarisNisanci7/pc_monitor/releases/latest)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4)
![Tauri v2](https://img.shields.io/badge/Tauri-v2-24c8db)
![Diller](https://img.shields.io/badge/Aray%C3%BCz-T%C3%BCrk%C3%A7e%20%7C%20English-8957e5)

[English](README.md) · Türkçe

![Genel Bakış](docs/screenshots/overview.jpg)

</div>

PC Monitor, çoğu bilgisayarda birikmiş üretici araçlarının (sensör izleyici, fan programı, RGB uygulaması, oyun hızlandırıcı) yerini tek bir küçük uygulamayla alır. Tauri v2 (Rust) ve React ile yazıldı. Yönetici yetkisi isteyen işler (sensörler, fanlar, FPS, RGB) küçük bir yardımcı süreçte çalışır; uygulamanın kendisi standart kullanıcıyla açılır.

## Özellikler

### İzleme
- **Genel Bakış** — CPU, GPU, RAM ve VRAM için canlı göstergeler, son 90 saniyenin grafiği, çekirdek yükleri, fanlar ve en çok kaynak kullanan işlemler.
- **Sensörler ve fanlar** — tüm LibreHardwareMonitor sensörleri; hazır fan profilleri (Sessiz, Dengeli, Performans, Maksimum), fan başına manuel hız ya da sıcaklık eğrisi, oyun sırasında ayrı profil.
- **İşlemci güç limitleri (salt okunur)** — AMD Ryzen'de PPT / TDC / EDC / sıcaklık; Intel'de MSR, MMIO ve dizüstü EC'den PL1 / PL2 ve işlemciyi o an neyin kıstığı.
- **Telemetri** — düzeni değiştirilebilen, ikinci monitöre sürüklenip tam ekran yapılabilen canlı panel; kısılma geçmişi, sürekli CSV kaydı ve "son 5 dakikayı kaydet".
- **Donanım** — işlemci topolojisi (P/E çekirdek, çift CCD / V-Cache), ekran kartları, monitörler, NVMe sağlığı, BIOS ve sürücü sürümleri.
- **Pil (dizüstü)** — şarj, yıpranma, kapasite, döngü sayısı, anlık şarj / deşarj gücü ve kalan süre. Prize takınca / çekince güç planını ve ekran yenileme hızını değiştirir.

### Ağ
- Bağdaştırıcı hızları, ping ve Wi-Fi sinyali / bant / kanal.
- **Uygulama başına** indirme ve yükleme, alan adlarıyla canlı bağlantılar.
- Uygulama başına yükleme sınırı ve tek tıkla internetini kesme (Windows QoS / filtreleme; ikisi de geçicidir, çıkışta geri alınır).

### Aydınlatma
- Gigabyte / AORUS RGB Fusion 2, MSI Mystic Light, Uniwill ve Clevo dizüstü klavyeleri.
- Sabit, nefes, gökkuşağı ve **sıcaklığa göre** renk (kendi renk duraklarınız, yumuşak geçişler); efekt hızı ayarlanabilir.
- Oyun başına aydınlatma; kilitte, boştayken ya da belirli saatlerde ışıkları kapatma; ekran renk modları (okuma / sıcak / gece).

### Oyun
- Steam, Epic, GOG ve Xbox kütüphanelerini tarar; başka bir exe'yi elle ekleyebilirsiniz.
- Oyun başlayınca güç planı, işlem önceliği ve çekirdek benzeşimi; oyun kapanınca hepsi geri alınır.
- Oyun içi gösterge (OSD), FPS / %1 low istatistikli benchmark kaydı ve karşılaştırma (JSON / CSV).
- Anında geçişli mod profilleri (junction / hardlink), config yedekleri ve mod log analizi.
- Klavye makroları, tuş atama ve oyunda Windows tuşu kilidi.
- Oyun sırasında işlemci kısılınca bildirim.

### Günlük kullanım
- Sistem tepsisinde çalışır, Windows ile başlar, sıcaklık uyarıları verir.
- Türkçe ve İngilizce arayüz.
- Yeni sürüm çıkınca bildirim; tek tıkla indirme, doğrulama ve kurulum.
- Ayar yedeği: fan eğrileri, aydınlatma, makrolar ve kurallar tek dosyada, bölüm bölüm geri yüklenir.
- Aynı ışık ya da fanları yönetebilen başka bir program (Gigabyte Control Center, iCUE, Armoury Crate…) açıksa uyarır.

## Ekran görüntüleri

| | |
|---|---|
| ![Sensörler ve fanlar](docs/screenshots/sensors.jpg) | ![Telemetri](docs/screenshots/telemetry.jpg) |
| **Sensörler ve fanlar** | **Telemetri** |
| ![Aydınlatma](docs/screenshots/lighting.jpg) | ![Oyunlar](docs/screenshots/games.jpg) |
| **Aydınlatma** | **Oyunlar** |
| ![Ağ](docs/screenshots/network.jpg) | ![Donanım](docs/screenshots/hardware.jpg) |
| **Ağ** | **Donanım** |

## Kurulum

[Releases](https://github.com/BarisNisanci7/pc_monitor/releases) sayfasından `PC Monitor_x.y.z_x64-setup.exe` dosyasını indirip çalıştırın. Yönetici izni gerekmez; uygulama kullanıcı klasörüne kurulur.

- **WebView2** Windows 11'de hazırdır; eksikse kurulum onu indirir.
- **.NET Framework 4.8** (gelişmiş sensörler, fan, FPS, RGB) Windows 10 1903 ve sonrasında hazırdır; eksikse kurulum uyarır.
- **PawnIO** sürücüsü (CPU çekirdek sıcaklıkları, anakart fanları) kurulu değilse kurulum sonunda sorulur. Kabul edilirse resmi sürüm [namazso/PawnIO.Setup](https://github.com/namazso/PawnIO.Setup)'tan indirilir, SHA-256 özeti doğrulanır ve kurulur (UAC onayı ister). PawnIO, PC Monitor ile birlikte dağıtılmaz; [pawnio.eu](https://pawnio.eu)'dan ayrıca da kurulabilir.

Kurulum dosyası imzasız olduğu için Windows SmartScreen uyarı verebilir: **Ek bilgi → Yine de çalıştır**.

### Desteklenen donanım

| Alan | Destek |
|---|---|
| Sensörler | LibreHardwareMonitor 0.9.6'nın okuduğu her şey (Intel, AMD, NVIDIA, SuperIO ile anakartlar) |
| Dizüstü fan ve EC | Uniwill / Tongfang (Monster, XMG, TUXEDO…), Clevo (Monster Abra, XMG, Sager, System76…) |
| RGB | Gigabyte RGB Fusion 2 (USB), MSI Mystic Light (USB), Uniwill ve Clevo klavyeler |
| GPU telemetrisi | NVIDIA (NVML), AMD / Intel (Windows performans sayaçları) |

> **Uyarı:** Dizüstü EC fan *kontrolü* deneyseldir ve Ayarlar'dan ayrıca açılır. Gömülü denetleyiciye doğrudan yazar ve üretici tarafından desteklenmez; yanlış fan hızı aşırı ısınmaya yol açabilir. Bilgisayarı yeniden başlatmak EC'yi fabrika davranışına döndürür.

## Yönetici izni gerektirenler

**Gelişmiş sensörleri başlat** yardımcı süreci UAC ile yükseltir; şunlar yalnızca o zaman gelir:

- FPS / %1 low (ETW: DXGI ve D3D9 present olayları),
- anakart fan kontrolü ve CPU çekirdek sıcaklıkları (PawnIO sürücüsü gerekir),
- Uniwill ve Clevo dizüstülerde EC sıcaklıkları, fan devirleri ve klavye aydınlatması (Clevo'da üreticinin Control Center sürücüsündeki `InsydeDCHU.dll` kullanılır, PC Monitor ile dağıtılmaz),
- uygulama başına ağ trafiği, yükleme sınırı ve engelleme.

Yardımcı süreç çalışmadan da uygulama temel telemetriyle (kullanım, bellek, GPU) çalışır.

## Derleme

Gereksinimler: Windows 10/11 x64, [Node.js](https://nodejs.org) + [pnpm](https://pnpm.io), Visual Studio C++ Build Tools ile [Rust](https://rustup.rs) ve .NET SDK (yardımcı süreç .NET Framework 4.8 hedefler).

```powershell
pnpm install
pnpm bridge        # C# yardımcı süreci src-tauri/resources/bridge içine derler
pnpm tauri dev     # geliştirme
pnpm tauri build   # kurulum paketi: src-tauri/target/release/bundle/nsis
```

Yardımcı sürecin derleme çıktıları depoda tutulmaz; yeni bir klonda `pnpm tauri dev` veya `pnpm tauri build` öncesinde bir kez `pnpm bridge` çalıştırın.

Testler (gerçek donanım + geçici klasör üzerinde): `src-tauri` içinde `cargo test --lib -- --test-threads=1`.

## Yapı

| Yol | İçerik |
|---|---|
| `src-tauri/src/telemetry.rs` | 1 Hz örnekleme döngüsü, fan eğrileri, FPS, tepsi ipucu, CSV kaydı |
| `src-tauri/src/automation.rs`, `fade.rs` | Fan profilleri, aydınlatma modları ve geçişleri, sıcaklık ve kısılma uyarıları |
| `src-tauri/src/hardware.rs`, `gpu.rs`, `disks.rs`, `drivers.rs` | CPU topolojisi, GPU (NVML / PDH), monitörler, NVMe sağlığı, sürücü sürümleri |
| `src-tauri/src/battery.rs`, `powersource.rs` | Pil bilgileri, prize takma / çekme otomasyonu |
| `src-tauri/src/net.rs`, `netrules.rs` | Ağ bağdaştırıcıları, ping, uygulama başına trafik, yükleme sınırı ve engelleme |
| `src-tauri/src/games.rs`, `optimizer.rs` | Kütüphane tarama, oyun modu ve geri yükleme |
| `src-tauri/src/keyhook.rs` | Makrolar, tuş atama, Windows tuşu kilidi |
| `src-tauri/src/profiles.rs`, `logs.rs`, `benchmark.rs` | Mod profilleri, log analizi, benchmark |
| `src-tauri/src/overlay.rs` | Oyun içi gösterge penceresi |
| `bridge/` | .NET yardımcı süreç: LibreHardwareMonitor, fanlar, ETW kare süreleri, RGB, dizüstü EC, ağ takibi |
| `bridge/PawnIo/` | [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) 0.2.12'den değiştirilmeden alınan `IntelMCHBAR.bin`; LGPL-2.1 (`bridge/PawnIo/COPYING`) |
| `src/pages/`, `src/components/` | Arayüz sayfaları ve ortak bileşenler |
| `src/lib/i18n/` | İngilizce çeviriler (kaynak dil Türkçe) |
| `diag/` | Uniwill EC ve yardımcı süreç için tanı betikleri |

Ayarlar, profiller, yedekler, benchmark sonuçları ve sensör kayıtları `%APPDATA%\com.pcmonitor.app` altında tutulur.
