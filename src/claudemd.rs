//! ~/.claude/CLAUDE.md içindeki yönetilen blok (kullanıcının geri kalan içeriğine dokunulmaz).
const BAS: &str = "<!-- webkonsol:baslangic -->";
const SON: &str = "<!-- webkonsol:bitis -->";

pub fn blok() -> String {
    format!(
        "{BAS}\n\
## Webkonsol\n\
\n\
Bu cihaz bir Webkonsol sunucusuna bağlı. Sunucudaki senkron dosyaların kopyası `~/Webkonsol/sunucu` \
altındadır (ör. sunucudaki `<ev>/notlar/a.md` burada `~/Webkonsol/sunucu/notlar/a.md`). Notlarda ya da \
talimatlarda sunucu yolu geçerse bu cihazda onun yerine `~/Webkonsol/sunucu` altındaki karşılığını kullan; \
oraya yazılanlar sunucuyla eşitlenir. `pano` komutu sunucudaki Pano'ya gider.\n\
{SON}"
    )
}

/// Bloğu ekler ya da yeniler. Saf fonksiyon.
pub fn guncelle(mevcut: &str) -> String {
    let yeni = blok();
    if let (Some(b), Some(s)) = (mevcut.find(BAS), mevcut.find(SON)) {
        if s > b {
            return format!("{}{}{}", &mevcut[..b], yeni, &mevcut[s + SON.len()..]);
        }
    }
    if mevcut.trim().is_empty() {
        format!("{yeni}\n")
    } else {
        let ayrac = if mevcut.ends_with("\n\n") { "" } else if mevcut.ends_with('\n') { "\n" } else { "\n\n" };
        format!("{mevcut}{ayrac}{yeni}\n")
    }
}

pub fn uygula() -> std::io::Result<()> {
    let yol = crate::ayar::ev().join(".claude").join("CLAUDE.md");
    let mevcut = std::fs::read_to_string(&yol).unwrap_or_default();
    let yeni = guncelle(&mevcut);
    if yeni != mevcut {
        crate::ayar::dosya_yaz(&yol, yeni.as_bytes(), false)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blok_ekleme_ve_yenileme() {
        assert_eq!(guncelle(""), format!("{}\n", blok()));
        let kullanici = "# Benim notlarım\nbir şey\n";
        let bir = guncelle(kullanici);
        assert!(bir.starts_with(kullanici));
        assert!(bir.contains("~/Webkonsol/sunucu"));
        // ikinci uygulama değiştirmez
        assert_eq!(guncelle(&bir), bir);
        // eski blok yenilenir, çevresi korunur
        let eski = format!("üst\n{BAS}\neski içerik\n{SON}\nalt\n");
        let yeni = guncelle(&eski);
        assert!(yeni.starts_with("üst\n"));
        assert!(yeni.ends_with("\nalt\n"));
        assert!(!yeni.contains("eski içerik"));
        assert_eq!(yeni.matches(BAS).count(), 1);
    }
}
