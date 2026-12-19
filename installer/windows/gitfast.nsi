; gitfast Windows Setup Wizard (NSIS Modern UI 2)
; Produces a standard per-user Windows installer with classic MUI2 styling,
; Start Menu & Desktop shortcuts, user PATH registration, Add/Remove Programs
; uninstaller, and automatic update marker for gitfast's built-in updater.

Unicode True
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "0.2.1"
!endif
!ifndef VI_VERSION
  !define VI_VERSION "${VERSION}.0"
!endif
!ifndef EXE_PATH
  !define EXE_PATH "..\..\target\release\gitfast.exe"
!endif
!ifndef ICON_PATH
  !define ICON_PATH "..\..\assets\icon.ico"
!endif
!ifndef LICENSE_PATH
  !define LICENSE_PATH "..\..\LICENSE"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "..\..\dist\gitfast-setup-${VERSION}-windows-x64.exe"
!endif

!define APP_NAME "gitfast"
!define APP_PUBLISHER "larpingpalma"
!define APP_URL "https://github.com/larpingpalma/gitfast"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_NAME}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "WinMessages.nsh"

!ifndef HWND_BROADCAST
  !define HWND_BROADCAST 0xffff
!endif

Name "${APP_NAME}"
Caption "${APP_NAME} Setup"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\${APP_NAME}"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
ShowInstDetails show
ShowUnInstDetails show
BrandingText "${APP_NAME} ${VERSION}"

VIProductVersion "${VI_VERSION}"
VIAddVersionKey "ProductName" "${APP_NAME} Setup"
VIAddVersionKey "CompanyName" "${APP_PUBLISHER}"
VIAddVersionKey "FileDescription" "${APP_NAME} Setup Wizard"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GPL-3.0-only"

; Classic NSIS Modern UI 2 styling (uses the default classic blue sidebar)
!define MUI_ABORTWARNING
!define MUI_ICON "${ICON_PATH}"
!define MUI_UNICON "${ICON_PATH}"

; Installer pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${LICENSE_PATH}"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_RUN "$INSTDIR\gitfast.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Run ${APP_NAME}"
!insertmacro MUI_PAGE_FINISH

; Uninstaller pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "${APP_NAME} (required)" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"

  ; Wait briefly if gitfast.exe is still exiting (e.g., during an in-app auto-update)
  StrCpy $R0 0
  ${DoWhile} $R0 < 20
    ${IfNot} ${FileExists} "$INSTDIR\gitfast.exe"
      ${ExitDo}
    ${EndIf}
    ClearErrors
    Delete "$INSTDIR\gitfast.exe"
    ${IfNot} ${Errors}
      ${ExitDo}
    ${EndIf}
    Sleep 300
    IntOp $R0 $R0 + 1
  ${Loop}

  File "/oname=gitfast.exe" "${EXE_PATH}"
  File "/oname=icon.ico" "${ICON_PATH}"

  ; Write managed-install marker so gitfast enables automatic GitHub Release update checks
  FileOpen $0 "$INSTDIR\.gitfast-managed-install" w
  FileWrite $0 '{"version":"${VERSION}","installer":"setup-wizard","platform":"windows"}'
  FileClose $0

  ; Write uninstaller
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Register in Windows Settings -> Installed Apps (per-user HKCU)
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\icon.ico"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Start Menu Shortcut" SecStartMenu
  CreateShortCut "$SMPROGRAMS\${APP_NAME}.lnk" "$INSTDIR\gitfast.exe" "" "$INSTDIR\icon.ico" 0
SectionEnd

Section "Desktop Shortcut" SecDesktop
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\gitfast.exe" "" "$INSTDIR\icon.ico" 0
SectionEnd

Section "Add to User PATH" SecPath
  ; Update HKCU\Environment\Path via PowerShell to avoid NSIS 1024-byte string truncation
  System::Call 'kernel32::SetEnvironmentVariable(t "GITFAST_INSTDIR", t "$INSTDIR")'
  nsExec::ExecToLog `powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -Command "$$dir = $$env:GITFAST_INSTDIR; $$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $$true); $$cur = $$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); $$parts = [System.Collections.Generic.List[string]]::new(); $$found = $$false; foreach ($$p in ($$cur -split ';')) { if ($$p) { $$parts.Add($$p); if ($$p.TrimEnd('\') -ieq $$dir.TrimEnd('\')) { $$found = $$true } } }; if (-not $$found) { $$parts.Add($$dir); $$key.SetValue('Path', ($$parts -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString) }; $$key.Close()"`
  Pop $0
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=2000
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "Install the ${APP_NAME} application and uninstaller."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} "Create a ${APP_NAME} shortcut in the Start Menu."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Create a ${APP_NAME} shortcut on the Desktop."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecPath} "Add the installation folder to your user PATH so you can launch gitfast from any terminal."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Function .onInstSuccess
  ; When invoked silently by gitfast's built-in updater (/S /LAUNCH), relaunch the updated app
  ${If} ${Silent}
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "/LAUNCH" $R1
    ${IfNot} ${Errors}
      Exec '"$INSTDIR\gitfast.exe"'
    ${EndIf}
  ${EndIf}
FunctionEnd

Section "Uninstall"
  ; Remove shortcuts
  Delete "$SMPROGRAMS\${APP_NAME}.lnk"
  Delete "$DESKTOP\${APP_NAME}.lnk"

  ; Remove $INSTDIR from user PATH safely
  System::Call 'kernel32::SetEnvironmentVariable(t "GITFAST_INSTDIR", t "$INSTDIR")'
  nsExec::ExecToLog `powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -Command "$$dir = $$env:GITFAST_INSTDIR; $$key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $$true); $$cur = $$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); $$parts = [System.Collections.Generic.List[string]]::new(); foreach ($$p in ($$cur -split ';')) { if ($$p -and $$p.TrimEnd('\') -ine $$dir.TrimEnd('\')) { $$parts.Add($$p) } }; $$key.SetValue('Path', ($$parts -join ';'), [Microsoft.Win32.RegistryValueKind]::ExpandString); $$key.Close()"`
  Pop $0
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=2000

  ; Remove installed files
  Delete "$INSTDIR\gitfast.exe"
  Delete "$INSTDIR\icon.ico"
  Delete "$INSTDIR\.gitfast-managed-install"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  ; Remove Add/Remove Programs registration
  DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd
