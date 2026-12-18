//! Webkonsol'un masaüstü yardımcı uygulaması (macOS: Mackonsol, Windows: Winkonsol):
//! Webkonsol arayüzü + bu cihazdaki Claude Code'u sunucuya bağlayan ajan.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ajan;
mod api;
mod ayar;
mod claudemd;
mod pano;
mod senk;
mod yol;

use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const PENCERE: &str = "ana";

/// Ana pencere hâlâ yerel bekleme sayfasında mı (sunucu sayfasına geçince false). Adres formu yalnız
/// yerel sayfadan kabul edilir: sunucudaki ya da sohbetteki bir bağlantı adresi değiştiremez.
static YEREL_SAYFADA: AtomicBool = AtomicBool::new(true);

fn main() {
    let arg: Vec<String> = std::env::args().collect();
    if arg.get(1).map(String::as_str) == Some("pano") {
        std::process::exit(pano::calistir(arg[2..].to_vec()));
    }
    if arg.get(1).map(String::as_str) == Some("ajan") {
        std::process::exit(basliksiz()); // pencere yok: ajan + senkron (eşleşmiş cihazda)
    }
    if arg.get(1).map(String::as_str) == Some("sunucu") {
        std::process::exit(sunucu_komutu(arg.get(2).map(String::as_str)));
    }

    // Windows'ta başlangıç kısayolu `--gizli` ile açar: pencere tepside bekler, ajan çalışır
    let gizli = arg.iter().any(|a| a == "--gizli");
    let kurucu = tauri::Builder::default();
    #[cfg(not(windows))]
    let kurucu = kurucu.menu(tauri::menu::Menu::default);
    kurucu
        .setup(move |app| {
            pencere_kur(
                app.handle(),
                WebviewWindowBuilder::new(app, PENCERE, WebviewUrl::App("index.html".into()))
                    .title(ayar::UYGULAMA_ADI)
                    .inner_size(1280.0, 840.0)
                    .min_inner_size(420.0, 560.0)
                    .visible(!(gizli && cfg!(windows))),
            )
            .on_navigation({
                let app = app.handle().clone();
                move |url| gezinme(&app, url)
            })
            .build()?;
            #[cfg(windows)]
            tepsi_kur(app)?;
            let handle = app.handle().clone();
            std::thread::spawn(move || arka_plan(handle));
            Ok(())
        })
        .on_window_event(|pencere, olay| {
            if let WindowEvent::CloseRequested { api, .. } = olay {
                if pencere.label() != PENCERE {
                    return; // önizleme pencereleri gerçekten kapanır
                }
                // kapatınca ajan sürsün: macOS'ta gizle (Dock'tan geri gelir), Windows'ta tepsiye, diğerlerinde küçült
                api.prevent_close();
                #[cfg(any(target_os = "macos", windows))]
                let _ = pencere.hide();
                #[cfg(not(any(target_os = "macos", windows)))]
                let _ = pencere.minimize();
            }
        })
        .build(tauri::generate_context!())
        .expect("uygulama başlatılamadı")
        .run(|_app, _olay| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _olay {
                pencereyi_goster(_app);
            }
        });
}

/// Önizleme ve indirme: webview varsayılanda `target=_blank` pencereleri ve indirmeleri sessizce iptal eder.
/// Webkonsol'un kendi adresi uygulama içinde yeni pencerede (aynı oturum çerezi) açılır, başka adresler
/// sistem tarayıcısında; indirmeler İndirilenler'e iner ve dosya Finder/Gezgin'de gösterilir.
fn pencere_kur<'a, M: Manager<tauri::Wry>>(
    app: &AppHandle,
    kurucu: WebviewWindowBuilder<'a, tauri::Wry, M>,
) -> WebviewWindowBuilder<'a, tauri::Wry, M> {
    let app = app.clone();
    let inenler: Arc<std::sync::Mutex<HashMap<String, PathBuf>>> = Arc::default();
    kurucu
        .on_new_window(move |url, _| {
            yeni_pencere(&app, url);
            tauri::webview::NewWindowResponse::Deny
        })
        .on_download(move |_, olay| {
            match olay {
                tauri::webview::DownloadEvent::Requested { url, destination } => {
                    inenler.lock().unwrap().insert(url.to_string(), destination.clone());
                }
                tauri::webview::DownloadEvent::Finished { url, path, success } => {
                    let yer = inenler.lock().unwrap().remove(url.as_str());
                    if let (true, Some(yol)) = (success, path.or(yer)) {
                        dosyayi_goster(&yol);
                    }
                }
                _ => {}
            }
            true
        })
}

/// Sunucu adresiyle aynı köken ve alt yoldaki adres uygulama içinde açılır.
fn ic_adres_mi(url: &tauri::Url, sunucu: &str) -> bool {
    let Ok(kok) = tauri::Url::parse(sunucu) else { return false };
    url.origin() == kok.origin() && url.path().starts_with(&format!("{}/", kok.path().trim_end_matches('/')))
}

fn yeni_pencere(app: &AppHandle, url: tauri::Url) {
    if !ic_adres_mi(&url, &ayar::sunucu()) {
        if matches!(url.scheme(), "http" | "https" | "mailto") {
            sistemde_ac(url.as_str());
        }
        return;
    }
    // pencere ana iş parçacığında kurulursa Windows'ta kilitlenebilir: ayrı iş parçacığında
    let app = app.clone();
    std::thread::spawn(move || {
        static SAYAC: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let no = SAYAC.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let ad = url.path_segments().and_then(|mut p| p.next_back()).map(|a| {
            let a = percent_decode(a);
            // ek adları "<16 hex>-<asıl ad>": baştaki kimliği göstermeyelim
            match a.split_once('-') {
                Some((k, kalan)) if k.len() == 16 && k.chars().all(|c| c.is_ascii_hexdigit()) => kalan.to_string(),
                _ => a,
            }
        });
        let kurucu = WebviewWindowBuilder::new(&app, format!("onizleme-{no}"), WebviewUrl::External(url))
            .title(ad.unwrap_or_else(|| ayar::UYGULAMA_ADI.into()))
            .inner_size(980.0, 760.0);
        if let Err(h) = pencere_kur(&app, kurucu).build() {
            eprintln!("önizleme penceresi açılamadı: {h}");
        }
    });
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut cikti = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                cikti.push(v);
                i += 3;
                continue;
            }
        }
        cikti.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&cikti).into_owned()
}

fn sistemde_ac(adres: &str) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(adres).spawn();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", adres])
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = std::process::Command::new("xdg-open").arg(adres).spawn();
}

/// İnen dosyayı Finder / Gezgin'de seçili gösterir.
fn dosyayi_goster(yol: &std::path::Path) {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(yol).spawn();
    #[cfg(windows)]
    {
        let mut a = std::ffi::OsString::from("/select,");
        a.push(yol);
        let _ = std::process::Command::new("explorer").arg(a).spawn();
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    if let Some(d) = yol.parent() {
        let _ = std::process::Command::new("xdg-open").arg(d).spawn();
    }
}

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
fn pencereyi_goster(app: &AppHandle) {
    if let Some(p) = app.get_webview_window(PENCERE) {
        let _ = p.show();
        let _ = p.unminimize();
        let _ = p.set_focus();
    }
}

/// Windows bildirim alanı simgesi: tıklayınca pencere, menüde Aç / Çık.
#[cfg(windows)]
fn tepsi_kur(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    let ac = MenuItem::with_id(app, "ac", format!("{} penceresini aç", ayar::UYGULAMA_ADI), true, None::<&str>)?;
    let cik = MenuItem::with_id(app, "cik", "Çık (bu bilgisayardaki sohbetler durur)", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&ac, &cik])?;
    let mut t = TrayIconBuilder::with_id("tepsi")
        .tooltip(ayar::UYGULAMA_ADI)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, olay| match olay.id().as_ref() {
            "ac" => pencereyi_goster(app),
            "cik" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tepsi, olay| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = olay {
                pencereyi_goster(tepsi.app_handle());
            }
        });
    if let Some(simge) = app.default_window_icon() {
        t = t.icon(simge.clone());
    }
    t.build(app)?;
    Ok(())
}

/// Uygulamanın kendi (gömülü) sayfası mı: macOS/Linux `tauri://localhost`, Windows `http(s)://tauri.localhost`.
fn yerel_url_mi(url: &tauri::Url) -> bool {
    matches!(
        (url.scheme(), url.host_str()),
        ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
    )
}

/// Ana penceredeki gezinmeler. Yerel sayfadaki adres formu `kaydet?sunucu=...` adresine gider: burada
/// yakalanır, adres kaydedilir ve uygulama yeniden başlar.
fn gezinme(app: &AppHandle, url: &tauri::Url) -> bool {
    if !yerel_url_mi(url) {
        YEREL_SAYFADA.store(false, Ordering::SeqCst);
        return true;
    }
    if url.path() != "/kaydet" {
        return true;
    }
    if !YEREL_SAYFADA.load(Ordering::SeqCst) {
        return false;
    }
    let girdi = url.query_pairs().find(|(a, _)| a == "sunucu").map(|(_, d)| d.into_owned()).unwrap_or_default();
    match ayar::sunucu_kaydet(Some(&girdi)) {
        Ok(()) => app.restart(),
        Err(h) => form_hatasi(app, &format!("Adres kaydedilemedi: {h}")),
    }
    false
}

/// `<uygulama> sunucu` (adresi yazar), `sunucu <adres>` (kaydeder), `sunucu --sil` (kayıtlı adresi siler).
fn sunucu_komutu(arg: Option<&str>) -> i32 {
    let sonuc = match arg {
        None => {
            let a = ayar::sunucu();
            println!("{}", if a.is_empty() { "(ayarlanmamış)" } else { &a });
            return 0;
        }
        Some("--sil") => ayar::sunucu_kaydet(None),
        Some(a) => ayar::sunucu_kaydet(Some(a)),
    };
    match sonuc {
        Ok(()) => {
            println!("Kaydedildi. Uygulamayı yeniden başlatın.");
            0
        }
        Err(h) => {
            eprintln!("sunucu: {h}");
            1
        }
    }
}

/// Penceresiz çalışma: mevcut eşleşmeyle ajan ve senkron. Belirteç iptal edilince 3 ile çıkar.
fn basliksiz() -> i32 {
    let adres = ayar::sunucu();
    if adres.is_empty() {
        eprintln!("ajan: sunucu adresi ayarlanmamış (`sunucu <adres>` alt komutu ya da WEBKONSOL_SUNUCU).");
        return 2;
    }
    let Some(e) = ayar::eslesme_oku() else {
        eprintln!("ajan: eşleşme yok (önce uygulamayı açıp eşleştir).");
        return 2;
    };
    let path = yol::yeni_path(&ayar::bin_dizini(), yol::kabuk_path().as_deref(), std::env::var_os("PATH"), &ayar::ev());
    let _ = pano::betik_yaz();
    let _ = claudemd::uygula();
    let gecerli = Arc::new(RwLock::new(Some(e.clone())));
    let (senk_tx, senk_rx) = mpsc::channel::<()>();
    {
        let adres = adres.clone();
        std::thread::spawn(move || senk_dongusu(&adres, gecerli, senk_rx));
    }
    let _ = senk_tx.send(());
    ajan::Ajan::new(&adres, &e.belirtec, path, senk_tx).calistir();
    ayar::eslesme_sil(); // belirteç iptal edildi
    3
}

/// Yerel bekleme sayfasında bir işlev çağırır (sayfa `ui/index.html`).
fn sayfada(app: &AppHandle, islev: &str, deger: &str) {
    if !YEREL_SAYFADA.load(Ordering::SeqCst) {
        return;
    }
    if let Some(p) = app.get_webview_window(PENCERE) {
        let js = format!(
            "(function(){{if(window.{islev})window.{islev}({});}})()",
            serde_json::to_string(deger).unwrap_or_default()
        );
        let _ = p.eval(&js);
    }
}

/// Yerel bekleme sayfasındaki durum yazısı.
fn durum(app: &AppHandle, metin: &str) {
    sayfada(app, "durumYaz", metin);
}

/// Sunucu adresi formunu (mevcut adresle) gösterir.
fn formu_goster(app: &AppHandle, mevcut: &str) {
    sayfada(app, "formuGoster", mevcut);
}

fn form_hatasi(app: &AppHandle, metin: &str) {
    sayfada(app, "formHatasi", metin);
}

fn git(app: &AppHandle, adres: &str) {
    if let (Some(p), Ok(url)) = (app.get_webview_window(PENCERE), tauri::Url::parse(adres)) {
        YEREL_SAYFADA.store(false, Ordering::SeqCst);
        let _ = p.navigate(url);
    }
}

fn arka_plan(app: AppHandle) {
    let adres = ayar::sunucu();
    if adres.is_empty() {
        // ilk açılış: adres sorulur; kaydedilince uygulama yeniden başlar (bkz. gezinme)
        loop {
            durum(&app, "Bağlanılacak Webkonsol sunucusunun adresini girin.");
            formu_goster(&app, "");
            std::thread::sleep(Duration::from_secs(2));
        }
    }
    // çocuk süreçlerin PATH'i (macOS'ta Finder'dan açılınca kısa olur)
    let path = yol::yeni_path(
        &ayar::bin_dizini(),
        yol::kabuk_path().as_deref(),
        std::env::var_os("PATH"),
        &ayar::ev(),
    );
    if let Err(h) = pano::betik_yaz() {
        eprintln!("pano betiği yazılamadı: {h}");
    }
    if let Err(h) = claudemd::uygula() {
        eprintln!("CLAUDE.md güncellenemedi: {h}");
    }

    let gecerli: Arc<RwLock<Option<ayar::Eslesme>>> = Arc::new(RwLock::new(None));
    let (senk_tx, senk_rx) = mpsc::channel::<()>();
    {
        let (adres, gecerli) = (adres.clone(), gecerli.clone());
        std::thread::spawn(move || senk_dongusu(&adres, gecerli, senk_rx));
    }

    loop {
        let e = match ayar::eslesme_oku() {
            Some(e) => e,
            None => match esles(&app, &adres) {
                Some(e) => e,
                None => continue,
            },
        };
        *gecerli.write().unwrap() = Some(e.clone());
        let _ = senk_tx.send(());
        git(&app, &format!("{adres}/sohbet?cihaz={}", e.cihaz));
        let ajan = ajan::Ajan::new(&adres, &e.belirtec, path.clone(), senk_tx.clone());
        ajan.calistir(); // yalnız belirteç iptal edilince döner
        *gecerli.write().unwrap() = None;
        ayar::eslesme_sil();
    }
}

/// Eşleşme isteği açar, onay sayfasını gösterir, onaylanınca belirteci kaydeder.
fn esles(app: &AppHandle, adres: &str) -> Option<ayar::Eslesme> {
    let api = api::Istemci::new(adres, None, Duration::from_secs(20));
    let istek = match api.post("/cihaz/api/istek", &json!({ "ad": ayar::makine_adi(), "isletim": ayar::isletim() })) {
        Ok(y) => y,
        Err(api::Hata::Sunucu(429, _)) => {
            durum(app, "Sunucu bu ağı geçici olarak engelledi; 5 dk sonra yeniden denenecek.");
            std::thread::sleep(Duration::from_secs(300));
            return None;
        }
        Err(h) => {
            durum(app, &format!("{adres} adresine ulaşılamadı ({h}); yeniden deneniyor…"));
            formu_goster(app, adres); // adres yanlış girildiyse düzeltilebilsin
            std::thread::sleep(Duration::from_secs(5));
            return None;
        }
    };
    let gizli = istek.get("istek").and_then(Value::as_str)?.to_string();
    let kod = istek.get("kod").and_then(Value::as_str)?.to_string();
    let sure = istek.get("sure").and_then(Value::as_u64).unwrap_or(600);
    git(app, &format!("{adres}/cihaz/onay?kod={kod}"));
    let bitis = Instant::now() + Duration::from_secs(sure + 5);
    while Instant::now() < bitis {
        std::thread::sleep(Duration::from_secs(2));
        let Ok(d) = api.post("/cihaz/api/istek-durum", &json!({ "istek": gizli })) else { continue };
        match d.get("durum").and_then(Value::as_str) {
            Some("onaylandi") => {
                let e = ayar::Eslesme {
                    cihaz: d.get("cihaz").and_then(Value::as_str)?.to_string(),
                    belirtec: d.get("belirtec").and_then(Value::as_str)?.to_string(),
                };
                if let Err(h) = ayar::eslesme_yaz(&e) {
                    eprintln!("eşleşme kaydedilemedi: {h}");
                }
                return Some(e);
            }
            Some("yok") => return None,
            _ => {}
        }
    }
    None
}

/// Açılışta, `senk` işinde ve 30 sn'de bir.
fn senk_dongusu(adres: &str, gecerli: Arc<RwLock<Option<ayar::Eslesme>>>, rx: Receiver<()>) {
    let ayna = ayar::ayna_koku();
    loop {
        match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while rx.try_recv().is_ok() {} // biriken tetikleri tek tura indir
        let Some(e) = gecerli.read().unwrap().clone() else { continue };
        let api = api::Istemci::new(adres, Some(&e.belirtec), Duration::from_secs(60));
        match senk::calistir(&api, &e.cihaz, &ayna) {
            Ok(oz) if oz.indirilen + oz.yuklenen + oz.cakisma + oz.silinen + oz.hata > 0 => {
                eprintln!("senk: {oz:?}");
            }
            Ok(_) => {}
            Err(h) => eprintln!("senk: {h}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ic_adres_ayrimi() {
        let k = "https://ornek.test/gizli-kok";
        let u = |a: &str| tauri::Url::parse(a).unwrap();
        assert!(ic_adres_mi(&u("https://ornek.test/gizli-kok/sohbet/api/s/x/gorsel/a.pdf?goster=1"), k));
        assert!(!ic_adres_mi(&u("https://ornek.test/gizli-kokbaska/x"), k));
        assert!(!ic_adres_mi(&u("https://ornek.test/baska"), k));
        assert!(!ic_adres_mi(&u("http://ornek.test/gizli-kok/x"), k));
        assert!(!ic_adres_mi(&u("https://kotu.test/gizli-kok/x"), k));
        assert!(!ic_adres_mi(&u("https://ornek.test/gizli-kok/x"), ""));
    }

    #[test]
    fn yerel_sayfa_ayrimi() {
        let u = |a: &str| tauri::Url::parse(a).unwrap();
        assert!(yerel_url_mi(&u("tauri://localhost/kaydet?sunucu=x")));
        assert!(yerel_url_mi(&u("http://tauri.localhost/index.html")));
        assert!(!yerel_url_mi(&u("http://localhost/kaydet")));
        assert!(!yerel_url_mi(&u("https://ornek.test/kaydet")));
    }

    #[test]
    fn yuzde_cozme() {
        assert_eq!(percent_decode("rapor%20son%C3%BC.pdf"), "rapor sonü.pdf");
        assert_eq!(percent_decode("a%2"), "a%2");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}
