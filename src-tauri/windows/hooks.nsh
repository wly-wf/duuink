!macro NSIS_HOOK_PREINSTALL
  ; Close the resident tray app (including legacy binary name on upgrade) and any helper subprocesses before replacing files.
  nsExec::Exec 'taskkill /IM "${MAINBINARYNAME}.exe" /F /T'
  Pop $0
  nsExec::Exec 'taskkill /IM "translator.exe" /F /T'
  Pop $0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; GNU/MinGW builds dynamically link WebView2Loader.dll; bundle it when present
  ; alongside the release binary (automatically skipped for MSVC static builds).
  !searchreplace _WEBVIEW2LOADER_SRC "${MAINBINARYSRCPATH}" "\${MAINBINARYNAME}.exe" "\WebView2Loader.dll"
  !if /FileExists "${_WEBVIEW2LOADER_SRC}"
    SetOutPath "$INSTDIR"
    File "${_WEBVIEW2LOADER_SRC}"
  !endif
  !undef _WEBVIEW2LOADER_SRC
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Close the resident tray app and any helper subprocesses before removing files.
  nsExec::Exec 'taskkill /IM "${MAINBINARYNAME}.exe" /F /T'
  Pop $0
  ; Clear Windows Credential Manager entries only on full uninstall when deleting app data.
  ; Must run before WebView2Loader.dll is removed so the binary can load on GNU builds.
  ${If} $UpdateMode <> 1
    ${If} $DeleteAppDataCheckboxState = 1
      IfFileExists "$INSTDIR\${MAINBINARYNAME}.exe" 0 +3
        nsExec::Exec '"$INSTDIR\${MAINBINARYNAME}.exe" --cleanup-credentials'
        Pop $0
    ${EndIf}
  ${EndIf}
  Delete "$INSTDIR\WebView2Loader.dll"
!macroend
