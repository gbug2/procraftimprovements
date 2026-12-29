; ProCraft's Windows installer as made on Linux (NSIS), built by package-linux.sh:
;
;   makensis -DVERSION=... -DSTAGE=... -DICON=... -DOUT=... procraft.nsi
;
; For the user alone, in their own programs folder, so that it asks for no administrator. A newer
; one goes over an older one; artworks and settings (AppData\Roaming\ProCraft) are never touched, by
; the uninstaller either.
Unicode true
Target amd64-unicode
!include "MUI2.nsh"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ProCraft"
Name "ProCraft"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\ProCraft"
InstallDirRegKey HKCU "Software\ProCraft" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\ProCraft.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start ProCraft"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section
  SetOutPath "$INSTDIR"
  ; (a running ProCraft holds its .exe: asked to be closed, rather than half replaced)
  again:
  ClearErrors
  Delete "$INSTDIR\ProCraft.exe"
  IfErrors 0 free
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "ProCraft is running. Close it, then try again." /SD IDCANCEL IDRETRY again
  Abort
  free:
  File "${STAGE}/*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\ProCraft.lnk" "$INSTDIR\ProCraft.exe"
  CreateShortcut "$DESKTOP\ProCraft.lnk" "$INSTDIR\ProCraft.exe"
  WriteRegStr HKCU "Software\ProCraft" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "DisplayName" "ProCraft"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\ProCraft.exe"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  ; only what was installed: never the folder with all in it, which may be one the user chose
  !include "${FILES}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\ProCraft.lnk"
  Delete "$DESKTOP\ProCraft.lnk"
  DeleteRegKey HKCU "${KEY}"
  DeleteRegKey HKCU "Software\ProCraft"
SectionEnd
