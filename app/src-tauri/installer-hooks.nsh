; Hooks of the Tauri NSIS installer (bundle > windows > nsis > installerHooks).
; They only ever delete files by name pattern, never a folder with its content: a link (junction)
; the user put in one of these folders is never followed.

; Before the files are copied, when upgrading an install of ours (its exe is there): remove the
; FFmpeg DLLs of that install, so that the DLLs of an older FFmpeg major version (avcodec-62.dll
; next to avcodec-63.dll…) do not stay behind. A first install, in whatever folder, deletes nothing.
!macro NSIS_HOOK_PREINSTALL
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    Delete "$INSTDIR\avcodec-*.dll"
    Delete "$INSTDIR\avformat-*.dll"
    Delete "$INSTDIR\avutil-*.dll"
    Delete "$INSTDIR\avfilter-*.dll"
    Delete "$INSTDIR\avdevice-*.dll"
    Delete "$INSTDIR\swscale-*.dll"
    Delete "$INSTDIR\swresample-*.dll"
    Delete "$INSTDIR\postproc-*.dll"
  ${EndIf}
!macroend

; The template's "Delete app data" box only removes the folders named after the identifier
; ($APPDATA\com.raidtech.captuwured, $LOCALAPPDATA\com.raidtech.captuwured: WebView2 data). The app keeps
; its own data under its product name. On the same condition (box ticked, not an update), remove
; the files the app writes there, by name, and nothing else: anything else that sits there (a
; library folder chosen by the user, say) is never touched. Each folder goes only if then empty.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    ; Settings, profiles (<exe>.toml, written through <file>.part) and the media index.
    Delete "$APPDATA\${PRODUCTNAME}\config.toml"
    Delete "$APPDATA\${PRODUCTNAME}\config.toml.part"
    Delete "$APPDATA\${PRODUCTNAME}\config.toml.bak-*"
    Delete "$APPDATA\${PRODUCTNAME}\library.db"
    Delete "$APPDATA\${PRODUCTNAME}\library.db-wal"
    Delete "$APPDATA\${PRODUCTNAME}\library.db-shm"
    Delete "$APPDATA\${PRODUCTNAME}\library.db-journal"
    Delete "$APPDATA\${PRODUCTNAME}\profiles\*.toml"
    Delete "$APPDATA\${PRODUCTNAME}\profiles\*.part"
    RMDir "$APPDATA\${PRODUCTNAME}\profiles"
    RMDir "$APPDATA\${PRODUCTNAME}"
    ; Thumbnails (<id>-<mtime_ms>.jpg, written through .jpg.part) and logs (app.<date>.log).
    Delete "$LOCALAPPDATA\${PRODUCTNAME}\thumbs\*.jpg"
    Delete "$LOCALAPPDATA\${PRODUCTNAME}\thumbs\*.jpg.part"
    RMDir "$LOCALAPPDATA\${PRODUCTNAME}\thumbs"
    Delete "$LOCALAPPDATA\${PRODUCTNAME}\logs\app.*.log"
    RMDir "$LOCALAPPDATA\${PRODUCTNAME}\logs"
    RMDir "$LOCALAPPDATA\${PRODUCTNAME}"
  ${EndIf}
!macroend
