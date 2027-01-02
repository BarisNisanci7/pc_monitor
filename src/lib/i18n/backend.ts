/**
 * English translations of the messages produced by the Rust backend and the C# sensor bridge
 * (error strings, optimizer log lines, game-session actions, bridge status texts, ...).
 * Keys are the exact Turkish text; {placeholders} are matched as patterns by tb() in ../i18n.ts.
 */
const en: Record<string, string> = {
  // ---------- automation.rs: fan presets, RGB validation, alerts ----------
  Otomatik: "Auto",
  Sessiz: "Silent",
  Dengeli: "Balanced",
  Performans: "Performance",
  Maksimum: "Maximum",
  Özel: "Custom",
  "Sıcaklık modunda {min} ile {max} arası renk durağı olmalı": "Temperature mode needs {min} to {max} colour stops",
  "Durak sıcaklıkları 0 ile 120 °C arasında olmalı": "Stop temperatures must be between 0 and 120 °C",
  "Durak sıcaklıkları küçükten büyüğe ve birbirinden farklı olmalı":
    "Stop temperatures must be distinct and in ascending order",
  "PC Monitor — yüksek sıcaklık": "PC Monitor — high temperature",
  "PC Monitor — işlemci kısılıyor": "PC Monitor — CPU throttling",
  "İşlemci": "CPU",
  "Ekran kartı": "GPU",
  "İşlemci {temp}°C (sınır {limit}°C)": "CPU {temp}°C (limit {limit}°C)",
  "Ekran kartı {temp}°C (sınır {limit}°C)": "GPU {temp}°C (limit {limit}°C)",
  "Oyun sırasında işlemci son 1 dakikanın %{share}'inde sıcaklık sınırındaydı; hızı düşüyor. Fanları ve hava akışını kontrol edin.":
    "During the game the CPU was at its temperature limit for {share}% of the last minute and is slowing down. Check the fans and airflow.",
  "Oyun sırasında işlemci son 1 dakikanın %{share}'inde güç limitindeydi. Dizüstündeyseniz üreticinin güç modunu kontrol edin.":
    "During the game the CPU was at its power limit for {share}% of the last minute. On a laptop, check the maker's power mode.",
  "Oyun sırasında işlemci son 1 dakikanın %{share}'inde güç limitindeydi ({watts} W). Dizüstündeyseniz üreticinin güç modunu kontrol edin.":
    "During the game the CPU was at its power limit ({watts} W) for {share}% of the last minute. On a laptop, check the maker's power mode.",
  "Oyun sırasında işlemci son 1 dakikanın %{share}'inde akım limitindeydi (TDC / EDC).":
    "During the game the CPU was at its current limit (TDC / EDC) for {share}% of the last minute.",

  // ---------- battery.rs / benchmark.rs / sensorlog.rs / update.rs / drivers.rs ----------
  "Pil raporu oluşturulamadı (powercfg çıkış kodu {code})": "Couldn't create the battery report (powercfg exit code {code})",
  "Benchmark bulunamadı": "Benchmark not found",
  "Zaten bir benchmark çalışıyor": "A benchmark is already running",
  "Henüz telemetri verisi yok": "No telemetry data yet",
  "curl çalıştırılamadı: {error}": "Couldn't run curl: {error}",
  "GitHub yanıtı okunamadı": "Couldn't read the GitHub response",
  "Geçersiz adres": "Invalid address",
  "Dosya bulunamadı: {path}": "File not found: {path}",
  "Oyun bulunamadı: {id}": "Game not found: {id}",
  "Bu oyun zaten listede": "This game is already in the list",

  // ---------- bridge.rs / lib.rs: sensor bridge status ----------
  "Yönetici izni (UAC) reddedildi": "Administrator permission (UAC) was denied",
  "Sensör köprüsü başlatılamadı: {error}": "Couldn't start the sensor bridge: {error}",
  "Sensör köprüsü bulunamadı (PcmBridge.exe). Uygulamayı yeniden kurun.": "The sensor bridge is missing (PcmBridge.exe). Install the app again.",
  "İptal edildi": "Cancelled",
  "Windows kullanıcısı okunamadı": "Couldn't read the Windows user",
  "Onay başka bir yönetici hesabıyla verildi. Bu seçenek yalnızca kendi hesabınız yöneticiyse çalışır.": "Permission came from another administrator account. This option only works if your own account is an administrator.",
  "Ayarlanamadı: zaman aşımı": "Couldn't set this up: timed out",
  "Ayarlanamadı: {error}": "Couldn't set this up: {error}",
  "Sensör köprüsü yanıt vermedi (zaman aşımı)": "The sensor bridge didn't respond (timed out)",
  "Sensör köprüsü çalışmıyor": "The sensor bridge is not running",
  "Sensör köprüsü bağlantısı koptu: {error}": "Sensor bridge connection lost: {error}",
  "Bilinmeyen hata": "Unknown error",
  "Geçersiz köprü yanıtı: {error}": "Invalid bridge response: {error}",

  // ---------- lib.rs: commands ----------
  "Geçersiz fan kimliği": "Invalid fan ID",
  "Geçersiz fan değeri": "Invalid fan value",
  "Eğri en az iki nokta içermeli": "The curve needs at least two points",
  "Bilinmeyen fan profili: {preset}": "Unknown fan profile: {preset}",
  "Bilinmeyen profil: {id}": "Unknown profile: {id}",
  "Geçersiz fan profili: {preset}": "Invalid fan profile: {preset}",
  "Geçersiz parlaklık: %{percent}": "Invalid brightness: {percent}%",
  "Geçersiz aydınlatma modu": "Invalid lighting mode",
  "Efekt hızı 1 ile 5 arasında olmalı": "The effect speed must be between 1 and 5",
  "Kısayol atanamadı ({hotkey}): {error}": "Couldn't assign the shortcut ({hotkey}): {error}",
  "Geçersiz ekran renk modu": "Invalid screen colour mode",
  "Geçersiz dil": "Invalid language",
  "Otomatik başlatma ayarlanamadı: {error}": "Couldn't set up launch at startup: {error}",
  "Geçersiz öncelik": "Invalid priority",
  Kısayol: "Hotkey",

  // ---------- colorramp.rs ----------
  "Bilinmeyen renk modu: {mode}": "Unknown colour mode: {mode}",
  "Windows ekran renk ayarını kabul etmedi": "Windows rejected the screen colour setting",
  "Ekran renk modu uygulandı (Windows sınırı nedeniyle %{percent} güçte)":
    "Screen colour mode applied (at {percent}% strength because of the Windows limit)",
  "Ekran renk modu uygulandı": "Screen colour mode applied",

  // ---------- disks.rs ----------
  Diğer: "Other",
  "Yedek alan eşiğin altına düştü": "Spare capacity fell below the threshold",
  "Sıcaklık sınırın dışında": "Temperature is outside the allowed range",
  "Sürücü güvenilirliği düştü (medya / iç hata)": "Drive reliability degraded (media / internal error)",
  "Sürücü salt okunur moda geçti": "The drive switched to read-only mode",
  "Geçici bellek yedeği arızalı": "The volatile memory backup has failed",
  "{count} medya / veri bütünlüğü hatası kaydedilmiş": "{count} media / data integrity errors logged",
  "Üreticinin öngördüğü yazma ömrü doldu (%{percent})": "The manufacturer's rated write endurance is used up ({percent}%)",
  "Yazma ömrünün %{percent}'i kullanılmış": "{percent}% of the write endurance has been used",
  "Yedek alan azalıyor (%{percent})": "Spare capacity is running low ({percent}%)",

  // ---------- hardware.rs: core groups ----------
  "CCD{n} · Frekans ({mb} MB L3)": "CCD{n} · Frequency ({mb} MB L3)",
  "P-Core ({count} çekirdek)": "P-Core ({count} cores)",
  "E-Core ({count} çekirdek)": "E-Core ({count} cores)",
  "Tüm çekirdekler ({count})": "All cores ({count})",

  // ---------- keyhook.rs ----------
  "Geçersiz tuş kodu": "Invalid key code",
  "Bir tuş kendisine atanamaz": "A key can't be remapped to itself",
  "Aynı tuş iki kez yeniden atanmış": "The same key is remapped twice",
  "Makronun adı boş olamaz": "The macro name can't be empty",
  "“{name}”: kısayol tuşu seçilmemiş": "“{name}”: no hotkey selected",
  "“{name}”: bu kısayol başka bir makroda da var": "“{name}”: this hotkey is already used by another macro",
  "“{name}”: 1–200 adım olmalı": "“{name}”: must have 1–200 steps",
  "“{name}”: geçersiz tuş": "“{name}”: invalid key",
  "“{name}”: metin 1–500 karakter olmalı": "“{name}”: text must be 1–500 characters",
  "“{name}”: bekleme en fazla 10 sn": "“{name}”: delay can be at most 10 s",

  // ---------- lightsched.rs ----------
  "Boşta kalma süresi en fazla 240 dakika olabilir": "The idle time can be at most 240 minutes",
  "Saatler SS:DD biçiminde olmalı (ör. 23:00)": "Times must be in HH:MM format (e.g. 23:00)",
  "Başlangıç ve bitiş saati aynı olamaz": "The start and end times can't be the same",

  // ---------- nightfan.rs ----------
  "Gece fan sınırı %30 ile %90 arasında olmalı": "The night fan limit must be between 30% and 90%",

  // ---------- fantest.rs ----------
  "Pompa ölçülmez: durması işlemciyi hızla ısıtır": "Pumps are not measured: the CPU heats up quickly when one stops",
  "Dizüstü fanları ölçülmez: durmaları işlemciyi hızla ısıtır": "Laptop fans are not measured: the CPU heats up quickly when they stop",
  "Bu fan devrini bildirmiyor, ölçülemez": "This fan does not report its speed, so it can't be measured",
  "Oyun sırasında fan ölçülmez": "Fans are not measured during a game",
  "İşlemci sıcaklığı okunamadan fan ölçülmez": "Fans are not measured while the CPU temperature can't be read",
  "Bilgisayar şu an sıcak: ölçüm için işlemci ve ekran kartı 75°C'nin altında olmalı": "The computer is warm right now: the CPU and GPU must be below 75°C to measure",
  "Fan bulunamadı": "Fan not found",
  "Şu an başka bir fan deneniyor": "Another fan is being tried out right now",
  "Bu fan şu an deneniyor": "This fan is being tried out right now",
  "Fan adı en fazla 40 karakter olabilir": "A fan name can have at most 40 characters",

  // ---------- turbo.rs, shortcuts.rs ----------
  "Denetlenebilen fan bulunamadı": "No fan that can be controlled was found",
  "Turbo soğutma sürüyor; önce onu durdurun": "Turbo cooling is running; stop it first",
  "Bu tuşlar kısayol olamaz: {keys}": "These keys can't be a shortcut: {keys}",
  "Bu kısayol başka bir iş için kullanılıyor: {keys}": "This shortcut is already used for something else: {keys}",
  "Önce Aydınlatma sayfasından bir ışık seçin": "Pick a light on the Lighting page first",
  "Işıklar zaten kapalı; açmak için Aydınlatma sayfasından bir ışık seçin": "The lights are already off; pick a light on the Lighting page to turn them on",

  // ---------- logs.rs: log analysis rules ----------
  "Eksik bağımlılık": "Missing dependency",
  "Bir mod ihtiyaç duyduğu başka bir modu / kütüphaneyi bulamıyor. Satırda adı geçen bağımlılığı kurun (ör. RED4ext, ArchiveXL, TweakXL, Codeware, BepInEx eklentisi veya VC++ Redistributable).":
    "A mod can't find another mod or library it needs. Install the dependency named on the line (e.g. RED4ext, ArchiveXL, TweakXL, Codeware, a BepInEx plugin or the VC++ Redistributable).",
  "Sürüm uyumsuzluğu": "Version mismatch",
  "Mod, oyunun ya da mod yükleyicinin farklı bir sürümü için derlenmiş. Modu ve yükleyiciyi oyun sürümüne uygun sürüme güncelleyin.":
    "The mod was built for a different version of the game or the mod loader. Update the mod and the loader to match your game version.",
  "Script derleme hatası": "Script compilation error",
  "Script'ler derlenemedi; genellikle eksik bir bağımlılık veya aynı sınıfı/metodu değiştiren iki mod yüzünden olur. Hatanın geçtiği dosyanın ait olduğu modu güncelleyin ya da kaldırın.":
    "The scripts failed to compile, usually because of a missing dependency or two mods changing the same class/method. Update or remove the mod that owns the file named in the error.",
  "Mod çakışması": "Mod conflict",
  "İki mod aynı kaydı / dosyayı / metodu değiştiriyor. Yalnızca biri etkili olur; yükleme sırasını düzenleyin veya modlardan birini kaldırın.":
    "Two mods change the same record / file / method. Only one of them takes effect; adjust the load order or remove one of the mods.",
  "Çökme / işlenmeyen hata": "Crash / unhandled error",
  "Oyun veya bir eklenti çöktü. Hemen üstündeki satırlarda adı geçen son yüklenen mod büyük olasılıkla sorumlu.":
    "The game or a plugin crashed. The last mod loaded, named in the lines just above, is the most likely culprit.",
  "Dosya erişim hatası": "File access error",
  "Bir dosyaya yazılamadı/okunamadı. Oyun klasörü korumalı bir konumda olabilir ya da dosya başka bir program tarafından kilitli.":
    "A file couldn't be written or read. The game folder may be in a protected location, or the file is locked by another program.",
  "Bellek yetersizliği": "Out of memory",
  "RAM veya VRAM tükendi. Doku kalitesini / doku modlarını azaltın, arka plan uygulamalarını kapatın.":
    "RAM or VRAM ran out. Lower the texture quality / texture mods and close background apps.",
  "Eklenti yüklenemedi": "Plugin failed to load",
  "Bir eklenti başlatılamadı; çoğunlukla oyun güncellemesinden sonra eski kalan eklentilerde görülür. Eklentiyi güncelleyin.":
    "A plugin failed to start; this mostly affects outdated plugins after a game update. Update the plugin.",
  "Hata satırı": "Error line",
  "Günlükte hata olarak işaretlenmiş bir satır. Tek başına sorun olmayabilir; çökme yaşıyorsanız ilgili modu kontrol edin.":
    "A line marked as an error in the log. It may not be a problem on its own; if you're crashing, check the mod involved.",

  // ---------- net.rs ----------
  "“{host}” çözümlenemedi": "Couldn't resolve “{host}”",
  "“{host}” için IPv4 adresi yok": "No IPv4 address for “{host}”",
  "ICMP açılamadı": "Couldn't open ICMP",

  // ---------- optimizer.rs: game sessions and log ----------
  "{game} oturumu bitti — {count} işlem eski ayarlarına döndürüldü":
    "{game} session ended — {count} processes restored",
  "Oyun modu {name} oyununa geçiyor": "Game mode is moving to {name}",
  "{name} algılandı — oyun modu uygulanıyor": "{name} detected — applying game mode",
  "Güç planı eski haline döndürüldü": "Power plan restored",
  "Bildirimler yeniden açıldı": "Notifications turned back on",
  "Güç planı → {plan}": "Power plan → {plan}",
  "Bildirimler susturuldu": "Notifications muted",
  "Oyun {name} (PID {pid}): öncelik → {priority}": "Game {name} (PID {pid}): priority → {priority}",
  "Oyun {name} (PID {pid}): çekirdek maskesi → {mask}": "Game {name} (PID {pid}): core mask → {mask}",
  "Oyun {name} (PID {pid}): öncelik → {priority}, çekirdek maskesi → {mask}":
    "Game {name} (PID {pid}): priority → {priority}, core mask → {mask}",
  "Arka plan {name} (PID {pid}): öncelik → {priority}": "Background {name} (PID {pid}): priority → {priority}",
  "Arka plan {name} (PID {pid}): çekirdek maskesi → {mask}": "Background {name} (PID {pid}): core mask → {mask}",
  "Arka plan {name} (PID {pid}): öncelik → {priority}, çekirdek maskesi → {mask}":
    "Background {name} (PID {pid}): priority → {priority}, core mask → {mask}",
  "{name} (PID {pid}): {error}": "{name} (PID {pid}): {error}",

  // ---------- powersource.rs ----------
  "Prize takılı": "Plugged in",
  Pilde: "On battery",
  "Ana ekran bulunamadı": "Primary display not found",
  "{display} {hz} Hz desteklemiyor ({rates})": "{display} doesn't support {hz} Hz ({rates})",
  "Yenileme hızı değiştirilemedi (kod {code})": "Couldn't change the refresh rate (code {code})",
  "{source}: oyun bitince güç planı → {name}": "{source}: power plan after the game → {name}",
  "{source}: güç planı → {name}": "{source}: power plan → {name}",
  "{source}: ekran yenileme hızı → {hz} Hz": "{source}: display refresh rate → {hz} Hz",

  // ---------- profiles.rs ----------
  "Oyun klasörü bulunamadı: {path}": "Game folder not found: {path}",
  "Oyun çalışırken profil değiştirilemez. Önce oyunu kapatın.":
    "Profiles can't be switched while the game is running. Close the game first.",
  "Profil adı boş olamaz": "The profile name can't be empty",
  "Etkin profil silinemez. Önce Vanilla'ya geçin.": "The active profile can't be deleted. Switch to Vanilla first.",
  "beklenen junction bulunamadı, dokunulmadı": "expected junction not found, left untouched",
  "{path}: orijinal geri yüklenemedi: {error}": "{path}: couldn't restore the original: {error}",
  "{path}: mevcut öğe yedeklenemedi, atlandı": "{path}: couldn't back up the existing item, skipped",
  "{path}: klasör bağlanamadı: {error}": "{path}: couldn't link the folder: {error}",
  "{path}: orijinal dosya yedeklenemedi, atlandı": "{path}: couldn't back up the original file, skipped",
  "{path}: dosya yerleştirilemedi": "{path}: couldn't place the file",
  "Profil bulunamadı": "Profile not found",
  "{count} dosya bağlanamadığı için kopyalandı (farklı sürücü veya izin kısıtı).":
    "{count} files were copied because they couldn't be linked (different drive or permission restriction).",
  "Kaynak bulunamadı: {path}": "Source not found: {path}",
  "Hedef yol oyun klasörüne göreli olmalı": "The target path must be relative to the game folder",
  "Geçersiz dosya adı": "Invalid file name",
  "Anlık görüntü için önce Vanilla'ya geçin": "Switch to Vanilla before taking a snapshot",
  "Değişiklikleri yakalamak için önce Vanilla'ya geçin": "Switch to Vanilla before capturing changes",
  "Önce temiz (vanilla) kurulumun anlık görüntüsünü alın": "Take a snapshot of the clean (vanilla) install first",
  "Önce yedeklenecek config yollarını ekleyin": "Add the config paths to back up first",
  "Config yollarının hiçbiri bulunamadı": "None of the config paths were found",
  "Yedek bulunamadı": "Backup not found",
  "Geri yükleme öncesi otomatik yedek": "Automatic backup before restore",

  // ---------- state.rs ----------
  "Sütun sayısı 1–6 olmalı": "The column count must be 1–6",
  "Panelde en az bir bileşen olmalı": "The panel needs at least one widget",
  "Bilinmeyen panel bileşeni: {id}": "Unknown panel widget: {id}",
  "Bileşen iki kez eklenmiş: {id}": "Widget added twice: {id}",
  "Bileşen boyutu geçersiz": "Invalid widget size",

  // ---------- toasts.rs / util.rs / winproc.rs ----------
  "Bildirim ayarı açılamadı: {error}": "Couldn't open the notification setting: {error}",
  "Bildirim ayarı yazılamadı: {error}": "Couldn't write the notification setting: {error}",
  "Geçersiz çekirdek maskesi: {mask}": "Invalid core mask: {mask}",
  "Sistem işlemi değiştirilemez": "System processes can't be modified",
  "İşlem açılamadı (PID {pid}): {code}": "Couldn't open the process (PID {pid}): {code}",
  "Öncelik ayarlanamadı (PID {pid}): {error}": "Couldn't set the priority (PID {pid}): {error}",
  "İşleme erişilemiyor (PID {pid})": "Can't access the process (PID {pid})",
  "Maske bu sistemde hiçbir çekirdeği kapsamıyor": "The mask doesn't cover any core on this system",
  "Affinity ayarlanamadı (PID {pid}): {error}": "Couldn't set the CPU affinity (PID {pid}): {error}",
  "Geçersiz güç planı: {guid}": "Invalid power plan: {guid}",
  "Güç planı değiştirilemedi (hata {code})": "Couldn't change the power plan (error {code})",

  // ---------- bridge (C#): messages sent back to the app ----------
  "PBO limitleri: PM tablo sürümü 0x{version} henüz desteklenmiyor":
    "PBO limits: PM table version 0x{version} is not supported yet",
  "Clevo arayüzü açılamadı: {error}": "Couldn't open the Clevo interface: {error}",
  "Dizüstü fan kontrolü kapalı (Ayarlar)": "Laptop fan control is off (Settings)",
  "Sıcaklık 92 °C'ye ulaştı; fanlar otomatiğe alındı.": "Temperature reached 92 °C; fans were set back to automatic.",
  "Sıcaklık 92°C üstüne çıktı: fanlar otomatiğe alındı": "Temperature went above 92°C: fans were set back to automatic",
  "FPS ölçümü yönetici izni gerektirir": "FPS measurement requires administrator permission",
  "ETW oturumu açılamadı: {error}": "Couldn't start the ETW session: {error}",
  "Mystic Light denetleyicisi açılamadı: {error}": "Couldn't open the Mystic Light controller: {error}",
  "MSI Mystic Light bulundu ama protokolü desteklenmiyor (0x52 raporu {n} bayt)":
    "MSI Mystic Light found, but its protocol isn't supported (0x52 report of {n} bytes)",
  "MSI Mystic Light bulundu ama 0x52 raporu okunamadı (761 baytlık yeni protokol olabilir)":
    "MSI Mystic Light found, but the 0x52 report couldn't be read (may be the new 761-byte protocol)",
  "Mystic Light denetleyicisi bulunamadı": "Mystic Light controller not found",
  "Mystic Light ayarı okunamadı": "Couldn't read the Mystic Light setting",
  "Mystic Light ayarı okunamadı: {error}": "Couldn't read the Mystic Light setting: {error}",
  "HID yazılamadı: {error}": "HID write failed: {error}",
  "RGB Fusion denetleyicisi açılamadı: {error}": "Couldn't open the RGB Fusion controller: {error}",
  "RGB Fusion denetleyicisi bulunamadı": "RGB Fusion controller not found",
  "Sensör kütüphanesi açılamadı: {error}": "Couldn't load the sensor library: {error}",
  "boş komut": "empty command",
  "rgb <r> <g> <b> <parlaklık> <gökkuşağı 0|1>": "rgb <r> <g> <b> <brightness> <rainbow 0|1>",
  "geçersiz sayı": "invalid number",
  "set <id> <yüzde>": "set <id> <percent>",
  "bilinmeyen komut: {command}": "unknown command: {command}",
  "Fan kontrolü bulunamadı: {id}": "Fan control not found: {id}",
  "Desteklenen bir aydınlatma aygıtı bulunamadı": "No supported lighting device found",
  "CPU çekirdek sıcaklıkları ve anakart fanları için PawnIO sürücüsü gerekli (pawnio.eu)":
    "The PawnIO driver is required for CPU core temperatures and motherboard fans (pawnio.eu)",
  "Fan tablosu hazırlanıyor (ilk seferde yaklaşık 20 sn sürer)…":
    "Preparing the fan table (takes about 20 s the first time)…",
  "Yönetici izni olmadan sınırlı sensör verisi": "Limited sensor data without administrator permission",
  "Dizüstü EC sensörleri yönetici izni gerektirir": "Laptop EC sensors require administrator permission",
  "EC iletişim hatası (0x{addr})": "EC communication error (0x{addr})",
  "EC yazma doğrulanamadı (0x{addr})": "EC write couldn't be verified (0x{addr})",
  "Bu EC özel fan tablosunu desteklemiyor: yalnızca izleme": "This EC doesn't support a custom fan table: monitoring only",
  "EC okunamadı: {error}": "Couldn't read the EC: {error}",
  "Bu makinede EC fan kontrolü desteklenmiyor": "EC fan control isn't supported on this machine",
  "EC fan kontrolü etkin değil": "EC fan control isn't enabled",
  "Sıcaklık çok yüksek: manuel fan reddedildi": "Temperature too high: manual fan setting refused",
  "EC okunamıyor": "The EC can't be read",
  "Bu makinede EC klavye aydınlatması bulunamadı": "No EC keyboard lighting found on this machine",
  "EC hatası: {error}": "EC error: {error}",
  "Fanlar otomatiğe alınamadı: {error}": "Couldn't set the fans back to automatic: {error}",
  "Dizüstü EC (Uniwill)": "Laptop EC (Uniwill)",
  "Dizüstü EC (Clevo)": "Laptop EC (Clevo)",
  "CPU Fanı": "CPU Fan",
  "GPU Fanı": "GPU Fan",
  // cooling guard
  "Kritik sıcaklık 70 ile 110 °C arasında olmalı (0 = kapalı)": "The critical temperature must be between 70 and 110 °C (0 = off)",
  "Kapatma süresi 1 ile 30 dakika arasında olmalı": "The time before shutting down must be between 1 and 30 minutes",
  "Kapatma iptal edilemedi: {error}": "Couldn't cancel the shutdown: {error}",
  // update, settings backup
  "{name} açıkken güncelleme kurulmaz; önce oyunu kapatın": "Updates are not installed while {name} is running; close the game first",
  "Sensör köprüsü kapanmadı; güncelleme kurulmadı. Uygulamayı kapatıp yeniden deneyin.": "The sensor bridge did not close, so the update was not installed. Close the app and try again.",
  "İndirilen dosya açılamadı: {error}": "Couldn't open the downloaded file: {error}",
  "İndirilen dosya GitHub'daki dosyayla eşleşmiyor; kurulmadı": "The downloaded file does not match the one on GitHub, so it was not installed",
  "Güncel sürümü kullanıyorsun": "You're on the latest version",
  "Bu sürüm uygulama içinden kurulamıyor; indirme sayfasını kullanın": "This release can't be installed from inside the app; use the download page",
  "İndirilemedi: {error}": "Download failed: {error}",
  "Kurulum klasörünün adı desteklenmiyor; indirme sayfasını kullanın": "The install folder's name isn't supported; use the download page",
  "Windows kurulum dosyasını açmadı": "Windows did not open the installer",
  "Kurulum başlatılamadı: {error}": "Couldn't start the installer: {error}",
  "Yedek yazılamadı: {error}": "Couldn't write the backup: {error}",
  "Yedek okunamadı: {error}": "Couldn't read the backup: {error}",
  "Bu dosya bir PC Monitor yedeği değil": "This file is not a PC Monitor backup",
  "Bu yedek daha yeni bir PC Monitor sürümüyle alınmış. Önce uygulamayı güncelleyin.": "This backup was made with a newer PC Monitor. Update the app first.",
  "Yedek dosyası bozuk": "The backup file is damaged",

  // ---------- excel.rs ----------
  "Excel dosyası yazılamadı; Excel'de açıksa kapatıp yeniden deneyin. ({error})": "Couldn't write the Excel file; if it is open in Excel, close it and try again. ({error})",
};

export default en;
