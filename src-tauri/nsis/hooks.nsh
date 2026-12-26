; Start Up Notch — NSIS installer/uninstaller hooks (Tauri v2).

!macro NSIS_HOOK_POSTINSTALL
  ; Per-user URL registration. Reject a placeholder character in the installed
  ; path itself; the only substitution must be the quoted "%1" URI argument.
  Push $0
  Push $1
  StrCpy $0 0
  jugaados_path_check:
    StrCpy $1 "$INSTDIR" 1 $0
    StrCmp $1 "%" jugaados_path_done
    StrCmp $1 "" jugaados_register
    IntOp $0 $0 + 1
    Goto jugaados_path_check
  jugaados_register:
    WriteRegStr HKCU "Software\Classes\jugaados\shell\open\command" "" "$\"$INSTDIR\startup.exe$\" $\"%1$\""
    WriteRegStr HKCU "Software\Classes\jugaados" "" "URL:JugaadOS"
    WriteRegStr HKCU "Software\Classes\jugaados" "URL Protocol" ""
  jugaados_path_done:
  Pop $1
  Pop $0
  ClearErrors
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Cleanly remove the per-user "Start with Windows" Registry entry if present,
  ; so uninstalling never leaves an orphan autostart value behind.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "StartUpNotch"
  ; Only remove this protocol if it still points to this installation. A
  ; newer or relocated copy may already own the registration.
  Push $0
  ReadRegStr $0 HKCU "Software\Classes\jugaados\shell\open\command" ""
  StrCmp $0 "$\"$INSTDIR\startup.exe$\" $\"%1$\"" 0 +2
  DeleteRegKey HKCU "Software\Classes\jugaados"
  Pop $0
  ClearErrors
!macroend
