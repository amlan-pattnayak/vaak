; vaak Windows per-user NSIS installer
; Built on GitHub Actions windows-latest via:
;   makensis /DAPP_VERSION=0.1.0-alpha.1 /DSTAGE_DIR=dist-bundle /DOUT_FILE=vaak-setup-x64.exe installer\vaak.nsi

Unicode True
!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef APP_VERSION
  !define APP_VERSION "0.1.0-alpha"
!endif
!ifndef STAGE_DIR
  !define STAGE_DIR "dist-bundle"
!endif
!ifndef OUT_FILE
  !define OUT_FILE "vaak-setup-x64.exe"
!endif

!define APP_NAME "vaak"
!define APP_PUBLISHER "vaak"
!define APP_URL "https://github.com/amlan-pattnayak/vaak"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\vaak"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "${OUT_FILE}"
InstallDir "$LOCALAPPDATA\vaak"
InstallDirRegKey HKCU "${UNINST_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUninstDetails show

; Modern UI 2 styling
!define MUI_ICON "..\apps\vaak-settings\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\apps\vaak-settings\src-tauri\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\vaak-settings.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open vaak Settings"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Function StopRunningVaak
  DetailPrint "Stopping any running vaak processes..."
  nsExec::ExecToLog 'taskkill /F /IM vaak-settings.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM vaak.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM vaak-stt-onnx.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM whisper-server.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM llama-server.exe'
  Pop $0
  Sleep 400
FunctionEnd

Function un.StopRunningVaak
  DetailPrint "Stopping any running vaak processes..."
  nsExec::ExecToLog 'taskkill /F /IM vaak-settings.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM vaak.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM vaak-stt-onnx.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM whisper-server.exe'
  Pop $0
  nsExec::ExecToLog 'taskkill /F /IM llama-server.exe'
  Pop $0
  Sleep 400
FunctionEnd

Section "Install vaak" SecMain
  SectionIn RO
  Call StopRunningVaak

  SetOutPath "$INSTDIR"
  File "${STAGE_DIR}\vaak.exe"
  File "${STAGE_DIR}\vaak-settings.exe"
  File "${STAGE_DIR}\vaak-stt-onnx.exe"
  File "${STAGE_DIR}\DirectML.dll"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Start Menu shortcuts
  CreateDirectory "$SMPROGRAMS\${APP_NAME}"
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\vaak-settings.exe" "" "$INSTDIR\vaak-settings.exe" 0
  CreateShortcut "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe"

  ; Add or Remove Programs metadata (per-user, no admin required)
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\vaak-settings.exe,0"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" "$0"
SectionEnd

Section "Uninstall"
  Call un.StopRunningVaak

  ; Remove startup entry if enabled
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "vaak"

  ; Remove installed binaries and shortcuts
  Delete "$INSTDIR\vaak.exe"
  Delete "$INSTDIR\vaak-settings.exe"
  Delete "$INSTDIR\vaak-stt-onnx.exe"
  Delete "$INSTDIR\DirectML.dll"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}\Uninstall ${APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${APP_NAME}"

  DeleteRegKey HKCU "${UNINST_KEY}"

  ; Ask before removing user settings, dictionary, history, and downloaded models
  IfSilent +3 0
  MessageBox MB_YESNO|MB_ICONQUESTION "Remove your vaak settings, dictionary, history, and downloaded models in $APPDATA\vaak?" IDNO +2
    RMDir /r "$APPDATA\vaak"
SectionEnd
