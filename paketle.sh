#!/usr/bin/env bash
# Kaynak kodu (target/, .git/, gen/ hariç) başka bir bilgisayarda derlemek üzere zip'e koyar.
# Kullanım: ./paketle.sh [çıktı.zip]          (varsayılan: target/winkonsol-kaynak.zip)
# WEBKONSOL_SUNUCU verilirse zip'e sunucu.txt olarak eklenir: o zip'ten derlenen uygulama bu adresle
# gelir, adres sorulmaz. Verilmezse depodaki sunucu.txt (varsa) eklenir.
set -euo pipefail
cd "$(dirname "$0")"
CIKTI="${1:-target/winkonsol-kaynak.zip}"
mkdir -p "$(dirname "$CIKTI")"
python3 -I - "$PWD" "$CIKTI" "${WEBKONSOL_SUNUCU:-}" <<'PY'
import os, sys, zipfile
kaynak, cikti, sunucu = sys.argv[1], sys.argv[2], sys.argv[3].strip()
ust = "winkonsol"
cikti_tam = os.path.abspath(cikti)
with zipfile.ZipFile(cikti, "w", zipfile.ZIP_DEFLATED) as z:
    for kok, dizinler, dosyalar in os.walk(kaynak):
        dizinler[:] = sorted(d for d in dizinler if d not in ("target", ".git", "gen"))
        for ad in sorted(dosyalar):
            tam = os.path.join(kok, ad)
            goreli = os.path.relpath(tam, kaynak)
            if os.path.abspath(tam) == cikti_tam or (sunucu and goreli == "sunucu.txt"):
                continue
            bilgi = zipfile.ZipInfo.from_file(tam, f"{ust}/{goreli}")
            bilgi.external_attr = (0o755 if ad.endswith(".sh") else 0o644) << 16
            with open(tam, "rb") as f:
                z.writestr(bilgi, f.read(), zipfile.ZIP_DEFLATED)
    if sunucu:
        bilgi = zipfile.ZipInfo(f"{ust}/sunucu.txt")
        bilgi.external_attr = 0o600 << 16
        z.writestr(bilgi, sunucu.rstrip("/") + "\n", zipfile.ZIP_DEFLATED)
print(cikti)
PY
