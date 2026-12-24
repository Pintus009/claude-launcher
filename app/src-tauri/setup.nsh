; Aggiunte al setup di Tauri (bundle.windows.nsis.installerHooks). Il resto del setup è il modello di tauri-cli.
; Usano le macro e le variabili del modello: ricontrollarle quando si aggiorna tauri-cli.

; Prima di sostituire l'exe se ne tiene una copia, per il caso in cui il setup si fermi a metà.
!macro NSIS_HOOK_PREINSTALL
  Delete "$INSTDIR\${MAINBINARYNAME}.old"
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    CopyFiles /SILENT "$INSTDIR\${MAINBINARYNAME}.exe" "$INSTDIR\${MAINBINARYNAME}.old"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  Delete "$INSTDIR\${MAINBINARYNAME}.old"

  ; Fino alla 5.2.0 Installa.cmd metteva l'exe qui: resterebbe una seconda copia, vecchia e mai aggiornata.
  ; Se la cartella è quella scelta per questa installazione, l'exe è quello appena messo: non si tocca.
  StrCpy $R8 "$LOCALAPPDATA\Programs\${PRODUCTNAME}"
  ${If} $INSTDIR != $R8
  ${AndIf} ${FileExists} "$R8\Claude-Launcher.exe"
    !insertmacro CheckIfAppIsRunning "$R8\Claude-Launcher.exe" "${PRODUCTNAME}"
    Delete "$R8\Claude-Launcher.exe"
    ${IfNot} ${FileExists} "$R8\Claude-Launcher.exe"
      !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$R8\Claude-Launcher.exe"
      Pop $0
      ${If} $0 = 1
        !insertmacro SetShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
      ${EndIf}
      !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$R8\Claude-Launcher.exe"
      Pop $0
      ${If} $0 = 1
        !insertmacro SetShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
      ${EndIf}
      RMDir "$R8" ; solo se è vuota
    ${EndIf}
  ${EndIf}
!macroend

; Disinstallando, nelle impostazioni di Claude Code torna la barra che c'era prima. Aggiornando no.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --togli-barra'
  ${EndIf}
!macroend

; Setup fermato a metà: torna l'exe di prima e, se era un aggiornamento, il launcher si riapre.
; Questo file è incluso prima che il modello definisca i suoi nomi e carichi i suoi plugin: qui servono nomi scritti per esteso.
Function .onInstFailed
  ${If} ${FileExists} "$INSTDIR\claude-launcher.old"
    Delete "$INSTDIR\claude-launcher.exe"
    ${IfNot} ${FileExists} "$INSTDIR\claude-launcher.exe"
      Rename "$INSTDIR\claude-launcher.old" "$INSTDIR\claude-launcher.exe"
    ${EndIf}
    Delete "$INSTDIR\claude-launcher.old"
  ${EndIf}
  ${GetOptions} $CMDLINE "/R" $R0
  ${IfNot} ${Errors}
  ${AndIf} ${FileExists} "$INSTDIR\claude-launcher.exe"
    Exec '"$INSTDIR\claude-launcher.exe"'
  ${EndIf}
FunctionEnd
