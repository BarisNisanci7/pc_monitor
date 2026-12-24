# PC Monitor — Yol haritası

Son güncelleme: 24 Aralık 2026 (sürüm 0.4.0).

Risk sınıfları:
- **Risksiz** — yalnızca okur ya da Windows'un kendi ayarlarını değiştirir; geri alınabilir, donanıma yazmaz.
- **Orta** — donanıma yazar ama bilinen, geri alınabilir bir ayardır (dizüstü EC, GPU fanı). Gerçek cihazda test ister.
- **Riskli** — voltaj / güç / bellek veri yolu. Yanlışlık kararsızlık ya da donanım hasarı getirebilir. Şimdilik ertelendi.

## 0. Bekleyen (kod değil)

| İş | Kimde |
|---|---|
| `git push` (güncelleme kontrolü + Clevo + MSI birleştirmesi) | Barış |
| v0.1.1 release'ini yayınlamak (`release-notes-0.1.1.md`) | Barış |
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
14f. ~~Ayar yedeği~~ — yapıldı: tüm ayarlar tek dosyaya; bölüm bölüm geri yükleme (Ayarlar > Ayar yedeği).
14g. ~~Uygulama içinden güncelleme~~ — yapıldı: indir, SHA-256 ile doğrula, kur, yeniden aç. 0.4.0 ve sonrasından çalışır; ilk gerçek denemesi 0.4.0'dan sonraki yayında.

### Sağlamlık ve yayın (sıradaki, Aşama C'den önce)
S1. ~~Geçici ağ kuralları ve ayar yedeği~~ — yapıldı: köprü çökse de internet kesme kalkar; bozuk ayar dosyası yedekten geri gelir ve üstte uyarı çıkar.
S2. ~~Hata kaydı~~ — yapıldı: arka plan, arayüz ve çökme hataları günlük dosyada (14 gün), Ayarlar > Hakkında'dan açılır; arayüz çökerse hata ekranı.
S3. Gerçek kullanım testleri (henüz denenmedi):
    - Ağ kuralları kurulu uygulamada uçtan uca (kes, geri aç, yükleme sınırı) ve "yalnızca oyun oynarken" seçeneği.
    - Oyun sunucusunun adresi ve pingi, çevrimiçi bir oyunla.
    - Windows tuşu kilidi, tuş atama ve makrolar, gerçek klavyeyle.
    - Oyunda bildirim susturma; oyun başına fan / RGB; nefes efekti; ışık zamanlaması.
S4. README'yi güncelleme: Ağ sayfası, makrolar, disk sağlığı, pil, güç kaynağı otomasyonu, İngilizce arayüz.
S5. Lisans dosyası seçip ekleme (karar Barış ve Birkan'da).
S6. 0.2.0 sürümü: numara, sürüm notları, GitHub release (eski sürümlere güncelleme bildirimi ancak o zaman gider).
S7. ~~GitHub Actions~~ — yazıldı (`.github/workflows/ci.yml`): her push ve PR'da köprü ve arayüz derlemesi, tip denetimi, Rust testleri. İlk çalışması push'la görülecek.
S8. Kurulum penceresindeki uyarıların İngilizcesi. Kod imzalama sertifikası ücretli, acil değil.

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
