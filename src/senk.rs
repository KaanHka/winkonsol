//! Dosya senkronu: sunucunun paylaştığı kökler ↔ cihazda `~/Webkonsol/sunucu/...`.
//! Hangi köklerin eşitleneceğini sunucu `senk/liste` yanıtında bildirir (`kokler`, `gizli`).
//! Taban: her dosya için en son eşitlenen sunucu özeti (yapılandırma dizininde `senk-durum.json`).
use crate::api::{Hata, Istemci};
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Sunucu kök listesi göndermezse (eski sunucu) yalnız bu kök eşitlenir.
pub const VARSAYILAN_KOK: &str = ".claude/CLAUDE.md";
pub const DOSYA_SINIRI: u64 = 5 * 1024 * 1024;
const CAKISMA: &str = ".cakisma-";

pub type Harita = BTreeMap<String, String>;

#[derive(Debug, PartialEq, Clone)]
pub enum Eylem {
    /// sunucudakini indir
    Indir(String),
    /// yereldekini yükle (`taban`: sunucunun bilinen özeti; yeni dosyada yok)
    Yukle { yol: String, taban: Option<String> },
    /// ikisi de değişti: yereli `.cakisma-` kopyasına al, sunucudakini indir
    Cakisma(String),
    /// sunucudan kalktı, yerelde değişmemiş: sil
    SilYerel(String),
    /// iki taraf aynı: yalnız tabanı güncelle
    Taban(String, String),
    /// iki tarafta da yok: tabandan düş
    TabanSil(String),
}

pub fn ozet(veri: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(veri);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn cakisma_mi(yol: &str) -> bool {
    yol.rsplit('/').next().is_some_and(|ad| ad.contains(CAKISMA) || ad.starts_with(".wk-tmp-"))
}

/// Göreli yolun biçimi güvenli mi: boş parça, ".", "..", mutlak yol, ters bölü, ":" ve NUL yok.
fn yol_bicimi_gecerli(yol: &str) -> bool {
    !yol.is_empty()
        && yol.len() <= 400
        && !yol.contains(['\\', '\0', ':'])
        && !yol.split('/').any(|p| p.is_empty() || p == "." || p == "..")
}

/// Eşitlenecek kökler (ayna dizinine göre göreli) ve dosyaları yalnız sahibine açık (unix'te 0600)
/// yazılacak "gizli" kökler. Sunucudan gelir; biçimi geçersiz adlar atılır.
#[derive(Debug, Clone, PartialEq)]
pub struct Kokler {
    pub kokler: Vec<String>,
    pub gizli: Vec<String>,
}

impl Default for Kokler {
    fn default() -> Self {
        Kokler { kokler: vec![VARSAYILAN_KOK.to_string()], gizli: Vec::new() }
    }
}

impl Kokler {
    /// `senk/liste` yanıtından: `"kokler": [..]`, `"gizli": [..]`. `kokler` alanı yoksa varsayılan.
    pub fn yanittan(yanit: &Value) -> Self {
        let liste = |ad: &str| -> Option<Vec<String>> {
            let dizi = yanit.get(ad)?.as_array()?;
            let mut v: Vec<String> = dizi
                .iter()
                .filter_map(Value::as_str)
                .filter(|k| yol_bicimi_gecerli(k))
                .map(str::to_string)
                .collect();
            v.sort();
            v.dedup();
            Some(v)
        };
        let Some(kokler) = liste("kokler") else { return Kokler::default() };
        let gizli = liste("gizli").unwrap_or_default().into_iter().filter(|g| kokler.contains(g)).collect();
        Kokler { kokler, gizli }
    }

    fn altinda(liste: &[String], yol: &str) -> bool {
        liste.iter().any(|k| yol == k || yol.strip_prefix(k.as_str()).is_some_and(|k| k.starts_with('/')))
    }

    /// Sunucudan gelen göreli yol güvenli mi: biçim doğru ve bildirilen köklerden birinin içinde.
    pub fn gecerli_yol(&self, yol: &str) -> bool {
        yol_bicimi_gecerli(yol) && Self::altinda(&self.kokler, yol)
    }

    pub fn gizli_mi(&self, yol: &str) -> bool {
        Self::altinda(&self.gizli, yol)
    }
}

/// Üç haritadan yapılacaklar. Saf fonksiyon (testlenir).
pub fn planla(sunucu: &Harita, taban: &Harita, yerel: &Harita) -> Vec<Eylem> {
    let mut yollar: BTreeSet<&String> = BTreeSet::new();
    yollar.extend(sunucu.keys());
    yollar.extend(taban.keys());
    yollar.extend(yerel.keys());
    let mut eylemler = Vec::new();
    for yol in yollar {
        let (s, t, l) = (sunucu.get(yol), taban.get(yol), yerel.get(yol));
        let y = yol.clone();
        match (s, l) {
            (Some(_), None) => eylemler.push(Eylem::Indir(y)), // yerelde yok ya da silindi
            (Some(s), Some(l)) if s == l => {
                if t != Some(s) {
                    eylemler.push(Eylem::Taban(y, s.clone()));
                }
            }
            (Some(s), Some(l)) => {
                if t == Some(l) {
                    eylemler.push(Eylem::Indir(y)); // yalnız sunucu değişti
                } else if t == Some(s) {
                    eylemler.push(Eylem::Yukle { yol: y, taban: Some(s.clone()) }); // yalnız yerel değişti
                } else {
                    eylemler.push(Eylem::Cakisma(y));
                }
            }
            (None, Some(l)) => match t {
                Some(t) if t == l => eylemler.push(Eylem::SilYerel(y)), // sunucudan kalktı
                _ => eylemler.push(Eylem::Yukle { yol: y, taban: None }), // yeni ya da sonradan değişmiş
            },
            (None, None) => eylemler.push(Eylem::TabanSil(y)),
        }
    }
    eylemler
}

/// Aynadaki dosyalar (yalnız kökler altında; çakışma kopyaları, sembolik bağlar ve büyükler hariç).
pub fn yerel_tara(ayna: &Path, kokler: &Kokler) -> Harita {
    let mut h = Harita::new();
    for kok in &kokler.kokler {
        let tam = yerel_yol(ayna, kok);
        let Ok(md) = std::fs::symlink_metadata(&tam) else { continue };
        if md.is_file() {
            if md.len() <= DOSYA_SINIRI {
                if let Ok(v) = std::fs::read(&tam) {
                    h.insert(kok.to_string(), ozet(&v));
                }
            }
        } else if md.is_dir() {
            tara(&tam, kok, kokler, &mut h);
        }
    }
    h
}

fn tara(dizin: &Path, onek: &str, kokler: &Kokler, h: &mut Harita) {
    let Ok(okuyucu) = std::fs::read_dir(dizin) else { return };
    for g in okuyucu.flatten() {
        let ad = g.file_name().to_string_lossy().to_string();
        let goreli = format!("{onek}/{ad}");
        let Ok(md) = std::fs::symlink_metadata(g.path()) else { continue };
        if md.is_dir() {
            tara(&g.path(), &goreli, kokler, h);
        } else if md.is_file() && md.len() <= DOSYA_SINIRI && !cakisma_mi(&goreli) && kokler.gecerli_yol(&goreli) {
            if let Ok(v) = std::fs::read(g.path()) {
                h.insert(goreli, ozet(&v));
            }
        }
    }
}

pub fn yerel_yol(ayna: &Path, yol: &str) -> PathBuf {
    yol.split('/').fold(ayna.to_path_buf(), |p, parca| p.join(parca))
}

fn durum_yolu() -> PathBuf {
    crate::ayar::yapilandirma_dizini().join("senk-durum.json")
}

pub fn taban_oku() -> Harita {
    std::fs::read(durum_yolu()).ok().and_then(|v| serde_json::from_slice(&v).ok()).unwrap_or_default()
}

fn taban_yaz(t: &Harita) {
    let _ = crate::ayar::gizli_yaz(&durum_yolu(), &serde_json::to_vec(t).unwrap_or_default());
}

#[derive(Default, Debug)]
pub struct Ozet {
    pub indirilen: usize,
    pub yuklenen: usize,
    pub cakisma: usize,
    pub silinen: usize,
    pub hata: usize,
}

/// Bir senkron turu.
pub fn calistir(api: &Istemci, cihaz: &str, ayna: &Path) -> Result<Ozet, Hata> {
    let yanit = api.post("/cihaz/api/senk/liste", &json!({}))?;
    let kokler = Kokler::yanittan(&yanit);
    let mut sunucu = Harita::new();
    if let Some(d) = yanit.get("dosyalar").and_then(Value::as_object) {
        for (yol, bilgi) in d {
            let boyut = bilgi.get("b").and_then(Value::as_u64).unwrap_or(0);
            if let Some(h) = bilgi.get("h").and_then(Value::as_str) {
                if kokler.gecerli_yol(yol) && boyut <= DOSYA_SINIRI {
                    sunucu.insert(yol.clone(), h.to_string());
                }
            }
        }
    }
    let mut taban = taban_oku();
    let yerel = yerel_tara(ayna, &kokler);
    let mut oz = Ozet::default();
    for eylem in planla(&sunucu, &taban, &yerel) {
        let sonuc = uygula(api, cihaz, ayna, &kokler, &eylem, &mut taban, &mut oz);
        match sonuc {
            Ok(()) => {}
            Err(Hata::Yetkisiz) => {
                taban_yaz(&taban);
                return Err(Hata::Yetkisiz);
            }
            Err(Hata::Ag(m)) => {
                taban_yaz(&taban);
                return Err(Hata::Ag(m));
            }
            Err(h) => {
                oz.hata += 1;
                eprintln!("senk: {eylem:?}: {h}");
            }
        }
    }
    taban_yaz(&taban);
    Ok(oz)
}

fn indir(api: &Istemci, ayna: &Path, kokler: &Kokler, yol: &str, taban: &mut Harita) -> Result<(), Hata> {
    let y = api.post("/cihaz/api/senk/al", &json!({ "yol": yol }))?;
    let icerik = y.get("icerik").and_then(Value::as_str).unwrap_or("");
    let veri = base64::engine::general_purpose::STANDARD
        .decode(icerik)
        .map_err(|_| Hata::Sunucu(0, "geçersiz içerik".into()))?;
    crate::ayar::dosya_yaz(&yerel_yol(ayna, yol), &veri, kokler.gizli_mi(yol))
        .map_err(|h| Hata::Sunucu(0, format!("yazılamadı: {h}")))?;
    taban.insert(yol.to_string(), ozet(&veri));
    Ok(())
}

fn cakisma_kopyasi(ayna: &Path, kokler: &Kokler, yol: &str, cihaz: &str) -> Result<(), Hata> {
    let kaynak = yerel_yol(ayna, yol);
    let veri = std::fs::read(&kaynak).map_err(|h| Hata::Sunucu(0, h.to_string()))?;
    let hedef = kaynak.with_file_name(format!(
        "{}{CAKISMA}{cihaz}",
        kaynak.file_name().map(|a| a.to_string_lossy().to_string()).unwrap_or_default()
    ));
    crate::ayar::dosya_yaz(&hedef, &veri, kokler.gizli_mi(yol)).map_err(|h| Hata::Sunucu(0, h.to_string()))
}

fn uygula(
    api: &Istemci,
    cihaz: &str,
    ayna: &Path,
    kokler: &Kokler,
    eylem: &Eylem,
    taban: &mut Harita,
    oz: &mut Ozet,
) -> Result<(), Hata> {
    match eylem {
        Eylem::Indir(yol) => {
            indir(api, ayna, kokler, yol, taban)?;
            oz.indirilen += 1;
        }
        Eylem::Cakisma(yol) => {
            cakisma_kopyasi(ayna, kokler, yol, cihaz)?;
            indir(api, ayna, kokler, yol, taban)?;
            oz.cakisma += 1;
        }
        Eylem::Yukle { yol, taban: t } => {
            let veri = std::fs::read(yerel_yol(ayna, yol)).map_err(|h| Hata::Sunucu(0, h.to_string()))?;
            let y = api.post(
                "/cihaz/api/senk/yaz",
                &json!({
                    "yol": yol,
                    "icerik": base64::engine::general_purpose::STANDARD.encode(&veri),
                    "taban": t,
                }),
            )?;
            if y.get("cakisma").and_then(Value::as_bool) == Some(true) {
                cakisma_kopyasi(ayna, kokler, yol, cihaz)?;
                indir(api, ayna, kokler, yol, taban)?;
                oz.cakisma += 1;
            } else if y.get("tamam").and_then(Value::as_bool) == Some(true) {
                let h = y.get("h").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| ozet(&veri));
                taban.insert(yol.clone(), h);
                oz.yuklenen += 1;
            } else {
                return Err(Hata::Sunucu(0, y.get("hata").and_then(Value::as_str).unwrap_or("").to_string()));
            }
        }
        Eylem::SilYerel(yol) => {
            let _ = std::fs::remove_file(yerel_yol(ayna, yol));
            taban.remove(yol);
            oz.silinen += 1;
        }
        Eylem::Taban(yol, h) => {
            taban.insert(yol.clone(), h.clone());
        }
        Eylem::TabanSil(yol) => {
            taban.remove(yol);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(ciftler: &[(&str, &str)]) -> Harita {
        ciftler.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn plan_kurallari() {
        let sunucu = h(&[
            ("notlar/yeni.md", "s1"),         // yerelde yok → indir
            ("notlar/ayni.md", "x"),          // aynı → taban
            ("notlar/sunucu-degisti.md", "s2"),
            ("notlar/yerel-degisti.md", "t3"),
            ("notlar/ikisi.md", "s4"),
            ("notlar/silinmis-yerel.md", "t5"), // yerelde silindi → tekrar indir
        ]);
        let taban = h(&[
            ("notlar/sunucu-degisti.md", "t2"),
            ("notlar/yerel-degisti.md", "t3"),
            ("notlar/ikisi.md", "t4"),
            ("notlar/silinmis-yerel.md", "t5"),
            ("notlar/sunucudan-kalkti.md", "t6"),
            ("notlar/kalkti-ama-degisti.md", "t7"),
            ("notlar/hic.md", "t8"),
        ]);
        let yerel = h(&[
            ("notlar/ayni.md", "x"),
            ("notlar/sunucu-degisti.md", "t2"),
            ("notlar/yerel-degisti.md", "l3"),
            ("notlar/ikisi.md", "l4"),
            ("notlar/sunucudan-kalkti.md", "t6"),
            ("notlar/kalkti-ama-degisti.md", "l7"),
            ("notlar/yerelde-yeni.md", "l9"),
        ]);
        let p = planla(&sunucu, &taban, &yerel);
        let var = |e: Eylem| assert!(p.contains(&e), "eksik: {e:?} / {p:?}");
        var(Eylem::Indir("notlar/yeni.md".into()));
        var(Eylem::Taban("notlar/ayni.md".into(), "x".into()));
        var(Eylem::Indir("notlar/sunucu-degisti.md".into()));
        var(Eylem::Yukle { yol: "notlar/yerel-degisti.md".into(), taban: Some("t3".into()) });
        var(Eylem::Cakisma("notlar/ikisi.md".into()));
        var(Eylem::Indir("notlar/silinmis-yerel.md".into()));
        var(Eylem::SilYerel("notlar/sunucudan-kalkti.md".into()));
        var(Eylem::Yukle { yol: "notlar/kalkti-ama-degisti.md".into(), taban: None });
        var(Eylem::Yukle { yol: "notlar/yerelde-yeni.md".into(), taban: None });
        var(Eylem::TabanSil("notlar/hic.md".into()));
        assert_eq!(p.len(), 10);
        // ikinci tur: her şey eşitse eylem yok
        let ayni = h(&[("ayar.json", "a")]);
        assert!(planla(&ayni, &ayni, &ayni).is_empty());
    }

    fn ornek() -> Kokler {
        Kokler::yanittan(&json!({
            "kokler": ["notlar", "gizli", "ayar.json", ".claude/CLAUDE.md", "../kacis", "/mutlak", "a//b", 5],
            "gizli": ["gizli", "olmayan-kok"],
        }))
    }

    #[test]
    fn kok_listesi() {
        let k = ornek();
        assert_eq!(k.kokler, [".claude/CLAUDE.md", "ayar.json", "gizli", "notlar"]);
        assert_eq!(k.gizli, ["gizli"]); // kök olmayan gizli ad atılır
        // eski sunucu: alan yok → yalnız varsayılan kök
        assert_eq!(Kokler::yanittan(&json!({ "dosyalar": {} })), Kokler::default());
        assert_eq!(Kokler::default().kokler, [VARSAYILAN_KOK]);
        assert!(Kokler::default().gizli.is_empty());
        // boş liste: hiçbir şey eşitlenmez
        assert!(!Kokler::yanittan(&json!({ "kokler": [] })).gecerli_yol(VARSAYILAN_KOK));
    }

    #[test]
    fn yol_denetimi() {
        let k = ornek();
        assert!(k.gecerli_yol("notlar/a.md"));
        assert!(k.gecerli_yol("ayar.json"));
        assert!(k.gecerli_yol(".claude/CLAUDE.md"));
        assert!(k.gecerli_yol("gizli/a/b.json"));
        assert!(!k.gecerli_yol("notlar/../../etc/passwd"));
        assert!(!k.gecerli_yol("/etc/passwd"));
        assert!(!k.gecerli_yol("baska/dosya"));
        assert!(!k.gecerli_yol("notlarx/a"));
        assert!(!k.gecerli_yol("notlar//a"));
        assert!(!k.gecerli_yol("notlar\\a"));
        assert!(!k.gecerli_yol("notlar/c:a"));
        assert!(!k.gecerli_yol("ayar.json/x/.."));
        assert!(!k.gecerli_yol("../kacis/a"));
        assert!(!k.gecerli_yol(".claude/settings.json"));
        assert!(k.gizli_mi("gizli/a.json") && !k.gizli_mi("gizlix/a") && !k.gizli_mi("notlar/a.md"));
        assert!(cakisma_mi("notlar/a.md.cakisma-abc"));
        assert!(cakisma_mi("notlar/.wk-tmp-1-a.md"));
        assert!(!cakisma_mi("notlar/a.md"));
    }

    #[test]
    fn tarama_cakisma_ve_kok_disini_atlar() {
        let ayna = std::env::temp_dir().join(format!("wk-senk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ayna);
        crate::ayar::dosya_yaz(&yerel_yol(&ayna, "notlar/a.md"), b"a", false).unwrap();
        crate::ayar::dosya_yaz(&yerel_yol(&ayna, "notlar/alt/b.md"), b"b", false).unwrap();
        crate::ayar::dosya_yaz(&yerel_yol(&ayna, "notlar/a.md.cakisma-x"), b"c", false).unwrap();
        crate::ayar::dosya_yaz(&yerel_yol(&ayna, "ayar.json"), b"g", false).unwrap();
        crate::ayar::dosya_yaz(&yerel_yol(&ayna, "gizli/s.json"), b"s", true).unwrap();
        crate::ayar::dosya_yaz(&yerel_yol(&ayna, ".claude/CLAUDE.md"), b"c", false).unwrap();
        crate::ayar::dosya_yaz(&yerel_yol(&ayna, ".claude/settings.json"), b"x", false).unwrap();
        crate::ayar::dosya_yaz(&yerel_yol(&ayna, "baska/z.md"), b"z", false).unwrap();
        let t = yerel_tara(&ayna, &ornek());
        let anahtarlar: Vec<&str> = t.keys().map(String::as_str).collect();
        assert_eq!(anahtarlar, [".claude/CLAUDE.md", "ayar.json", "gizli/s.json", "notlar/a.md", "notlar/alt/b.md"]);
        // varsayılan kökle yalnız CLAUDE.md
        let v = yerel_tara(&ayna, &Kokler::default());
        assert_eq!(v.keys().map(String::as_str).collect::<Vec<_>>(), [".claude/CLAUDE.md"]);
        assert_eq!(t["notlar/a.md"], ozet(b"a"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let kip = std::fs::metadata(yerel_yol(&ayna, "gizli/s.json")).unwrap().permissions().mode();
            assert_eq!(kip & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&ayna).unwrap();
    }
}
