<div align="center">

# PC Monitor

**Windows 10/11 için sistem monitörü, fan ve RGB kontrolü ve oyun optimizasyonu, tek ve hafif bir uygulamada.**

[![Son sürüm](https://img.shields.io/github/v/release/BarisNisanci7/pc_monitor?label=indir&color=2ea043)](https://github.com/BarisNisanci7/pc_monitor/releases/latest)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4)
![Tauri v2](https://img.shields.io/badge/Tauri-v2-24c8db)
![Diller](https://img.shields.io/badge/Aray%C3%BCz-T%C3%BCrk%C3%A7e%20%7C%20English-8957e5)

[English](README.md) · Türkçe

![Genel Bakış](docs/screenshots/tr/overview.jpg)

</div>

PC Monitor, çoğu bilgisayarda birikmiş üretici araçlarının (sensör izleyici, fan programı, RGB uygulaması, oyun hızlandırıcı) yerini tek bir küçük uygulamayla alır. Tauri v2 (Rust) ve React ile yazıldı. Yönetici yetkisi isteyen işler (sensörler, fanlar, FPS, RGB) küçük bir yardımcı süreçte çalışır; uygulamanın kendisi standart kullanıcıyla açılır.

## Özellikler

### İzleme
- **Genel Bakış** — bir sorun olup olmadığını söyleyen tek cümle, CPU, GPU, RAM ve VRAM için canlı göstergeler, son 90 saniyeden 24 saate kadar CPU, GPU ve RAM yükünün grafiği, çekirdek yükleri, fanlar, çalışan oyun ve FPS'i, en çok kaynak kullanan işlemler.
- **Sensörler** — LibreHardwareMonitor'ün okuduğu bütün sensörler, en düşük ve en yüksek değerleriyle.
- **İşlemci güç limitleri (salt okunur)** — AMD Ryzen'de PPT / TDC / EDC / sıcaklık; Intel'de MSR, MMIO ve dizüstü EC'den PL1 / PL2 ve işlemciyi o an neyin kıstığı.
- **Telemetri** — düzeni değiştirilebilen, ikinci monitöre sürüklenip tam ekran yapılabilen canlı panel; kısılma geçmişi, sürekli CSV kaydı ve "son 5 dakikayı kaydet".
- **Yük geçmişi** — son 30 günün CPU, GPU ve RAM yükü, sıcaklıkları ve gücü, oynadığınız oyunlarla birlikte grafikte; bir ana tıklayınca o sırada en çok kaynak kullanan programlar görünür. Açık gelir, kapatılabilir, bilgisayarınızdan dışarı çıkmaz.
- **Excel'e aktarma** — yük geçmişi, çalışan programlar ve oyun geçmişi `.xlsx` dosyası olarak.
- **Donanım** — işlemci topolojisi (P/E çekirdek, çift CCD / V-Cache), ekran kartları, kendi adlarıyla monitörler, disk sağlığı, BIOS ve sürücü sürümleri. Uyarısı olan bölüm listede işaretlenir.
- **Sistem sağlığı (salt okunur)** — bellek hızı (EXPO / XMP açık mı), Resizable BAR, ekran kartı ve SSD'lerin PCIe bağlantısı, Secure Boot, TPM; Windows bir donanım hatası (WHEA) kaydedince bildirim.
- **Pil (dizüstü)** — şarj, yıpranma, kapasite, döngü sayısı, anlık şarj / deşarj gücü ve kalan süre. Prize takınca / çekince güç planını ve ekran yenileme hızını değiştirir.

### Soğutma
- **Fan kontrolü** — hazır profiller (Sessiz, Dengeli, Performans, Maksimum) ya da fan başına manuel hız veya sıcaklık eğrisi. Eğri, CPU ve GPU'dan sıcak olanı izleyebilir; oyun sırasında ayrı bir profil çalışabilir.
- **Gece fan sınırı** — seçtiğiniz saatlerde hazır profiller ve eğriler belirlediğiniz hızı geçmez; soğutma koruması gerekirse bu sınırı aşar.
- **Soğutma koruması** — fan ya da pompa durunca uyarır, kritik sıcaklıkta bütün fanları %100 yapar, istenirse soğumayan bilgisayarı kapatır (varsayılan kapalı).
- **Turbo soğutma** — bütün fanlar iki dakika tam hızda, sonra eski haline döner.
- **Fan araçları** — bir girişe hangi fanın bağlı olduğunu bulma, fana ad verme, dönmeye başladığı hızı ve en yüksek devrini ölçme (pompada ve dizüstü fanlarında ölçülmez; ısınma olursa kendiliğinden bırakır).
- **Soğutma sağlığı** — CPU ve GPU sıcaklığını aynı güç tüketiminde haftalar boyunca karşılaştırır, yükselince haber verir; bu toz ya da eskimiş termal macun anlamına gelebilir.

### Aydınlatma ve monitörler
- Gigabyte / AORUS RGB Fusion 2, MSI Mystic Light, Uniwill ve Clevo dizüstü klavyeleri.
- Sabit, nefes, gökkuşağı ve **sıcaklığa göre** renk (kendi renk duraklarınız, yumuşak geçişler); efekt hızı ayarlanabilir.
- Kilitte, boştayken ya da belirli saatlerde ışıkları kapatma.
- **Monitör parlaklığı** — DDC/CI destekleyen her monitör için bir kaydırıcı. Desteklemeyen monitör listede görünmez; bazı monitörlerde DDC/CI'nin monitörün kendi menüsünden açılması gerekir.
- Ekran renk modları: okuma, sıcak ve gece.

### Oyun
- **Kütüphane** — Steam, Epic, GOG ve Xbox'ı tarar; başka bir exe'yi elle ekleyebilirsiniz. Her oyunun kendi fan profili ve aydınlatması olabilir.
- **Oyun modu** — oyun başlayınca güç planı, işlem önceliği, oyunun çalışacağı çekirdekler ve susturulan Windows bildirimleri; oyun kapanınca hepsi geri alınır.
- **Oyun içi gösterge (OSD)** — FPS, %1 low, kare süresi, sıcaklıklar ve fazlası; seçtiğiniz monitörde ve köşede.
- **Oyun geçmişi** — her oturumun süresi, ortalama FPS'i, %1 low değeri, en yüksek sıcaklıkları, işlemci kısılması, dakika dakika FPS, yük ve sıcaklığı, FPS'i neyin sınırladığı; aynı oyunun önceki oturumlarıyla karşılaştırılır.
- **Benchmark** — FPS / %1 low istatistikli kayıt ve karşılaştırma (JSON / CSV).
- **Mod profilleri** — anında geçiş (junction / hardlink), config yedekleri ve mod log analizi.
- Klavye makroları, tuş atama ve oyunda Windows tuşu kilidi.
- Oyun sırasında işlemci kısılınca bildirim.

### Ağ
- **Uygulama başına** indirme ve yükleme, alan adlarıyla canlı bağlantılar.
- Uygulama başına yükleme sınırı ve tek tıkla internetini kesme (Windows QoS / filtreleme; ikisi de geçicidir, çıkışta geri alınır).
- Bağdaştırıcı hızları, ping, çalışan oyunun sunucusu ve pingi, Wi-Fi sinyali / bandı / kanalı.
- Bir program internete ilk kez bağlanınca bildirim.

### Günlük kullanım
- **Hızlı profiller** — Sessiz, Dengeli ve Performans; fan profilini, güç planını, aydınlatmayı ve monitör parlaklığını tek tıkla değiştirir. Oyun sürerken oyunun kendi ayarları geçerlidir; oyun yokken en son değişiklik geçerlidir (profil, elle değişiklik ya da fiş).
- **Tepsi menüsü ve genel kısayollar** — hızlı profil, turbo soğutma ve ışıkları kapatma; monitör parlaklığı da tepsi menüsünde. Kısayollar, Ayarlar'dan siz verene kadar boştur.
- Windows ile başlar, tepsideyken de sıcaklık uyarısı verir. Tepsideyken arayüzü bellekten çıkar; geriye uygulamanın kendisi (40 MB dolayında) ve sensör yardımcısı kalır.
- **Güncelleme** — yeni sürüm çıkınca bildirim; tek tıkla indirme, doğrulama ve kurulum.
- **Ayar yedeği** — fan eğrileri, aydınlatma, makrolar ve kurallar tek dosyada, bölüm bölüm geri yüklenir.
- Aynı ışık ya da fanları yönetebilen başka bir program (Gigabyte Control Center, iCUE, Armoury Crate…) açıksa uyarır.
- Türkçe ve İngilizce arayüz; her sayfada sol üstten değiştirilir.

## Ekran görüntüleri

| | |
|---|---|
| ![Sensörler ve fanlar](docs/screenshots/tr/sensors.jpg) | ![Telemetri](docs/screenshots/tr/telemetry.jpg) |
| **Sensörler ve Fanlar** | **Telemetri** |
| ![Yük geçmişi](docs/screenshots/tr/recordings.jpg) | ![İşlemler](docs/screenshots/tr/processes.jpg) |
| **Yük geçmişi** | **İşlemler** |
| ![Oyunlar](docs/screenshots/tr/games.jpg) | ![Oyun Geçmişi](docs/screenshots/tr/history.jpg) |
| **Oyunlar** | **Oyun Geçmişi** |
| ![Oyun İçi Gösterge](docs/screenshots/tr/overlay.jpg) | ![Aydınlatma](docs/screenshots/tr/lighting.jpg) |
| **Oyun İçi Gösterge** | **Aydınlatma** |
| ![Ağ](docs/screenshots/tr/network.jpg) | ![Donanım](docs/screenshots/tr/hardware.jpg) |
| **Ağ** | **Donanım** |

<sub>Sürüm 0.7.0, örnek verilerle.</sub>

## Kurulum

[Releases](https://github.com/BarisNisanci7/pc_monitor/releases) sayfasından `PC Monitor_x.y.z_x64-setup.exe` dosyasını indirip çalıştırın. Yönetici izni gerekmez; uygulama kullanıcı klasörüne kurulur.

- **WebView2** Windows 11'de hazırdır; eksikse kurulum onu indirir.
- **.NET Framework 4.8** (sensör köprüsü: sıcaklıklar, fan, FPS, RGB) Windows 10 1903 ve sonrasında hazırdır; eksikse kurulum uyarır.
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

Her sayfada sol altta, **Sensör köprüsü**'nün yanındaki **Başlat** yardımcı süreci yönetici olarak açar (Windows onay ister); şunlar yalnızca o zaman gelir:

- FPS / %1 low (ETW: DXGI ve D3D9 present olayları),
- anakart fan kontrolü ve CPU çekirdek sıcaklıkları (PawnIO sürücüsü gerekir),
- Uniwill ve Clevo dizüstülerde EC sıcaklıkları, fan devirleri ve klavye aydınlatması (Clevo'da üreticinin Control Center sürücüsündeki `InsydeDCHU.dll` kullanılır, PC Monitor ile dağıtılmaz),
- uygulama başına ağ trafiği, yükleme sınırı ve engelleme.

Yardımcı süreç çalışmadan da uygulama temel telemetriyle (kullanım, bellek, GPU) çalışır.

Windows, yardımcı süreç her başladığında sorar. Kendi hesabınız yöneticiyse **Ayarlar > Genel > Windows onayını bir kez sor** bunu değiştirir: yardımcı süreç, yalnızca yöneticilerin değiştirebildiği `Program Files` klasörüne kopyalanır ve kendiliğinden çalışmayan bir zamanlanmış görev bu kopyayı başlatır. Bedeli şu: bilgisayardaki başka programlar da yardımcı süreci sormadan başlatabilir ve fan hızını, ışıkları, programların internet erişimini değiştirebilir. Seçenek kapalı gelir; kapatınca ya da PC Monitor'ü kaldırınca ikisi de silinir.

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
| `src-tauri/src/guard.rs` | Soğutma koruması: duran fanlar, kritik sıcaklık, kapatma |
| `src-tauri/src/nightfan.rs` | Gece fan sınırı |
| `src-tauri/src/fantest.rs` | Fanı bulma, adlandırma ve ölçme |
| `src-tauri/src/cooling.rs` | Soğutma sağlığı: aynı güç tüketimindeki sıcaklıklar, haftalar boyunca |
| `src-tauri/src/automation.rs`, `fade.rs` | Fan profilleri, aydınlatma modları ve geçişleri, sıcaklık ve kısılma uyarıları |
| `src-tauri/src/hardware.rs`, `gpu.rs`, `disks.rs`, `drivers.rs` | CPU topolojisi, GPU (NVML / PDH), monitörler, NVMe sağlığı, sürücü sürümleri |
| `src-tauri/src/battery.rs`, `powersource.rs` | Pil bilgileri, prize takma / çekme otomasyonu |
| `src-tauri/src/quickprofile.rs` | Tek tık profiller: fan, güç planı, aydınlatma, monitör parlaklığı |
| `src-tauri/src/window.rs` | Ana pencere: tepside gerçekten kapanır, istenince aynı yerde yeniden açılır |
| `src-tauri/src/shortcuts.rs`, `turbo.rs` | Tepsi menüsü ve kısayolların yaptığı işler, turbo soğutma |
| `src-tauri/src/health.rs`, `whea.rs` | Sistem sağlığı (bellek hızı, ReBAR, PCIe, Secure Boot, TPM); Windows'un donanım hatası kayıtları |
| `src-tauri/src/brightness.rs`, `ddc.rs` | Monitör parlaklığı; monitörlerle DDC/CI üzerinden konuşma |
| `src-tauri/src/lightsched.rs`, `colorramp.rs`, `rivals.rs` | Işık zamanlaması, ekran renk modları, aynı ışıkları yöneten başka programlar |
| `src-tauri/src/net.rs`, `netrules.rs`, `newapps.rs` | Ağ bağdaştırıcıları, ping, uygulama başına trafik, yükleme sınırı ve engelleme, internete ilk kez bağlanan programlar |
| `src-tauri/src/games.rs`, `optimizer.rs` | Kütüphane tarama, oyun modu ve geri yükleme |
| `src-tauri/src/keyhook.rs` | Makrolar, tuş atama, Windows tuşu kilidi |
| `src-tauri/src/profiles.rs`, `logs.rs`, `benchmark.rs` | Mod profilleri, log analizi, benchmark |
| `src-tauri/src/sessions.rs`, `playfps.rs` | Oyun geçmişi |
| `src-tauri/src/loadlog.rs`, `excel.rs` | Yük geçmişi; Excel dosyaları |
| `src-tauri/src/overlay.rs` | Oyun içi gösterge penceresi |
| `src-tauri/src/bridge.rs` | Yardımcı süreci başlatma ve onunla konuşma |
| `src-tauri/src/approval.rs` | Kullanıcı bir kez onayladıysa yardımcı süreci sormadan başlatma |
| `src-tauri/src/update.rs`, `backup.rs`, `errlog.rs` | Güncelleme, ayar yedeği, hata günlüğü |
| `bridge/` | .NET yardımcı süreç: LibreHardwareMonitor, fanlar, ETW kare süreleri, RGB, dizüstü EC, ağ takibi |
| `bridge/PawnIo/` | [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) 0.2.12'den değiştirilmeden alınan `IntelMCHBAR.bin`; LGPL-2.1 (`bridge/PawnIo/COPYING`) |
| `src/pages/`, `src/components/` | Arayüz sayfaları ve ortak bileşenler |
| `src/lib/i18n/` | İngilizce çeviriler (kaynak dil Türkçe) |
| `diag/` | Uniwill EC ve yardımcı süreç için tanı betikleri |

Ayarlar, profiller, yedekler, benchmark sonuçları, yük geçmişi ve sensör kayıtları `%APPDATA%\com.pcmonitor.app` altında tutulur.

## Lisans

PC Monitor özgür yazılımdır ve [GNU Genel Kamu Lisansı 3.0 (GPL-3.0)](LICENSE) altındadır. Kullanabilir, inceleyebilir, değiştirebilir ve paylaşabilirsiniz. Bir kopyasını ya da değiştirilmiş hâlini başkasına verirseniz kaynak kodunu da aynı lisansla vermeniz gerekir. Hiçbir garanti verilmez.

Telif hakkı (C) 2026 Barış Nişancı ve katkı verenler.

Katkı verenler: Birkan Cemil Abacı (Clevo dizüstüler, MSI ışıkları). Pull request gönderen, kodunun aynı lisansla yayımlanmasını kabul eder.

- Kullanılan paketler kendi lisanslarında kalır; liste [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) dosyasındadır. Paketler değişince liste `pnpm bridge` ve `pnpm notices` ile yenilenir.
- Gigabyte ve MSI anakartların ışık kodu [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB)'yi izler. Dizüstü fan ve klavye kodu [tuxedo-drivers](https://gitlab.com/tuxedocomputers/development/packages/tuxedo-drivers) ile Linux'un `uniwill-laptop` sürücüsünü izler. Bu protokolleri çözen herkese teşekkürler.
