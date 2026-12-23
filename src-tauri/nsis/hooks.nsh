; Start Up Notch — NSIS installer/uninstaller hooks (Tauri v2).

!macro NSIS_HOOK_POSTUNINSTALL
  ; Cleanly remove the per-user "Start with Windows" Registry entry if present,
  ; so uninstalling never leaves an orphan autostart value behind.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "StartUpNotch"
  ClearErrors
!macroend
