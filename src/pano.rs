//! `<uygulama> pano ...`: cihazdaki Claude'un `pano` komutu, sunucudaki Pano'ya gider.
use crate::api::{Hata, Istemci};
use serde_json::{json, Value};
use std::time::Duration;

pub fn calistir(arg: Vec<String>) -> i32 {
    let adres = crate::ayar::sunucu();
    let Some(e) = crate::ayar::eslesme_oku() else {
        eprintln!("pano: bu cihaz Webkonsol'la eşleşmemiş ({} uygulamasını açıp eşleştir).", crate::ayar::UYGULAMA_ADI);
        return 2;
    };
    if adres.is_empty() {
        eprintln!("pano: sunucu adresi ayarlanmamış.");
        return 2;
    }
    let api = Istemci::new(&adres, Some(&e.belirtec), Duration::from_secs(90));
    let sohbet = std::env::var("WEBKONSOL_SOHBET").unwrap_or_default();
    match api.post("/cihaz/api/pano", &json!({ "arg": arg, "sohbet": sohbet })) {
        Ok(y) => {
            let cikti = y.get("cikti").and_then(Value::as_str).unwrap_or("");
            let kod = y.get("kod").and_then(Value::as_i64).unwrap_or(1) as i32;
            if kod == 0 {
                print!("{cikti}");
            } else {
                eprint!("{cikti}");
            }
            kod
        }
        Err(Hata::Yetkisiz) => {
            eprintln!("pano: cihaz belirteci geçersiz (uygulamadan yeniden eşleştir).");
            2
        }
        Err(h) => {
            eprintln!("pano: {h}");
            1
        }
    }
}

/// ~/Webkonsol/bin/pano (unix) ve pano.cmd (Windows): uygulama ikilisini `pano` alt komutuyla çağırır.
pub fn betik_yaz() -> std::io::Result<()> {
    let ikili = std::env::current_exe()?;
    let bin = crate::ayar::bin_dizini();
    crate::ayar::dizin_ac(&bin, false)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let yol = ikili.to_string_lossy().replace('\'', "'\\''");
        let icerik = format!("#!/bin/sh\n# Webkonsol: sunucudaki Pano\nexec '{yol}' pano \"$@\"\n");
        let hedef = bin.join("pano");
        crate::ayar::dosya_yaz(&hedef, icerik.as_bytes(), false)?;
        std::fs::set_permissions(&hedef, std::fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(windows)]
    {
        let icerik = format!("@echo off\r\n\"{}\" pano %*\r\n", ikili.to_string_lossy());
        crate::ayar::dosya_yaz(&bin.join("pano.cmd"), icerik.as_bytes(), false)?;
    }
    Ok(())
}
