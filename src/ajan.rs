//! Ajan döngüsü: sunucunun uzun yoklamasından gelen işleri uygular (yerel `claude` süreçleri).
use crate::api::{Hata, Istemci};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TOPLU_SURE: Duration = Duration::from_millis(150);
const TOPLU_SATIR: usize = 200;

struct Surec {
    stdin: Option<ChildStdin>,
    pid: u32,
}

type Surecler = Arc<Mutex<HashMap<String, Surec>>>;

pub struct Ajan {
    adres: String,
    belirtec: String,
    surecler: Surecler,
    path: OsString,
    ev: PathBuf,
    senk: Sender<()>,
}

impl Ajan {
    pub fn new(adres: &str, belirtec: &str, path: OsString, senk: Sender<()>) -> Self {
        Ajan {
            adres: adres.to_string(),
            belirtec: belirtec.to_string(),
            surecler: Arc::new(Mutex::new(HashMap::new())),
            path,
            ev: crate::ayar::ev(),
            senk,
        }
    }

    /// Belirteç iptal edilene kadar döner (Hata::Yetkisiz ile çıkar).
    pub fn calistir(&self) -> Hata {
        let api = Istemci::new(&self.adres, Some(&self.belirtec), Duration::from_secs(45));
        let mut geri = Duration::from_secs(1);
        loop {
            let calisanlar: Vec<String> = self.surecler.lock().unwrap().keys().cloned().collect();
            let govde = json!({
                "ev": self.ev.to_string_lossy(),
                "surum": crate::ayar::SURUM,
                "isletim": crate::ayar::isletim(),
                "makine": crate::ayar::makine_adi(),
                "calisanlar": calisanlar,
            });
            match api.post("/cihaz/api/bekle", &govde) {
                Ok(y) => {
                    geri = Duration::from_secs(1);
                    for is_ in y.get("isler").and_then(Value::as_array).cloned().unwrap_or_default() {
                        self.isle(&is_);
                    }
                }
                Err(Hata::Yetkisiz) => {
                    self.hepsini_durdur();
                    return Hata::Yetkisiz;
                }
                Err(Hata::Sunucu(429, _)) => {
                    // IP engellendi: uzun bekle
                    eprintln!("ajan: sunucu bu IP'yi engelledi; 5 dk sonra yeniden");
                    std::thread::sleep(Duration::from_secs(300));
                }
                Err(h) => {
                    eprintln!("ajan: {h}; {} sn sonra yeniden", geri.as_secs());
                    std::thread::sleep(geri);
                    geri = (geri * 2).min(Duration::from_secs(30));
                }
            }
        }
    }

    fn isle(&self, is_: &Value) {
        let tur = is_.get("tur").and_then(Value::as_str).unwrap_or("");
        let rid = is_.get("rid").and_then(Value::as_str).unwrap_or("").to_string();
        match tur {
            "baslat" => self.baslat(&rid, is_),
            "girdi" => {
                let mut s = self.surecler.lock().unwrap();
                if let Some(stdin) = s.get_mut(&rid).and_then(|x| x.stdin.as_mut()) {
                    let mut metin = String::new();
                    for satir in is_.get("satirlar").and_then(Value::as_array).cloned().unwrap_or_default() {
                        metin.push_str(satir.as_str().unwrap_or(""));
                        metin.push('\n');
                    }
                    let _ = stdin.write_all(metin.as_bytes()).and_then(|_| stdin.flush());
                }
            }
            "girdi_kapat" => {
                if let Some(x) = self.surecler.lock().unwrap().get_mut(&rid) {
                    x.stdin = None; // boru kapanır, Claude elindekini bitirip çıkar
                }
            }
            "sonlandir" => sonlandir(&self.surecler, &rid),
            "senk" => {
                let _ = self.senk.send(());
            }
            _ => {}
        }
    }

    fn baslat(&self, rid: &str, is_: &Value) {
        if rid.is_empty() || self.surecler.lock().unwrap().contains_key(rid) {
            return;
        }
        let arg: Vec<String> = is_
            .get("arg")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let dizin = crate::yol::dizin_genislet(is_.get("dizin").and_then(Value::as_str).unwrap_or("~"), &self.ev);
        let ortam: Vec<(String, String)> = is_
            .get("ortam")
            .and_then(Value::as_object)
            .map(|o| o.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string()))).collect())
            .unwrap_or_default();
        let (tx, rx) = mpsc::channel::<Olay>();
        let api = Istemci::new(&self.adres, Some(&self.belirtec), Duration::from_secs(30));
        // açılışta kabuk PATH'i alınamadıysa ya da Claude Code sonradan kurulduysa: kabuğa yeniden sor
        let mut path = self.path.clone();
        let mut bulunan = crate::yol::claude_bul(&path, &self.ev);
        if bulunan.is_none() {
            path = crate::yol::yeni_path(&crate::ayar::bin_dizini(), crate::yol::kabuk_path().as_deref(),
                                         Some(self.path.clone()), &self.ev);
            bulunan = crate::yol::claude_bul(&path, &self.ev).or_else(|| crate::yol::kabuktaki_claude(&self.ev));
        }
        let Some(claude) = bulunan else {
            let _ = tx.send(Olay::Hata(if cfg!(windows) {
                "Bu cihazda `claude` bulunamadı. PowerShell'de `where.exe claude` yazıp bak: çıktı yoksa Claude Code \
                 kurulu değil (`irm https://claude.ai/install.ps1 | iex`); varsa o yolu bildir."
                    .into()
            } else {
                format!(
                    "Bu cihazda `claude` bulunamadı. Terminal'de `which claude` yazıp bak: çıktı yoksa Claude Code \
                     kurulu değil; varsa o yolu bildir ({} PATH'i giriş kabuğundan okuyor).",
                    crate::ayar::UYGULAMA_ADI
                )
            }));
            drop(tx);
            let (rid, surecler) = (rid.to_string(), self.surecler.clone());
            std::thread::spawn(move || toplayici(api, rid, rx, None, surecler));
            return;
        };
        match baslat_surec(&claude, arg.get(1..).unwrap_or(&[]), &dizin, &ortam, &path) {
            Ok(mut cocuk) => {
                let pid = cocuk.id();
                let stdin = cocuk.stdin.take();
                if let Some(o) = cocuk.stdout.take() {
                    okuyucu(o, tx.clone(), true);
                }
                if let Some(o) = cocuk.stderr.take() {
                    okuyucu(o, tx.clone(), false);
                }
                drop(tx);
                self.surecler.lock().unwrap().insert(rid.to_string(), Surec { stdin, pid });
                let (rid, surecler) = (rid.to_string(), self.surecler.clone());
                std::thread::spawn(move || toplayici(api, rid, rx, Some(cocuk), surecler));
            }
            Err(h) => {
                let _ = tx.send(Olay::Hata(format!("claude başlatılamadı: {h}")));
                drop(tx);
                let (rid, surecler) = (rid.to_string(), self.surecler.clone());
                std::thread::spawn(move || toplayici(api, rid, rx, None, surecler));
            }
        }
    }

    fn hepsini_durdur(&self) {
        let ridler: Vec<String> = self.surecler.lock().unwrap().keys().cloned().collect();
        for rid in ridler {
            sonlandir(&self.surecler, &rid);
        }
    }
}

fn baslat_surec(
    claude: &Path,
    arg: &[String],
    dizin: &Path,
    ortam: &[(String, String)],
    path: &OsString,
) -> std::io::Result<Child> {
    let (program, on) = crate::yol::claude_komutu(claude, path);
    let betik = crate::yol::toplu_betik_mi(&program);
    let mut k = Command::new(&program);
    k.args(on)
        .args(arg.iter().map(|a| if betik { crate::yol::toplu_betik_argumani(a) } else { a.clone() }))
        .current_dir(dizin)
        .env("PATH", path)
        .envs(ortam.iter().map(|(a, b)| (a, b)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        k.process_group(0); // durdururken bütün alt süreçler gitsin
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        k.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    k.spawn()
}

/// Süreci (alt süreçleriyle) durdurur.
fn sonlandir(surecler: &Surecler, rid: &str) {
    let Some(pid) = surecler.lock().unwrap().get(rid).map(|s| s.pid) else { return };
    #[cfg(unix)]
    {
        unsafe {
            libc::kill(-(pid as i32), libc::SIGTERM);
        }
        let (s, rid) = (surecler.clone(), rid.to_string());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            if s.lock().unwrap().get(&rid).map(|x| x.pid) == Some(pid) {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
        });
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(0x0800_0000)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

enum Olay {
    Cikti(String),
    Hata(String),
}

fn okuyucu<R: std::io::Read + Send + 'static>(akis: R, tx: Sender<Olay>, stdout: bool) {
    std::thread::spawn(move || {
        let mut r = BufReader::new(akis);
        let mut tampon = Vec::new();
        loop {
            tampon.clear();
            match r.read_until(b'\n', &mut tampon) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let satir = String::from_utf8_lossy(&tampon).trim_end_matches(['\n', '\r']).to_string();
                    let olay = if stdout { Olay::Cikti(satir) } else { Olay::Hata(satir) };
                    if tx.send(olay).is_err() {
                        break;
                    }
                }
            }
        }
    });
}

/// Bekleyen satırlar; gönderilemezse birikir, sırası bozulmadan yeniden denenir.
#[derive(Default)]
pub struct Toplu {
    pub stdout: Vec<String>,
    pub stderr: Vec<String>,
    ilk: Option<Instant>,
}

impl Toplu {
    pub fn ekle(&mut self, satir: String, stdout: bool) {
        if stdout {
            self.stdout.push(satir);
        } else if self.stderr.len() < 200 {
            self.stderr.push(satir);
        }
        self.ilk.get_or_insert_with(Instant::now);
    }
    pub fn bos(&self) -> bool {
        self.stdout.is_empty() && self.stderr.is_empty()
    }
    /// 150 ms geçti ya da 200 satır birikti
    pub fn gonderilmeli(&self, simdi: Instant) -> bool {
        !self.bos()
            && (self.stdout.len() + self.stderr.len() >= TOPLU_SATIR
                || self.ilk.is_some_and(|i| simdi.duration_since(i) >= TOPLU_SURE))
    }
    pub fn temizle(&mut self) {
        self.stdout.clear();
        self.stderr.clear();
        self.ilk = None;
    }
}

/// Çıktıyı toplayıp gönderir; süreç bitince son toplu gönderimle `bitti` bildirir.
fn toplayici(api: Istemci, rid: String, rx: Receiver<Olay>, mut cocuk: Option<Child>, surecler: Surecler) {
    let mut toplu = Toplu::default();
    let mut geri = Duration::from_millis(500);
    let mut sonraki_deneme = Instant::now();
    let mut istenmiyor = false; // sunucu bu süreci tanımıyor: çıktıyı at
    let mut akis_bitti = false;
    while !akis_bitti {
        match rx.recv_timeout(TOPLU_SURE) {
            Ok(Olay::Cikti(s)) => toplu.ekle(s, true),
            Ok(Olay::Hata(s)) => toplu.ekle(s, false),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => akis_bitti = true,
        }
        if istenmiyor {
            toplu.temizle();
            continue;
        }
        let simdi = Instant::now();
        if !akis_bitti && toplu.gonderilmeli(simdi) && simdi >= sonraki_deneme {
            match gonder(&api, &rid, &toplu, false, None) {
                Ok(devam) => {
                    toplu.temizle();
                    geri = Duration::from_millis(500);
                    if !devam {
                        istenmiyor = true;
                        sonlandir(&surecler, &rid);
                    }
                }
                Err(Hata::Yetkisiz) => {
                    istenmiyor = true;
                    sonlandir(&surecler, &rid);
                }
                Err(_) => {
                    sonraki_deneme = simdi + geri;
                    geri = (geri * 2).min(Duration::from_secs(15));
                }
            }
        }
    }
    let kod = cocuk.as_mut().map(|c| c.wait().ok().and_then(|d| cikis_kodu(&d)).unwrap_or(1)).unwrap_or(127);
    surecler.lock().unwrap().remove(&rid);
    if istenmiyor {
        return;
    }
    // son gönderim: ağ dönene kadar dene (en çok ~1 saat)
    let bitis = Instant::now() + Duration::from_secs(3600);
    loop {
        match gonder(&api, &rid, &toplu, true, Some(kod)) {
            Ok(_) | Err(Hata::Yetkisiz) => return,
            Err(Hata::Sunucu(_, _)) if Instant::now() > bitis => return,
            Err(_) if Instant::now() > bitis => return,
            Err(_) => {
                std::thread::sleep(geri);
                geri = (geri * 2).min(Duration::from_secs(15));
            }
        }
    }
}

fn gonder(api: &Istemci, rid: &str, toplu: &Toplu, bitti: bool, kod: Option<i32>) -> Result<bool, Hata> {
    let y = api.post(
        "/cihaz/api/cikti",
        &json!({ "rid": rid, "stdout": toplu.stdout, "stderr": toplu.stderr, "bitti": bitti, "kod": kod }),
    )?;
    Ok(y.get("devam").and_then(Value::as_bool).unwrap_or(true))
}

fn cikis_kodu(d: &std::process::ExitStatus) -> Option<i32> {
    if let Some(k) = d.code() {
        return Some(k);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(s) = d.signal() {
            return Some(128 + s);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toplu_kurallari() {
        let mut t = Toplu::default();
        let bas = Instant::now();
        assert!(!t.gonderilmeli(bas));
        t.ekle("a".into(), true);
        assert!(!t.gonderilmeli(Instant::now()));
        assert!(t.gonderilmeli(Instant::now() + TOPLU_SURE));
        t.temizle();
        for i in 0..TOPLU_SATIR {
            t.ekle(i.to_string(), true);
        }
        assert!(t.gonderilmeli(Instant::now()));
        t.temizle();
        for i in 0..500 {
            t.ekle(i.to_string(), false);
        }
        assert_eq!(t.stderr.len(), 200);
    }

    #[cfg(unix)]
    #[test]
    fn surec_cikti_ve_girdi() {
        // gerçek süreç: girdiyi satır satır geri yazan kabuk
        let (tx, rx) = mpsc::channel();
        let mut c = baslat_surec(
            Path::new("/bin/sh"),
            &["-c".into(), "while read x; do echo \"o:$x\"; done; echo son >&2; exit 3".into()],
            &std::env::temp_dir(),
            &[("A".into(), "1".into())],
            &std::env::var_os("PATH").unwrap(),
        )
        .unwrap();
        okuyucu(c.stdout.take().unwrap(), tx.clone(), true);
        okuyucu(c.stderr.take().unwrap(), tx.clone(), false);
        drop(tx);
        let mut stdin = c.stdin.take().unwrap();
        stdin.write_all(b"bir\niki\n").unwrap();
        drop(stdin);
        let mut cikti = Vec::new();
        let mut hata = Vec::new();
        for o in rx {
            match o {
                Olay::Cikti(s) => cikti.push(s),
                Olay::Hata(s) => hata.push(s),
            }
        }
        assert_eq!(cikti, ["o:bir", "o:iki"]);
        assert_eq!(hata, ["son"]);
        assert_eq!(cikis_kodu(&c.wait().unwrap()), Some(3));
    }

    #[cfg(unix)]
    #[test]
    fn grup_sonlandirma() {
        let surecler: Surecler = Arc::new(Mutex::new(HashMap::new()));
        let mut c = baslat_surec(
            Path::new("/bin/sh"),
            &["-c".into(), "sleep 30 & sleep 30; wait".into()],
            &std::env::temp_dir(),
            &[],
            &std::env::var_os("PATH").unwrap(),
        )
        .unwrap();
        surecler.lock().unwrap().insert("r".into(), Surec { stdin: None, pid: c.id() });
        let bas = Instant::now();
        sonlandir(&surecler, "r");
        let d = c.wait().unwrap();
        assert!(bas.elapsed() < Duration::from_secs(4));
        assert_eq!(cikis_kodu(&d), Some(128 + libc::SIGTERM));
    }
}
