; Hooks of the Tauri NSIS installer (bundle > windows > nsis > installerHooks).

; Before the files are copied: remove the FFmpeg DLLs of an earlier install, so that the DLLs of an
; older FFmpeg major version (avcodec-62.dll next to avcodec-63.dll…) do not stay behind. Only these
; name patterns, only in the install dir.
!macro NSIS_HOOK_PREINSTALL
  Delete "$INSTDIR\av*-*.dll"
  Delete "$INSTDIR\sw*-*.dll"
  Delete "$INSTDIR\postproc*.dll"
!macroend

; The template's "Delete app data" box only removes the folders named after the identifier
; ($APPDATA\com.raidtech.clipper, $LOCALAPPDATA\com.raidtech.clipper: WebView2 data). The app keeps
; its own data under its product name. On the same condition (box ticked, not an update), remove
; the files and folders the app writes there, by name, and nothing else: a folder chosen by the
; user (a library folder, say) that sits there is never touched. The parents go only if empty.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    ; Settings, profiles and the media index.
    Delete "$APPDATA\${PRODUCTNAME}\config.toml"
    Delete "$APPDATA\${PRODUCTNAME}\config.toml.part"
    Delete "$APPDATA\${PRODUCTNAME}\config.toml.bak-*"
    Delete "$APPDATA\${PRODUCTNAME}\library.db"
    Delete "$APPDATA\${PRODUCTNAME}\library.db-wal"
    Delete "$APPDATA\${PRODUCTNAME}\library.db-shm"
    Delete "$APPDATA\${PRODUCTNAME}\library.db-journal"
    RmDir /r "$APPDATA\${PRODUCTNAME}\profiles"
    RmDir "$APPDATA\${PRODUCTNAME}"
    ; Thumbnails and logs.
    RmDir /r "$LOCALAPPDATA\${PRODUCTNAME}\thumbs"
    RmDir /r "$LOCALAPPDATA\${PRODUCTNAME}\logs"
    RmDir "$LOCALAPPDATA\${PRODUCTNAME}"
  ${EndIf}
!macroend
