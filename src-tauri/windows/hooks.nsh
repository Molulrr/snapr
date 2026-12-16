; Snapr - Ergaenzungen zum Tauri-NSIS-Installer
;
; Nach der Installation: Falls Win+Shift+S schon an Snapr uebergeben war, zeigt der
; Eintrag auf die neu installierte .exe (z. B. nach einem Update oder neuem Ordner).
; Vor der Deinstallation: alle Snapr-Eintraege in der Registry entfernen, damit
; Win+Shift+S wieder beim Snipping Tool landet und kein Autostart uebrig bleibt.

!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $0 HKCU "Software\Classes\Snapr.ScreenClip\shell\open\command" ""
  StrCmp $0 "" snapr_skip_screenclip
    WriteRegStr HKCU "Software\Classes\Snapr.ScreenClip\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" --screenclip "%1"'
  snapr_skip_screenclip:
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Win+Shift+S (ms-screenclip) zurueckgeben
  DeleteRegKey HKCU "Software\Classes\Snapr.ScreenClip"
  DeleteRegKey HKCU "Software\Snapr"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Snapr"
  ; Autostart entfernen
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Snapr"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "snapr"
!macroend
