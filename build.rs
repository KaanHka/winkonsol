//! Derleme anında:
//! - ürün adı ve identifier `tauri.conf.json`'dan okunur (`WK_URUN`, `WK_KIMLIK`);
//! - isteğe bağlı varsayılan sunucu adresi gömülür: önce `WEBKONSOL_SUNUCU` ortam değişkeni,
//!   yoksa depo kökündeki `sunucu.txt` (git'e girmez). İkisi de yoksa adres ilk açılışta sorulur.
fn main() {
    let kok = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());

    let conf_yolu = kok.join("tauri.conf.json");
    println!("cargo:rerun-if-changed={}", conf_yolu.display());
    let conf: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&conf_yolu).expect("tauri.conf.json okunamadı"))
            .expect("tauri.conf.json geçersiz");
    let alan = |ad: &str| conf.get(ad).and_then(|v| v.as_str()).unwrap_or_else(|| panic!("tauri.conf.json: {ad} yok"));
    println!("cargo:rustc-env=WK_URUN={}", alan("productName"));
    println!("cargo:rustc-env=WK_KIMLIK={}", alan("identifier"));

    let dosya = kok.join("sunucu.txt");
    println!("cargo:rerun-if-changed={}", dosya.display());
    println!("cargo:rerun-if-env-changed=WEBKONSOL_SUNUCU");
    let adres = std::env::var("WEBKONSOL_SUNUCU")
        .ok()
        .filter(|a| !a.trim().is_empty())
        .or_else(|| std::fs::read_to_string(&dosya).ok())
        .unwrap_or_default();
    let hedef = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("sunucu.txt");
    std::fs::write(hedef, adres.trim()).unwrap();

    tauri_build::build()
}
