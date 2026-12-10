; Nib's installer hooks (see bundle.windows.nsis.installerHooks).

; When updating, the stock installer keeps an existing shortcut that already
; points at Nib.exe and doesn't rewrite its AppUserModelID. Nib's ID changed
; in 0.2.2, and Windows groups the app's windows and Start entry by that ID,
; so stamp the current one onto Nib's shortcuts.
!macro NSIS_HOOK_POSTINSTALL
  ${If} ${FileExists} "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  ${EndIf}
  ${If} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
    !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
  ${EndIf}
!macroend
