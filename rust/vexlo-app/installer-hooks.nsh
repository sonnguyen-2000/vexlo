; Hooks of the Tauri installer.
; The Electron version of Vexlo (electron-builder installer, same product) is removed first, KEEPING the data in %APPDATA%\Vexlo:
; its uninstaller is started with --updated, which is the flag that tells it not to delete settings and the download list.

!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $R1 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\dev.vexlo.app" "InstallLocation"
  ${If} $R1 != ""
  ${AndIf} ${FileExists} "$R1\Uninstall Vexlo.exe"
    nsExec::Exec 'taskkill /F /T /IM "Vexlo.exe"'
    Sleep 800
    ExecWait '"$R1\Uninstall Vexlo.exe" /S --updated _?=$R1'
    Delete "$R1\Uninstall Vexlo.exe"
    RMDir /r "$R1"
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\dev.vexlo.app"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
!macroend

; Stop a running Vexlo (it lives in the tray) so its files are not locked, and remove the browser pairing entries.
!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec 'taskkill /F /T /IM "Vexlo.exe"'
  nsExec::Exec 'taskkill /F /T /IM "vexlo-host.exe"'
  Sleep 800
  DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\dev.vexlo.host"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\dev.vexlo.host"
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\dev.vexlo.host"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
!macroend
