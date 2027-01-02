# PC Monitor — Yol haritası

Son güncelleme: 2 Ocak 2027 (sürüm 0.7.0).

Risk sınıfları:
- **Risksiz** — yalnızca okur ya da Windows'un kendi ayarlarını değiştirir; geri alınabilir, donanıma yazmaz.
- **Orta** — donanıma yazar ama bilinen, geri alınabilir bir ayardır (dizüstü EC, GPU fanı). Gerçek cihazda test ister.
- **Riskli** — voltaj / güç / bellek veri yolu. Yanlışlık kararsızlık ya da donanım hasarı getirebilir. Şimdilik ertelendi.

## 0. Bekleyen (kod değil)

| İş | Kimde |
|---|---|
| Dizüstünde fan açılış düzeltmesini denemek (uygulama yeniden başlayınca Maksimum hemen tepki veriyor mu) | Barış |

## 1. Şu an uygulamada olanlar

- **İzleme:** Genel bakış, donanım, LibreHardwareMonitor sensörleri, ikinci monitör için telemetri paneli.
- **Fan:** Hazır profiller, fan başına manuel hız ve sıcaklık eğrisi (yumuşatmalı), oyun sırasında ayrı profil. Masaüstü (SuperIO), Uniwill ve Clevo dizüstü EC.
- **İşlemci limitleri (salt okunur):** AMD PPT/TDC/EDC/sıcaklık; Intel PL1/PL2 (MSR + MMIO + Uniwill EC), sınırlama nedeni, gözlenen limit.
- **Aydınlatma:** Gigabyte RGB Fusion 2, MSI Mystic Light, Uniwill ve Clevo klavye. Sabit, nefes, gökkuşağı, sıcaklığa göre (özel renk durakları, yumuşak geçiş), kapalı; oyun başına aydınlatma; kilit / boşta / saat aralığında kapatma.
- **Oyun:** Kütüphane tarama (Steam/Epic/GOG/Xbox), oyun açılınca güç planı / öncelik / çekirdek benzeşimi, işlemler, mod profilleri, benchmark (JSON/CSV), oyun içi gösterge (OSD).
- **Pil (dizüstü):** Şarj, sağlık, kapasite, döngü sayısı, anlık şarj / deşarj gücü, kalan süre, Windows pil raporu. Prize takılınca / çekilince güç planı ve ekran yenileme hızı değişimi.
- **Disk / sürücüler:** NVMe sağlığı, BIOS ve sürücü sürümleri.
- **Ağ:** Bağdaştırıcı hızları ve ping, Wi-Fi sinyali / bant / kanal, uygulama başına indirme / yükleme (köprüyle), oyun sunucusu pingi, uygulama başına yükleme sınırı ve internet kesme (Windows QoS / ağ filtresi; ikisi de geçici).
- **Ekran:** Renk modları (okuma / sıcak / gece).
- **Klavye:** Makrolar, tuş atama, oyunda Windows tuşu kilidi.
- **Sistem:** Tepside çalışma, Windows ile başlama, sıcaklık uyarıları, güncelleme bildirimi; kurulumda .NET ve PawnIO denetimi.

## 2. Üretici programlarında olup bizde olmayanlar

Kaynak: MSI Center / Afterburner, ASUS Armoury Crate, Gigabyte Control Center, Lenovo Vantage / Legion, HP Omen Gaming Hub, Alienware Command Center, Uniwill / Clevo Control Center, NZXT CAM, Corsair iCUE, Razer Synapse, HWiNFO, FanControl. (Bu liste bu programların genel olarak bilinen özelliklerinden derlendi; tek tek güncel sürümleri taranmadı.)

| Özellik | Örnek program | Risk |
|---|---|---|
| Limit / kısılma geçmişi (oyun sırasında neden yavaşladı) | HWiNFO, Afterburner | Risksiz |
| Sensörleri dosyaya kaydetme (sürekli log, CSV) | HWiNFO, Afterburner | Risksiz |
| Pil sağlığı (tasarım / tam şarj kapasitesi, döngü), pil raporu | Lenovo Vantage, Armoury Crate | Risksiz |
| Prizde / pilde ekran yenileme hızını otomatik değiştirme | Armoury Crate, Omen, Vantage | Risksiz |
| Prizde / pilde güç planını otomatik değiştirme | Armoury Crate, Vantage | Risksiz |
| Kilitlenince / boşta / gece ışıkları kapatma, zamanlama | iCUE, Armoury Crate, CAM | Risksiz |
| Ek RGB efektleri: nefes alma, dalga, sese göre, ekran rengine göre | iCUE, Aura, Synapse | Risksiz |
| Oyun modu ekleri: Windows tuşunu kilitleme, bildirimleri susturma | Armoury Crate, Omen, Synapse | Risksiz |
| Oyun başına fan ve RGB profili | Armoury Crate, Omen, Synapse | Risksiz |
| Kısılma / limit uyarısı (oyunda güç ya da sıcaklık sınırına takılınca bildirim) | Omen, Afterburner | Risksiz |
| Disk sağlığı (SMART, ömür, sıcaklık) | Armoury Crate, GCC, CAM | Risksiz |
| Ağ izleme: işlem başına bant genişliği, ping | Omen, Armoury Crate | Risksiz |
| Sürücü / BIOS sürümlerini gösterme, güncelleme sayfasına bağlantı | MSI Center, GCC Live Update | Risksiz |
| Özelleştirilebilir sensör paneli (ikinci ekran / mini ekran düzenleri) | CAM, AIDA64 SensorPanel | Risksiz |
| Telefondan izleme (yerel ağda web paneli) | NZXT CAM mobil | Orta (güvenlik) |
| Ekran renk modları (sRGB, oyun, okuma / mavi ışık azaltma, film) | MSI True Color, Armoury Crate | Risksiz |
| Ağ izleme: işlem başına indirme / yükleme hızı | MSI / ASUS LAN Manager, Killer | Risksiz |
| Uygulama başına yükleme hızı sınırı (Windows QoS) | LAN Manager, cFosSpeed | Orta (Windows ayarı) |
| Yazılım makroları ve tuş atama (kısayola tuş dizisi bağlama) | Synapse, iCUE, Armoury Crate | Risksiz (oyunlarda hile koruması uyarısı) |
| İngilizce arayüz | Hepsi | Risksiz |
| Pil şarj limiti (%60 / %80'de durdurma) | Vantage, Armoury, Control Center | Orta |
| Dizüstü güç modunu değiştirme (EC güç limitleri) | Control Center, Vantage, Armoury | Orta |
| Klavye ışığı zaman aşımı, Fn kilidi, dokunmatik yüzey kapatma | Control Center, Vantage | Orta |
| GPU fan eğrisi (NVIDIA NVML) | Afterburner | Orta |
| RAM RGB (SMBus) | iCUE, Mystic Light, Fusion | Riskli |
| PBO / Curve Optimizer yazma | Ryzen Master | Riskli |
| GPU hız aşırtma / undervolt / güç limiti | Afterburner, Armoury Crate | Riskli |
| Intel PL1 / PL2 yazma, undervolt | ThrottleStop, XTU | Riskli |

## 3. Sıra

### Seçilen işler (24 Aralık 2026) — sıradaki
Tam liste ve gerekçeler bölüm 4'te. Sıra bağımlılığa göre: önce koruma, sonra ona yaslanan fan işleri, sonra profil ve onu çağıran kısayollar. Her yeni ayar, ayar yedeğine de (`backup.rs`) eklenir.

**Soğutma (öneri: 0.5.0)**

Y1. ~~**Soğutma koruması**~~ — yapıldı: dönerken duran fan ya da pompa için bildirim ve üstte uyarı; kritik sıcaklıkta tüm fanlar %100, soğuyunca önceki ayar geri gelir; istenirse süre sonunda bilgisayarı kapatma (varsayılan kapalı). Ayarlar > Soğutma Koruması. Hazır profiller adında "Pump" geçen başlıkları anakarta bırakır (Maksimum hariç). Sınırı: uygulama açıldığından beri hiç dönmemiş fan, Y3 ile ölçülmediyse bildirilmez, çünkü boş fan girişinden ayırt edilemiyor.

Y2. ~~**Karma sensör ve gece fan sınırı**~~ — yapıldı: özel eğride kaynak olarak "CPU ve GPU'dan sıcak olan" (yeni eğrilerde varsayılan); belirli saatlerde hazır profiller ve eğriler için en yüksek fan hızı (%30–90, varsayılan kapalı). Pompalar, elle ayarlanan fanlar ve Otomatik profil etkilenmez. Y1'in koruması sınırı aşar ve sınır ardından 30 dakika dinlenir; koruma kapalıysa sınır hiç uygulanmaz.

Y3. ~~**Fan bulucu ve kalibrasyon**~~ — yapıldı: her fan satırındaki araç düğmesinde ad verme, "Hangi fan?" (8 saniye hızlandırır) ve "Ölç" (dönmeye başladığı en düşük yüzde, en yüksek devir). Pompada, dizüstü fanlarında, oyunda ve 75°C üstünde ölçmez; 85°C'de bırakır ve duran fanı önce tam hızla döndürür. Ölçülen fan Y1'in sınırını da kapatır: uygulama açıldığından beri hiç dönmese bile bildirilir. Eğri fanın kalkış hızının altına inerse uyarı çıkar.

**Tek tık kontrol (öneri: 0.6.0)**

Y4. ~~**Tek tık profil**~~ — yapıldı: Genel Bakış'ın üstünde Sessiz / Dengeli / Performans; her profilin fan profili, güç planı ve aydınlatması "Düzenle" ile seçilir ("Değiştirme" = o parçaya dokunma; aydınlatma başlangıçta böyle). Kural: oyun sürerken oyunun kendi ayarları geçerlidir ve seçilen profil oyun bitince devreye girer; oyun yokken en son değişiklik geçerlidir (profil, elle değişiklik ya da fişin takılıp çekilmesi). Gece fan sınırı ve soğutma koruması profilin de üstündedir. Bir ayar sonradan değişirse profil seçili görünmez.

Y5. ~~**Kısayollar ve tepsi menüsü**~~ — yapıldı: tepsi menüsünde hızlı profil, turbo soğutma ve "Işıkları kapat" (açık olanın yanında onay işareti); aynıları Ayarlar > Kısayollar'da genel kısayol olarak da verilir, başlangıçta boştur. Turbo bütün fanları (pompa dahil) 2 dakika %100 yapar, gece sınırının üstündedir, süren fan denemesini bitirir, sonunda önceki ayar döner; her sayfada kalan süre görünür. Kapatılan ışıklar yeniden başlatınca da kapalı kalır; Aydınlatma sayfasından ya da ışık içeren bir profilden yeni ışık seçilince açılır. Sınırı: makro kısayollarıyla çakışma denetlenmez, orada makro çalışır.

Y6. ~~**Monitör parlaklığı**~~ — yapıldı: Aydınlatma sayfasında monitör başına kaydırıcı (DDC/CI), tepsi simgesinin sağ tık menüsünde onar onar yüzdeler, hızlı profillerde "Monitör parlaklığı" satırı. Monitör bir ayarı almazsa adı söylenir ve kaydırıcı gerçek değere döner. Monitörle ayrı bir iş parçacığı konuşur; yetenek sorgusu 2–5 saniye sürdüğü için hiç yapılmaz, parlaklık doğrudan sorulur (~60 ms). Desteklemeyen ekran gizlenir. Sınırları: dizüstünün kendi ekranı yok (Windows'un kendi ayarı var), monitör başka bir girişe takılınca profildeki değeri yeniden ayarlanmalı, oyuna özel parlaklık yok.

**Bilgi ve hafiflik (öneri: 0.7.0)**

Y7. ~~**Sistem sağlığı kartı ve WHEA uyarısı**~~ — yapıldı: Donanım sayfasında bellek hızı (EXPO / XMP), Resizable BAR, ekran kartı ve SSD'lerin PCIe bağlantısı, Secure Boot, TPM ve son 30 günün donanım hataları; yeni WHEA kaydında bildirim (Ayarlar > Bildirimler'den kapanır, düzeltilen hatalarda parça başına günde bir). Yalnızca okur, yönetici izni istemez. Sınırları: modülün satıldığı hız parça numarasından çıkarılır (bilinen markalar), ekran kartının PCIe hızı yalnızca NVIDIA'da, boşta düşen bağlantı hızı ancak yük altında görülünce yargılanır.

Y8. ~~**Tepsideyken arayüzü kapatma**~~ — yapıldı: pencere kapatılınca önce gizlenir, 10 saniye sonra gerçekten kapanır ve WebView2 süreçleri biter; simgeye tıklayınca aynı yer ve boyutta yeniden açılır (~0,4 saniye). Windows ile tepside başlarken pencere hiç oluşturulmaz. Ölçüm (geliştirme derlemesi, sensör yardımcısı hariç): tepside 210 MB yerine 35–40 MB. Oyun içi gösterge de gizlendikten bir dakika sonra kapanır. Sürüm denetimi arka uçta (`update.rs`), "sonra hatırlat" ve indirme durumu da orada tutulur; indirme sürerken pencere kapatılmaz.

### Aşama A — risksiz, yüksek fayda
1. ~~**Limit / kısılma geçmişi**~~ — yapıldı: güç grafiğinde limit çizgisi ve kısılma şeridi.
2. ~~**Sensör kaydı**~~ — yapıldı: günlük CSV (14 gün), son 5 dakikayı kaydetme, kayıt klasörü.
3. ~~**Kısılma uyarısı**~~ — yapıldı: oyun oturumu başına bir bildirim (güç, akım, sıcaklık).
4. ~~**Pil kartı**~~ — yapıldı: Donanım sayfasında şarj, sağlık, kapasite, döngü, anlık güç ve kalan süre; Windows pil raporu düğmesi.
5. ~~**Prize göre otomatik ayar**~~ — yapıldı: Ayarlar > Güç Kaynağı; prizde / pilde güç planı ve ana ekran yenileme hızı (oyun modu planı tutuyorsa oyun bitince uygulanır).
6. ~~**Işık zamanlaması**~~ — yapıldı: Aydınlatma sayfasında kilitlenince, belirli süre boşta kalınca (oyun dışında) ve saat aralığında ışıkları kapatma.

### Aşama B — risksiz, orta fayda
7. ~~Oyun başına fan ve RGB profili~~ — yapıldı: Oyunlar listesinde oyun başına fan profili ve aydınlatma (oyun oturumu sürerken).
8. ~~Oyun modu ekleri~~ — yapıldı: oyun öndeyken Windows tuşu kilidi; oyun boyunca Windows bildirimlerini kapatma (çökmede günlükten geri yüklenir).
9. ~~RGB nefes alma efekti~~ — yapıldı: "Nefes" modu, yumuşak geçiş altyapısıyla.
10. ~~Disk sağlığı kartı~~ — yapıldı: NVMe sağlık günlüğü yönetici izni olmadan (kalan ömür, sıcaklık, yazılan veri, hatalar). SATA SMART için köprü gerekir.
11. ~~Ağ ve ping izleme~~ — yapıldı: Ağ sayfası; bağdaştırıcı hızları, ping, dalgalanma, kayıp, Wi-Fi ayrıntıları, uygulama başına trafik (köprüde ETW), oyun sunucusunun adresi ve pingi.
11c. ~~Canlı bağlantı listesi~~ — yapıldı: Ağ sayfasında son bir dakikada veri aktaran bağlantılar (uygulama, uzak adres, port, TCP/UDP, hız, toplam) ve Windows DNS olaylarından alan adları. Sırada: pktmon ile paket kaydı.
11a. ~~Ekran renk modları~~ — yapıldı: gamma rampasıyla standart / okuma / sıcak / gece; Windows çok güçlü tonu sınırlayınca en güçlü kabul edileni uygular, çıkışta geri alır.
11b. ~~Yazılım makroları ve tuş atama~~ — yapıldı: Ayarlar > Makrolar ve Tuşlar; tuş yeniden atama / kapatma, kısayola tuş + metin + bekleme dizisi; hile koruması uyarısı.
12. ~~Sürücü / BIOS sürüm bilgisi~~ — yapıldı: Donanım sayfasında BIOS tarihi, sürücü sürüm / tarih, üretici sayfası bağlantıları.
13. ~~İngilizce arayüz~~ — yapıldı: sol üstteki EN / TR düğmesi, yeni kurulumlar İngilizce başlar; tepsi menüsü ve bildirimler dahil.
14. ~~Özelleştirilebilir sensör paneli~~ — yapıldı: Telemetri > Düzeni düzenle; bileşen seçme, sıralama, boyut, sütun sayısı, hazır düzenler (ağ ve saat bileşenleri eklendi).

14a. ~~Oyun özeti ve geçmişi~~ — yapıldı: oyun kapanınca süre, FPS, sıcaklık ve kısılma özeti; önceki oturumlarla karşılaştırma.
14b. ~~Soğutma sağlığı~~ — yapıldı: aynı güç ve fan ayarındaki sıcaklığı haftalarca izler, 5°C artışta uyarır (Donanım sayfası).
14c. ~~İnternete ilk kez çıkan uygulama bildirimi~~ — yapıldı: 3 gün öğrenir, sonra bildirir (Ağ sayfası).
14d. ~~Geçmişte maç içi FPS~~ — yapıldı: menü ve yükleme ekranları ekran kartı yükünden ayırt edilir, ortalama FPS ve %1 low hesabına girmez.
14e. ~~Çakışan program uyarısı~~ — yapıldı: GCC, iCUE, Armoury Crate gibi programlar aynı ışık ya da fanları yönetebiliyorsa üstte uyarı çıkar.
14f. ~~Ayar yedeği~~ — yapıldı: tüm ayarlar tek dosyaya; bölüm bölüm geri yükleme (Ayarlar > Yedek ve Hakkında).
14g. ~~Uygulama içinden güncelleme~~ — yapıldı: indir, SHA-256 ile doğrula, kur, yeniden aç. 0.4.0 ve sonrasından çalışır; 0.4.0'dan 0.5.0'a gerçek güncellemede denendi.
14h. ~~Yük geçmişi ve Excel~~ — yapıldı: CPU, GPU ve RAM yükü 10 saniyede bir kaydedilir (30 gün), Telemetri > Kayıtlar'da grafikle incelenir; bir ana tıklayınca o dakikanın programları. Yük geçmişi, işlemler ve oyun geçmişi .xlsx olarak aktarılır.

### Sağlamlık ve yayın (sıradaki, Aşama C'den önce)
S1. ~~Geçici ağ kuralları ve ayar yedeği~~ — yapıldı: köprü çökse de internet kesme kalkar; bozuk ayar dosyası yedekten geri gelir ve üstte uyarı çıkar.
S2. ~~Hata kaydı~~ — yapıldı: arka plan, arayüz ve çökme hataları günlük dosyada (14 gün), Ayarlar > Yedek ve Hakkında'dan açılır; arayüz çökerse hata ekranı.
S3. Gerçek kullanım testleri (henüz denenmedi):
    - Ağ kuralları kurulu uygulamada uçtan uca (kes, geri aç, yükleme sınırı) ve "yalnızca oyun oynarken" seçeneği.
    - Oyun sunucusunun adresi ve pingi, çevrimiçi bir oyunla.
    - Windows tuşu kilidi ve tuş atama, gerçek klavyeyle. Makro masaüstünde denendi, çalışıyor.
    - Makro ve tuş atama oyunun içinde: tuşlar tarama kodu olmadan gönderiliyor, bazı oyunlar bunu görmeyebilir.
    - Oyunda bildirim susturma; oyun başına fan / RGB; nefes efekti; ışık zamanlaması.
S4. ~~README güncellemesi~~ — yapıldı.
S5. ~~Lisans~~ — yapıldı: GPL-3.0 (`LICENSE`), Birkan'ın onayıyla. Kullanılan paketlerin lisansları `THIRD-PARTY-NOTICES.txt` içinde, paketler değişince `pnpm bridge` ve `pnpm notices` ile yenilenir.
S6. ~~Sürüm yayınlama~~ — yapıldı: son yayın 0.6.0 (29 Aralık 2026).
S7. ~~GitHub Actions~~ — yazıldı (`.github/workflows/ci.yml`): her push ve PR'da köprü ve arayüz derlemesi, tip denetimi, Rust testleri. Çalışıyor.
S8. Kod imzalama sertifikası: ücretli, acil değil. (Kurulum penceresi zaten İngilizce.)
S9. ~~Ayarlar sayfasının düzeni~~ — yapıldı: solda bölümler (Genel, Bildirimler, Soğutma Koruması, Kısayollar, Makrolar ve Tuşlar, dizüstünde Güç Kaynağı, Yedek ve Hakkında), sağda aynı hizada tek sütun. Otomatik oyun modu yalnızca Oyunlar sayfasında. Kısayol kutuları, basılan tuşlar başka bir programa aitse bunu söyler; makroda Ekle'ye basılmamış metin kaydedilince kaybolmaz.
S10. Diğer sayfaların düzeni, sırayla: ~~Oyunlar~~ — yapıldı: Ayarlar'daki gibi bölümler (Kütüphane, Oyun modu, Arka plan uygulamaları, Günlük); oyuna özel fan ve ışık düğmesi hep görünür ve seçileni yazar; oyun modu kapalıyken nelerin uygulanmadığı söylenir. ~~Donanım~~ — yapıldı: Özet, İşlemci, Ekran, Diskler, Soğutma, dizüstünde Pil, Sürücüler ve BIOS; bir bölümdeki uyarı soldaki listede de görünür; maske satırları yerine çekirdek gruplarında "Oyun için" ve "Arka plan için" yazar. ~~Ağ~~ — yapıldı: uygulama listesi en üstte (ilk 10 uygulama), altında Hız ve ping; bağlı olmayan bağdaştırıcılar tek satır; Kablosuz bağlantı kartı yalnızca Wi-Fi'ye bağlıyken, Oyun sunucusu kartı yalnızca oyun sırasında, diğer zamanlarda tek satırlık not.
S11. Taramayla bulunan bir oyunu kalıcı gizleme: şu an listeden kaldırılan Steam, Epic, GOG ve Xbox oyunları her açılışta ve taramada geri geliyor.
S12. ~~Sensör köprüsünü tek yerden yönetme~~ — yapıldı: her sayfada sol altta durumu ve "Başlat" düğmesi var, hata olursa nedeni orada yazar. Her yerde aynı ad ("sensör köprüsü") kullanılır; Ağ ve Aydınlatma sayfalarında köprü kapalıyken düğme boş kalan yerin içinde. Durdurma yalnızca Sensörler & Fanlar sayfasında.
S13. ~~Monitörlerin gerçek adları~~ — yapıldı: Donanım ve Oyun İçi Gösterge sayfaları monitörün kendi adını gösterir ("LG ULTRAGEAR"); adı olmayan dizüstü panelleri "Ekran 1" olur. Liste, göstergenin monitörleri saydığı sırayla kurulur.
S14. Son kullanıcı gözüyle inceleme (30 Aralık 2026), sırayla yapıldı:
    - ~~İlk açılış ekranı~~ — yeni kurulumda dil, sensör köprüsü, oyun modu ve Windows ile başlatma sorulur; yanıtlanmadan hiçbiri açılmaz. Eski kurulumlarda çıkmaz.
    - ~~Durum cümlesi~~ — Genel Bakış'ın üstünde: her şey yolunda mı, değilse en önemli sorun ve ilgili sayfanın düğmesi.
    - ~~FPS'i ne sınırladı~~ — oyun kapanınca bildirimde ve Oyun Geçmişi'nde: ekran kartı, işlemci, FPS sınırı ya da karışık.
    - ~~İşlemler~~ — program başına tek satır, açılınca tek tek işlemler; öncelik ve çekirdekler bütün programa uygulanır. Fare listenin üstündeyken satırlar yer değiştirmez.
    - ~~Windows onayını bir kez sor~~ — isteğe bağlı, kapalı gelir (`approval.rs`): köprü Program Files'a kopyalanır ve bir zamanlanmış görev bu kopyayı başlatır. Köprü bir güncellemeyle değişirse bir kez daha sorulur. **Gerçek onay penceresiyle henüz denenmedi.**
    - ~~Küçük düzeltmeler~~ — ekran kartı kullanımı kırmızıya dönmez, boş değerler soluk, Benchmark son sonuçla açılır, tepsiye ilk küçülmede bildirim, en küçük pencerede Telemetri başlığı.
S15. ~~Açıkken ikinci açılışta pencerenin gelmemesi~~ — yapıldı: uygulama yönetici olarak çalışırken normal açılan ikinci kopyanın "pencereyi göster" mesajını Windows engelliyordu. Artık yalnızca bu mesaja izin var (`window.rs`).

### Aşama C — orta risk, gerçek cihazda test şart
15. Pil şarj limiti (Uniwill / Clevo EC).
16. GPU fan eğrisi (NVML).
17. Dizüstü güç modunu değiştirme (cihazın izin verdiği aralıkta).
18. Klavye ışığı zaman aşımı, Fn kilidi.
19. Telefondan izleme (yalnızca yerel ağ, şifreli bağlantı).
19a. ~~Uygulama başına yükleme hızı sınırı~~ — yapıldı: Ağ sayfasında uygulama başına yükleme sınırı (QoS ilkesi) ve internet kesme (WFP ağ filtresi), istenirse yalnızca oyunda; köprü kapanınca kaldırılır. Köprü çökerse filtreyi Windows siler, sınır en geç yeniden başlatmada kalkar. İndirme hızı Windows araçlarıyla sınırlanamaz (sürücü gerekir).

### Aşama D — riskli, ertelendi
20. RAM RGB (SMBus).
21. PBO / Curve Optimizer yazma.
22. GPU hız aşırtma / undervolt.
23. Intel güç limiti yazma / undervolt.

## 4. Özellik değerlendirmesi (24 Aralık 2026)

MSI Center / Gigabyte Control Center benzeri programlardan derlenen uzun özellik listesinin, bizde olmayan ya da eksik olan kısmı. Fayda, risk ve gereken işe göre ayrıldı; yeniden bakmak için burada duruyor. **[Seçildi]** olanlar bölüm 3'teki "Seçilen işler"de.

### 4.1 Yapılması önerilenler

| Özellik | Neden | İş |
|---|---|---|
| Soğutma koruması **[Seçildi: Y1]** | Pompa ya da fan durursa haber veren bir şey yok; hazır profiller pompayı da yavaşlatabiliyor | Orta |
| Özel eğride karma sensör, gece fan sınırı **[Seçildi: Y2]** | Kasa fanı işlemci ve ekran kartından sıcak olana göre döner | Küçük |
| Fan bulucu ve kalibrasyon **[Seçildi: Y3]** | Hangi fanın nereye takılı olduğu ve yüzde kaçta döndüğü bilinir | Orta |
| Kısayollar ve tepsi menüsü **[Seçildi: Y5]** | Profil, turbo soğutma ve ışık kapatma pencere açmadan yapılır | Küçük |
| Sistem sağlığı kartı ve WHEA uyarısı **[Seçildi: Y7]** | EXPO, ReBAR ya da PCIe hızının yanlış olduğunu çoğu kişi fark etmez; yalnızca okur | Orta |
| Tepsideyken arayüzü kapatma **[Seçildi: Y8]** | Bellek kullanımı düşer; rakiplerden ayrıldığımız nokta hafiflik | Orta |
| ~~Ayarları dışa / içe aktarma~~ | 0.4.0'da yapıldı (14f) | — |

### 4.2 Olsa iyi olur, olmaması eksiklik yaratmaz
- Fan, güç planı ve RGB'yi birlikte değiştiren tek tık profil **[Seçildi: Y4]**
- Monitör parlaklığı (DDC/CI) **[Seçildi: Y6]**
- Monitörde giriş seçimi, kontrast ve ses (DDC/CI)
- Oyunda otomatik Hz ve HDR
- Saat yanında sıcaklık rakamı
- ~~Eski kayıtları uygulama içinde grafikle inceleme~~ — 0.7.0'da yapıldı (14h)
- Fanlar için ayrı durma eşiği (Zero RPM); bugün özel eğride %0 seçilebiliyor
- Sürücü yedekleme
- "Eğer-öyleyse" kural motoru (büyük iş)

### 4.3 Olsa da olur, olmasa da olur
- Ses cihazı değiştirme
- Açık tema
- Sese ve ekrana göre RGB, dalga efekti
- Oyun, film ve sRGB ekran modları
- Dahili stres testi (OCCT ve Cinebench zaten var)
- Telefondan izleme (ağa port açtığı için güvenlik işi de getirir)
- Modülleri tek tek kapatma, UPS, Wake-on-LAN, DNS aracı

### 4.4 Riskli olabilir

| Özellik | Risk |
|---|---|
| GPU güç sınırı, hız aşırtma, undervolt | Oyun ya da sürücü çökmesi; bu grubun en güvenlisi güç sınırı |
| Intel PL1 / PL2 yazma | Isınma; bazı cihazlarda BIOS kilitli |
| Dizüstü pil şarj sınırı ve güç modu | EC'ye yazar, her modelde ayrı test ister |
| Curve Optimizer, işlemci undervolt, otomatik hız aşırtma | Kararsızlık ve veri bozulması |
| RAM RGB | Yanlış yazma RAM'in SPD bilgisini bozabilir |
| Sürücüleri otomatik kurma | Yanlış sürücü sistemi bozabilir |

Bunlardan birine girilirse önce "15 saniyede onaylanmazsa geri al" ve çökme sonrası sıfırlama yapılmalı.

### 4.5 Yapılmayacaklar
- **RAM temizleyici:** Faydası yok, takılma bile yaratabilir.
- **Windows servislerini durdurma:** Kazancı çok az, bozma ihtimali yüksek.
- **Uygulamadan BIOS güncelleme:** Yarıda kalırsa anakart açılmayabilir; üretici sayfasına bağlantı yeterli.
- **Çekirdek park etme:** Çift CCD'li X3D işlemcilerde bunu AMD sürücüsü yapıyor, karışmak performansı düşürebilir.
- **Yapay zekâ gürültü engelleme ve ekolayzır:** Ayrı bir ürün kadar iş; hazır ücretsiz araçlar var.
- **İndirme hızı sınırlama:** Kendi ağ sürücümüzü yazmak gerekir.
- **MUX, kapalıyken USB şarjı, AIO ekranları:** Her marka ve modelde ayrı çözüm ister.
- **Eklenti sistemi:** Yönetici yetkili sürece yabancı kod sokmak güvenlik açığı olur.
