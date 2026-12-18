#!/usr/bin/env bash
# Winkonsol'u Linux'tan Windows için derler: cargo-xwin (MSVC hedefi) + makensis.
# Çıktı (varsayılan): target/dist/Winkonsol-Kurulum.exe (kurulum) ve target/dist/winkonsol.exe (tek dosya).
# Ortam: CIKTI=<kurulum.exe yolu>, TEK=<tek dosya yolu>, WEBKONSOL_SUNUCU=<gömülecek varsayılan adres (isteğe bağlı)>
# Gerekli: rustup target add x86_64-pc-windows-msvc, cargo install cargo-xwin, apt install clang lld llvm nsis
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"
HEDEF=x86_64-pc-windows-msvc
cargo xwin build --release --target "$HEDEF"
IKILI="$PWD/target/$HEDEF/release/winkonsol.exe"
SURUM="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
CIKTI="${CIKTI:-$PWD/target/dist/Winkonsol-Kurulum.exe}"
TEK="${TEK:-$PWD/target/dist/winkonsol.exe}"
mkdir -p "$(dirname "$CIKTI")" "$(dirname "$TEK")"
makensis -V2 -DSURUM="$SURUM" -DIKILI="$IKILI" -DCIKTI="$CIKTI" windows/kurulum.nsi
install -m 644 "$IKILI" "$TEK"
ls -la "$CIKTI" "$TEK"
