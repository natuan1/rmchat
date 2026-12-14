; RMChat Setup — NSIS, chạy bằng: (cd dist && makensis rmchat.nsi)
; → RMChat-Setup-<ver>-x64.exe
; Cài vào %LOCALAPPDATA%\Programs\RMChat, shortcut Start Menu + Desktop,
; gỡ qua Uninstall.exe (dữ liệu người dùng trong %APPDATA%\rmchat giữ lại).

!define APPNAME "RMChat"
!define VERSION "0.5.2"
!define UNINSTKEY "RMChat"

Name "${APPNAME} ${VERSION}"
OutFile "RMChat-Setup-${VERSION}-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\${APPNAME}"
InstallDirRegKey HKCU "Software\${UNINSTKEY}" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Unicode true

VIProductVersion "0.5.2.0"
VIAddVersionKey /LANG=1033 ProductName "${APPNAME}"
VIAddVersionKey /LANG=1033 FileDescription "${APPNAME} Setup"
VIAddVersionKey /LANG=1033 ProductVersion "${VERSION}"
VIAddVersionKey /LANG=1033 FileVersion "${VERSION}.0"
VIAddVersionKey /LANG=1033 LegalCopyright "MIT License"

Page directory
Page instfiles

Section ""
	SetOutPath "$INSTDIR"
	File /oname=${APPNAME}.exe "..\target\x86_64-pc-windows-gnu\release\rmchat.exe"
	WriteUninstaller "$INSTDIR\Uninstall.exe"

	; Shortcut Start Menu + Desktop
	CreateDirectory "$SMPROGRAMS\${APPNAME}"
	CreateShortCut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\${APPNAME}.exe"
	CreateShortCut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${APPNAME}.exe"

	; Gỡ qua Settings > Apps
	WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "DisplayName" "${APPNAME}"
	WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "DisplayVersion" "${VERSION}"
	WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "Publisher" "Indie Vibe"
	WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "DisplayIcon" "$INSTDIR\${APPNAME}.exe"
	WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "InstallLocation" "$INSTDIR"
	WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "UninstallString" "$INSTDIR\Uninstall.exe"
	WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "NoModify" 1
	WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
	Delete "$INSTDIR\${APPNAME}.exe"
	Delete "$INSTDIR\Uninstall.exe"
	RMDir "$INSTDIR"
	Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
	RMDir "$SMPROGRAMS\${APPNAME}"
	Delete "$DESKTOP\${APPNAME}.lnk"
	DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${UNINSTKEY}"
	DeleteRegKey HKCU "Software\${UNINSTKEY}"
	; Dữ liệu người dùng (%APPDATA%\rmchat, %LOCALAPPDATA%\rmchat) giữ nguyên.
SectionEnd
