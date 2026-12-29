; RCON CoDMW — русский установщик NSIS.
; Сборка выполняется в .github/workflows/build.yml.

!ifndef VERSION
  !define VERSION "1.0.8"
!endif
!ifndef REPO_DIR
  !error "REPO_DIR is required"
!endif
!ifndef BIN_DIR
  !error "BIN_DIR is required"
!endif
!ifndef OUT_FILE
  !error "OUT_FILE is required"
!endif
!ifndef ICON_FILE
  !define ICON_FILE "${REPO_DIR}\assets\rcon-codmw.ico"
!endif

!define APP_NAME "RCON CoDMW"
!define APP_EXE "rcon-codmw.exe"
!define REG_KEY "Software\RCON CoDMW"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\RCON CoDMW"

Unicode true
Name "${APP_NAME}"
OutFile "${OUT_FILE}"
InstallDir "$PROGRAMFILES64\${APP_NAME}"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUninstDetails show
BrandingText "${APP_NAME} ${VERSION} • codmw.ru"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "CoDMW"
VIAddVersionKey "FileDescription" "Установщик RCON CoDMW"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "RCON CoDMW contributors and the openHLSW contributors"

!include "MUI2.nsh"
!define MUI_ICON "${ICON_FILE}"
!define MUI_UNICON "${ICON_FILE}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Запустить RCON CoDMW"
!define MUI_FINISHPAGE_LINK "Открыть сайт codmw.ru"
!define MUI_FINISHPAGE_LINK_LOCATION "https://codmw.ru"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${REPO_DIR}\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_WELCOME
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "Russian"

Function .onInit
  SetRegView 64
  ReadRegStr $0 HKLM "${REG_KEY}" "InstallDir"
  StrCmp $0 "" +2
  StrCpy $INSTDIR $0
FunctionEnd

Section "RCON CoDMW" SEC_MAIN
  SetRegView 64
  SetShellVarContext all
  SetOverwrite on
  SetOutPath "$INSTDIR"

  File "${BIN_DIR}\rcon-codmw.exe"
  File "${BIN_DIR}\rcon-codmw-cli.exe"
  File "${BIN_DIR}\rcon-codmw-tui.exe"
  File "${REPO_DIR}\README.md"
  File "${REPO_DIR}\CHANGELOG.md"
  File "/oname=LICENSE.txt" "${REPO_DIR}\LICENSE"
  File "/oname=GAME-ICONS-NOTICE.txt" "${REPO_DIR}\assets\games\NOTICE.txt"
  File "/oname=FLAGS-LICENSE.txt" "${REPO_DIR}\assets\FLAGS-LICENSE.txt"

  CreateDirectory "$SMPROGRAMS\RCON CoDMW"
  CreateShortcut "$SMPROGRAMS\RCON CoDMW\RCON CoDMW.lnk" \
    "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\RCON CoDMW\Удалить RCON CoDMW.lnk" \
    "$INSTDIR\Uninstall.exe"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  WriteRegStr HKLM "${REG_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "${REG_KEY}" "InstallKind" "exe"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "Publisher" "CoDMW"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "URLInfoAbout" "https://codmw.ru"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "HelpLink" "https://github.com/K-Faktor/RCON-CoDMW/issues"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "URLUpdateInfo" "https://github.com/K-Faktor/RCON-CoDMW/releases"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetRegView 64
  SetShellVarContext all

  Delete "$SMPROGRAMS\RCON CoDMW\RCON CoDMW.lnk"
  Delete "$SMPROGRAMS\RCON CoDMW\Удалить RCON CoDMW.lnk"
  RMDir "$SMPROGRAMS\RCON CoDMW"

  Delete "$INSTDIR\rcon-codmw.exe"
  Delete "$INSTDIR\rcon-codmw-cli.exe"
  Delete "$INSTDIR\rcon-codmw-tui.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\GAME-ICONS-NOTICE.txt"
  Delete "$INSTDIR\FLAGS-LICENSE.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKLM "${REG_KEY}"
  DeleteRegKey HKLM "${UNINSTALL_KEY}"
SectionEnd
