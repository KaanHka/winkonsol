//! Sunucuyla JSON konuşma (`<adres>/cihaz/api/...`).
use serde_json::Value;
use std::time::Duration;

#[derive(Debug)]
pub enum Hata {
    /// 401: belirteç iptal edilmiş ya da yok
    Yetkisiz,
    /// ağ ya da zaman aşımı
    Ag(String),
    /// sunucu başka bir hata döndü
    Sunucu(u16, String),
}

impl std::fmt::Display for Hata {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Hata::Yetkisiz => write!(f, "yetkisiz"),
            Hata::Ag(m) => write!(f, "ağ hatası: {m}"),
            Hata::Sunucu(k, m) => write!(f, "sunucu {k}: {m}"),
        }
    }
}

#[derive(Clone)]
pub struct Istemci {
    adres: String,
    belirtec: Option<String>,
    ajan: ureq::Agent,
}

impl Istemci {
    pub fn new(adres: &str, belirtec: Option<&str>, zaman_asimi: Duration) -> Self {
        let ajan = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(zaman_asimi)
            .timeout_write(Duration::from_secs(60))
            .user_agent(&format!("{}/{}", crate::ayar::PAKET, crate::ayar::SURUM))
            .build();
        Istemci { adres: adres.trim_end_matches('/').to_string(), belirtec: belirtec.map(str::to_string), ajan }
    }

    pub fn post(&self, yol: &str, govde: &Value) -> Result<Value, Hata> {
        let mut istek = self.ajan.post(&format!("{}{}", self.adres, yol));
        if let Some(b) = &self.belirtec {
            istek = istek.set("Authorization", &format!("Bearer {b}"));
        }
        match istek.send_json(govde) {
            Ok(yanit) => yanit.into_json::<Value>().map_err(|h| Hata::Ag(h.to_string())),
            Err(ureq::Error::Status(401, _)) => Err(Hata::Yetkisiz),
            Err(ureq::Error::Status(kod, yanit)) => {
                let metin = yanit.into_string().unwrap_or_default();
                let mesaj = serde_json::from_str::<Value>(&metin)
                    .ok()
                    .and_then(|v| v.get("hata").and_then(|h| h.as_str()).map(str::to_string))
                    .unwrap_or_else(|| metin.chars().take(200).collect());
                Err(Hata::Sunucu(kod, mesaj))
            }
            Err(h) => Err(Hata::Ag(h.to_string())),
        }
    }
}
