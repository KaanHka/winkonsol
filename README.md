# Winkonsol

**Winkonsol**, Claude Code için özelleştirilmiş, kendi sunucunuzda çalışan web arayüzü
[Webkonsol](https://github.com/KaanHka/webkonsol)'un **Windows yardımcı uygulamasıdır**. Bilgisayarınızı
Webkonsol sunucusuna bir "cihaz" olarak bağlar: sunucudaki bir sohbeti bu cihaza yönlendirdiğinizde `claude`
komutu sunucuda değil **bu bilgisayarda** çalışır, çıktısı canlı olarak sunucudaki sohbete akar.

| Aile | Ne |
|---|---|
| [Webkonsol](https://github.com/KaanHka/webkonsol) | Sunucu + web arayüzü (Claude Code için) |
| [Mackonsol](https://github.com/KaanHka/mackonsol) | macOS uygulaması |
| [Winkonsol](https://github.com/KaanHka/winkonsol) | Windows uygulaması (bu depo) |

> Bu proje Anthropic'in resmî bir ürünü değildir; Anthropic ile bağlantısı yoktur. "Claude" ve "Claude Code"
> Anthropic'in markalarıdır. Uygulama yalnızca bilgisayarınızda kurulu Claude Code CLI'ını çalıştırır.

## Ne yapar

- **Webkonsol penceresi.** Uygulama penceresi, eşleştiğiniz Webkonsol sunucusunun arayüzünü açar (WebView2).
- **Yerel Claude Code.** Cihaza bağlı sohbetlerde sunucu iş gönderir; uygulama bu bilgisayardaki `claude`'u
  konsol penceresi açmadan başlatır, girdiyi iletir, stdout/stderr'i sunucuya geri akıtır, durdurma isteğinde
  süreci alt süreçleriyle (`taskkill /T`) sonlandırır.
- **Dosya senkronu.** Sunucunun paylaştığı dosyalar `%USERPROFILE%\Webkonsol\sunucu\` altına iner; burada
  değişen dosyalar sunucuya geri yüklenir.
- **`pano` köprüsü.** `%USERPROFILE%\Webkonsol\bin\pano.cmd`, Webkonsol sunucusundaki Pano'ya gider; bu
  bilgisayarda çalışan Claude Code da `pano` komutunu sunucudaymış gibi kullanabilir.
- **Önizleme ve indirmeler.** Sunucunun kendi adresindeki bağlantılar (ör. sohbetteki bir PDF) uygulama içinde,
  aynı oturumla ayrı bir pencerede açılır; başka adresler varsayılan tarayıcıda açılır. İndirilen dosyalar
  İndirilenler klasörüne iner ve Dosya Gezgini'nde seçili olarak gösterilir.
- **Bildirim alanı.** Uygulama tepside bir simgeyle çalışır; isteğe bağlı olarak Windows açılınca başlar.

## Nasıl çalışır

### Sunucu adresi

Uygulama ilk açılışta Webkonsol sunucunuzun adresini sorar (tarayıcıda Webkonsol'u açtığınız adres, alt yol
dahil; ör. `https://sunucu.ornek/webkonsol`). Adres kaydedilince uygulama yeniden başlar. Adres şu sırayla
belirlenir:

1. Çalışma anındaki `WEBKONSOL_SUNUCU` ortam değişkeni,
2. uygulamada kaydedilen adres (`%APPDATA%\io.github.kaanhka.winkonsol\sunucu.txt`),
3. derlemede gömülen varsayılan adres (`WEBKONSOL_SUNUCU` ile derleme ya da depo kökünde `sunucu.txt`;
   bkz. `sunucu.txt.ornek`).

Adresi sonradan değiştirmek için uygulamadan çıkıp `%APPDATA%\io.github.kaanhka.winkonsol\sunucu.txt`
dosyasını silin (uygulama yeniden sorar) ya da `winkonsol.exe sunucu https://yeni.ornek/yol` /
`winkonsol.exe sunucu --sil` alt komutlarını kullanın (uygulama penceresiz bir Windows uygulaması olduğundan
komut satırına çıktı yazmayabilir; değişiklik yine de uygulanır, uygulamayı yeniden başlatın). Adres değişince eski sunucuya ait eşleşme ve senkron
durumu silinir, `Webkonsol\sunucu` dizini `Webkonsol\sunucu.eski-<zaman>` adıyla kenara alınır (eski sunucunun
dosyaları yenisine yüklenmez). Dosyayı elle sildiğinizde bu temizlik yapılmaz; alt komut tercih edilir.

### Eşleşme

1. Uygulama sunucuda bir eşleşme isteği açar (bilgisayar adı ve işletim sistemiyle).
2. Sunucu 8 karakterlik bir kod (`XXXX-XXXX`) üretir; uygulama penceresinde Webkonsol'un onay sayfası açılır.
3. Webkonsol yöneticisi kendi oturumuyla giriş yapıp kodu onaylar.
4. Uygulama onayı bekler (kod sunucunun belirlediği süre boyunca, varsayılan 10 dakika geçerlidir) ve onaylanınca
   cihaz belirtecini **bir kez** alır; belirteç `%APPDATA%\io.github.kaanhka.winkonsol\cihaz.json`'a yazılır.
5. Cihaz Webkonsol ayarlarından silinirse sunucu belirteci reddeder; uygulama belirteci siler ve yeniden eşleşme
   ister.

Uygulama yalnız dışa bağlantı kurar; bilgisayarda dinleyen bir port açılmaz.

### İş kuyruğu (uzun yoklama)

Eşleşmiş uygulama sunucuya sürekli bir uzun yoklama isteği gönderir; sunucu bekleyen işleri (başlat, girdi,
girdiyi kapat, sonlandır, senkronla) bu isteğin yanıtında verir. Bağlantı koparsa uygulama artan aralıklarla
(en çok 30 sn) yeniden dener. Çıktı satırları en çok 150 ms ya da 200 satırda bir toplu gönderilir; ağ geçici
olarak giderse çıktı birikir ve sırası bozulmadan yeniden gönderilir.

Çalışma dizini sunucudan gelir: `~` ve `~\...` kullanıcı klasörüne açılır; bu bilgisayarda var olmayan bir
dizin istenirse kullanıcı klasörü kullanılır.

### Yerel `claude`'un bulunması

Winkonsol `claude`'u `PATH`'te, sonra `%USERPROFILE%\.local\bin`, `%USERPROFILE%\.claude\local` ve
`%APPDATA%\npm` içinde arar. Her dizinde önce yerel kurulumun `claude.exe`'si, sonra npm'in `claude.cmd`'si
aranır. npm sarmalayıcısı (`claude.cmd`) bulunursa, `cmd.exe` satır sonu içeren argümanları taşıyamadığı için
paketin `cli.js`'i doğrudan `node.exe` ile çalıştırılır; bu mümkün değilse argümanlardaki satır sonları
boşluğa çevrilir.

`claude` bulunamazsa sohbete açıklayıcı bir hata yazılır (PowerShell'de `where.exe claude` ile kontrol edin).

### Dosya senkronu

- Hangi dosyaların eşitleneceğine **sunucu** karar verir: `senk/liste` yanıtındaki `kokler` (ayna dizinine göre
  göreli kök adları) ve `gizli` alanları. Bu alanları göndermeyen eski sunucularda yalnız `.claude/CLAUDE.md`
  eşitlenir.
- Ayna: `%USERPROFILE%\Webkonsol\sunucu\<kök>\...`. Açılışta, sunucu istediğinde ve 30 sn'de bir iki yönlü
  eşitlenir.
- Her dosya için son eşitlenen sunucu özeti (SHA-256) tutulur. Yalnız bir taraf değiştiyse o taraf kazanır;
  **ikisi de değiştiyse sunucu kazanır**, yerel hâl yanına `<ad>.cakisma-<cihaz>` olarak kopyalanır.
- Yerelde silinen dosya bir sonraki turda yeniden iner; sunucudan kalkan ve yerelde değişmemiş dosya yerelden
  silinir.
- 5 MB'tan büyük dosyalar, sembolik bağlar ve çakışma kopyaları eşitlenmez. Sunucudan gelen yollar
  denetlenir: bildirilen köklerin dışı, `..`, mutlak yol, ters bölü ve `:` içeren yollar reddedilir.
- `%USERPROFILE%\.claude\CLAUDE.md` dosyanıza `<!-- webkonsol:baslangic -->` / `<!-- webkonsol:bitis -->`
  işaretleri arasında kısa bir blok eklenir: Claude Code'a bu cihazın bir Webkonsol sunucusuna bağlı olduğunu ve
  sunucu yolları yerine `~/Webkonsol/sunucu` altındaki kopyaları kullanması gerektiğini söyler. Dosyanın geri
  kalanına dokunulmaz.

### Windows davranışı

- Pencereyi kapatmak uygulamayı **kapatmaz**: pencere bildirim alanına (tepsi) iner, ajan çalışmaya devam eder.
- Tepsi simgesine sol tıklamak pencereyi açar; sağ tık menüsünde **Winkonsol penceresini aç** ve **Çık** vardır.
  Çıkmak bu bilgisayardaki sohbetleri durdurur.
- Kurulumda **Windows açılınca başlat** seçilirse Başlangıç klasörüne `--gizli` argümanlı bir kısayol konur:
  uygulama oturum açılınca penceresiz başlar, tepside bekler.
- Penceresiz çalışma için `winkonsol.exe ajan` alt komutu da vardır (önceden eşleşmiş olmak gerekir).

## Gereksinimler

- Windows 10 veya 11 (64 bit), Microsoft Edge WebView2 Runtime (Windows 11'de ve güncel Windows 10'da hazır)
- [Claude Code](https://docs.anthropic.com/en/docs/claude-code) CLI kurulu ve **giriş yapılmış** olmalı
  (ör. PowerShell'de `irm https://claude.ai/install.ps1 | iex`, ardından bir kez `claude` çalıştırıp oturum açın)
- [Git for Windows](https://git-scm.com/download/win) (Claude Code Windows'ta Git Bash'i kullanır)
- Cihaz desteği olan bir [Webkonsol](https://github.com/KaanHka/webkonsol) sunucusu

## Kurulum

### Kurulum sihirbazı

`Winkonsol-Kurulum.exe` kullanıcı başına kurar, **yönetici izni istemez**:

- `%LOCALAPPDATA%\Winkonsol\winkonsol.exe`, Başlat menüsü kısayolu,
- isteğe bağlı: masaüstü kısayolu ve **Windows açılınca başlat**,
- kaldırma kaydı (Ayarlar → Uygulamalar).

Kurulum dosyasını aşağıdaki gibi kendiniz derleyebilirsiniz.

### Linux'tan derleme (önerilen)

```bash
rustup target add x86_64-pc-windows-msvc
cargo install --locked cargo-xwin
sudo apt install clang lld llvm nsis
./windows-derle.sh
```

Çıktı: `target/dist/Winkonsol-Kurulum.exe` (kurulum) ve `target/dist/winkonsol.exe` (tek dosya, kurulumsuz).
`cargo-xwin` ilk derlemede Microsoft CRT/SDK dosyalarını indirir (Microsoft'un lisans koşulları geçerlidir).
Varsayılan sunucu adresini gömmek için: `WEBKONSOL_SUNUCU=https://sunucu.ornek/webkonsol ./windows-derle.sh`.

Windows birim testleri wine ile: `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER=wine64 cargo xwin test --target x86_64-pc-windows-msvc`.

### Windows'ta derleme

Gerekenler: [Rust](https://rustup.rs) ve Visual Studio Build Tools (C++ iş yükü). Depo klasöründe:

```powershell
powershell -ExecutionPolicy Bypass -File windows-derle.ps1
```

Betik derler, `%LOCALAPPDATA%\Winkonsol\winkonsol.exe` olarak kopyalar, Başlat menüsü kısayolu oluşturur ve
uygulamayı açar (kaldırma kaydı ve başlangıç kısayolu oluşturmaz; bunlar için kurulum sihirbazını kullanın).
Kaynağı başka bir bilgisayara götürmek için Linux/macOS'ta `./paketle.sh` → `target/winkonsol-kaynak.zip`.

### İmzasız uygulama uyarısı (SmartScreen)

Kurulum ve uygulama kod imzalama sertifikasıyla imzalanmaz. Windows SmartScreen "Windows bilgisayarınızı korudu"
uyarısı gösterirse **Ek bilgi → Yine de çalıştır**'a tıklayın.

## Güvenlik notları

- **Eşleştirdiğiniz sunucu, bu bilgisayarda sizin kullanıcı yetkilerinizle `claude` çalıştırabilir** (çalışma
  dizini, argümanlar ve ortam değişkenleri sunucudan gelir). Yalnız kendi yönettiğiniz ve güvendiğiniz bir
  Webkonsol sunucusuyla eşleştirin.
- Sunucuda cihaz belirtecinin yalnız SHA-256 özeti saklanır; belirtecin kendisi yalnız bu bilgisayarda,
  kullanıcı profilinizdeki `cihaz.json` dosyasında durur. Cihazı Webkonsol ayarlarından silmek belirteci hemen
  geçersiz kılar.
- Uygulamanın kendisinin yazdığı yerler: `%APPDATA%\io.github.kaanhka.winkonsol\` (`sunucu.txt`, `cihaz.json`,
  `senk-durum.json`), `%USERPROFILE%\Webkonsol\` (`sunucu\` aynası ve `bin\pano.cmd`),
  `%USERPROFILE%\.claude\CLAUDE.md` içindeki yönetilen blok ve kurulum dizini. Senkron yalnız sunucunun
  bildirdiği kökler içinde, `Webkonsol\sunucu` altında yazar.
- Sunucu adresi formu yalnız uygulamanın kendi yerel sayfasından kabul edilir; sunucudaki ya da sohbetteki bir
  bağlantı adresi değiştiremez.

## Kaldırma

1. Tepsi menüsünden **Çık**.
2. **Ayarlar → Uygulamalar → Winkonsol → Kaldır** (ya da `%LOCALAPPDATA%\Winkonsol\kaldir.exe`). Kısayollar ve
   kaldırma kaydı silinir.
3. Eşleşme ve senkron verileri bilerek bırakılır; isterseniz silin: `%APPDATA%\io.github.kaanhka.winkonsol\`
   ve `%USERPROFILE%\Webkonsol\`.
4. `%USERPROFILE%\.claude\CLAUDE.md` içindeki `webkonsol:baslangic` … `webkonsol:bitis` bloğunu silin.
5. Webkonsol ayarlarından cihazı silin.

## Geliştirme

Rust kodu Linux'ta da derlenip sınanabilir (WebKitGTK geliştirme paketleri gerekir):

```bash
cargo build
cargo test
cargo clippy --all-targets
cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets   # Windows'a özel kod
```

Kod yapısı: `src/main.rs` (pencere, tepsi, eşleşme, senkron döngüsü), `src/ajan.rs` (iş kuyruğu, `claude`
süreçleri), `src/senk.rs` (senkron planı), `src/yol.rs` (PATH ve `claude` bulma), `src/ayar.rs` (adres,
belirteç, dizinler), `src/claudemd.rs`, `src/pano.rs`, `src/api.rs`. Ürün adı ve identifier
`tauri.conf.json`'dan okunur; kurulum betiği `windows/kurulum.nsi`.

## Lisans

[MIT](LICENSE)

---

## English summary

**Winkonsol** is the Windows companion app for [Webkonsol](https://github.com/KaanHka/webkonsol), a self-hosted
web interface customized for Claude Code. It pairs your PC with a Webkonsol server as a "device": chats routed to
the device run the locally installed `claude` CLI on your PC and stream output back to the server. Sibling
projects: [Webkonsol](https://github.com/KaanHka/webkonsol) (server + web UI) and
[Mackonsol](https://github.com/KaanHka/mackonsol) (macOS).

- **Pairing:** the app requests an 8-character code; a Webkonsol administrator approves it; the app receives a
  device token once (the server keeps only its SHA-256 hash). Outbound connections only.
- **Job queue:** long polling; the app starts/stops local `claude` processes (no console window), forwards input
  and streams output. `claude.exe` is preferred; npm's `claude.cmd` is run as `node cli.js` so multi-line
  arguments survive.
- **File sync:** the server decides which roots to share (`kokler` / `gizli` fields of `senk/liste`; older
  servers: only `.claude/CLAUDE.md`). Mirror at `%USERPROFILE%\Webkonsol\sunucu`, two-way every 30 s; on conflict
  the server wins and the local copy is kept as `<name>.cakisma-<device>`.
- **`pano` bridge:** `%USERPROFILE%\Webkonsol\bin\pano.cmd` talks to the server's board.
- **Windows:** closing the window sends it to the notification area; tray menu has Open / Quit; the installer can
  add a "start with Windows" shortcut (`--gizli`, starts hidden in the tray).
- **Install:** per-user NSIS installer, no admin rights (`%LOCALAPPDATA%\Winkonsol`). Build it from Linux with
  `./windows-derle.sh` (cargo-xwin + NSIS) or on Windows with `windows-derle.ps1`. Unsigned: on SmartScreen choose
  "More info → Run anyway".
- **Server address:** asked on first launch, or embedded at build time with `WEBKONSOL_SUNUCU`.
- **Security:** a paired server can run `claude` on your PC with your user privileges — pair only with a server
  you control.
- **Requirements:** Windows 10/11 x64, WebView2, Claude Code CLI installed and signed in, Git for Windows.

Not an official Anthropic product; not affiliated with Anthropic. MIT licensed.
