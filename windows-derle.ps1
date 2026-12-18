# Winkonsol'u Windows'ta kaynaktan derler ve kullanıcı başına kurar (%LOCALAPPDATA%\Winkonsol).
# Gerekli: Rust (https://rustup.rs), Visual Studio Build Tools (C++ iş yükü), WebView2 (Windows 10/11'de hazır).
# Kullanım: PowerShell'de depo klasöründe
#   powershell -ExecutionPolicy Bypass -File windows-derle.ps1
# İsteğe bağlı: $env:WEBKONSOL_SUNUCU = "https://sunucu.ornek/yol" (adres uygulamaya gömülür; verilmezse
# ve sunucu.txt yoksa uygulama ilk açılışta adresi sorar).
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $cargo = Join-Path $env:USERPROFILE ".cargo\bin"
    if (Test-Path (Join-Path $cargo "cargo.exe")) {
        $env:PATH = "$cargo;$env:PATH"
    } else {
        throw "Rust bulunamadı: https://rustup.rs adresinden kurup bu betiği yeniden çalıştırın."
    }
}

cargo build --release
if ($LASTEXITCODE -ne 0) { throw "Derleme başarısız." }

$hedef = Join-Path $env:LOCALAPPDATA "Winkonsol"
New-Item -ItemType Directory -Force -Path $hedef | Out-Null
Get-Process winkonsol -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500
Copy-Item target\release\winkonsol.exe (Join-Path $hedef "winkonsol.exe") -Force

# Başlat menüsü kısayolu
$kisayol = Join-Path ([Environment]::GetFolderPath("Programs")) "Winkonsol.lnk"
$ws = New-Object -ComObject WScript.Shell
$k = $ws.CreateShortcut($kisayol)
$k.TargetPath = Join-Path $hedef "winkonsol.exe"
$k.WorkingDirectory = $hedef
$k.Save()

Start-Process (Join-Path $hedef "winkonsol.exe")
Write-Host "Kuruldu: $hedef"
