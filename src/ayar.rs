//! Yapılandırma: sunucu adresi, eşleşme belirteci ve dizinler.
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Derlemede gömülen varsayılan adres (boş olabilir; bkz. build.rs).
const GOMULU_SUNUCU: &str = include_str!(concat!(env!("OUT_DIR"), "/sunucu.txt"));
pub const SURUM: &str = env!("CARGO_PKG_VERSION");
/// Cargo paket adı (ikili adı; user-agent'ta kullanılır).
pub const PAKET: &str = env!("CARGO_PKG_NAME");
/// Uygulamanın görünen adı (`tauri.conf.json` → productName).
pub const UYGULAMA_ADI: &str = env!("WK_URUN");
/// Uygulama kimliği (`tauri.conf.json` → identifier); yapılandırma dizininin adı.
pub const KIMLIK: &str = env!("WK_KIMLIK");

/// Webkonsol adresi (varsa alt yol dahil), sonunda "/" olmadan; boşsa henüz ayarlanmamış.
/// Sıra: `WEBKONSOL_SUNUCU` ortam değişkeni → uygulamada kaydedilen adres → derlemede gömülen adres.
pub fn sunucu() -> String {
    if let Some(a) = std::env::var("WEBKONSOL_SUNUCU").ok().and_then(|a| adres_duzelt(&a)) {
        return a;
    }
    if let Some(a) = std::fs::read_to_string(sunucu_dosyasi()).ok().and_then(|a| adres_duzelt(&a)) {
        return a;
    }
    adres_duzelt(GOMULU_SUNUCU).unwrap_or_default()
}

fn sunucu_dosyasi() -> PathBuf {
    yapilandirma_dizini().join("sunucu.txt")
}

/// Kullanıcının girdiği adresi denetler ve sadeleştirir: yalnız http(s), kullanıcı adı/parola, sorgu ve
/// parça içermeyen, sonunda "/" olmayan biçim. Geçersizse None.
pub fn adres_duzelt(girdi: &str) -> Option<String> {
    let g = girdi.trim();
    if g.is_empty() {
        return None;
    }
    let url = tauri::Url::parse(g).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    Some(url.as_str().trim_end_matches('/').to_string())
}

/// Adresi kaydeder. Adres değiştiyse eski sunucuya ait eşleşme ve senkron durumu silinir, ayna dizini
/// `sunucu.eski-<zaman>` adıyla kenara alınır (eski sunucunun dosyaları yenisine yüklenmesin).
/// `None`: kayıtlı adresi siler.
pub fn sunucu_kaydet(adres: Option<&str>) -> std::io::Result<()> {
    let onceki = sunucu();
    let yeni = match adres {
        Some(a) => Some(adres_duzelt(a).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "geçersiz adres (ör. https://sunucu.ornek/yol)")
        })?),
        None => None,
    };
    if yeni.as_deref().unwrap_or("") != onceki && !onceki.is_empty() {
        eslesme_sil();
        let _ = std::fs::remove_file(yapilandirma_dizini().join("senk-durum.json"));
        let ayna = ayna_koku();
        if ayna.exists() {
            let zaman = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            std::fs::rename(&ayna, ayna.with_file_name(format!("sunucu.eski-{zaman}")))?;
        }
    }
    match yeni {
        Some(a) => dosya_yaz(&sunucu_dosyasi(), format!("{a}\n").as_bytes(), true),
        None => match std::fs::remove_file(sunucu_dosyasi()) {
            Err(h) if h.kind() != std::io::ErrorKind::NotFound => Err(h),
            _ => Ok(()),
        },
    }
}

pub fn ev() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// macOS: `~/Library/Application Support/<identifier>`, Windows: `%APPDATA%\<identifier>`,
/// Linux: `~/.config/<identifier>`.
pub fn yapilandirma_dizini() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| ev().join(".config")).join(KIMLIK)
}

/// Uygulamanın ev dizinindeki kökü: `~/Webkonsol`.
pub fn webkonsol_dizini() -> PathBuf {
    ev().join("Webkonsol")
}

/// Sunucudaki senkron dosyalarının aynası: `~/Webkonsol/sunucu`.
pub fn ayna_koku() -> PathBuf {
    webkonsol_dizini().join("sunucu")
}

/// Yardımcı komutlar (`pano`): `~/Webkonsol/bin`.
pub fn bin_dizini() -> PathBuf {
    webkonsol_dizini().join("bin")
}

pub fn isletim() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "linux"
    }
}

pub fn makine_adi() -> String {
    let ad = gethostname::gethostname().to_string_lossy().trim().to_string();
    let ad = ad.trim_end_matches(".local").to_string();
    if ad.is_empty() {
        "Cihaz".into()
    } else {
        ad
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Eslesme {
    pub cihaz: String,
    pub belirtec: String,
}

fn eslesme_yolu() -> PathBuf {
    yapilandirma_dizini().join("cihaz.json")
}

pub fn eslesme_oku() -> Option<Eslesme> {
    let veri = std::fs::read(eslesme_yolu()).ok()?;
    let e: Eslesme = serde_json::from_slice(&veri).ok()?;
    (!e.cihaz.is_empty() && !e.belirtec.is_empty()).then_some(e)
}

pub fn eslesme_yaz(e: &Eslesme) -> std::io::Result<()> {
    gizli_yaz(&eslesme_yolu(), &serde_json::to_vec_pretty(e).unwrap_or_default())
}

pub fn eslesme_sil() {
    let _ = std::fs::remove_file(eslesme_yolu());
}

/// Atomik yazım; unix'te 0600 (dizin 0700).
pub fn gizli_yaz(yol: &Path, veri: &[u8]) -> std::io::Result<()> {
    dosya_yaz(yol, veri, true)
}

/// Aynı dizinde geçici dosyaya yazıp yerine taşır. `gizli`: unix'te 0600, yoksa 0644.
pub fn dosya_yaz(yol: &Path, veri: &[u8], gizli: bool) -> std::io::Result<()> {
    if let Some(ust) = yol.parent() {
        dizin_ac(ust, gizli)?;
    }
    let ad = yol.file_name().map(|a| a.to_string_lossy().to_string()).unwrap_or_default();
    let gecici = yol.with_file_name(format!(".wk-tmp-{}-{}", std::process::id(), ad));
    {
        let mut f = dosya_ac(&gecici, gizli)?;
        f.write_all(veri)?;
        f.sync_all()?;
    }
    std::fs::rename(&gecici, yol).inspect_err(|_| {
        let _ = std::fs::remove_file(&gecici);
    })
}

#[cfg(unix)]
fn dosya_ac(yol: &Path, gizli: bool) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(if gizli { 0o600 } else { 0o644 })
        .open(yol)
}

#[cfg(not(unix))]
fn dosya_ac(yol: &Path, _gizli: bool) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(yol)
}

#[cfg(unix)]
pub fn dizin_ac(yol: &Path, gizli: bool) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if yol.is_dir() {
        return Ok(());
    }
    std::fs::DirBuilder::new().recursive(true).mode(if gizli { 0o700 } else { 0o755 }).create(yol)
}

#[cfg(not(unix))]
pub fn dizin_ac(yol: &Path, _gizli: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(yol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adres_denetimi() {
        assert_eq!(adres_duzelt(" https://sunucu.ornek/yol/ ").as_deref(), Some("https://sunucu.ornek/yol"));
        assert_eq!(adres_duzelt("https://sunucu.ornek").as_deref(), Some("https://sunucu.ornek"));
        assert_eq!(adres_duzelt("http://192.0.2.10:8080/wk").as_deref(), Some("http://192.0.2.10:8080/wk"));
        assert_eq!(adres_duzelt(""), None);
        assert_eq!(adres_duzelt("sunucu.ornek"), None);
        assert_eq!(adres_duzelt("ftp://sunucu.ornek"), None);
        assert_eq!(adres_duzelt("file:///etc/passwd"), None);
        assert_eq!(adres_duzelt("javascript:alert(1)"), None);
        assert_eq!(adres_duzelt("https://k:p@sunucu.ornek"), None);
        assert_eq!(adres_duzelt("https://sunucu.ornek/?a=1"), None);
    }
}
