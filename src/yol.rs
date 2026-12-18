//! Yol işleri: çalışma dizini, PATH ve yerel `claude`.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Sunucudan gelen dizin: "~" / "~/..." ev dizinine açılır; var olan mutlak dizin olduğu gibi; gerisi ev dizini.
pub fn dizin_genislet(dizin: &str, ev: &Path) -> PathBuf {
    let d = dizin.trim();
    let aday = if d.is_empty() || d == "~" {
        ev.to_path_buf()
    } else if let Some(kalan) = d.strip_prefix("~/").or_else(|| d.strip_prefix("~\\")) {
        ev.join(kalan)
    } else {
        PathBuf::from(d)
    };
    if aday.is_absolute() && aday.is_dir() {
        aday
    } else {
        ev.to_path_buf()
    }
}

/// Giriş kabuğunda tek komut çalıştırır, işaretler arasındaki çıktıyı döner (.zshrc'nin yazdıkları karışmaz).
/// Önce etkileşimli (-ilc: nvm/fnm gibi .zshrc ayarları), olmazsa yalnız giriş kabuğu (-lc). Ağır kabuk için 15 sn.
#[cfg(unix)]
fn kabukta(komut: &str) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let kabuk = std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/zsh".into());
    let betik = format!("printf '\\n__WK_BAS__'; {komut}; printf '__WK_SON__\\n'");
    for bayrak in ["-ilc", "-lc"] {
        let Ok(mut cocuk) = Command::new(&kabuk)
            .args([bayrak, &betik])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        let mut cikis = cocuk.stdout.take();
        let okuyucu = std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(o) = cikis.as_mut() {
                let _ = o.read_to_string(&mut s);
            }
            s
        });
        let bitis = Instant::now() + Duration::from_secs(15);
        let bitti = loop {
            match cocuk.try_wait() {
                Ok(Some(_)) => break true,
                Ok(None) if Instant::now() < bitis => std::thread::sleep(Duration::from_millis(50)),
                _ => {
                    let _ = cocuk.kill();
                    let _ = cocuk.wait();
                    break false;
                }
            }
        };
        let cikti = okuyucu.join().unwrap_or_default();
        if !bitti {
            continue;
        }
        if let Some(deger) = isaretler_arasi(&cikti) {
            return Some(deger);
        }
    }
    None
}

#[cfg_attr(not(unix), allow(dead_code))] // testte her platformda sınanır
fn isaretler_arasi(cikti: &str) -> Option<String> {
    let bas = cikti.rfind("__WK_BAS__")? + "__WK_BAS__".len();
    let son = cikti[bas..].find("__WK_SON__")? + bas;
    let deger = cikti[bas..son].trim().to_string();
    (!deger.is_empty()).then_some(deger)
}

/// macOS'ta Finder'dan açılan uygulamanın PATH'i kısadır: kullanıcının giriş kabuğundan al.
#[cfg(unix)]
pub fn kabuk_path() -> Option<String> {
    kabukta("printf %s \"$PATH\"")
}

/// Kabuğun bildiği `claude` (PATH ya da takma ad, ör. alias claude=~/.claude/local/claude).
#[cfg(unix)]
pub fn kabuktaki_claude(ev: &Path) -> Option<PathBuf> {
    let satir = kabukta("command -v claude")?;
    let yol = match satir.strip_prefix("alias claude=") {
        Some(a) => a.trim_matches(|c| c == '\'' || c == '"').split_whitespace().next()?.to_string(),
        None => satir.lines().last()?.trim().to_string(),
    };
    let yol = match yol.strip_prefix("~/") {
        Some(k) => ev.join(k),
        None => PathBuf::from(yol),
    };
    yol.is_file().then_some(yol)
}

#[cfg(not(unix))]
pub fn kabuktaki_claude(_ev: &Path) -> Option<PathBuf> {
    None
}

#[cfg(not(unix))]
pub fn kabuk_path() -> Option<String> {
    None
}

/// Çocuk süreçlerin PATH'i: ~/Webkonsol/bin + kabuk PATH'i + mevcut PATH + bilinen yerler (tekrarsız).
pub fn yeni_path(bin: &Path, kabuk: Option<&str>, mevcut: Option<OsString>, ev: &Path) -> OsString {
    let mut liste: Vec<PathBuf> = vec![bin.to_path_buf()];
    if let Some(k) = kabuk {
        liste.extend(std::env::split_paths(k));
    }
    if let Some(m) = mevcut {
        liste.extend(std::env::split_paths(&m));
    }
    liste.extend(bilinen_yerler(ev));
    let mut tekil: Vec<PathBuf> = Vec::new();
    for y in liste {
        if !y.as_os_str().is_empty() && !tekil.contains(&y) {
            tekil.push(y);
        }
    }
    std::env::join_paths(tekil).unwrap_or_default()
}

fn bilinen_yerler(ev: &Path) -> Vec<PathBuf> {
    let mut v = vec![ev.join(".local").join("bin"), ev.join(".claude").join("local")];
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            v.push(PathBuf::from(appdata).join("npm"));
        }
    } else {
        // npm/node sürüm yöneticileri: nvm'de en yeni sürüm önce
        let mut nvm: Vec<PathBuf> = std::fs::read_dir(ev.join(".nvm/versions/node"))
            .map(|d| d.flatten().map(|x| x.path().join("bin")).collect())
            .unwrap_or_default();
        nvm.sort_by_key(|a| std::cmp::Reverse(surum_anahtari(a)));
        v.extend(nvm);
        v.extend(
            [".volta/bin", ".bun/bin", ".npm-global/bin", ".npm/bin", ".asdf/shims", ".local/share/mise/shims",
             "Library/pnpm", ".local/share/pnpm", ".yarn/bin"]
                .map(|k| ev.join(k)),
        );
        v.extend(["/opt/homebrew/bin", "/opt/homebrew/opt/node/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    }
    v
}

/// "v20.11.1" → [20, 11, 1] (nvm dizinlerini sürüme göre sıralamak için).
fn surum_anahtari(yol: &Path) -> Vec<u64> {
    yol.parent()
        .and_then(Path::file_name)
        .and_then(|a| a.to_str())
        .map(|a| a.trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0)).collect())
        .unwrap_or_default()
}

/// Yerel `claude` ikilisi: önce PATH, sonra bilinen yerler.
pub fn claude_bul(path: &OsString, ev: &Path) -> Option<PathBuf> {
    let adlar: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let mut yerler: Vec<PathBuf> = std::env::split_paths(path).collect();
    yerler.extend(bilinen_yerler(ev));
    // Windows'ta yerel kurulumun claude.exe'si, PATH'te önde olsa da npm'in claude.cmd'sinden önce gelir
    for ad in adlar {
        for y in &yerler {
            let aday = y.join(ad);
            if aday.is_file() {
                return Some(aday);
            }
        }
    }
    None
}

/// Başlatılacak program ve önüne eklenecek argümanlar. npm'in `claude.cmd` sarmalayıcısı cmd.exe'den geçer:
/// satır sonu içeren argüman (sistem notu) taşınamaz. Paketin cli.js'i varsa doğrudan node ile çalıştırılır.
pub fn claude_komutu(claude: &Path, path: &OsString) -> (PathBuf, Vec<String>) {
    if !toplu_betik_mi(claude) {
        return (claude.to_path_buf(), Vec::new());
    }
    let dizin = claude.parent().unwrap_or(Path::new("."));
    let cli = dizin.join("node_modules").join("@anthropic-ai").join("claude-code").join("cli.js");
    if cli.is_file() {
        let node = Some(dizin.join("node.exe"))
            .filter(|n| n.is_file())
            .or_else(|| std::env::split_paths(path).map(|y| y.join("node.exe")).find(|n| n.is_file()));
        if let Some(node) = node {
            return (node, vec![cli.to_string_lossy().into_owned()]);
        }
    }
    (claude.to_path_buf(), Vec::new())
}

pub fn toplu_betik_mi(yol: &Path) -> bool {
    yol.extension()
        .and_then(|u| u.to_str())
        .is_some_and(|u| u.eq_ignore_ascii_case("cmd") || u.eq_ignore_ascii_case("bat"))
}

/// .cmd/.bat'e geçen argümanlarda satır sonu olamaz (Rust reddeder, cmd.exe keser): boşluğa çevir.
pub fn toplu_betik_argumani(a: &str) -> String {
    a.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dizin_genisletme() {
        let gecici = std::env::temp_dir().join(format!("wk-yol-{}", std::process::id()));
        std::fs::create_dir_all(gecici.join("proje")).unwrap();
        assert_eq!(dizin_genislet("~", &gecici), gecici);
        assert_eq!(dizin_genislet("", &gecici), gecici);
        assert_eq!(dizin_genislet("~/proje", &gecici), gecici.join("proje"));
        assert_eq!(dizin_genislet("~/yok", &gecici), gecici);
        assert_eq!(dizin_genislet("/olmayan-dizin-xyz", &gecici), gecici);
        assert_eq!(dizin_genislet("goreli", &gecici), gecici);
        let mutlak = gecici.join("proje");
        assert_eq!(dizin_genislet(mutlak.to_str().unwrap(), &gecici), mutlak);
        std::fs::remove_dir_all(&gecici).unwrap();
    }

    #[test]
    fn isaret_ayiklama() {
        assert_eq!(isaretler_arasi("selam zshrc\n__WK_BAS__/a:/b__WK_SON__\n").as_deref(), Some("/a:/b"));
        assert_eq!(isaretler_arasi("__WK_BAS____WK_SON__"), None);
        assert_eq!(isaretler_arasi("bozuk"), None);
    }

    #[test]
    fn nvm_en_yeni_once() {
        let ev = std::env::temp_dir().join(format!("wk-nvm-{}", std::process::id()));
        for s in ["v18.2.0", "v20.11.1", "v20.9.0"] {
            std::fs::create_dir_all(ev.join(".nvm/versions/node").join(s).join("bin")).unwrap();
        }
        let y = bilinen_yerler(&ev);
        let i = |s: &str| y.iter().position(|p| p.ends_with(format!("{s}/bin"))).unwrap();
        if !cfg!(windows) {
            assert!(i("v20.11.1") < i("v20.9.0") && i("v20.9.0") < i("v18.2.0"));
        }
        std::fs::remove_dir_all(&ev).unwrap();
    }

    #[test]
    fn npm_sarmalayicisi_node_ile() {
        let d = std::env::temp_dir().join(format!("wk-npm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d); // önceki başarısız koşudan kalan
        let paket = d.join("node_modules").join("@anthropic-ai").join("claude-code");
        std::fs::create_dir_all(&paket).unwrap();
        let cmd = d.join("claude.cmd");
        std::fs::write(&cmd, "@echo off").unwrap();
        // cli.js var ama node yok: sarmalayıcının kendisi
        let bos = OsString::new();
        assert_eq!(claude_komutu(&cmd, &bos), (cmd.clone(), vec![]));
        std::fs::write(paket.join("cli.js"), "").unwrap();
        std::fs::write(d.join("node.exe"), "").unwrap();
        let (prog, on) = claude_komutu(&cmd, &bos);
        assert_eq!(prog, d.join("node.exe"));
        assert_eq!(on, vec![paket.join("cli.js").to_string_lossy().into_owned()]);
        // .exe ise dokunulmaz
        let exe = d.join("claude.exe");
        assert_eq!(claude_komutu(&exe, &bos), (exe.clone(), vec![]));
        assert!(toplu_betik_mi(Path::new("a/CLAUDE.CMD")) && !toplu_betik_mi(Path::new("claude")));
        assert_eq!(toplu_betik_argumani("a\r\nb\nc"), "a b c");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn path_birlesimi_tekrarsiz() {
        let ev = PathBuf::from("/ev/k");
        let p = yeni_path(Path::new("/ev/k/Webkonsol/bin"), Some("/a:/b"), Some(OsString::from("/b:/c")), &ev);
        let liste: Vec<PathBuf> = std::env::split_paths(&p).collect();
        assert_eq!(liste[0], PathBuf::from("/ev/k/Webkonsol/bin"));
        assert_eq!(liste.iter().filter(|x| x.as_path() == Path::new("/b")).count(), 1);
        assert!(liste.contains(&PathBuf::from("/c")));
        assert!(liste.contains(&PathBuf::from("/ev/k/.local/bin")));
    }
}
