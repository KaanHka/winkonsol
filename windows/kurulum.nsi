; Winkonsol kurulumu (kullanıcı başına, yönetici izni istemez).
; Linux'ta derlenir: ../windows-derle.sh (makensis -DSURUM=… -DIKILI=… -DCIKTI=…)
Unicode true
!include "MUI2.nsh"

!ifndef SURUM
  !define SURUM "0.1.0"
!endif
!define AD "Winkonsol"
!define KAYIT "Software\Microsoft\Windows\CurrentVersion\Uninstall\${AD}"

Name "${AD}"
OutFile "${CIKTI}"
InstallDir "$LOCALAPPDATA\${AD}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "${AD}"
VIProductVersion "${SURUM}.0"
VIAddVersionKey "ProductName" "${AD}"
VIAddVersionKey "FileDescription" "${AD} kurulumu"
VIAddVersionKey "FileVersion" "${SURUM}"
VIAddVersionKey "CompanyName" "${AD}"
VIAddVersionKey "LegalCopyright" "MIT License"

!define MUI_ICON "..\icons\icon.ico"
!define MUI_UNICON "..\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\winkonsol.exe"
!define MUI_FINISHPAGE_RUN_TEXT "${AD}'u şimdi aç"

!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Turkish"

Section "${AD}" bolum_ana
  SectionIn RO
  ; açık olan kopya dosyayı kilitler
  nsExec::Exec 'taskkill /F /T /IM winkonsol.exe'
  Sleep 500
  SetOutPath "$INSTDIR"
  File "/oname=winkonsol.exe" "${IKILI}"
  WriteUninstaller "$INSTDIR\kaldir.exe"
  CreateShortCut "$SMPROGRAMS\${AD}.lnk" "$INSTDIR\winkonsol.exe"
  WriteRegStr HKCU "${KAYIT}" "DisplayName" "${AD}"
  WriteRegStr HKCU "${KAYIT}" "DisplayVersion" "${SURUM}"
  WriteRegStr HKCU "${KAYIT}" "Publisher" "${AD}"
  WriteRegStr HKCU "${KAYIT}" "DisplayIcon" "$INSTDIR\winkonsol.exe"
  WriteRegStr HKCU "${KAYIT}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KAYIT}" "UninstallString" '"$INSTDIR\kaldir.exe"'
  WriteRegDWORD HKCU "${KAYIT}" "NoModify" 1
  WriteRegDWORD HKCU "${KAYIT}" "NoRepair" 1
SectionEnd

Section "Masaüstü kısayolu" bolum_masaustu
  CreateShortCut "$DESKTOP\${AD}.lnk" "$INSTDIR\winkonsol.exe"
SectionEnd

Section "Windows açılınca başlat (sohbetler bu bilgisayarda sürebilsin)" bolum_baslangic
  CreateShortCut "$SMSTARTUP\${AD}.lnk" "$INSTDIR\winkonsol.exe" "--gizli"
SectionEnd

Section "Uninstall"
  nsExec::Exec 'taskkill /F /T /IM winkonsol.exe'
  Sleep 500
  Delete "$SMPROGRAMS\${AD}.lnk"
  Delete "$DESKTOP\${AD}.lnk"
  Delete "$SMSTARTUP\${AD}.lnk"
  Delete "$INSTDIR\winkonsol.exe"
  Delete "$INSTDIR\kaldir.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${KAYIT}"
  ; eşleşme (%APPDATA%\io.github.kaanhka.winkonsol) ve %USERPROFILE%\Webkonsol aynası bilerek bırakılır
  ; (yeniden kurulumda kaldığı yerden sürer; elle silinebilir)
SectionEnd
