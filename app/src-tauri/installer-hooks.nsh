; Hooks of the Tauri NSIS installer (bundle > windows > nsis > installerHooks).
; They only ever delete files by name pattern, never a folder with its content (no RMDir /r): a
; folder goes only once empty. A folder that is a link (junction, symbolic link: a reparse point)
; is never entered, so nothing is ever deleted through one.
;
; The currentUser install puts the program in $LOCALAPPDATA\Captuwured too (the exe, the FFmpeg
; DLLs, licenses\, uninstall.exe), beside the data of the app (thumbs\, logs\…). No pattern below
; matches a file of the program, and the data hook does nothing during an update.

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

; Stack: a path. Pushes 1 when it is a folder that is not a link, 0 otherwise (absent, a file, a
; junction or a symbolic link). GetFileAttributesW does not follow the link it is given. The
; System plugin is the one of NSIS, already used by the Tauri template.
Function un.CaptuwuredRealDir
  Exch $0
  Push $1
  Push $2
  System::Call 'kernel32::GetFileAttributesW(w r0) i .r1'
  StrCpy $0 0
  ${If} $1 <> -1
    IntOp $2 $1 & 0x10 ; FILE_ATTRIBUTE_DIRECTORY
    ${If} $2 <> 0
      IntOp $2 $1 & 0x400 ; FILE_ATTRIBUTE_REPARSE_POINT
      ${If} $2 = 0
        StrCpy $0 1
      ${EndIf}
    ${EndIf}
  ${EndIf}
  Pop $2
  Pop $1
  Exch $0
FunctionEnd

; Stack: the shares folder. In each share folder (<share id>) that is not a link: the share copy
; (<name>.mp4, written through <name>.mp4.part; <name>.jpg, a screenshot made a JPEG for Discord),
; then the folder if empty.
Function un.CaptuwuredCleanShares
  Exch $0
  Push $1
  Push $2
  Push $3
  FindFirst $1 $2 "$0\*"
  ${DoWhile} $2 != ""
    ${If} $2 != "."
    ${AndIf} $2 != ".."
      Push "$0\$2"
      Call un.CaptuwuredRealDir
      Pop $3
      ${If} $3 = 1
        Delete "$0\$2\*.mp4"
        Delete "$0\$2\*.mp4.part"
        Delete "$0\$2\*.jpg"
        Delete "$0\$2\*.part"
        RMDir "$0\$2"
      ${EndIf}
    ${EndIf}
    FindNext $1 $2
  ${Loop}
  FindClose $1
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; Stack: the editor folder. In each session folder (<token>) that is not a link, left by an app that
; did not close (the app empties it when it starts): the preview proxy, the tracks, the filmstrip
; (each written through <file>.part), then the folder if empty.
Function un.CaptuwuredCleanEditor
  Exch $0
  Push $1
  Push $2
  Push $3
  FindFirst $1 $2 "$0\*"
  ${DoWhile} $2 != ""
    ${If} $2 != "."
    ${AndIf} $2 != ".."
      Push "$0\$2"
      Call un.CaptuwuredRealDir
      Pop $3
      ${If} $3 = 1
        Delete "$0\$2\proxy.mp4"
        Delete "$0\$2\proxy.mp4.part"
        Delete "$0\$2\track-*.m4a"
        Delete "$0\$2\track-*.m4a.part"
        Delete "$0\$2\filmstrip.jpg"
        RMDir "$0\$2"
      ${EndIf}
    ${EndIf}
    FindNext $1 $2
  ${Loop}
  FindClose $1
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; Sets $0 to 1 when `path` is a folder that is not a link (un.CaptuwuredRealDir).
!macro CAPTUWURED_REAL_DIR path
  Push "${path}"
  Call un.CaptuwuredRealDir
  Pop $0
!macroend

; The template's "Delete app data" box only removes the folders named after the identifier
; ($APPDATA\com.raidtech.captuwured, $LOCALAPPDATA\com.raidtech.captuwured: WebView2 data). The app keeps
; its own data under its product name. On the same condition (box ticked, not an update), remove
; the files the app writes there, by name, and nothing else: anything else that sits there (a
; library folder chosen by the user, say) is never touched. Each folder goes only if then empty.
;
; Not removed: the secrets of the shares (Fireshare token and password, keys of the ShareX
; uploaders), kept in the Windows Credential Manager under targets starting with "Captuwured/"
; (crates/clipper-upload/src/secrets.rs). NSIS cannot list them without a plugin of its own; the
; user removes them in « Gestionnaire d'identification » > « Informations d'identification Windows ».
; Nor the clips and screenshots (the library folder, in Videos by default), which are the user's.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    Push $0

    ; %APPDATA%\Captuwured: settings, profiles, index, presets, covers, uploaders.
    !insertmacro CAPTUWURED_REAL_DIR "$APPDATA\${PRODUCTNAME}"
    ${If} $0 = 1
      ; Settings (written through <file>.part; put aside as config.toml.bak-<date>[ (n)] when reset).
      Delete "$APPDATA\${PRODUCTNAME}\config.toml"
      Delete "$APPDATA\${PRODUCTNAME}\config.toml.part"
      Delete "$APPDATA\${PRODUCTNAME}\config.toml.bak-*"
      ; Media index (SQLite and its side files; an unreadable one is put aside as
      ; library.db.corrupt-<date>).
      Delete "$APPDATA\${PRODUCTNAME}\library.db"
      Delete "$APPDATA\${PRODUCTNAME}\library.db-wal"
      Delete "$APPDATA\${PRODUCTNAME}\library.db-shm"
      Delete "$APPDATA\${PRODUCTNAME}\library.db-journal"
      Delete "$APPDATA\${PRODUCTNAME}\library.db.corrupt-*"
      ; Game profiles: <exe>.toml, written through <file>.part.
      !insertmacro CAPTUWURED_REAL_DIR "$APPDATA\${PRODUCTNAME}\profiles"
      ${If} $0 = 1
        Delete "$APPDATA\${PRODUCTNAME}\profiles\*.toml"
        Delete "$APPDATA\${PRODUCTNAME}\profiles\*.part"
        RMDir "$APPDATA\${PRODUCTNAME}\profiles"
      ${EndIf}
      ; Editor presets imported: <name>[ (n)].toml.
      !insertmacro CAPTUWURED_REAL_DIR "$APPDATA\${PRODUCTNAME}\presets"
      ${If} $0 = 1
        Delete "$APPDATA\${PRODUCTNAME}\presets\*.toml"
        Delete "$APPDATA\${PRODUCTNAME}\presets\*.part"
        RMDir "$APPDATA\${PRODUCTNAME}\presets"
      ${EndIf}
      ; Covers of the games: <key>.png|jpg|jpeg|webp, copied through <file>.part.
      !insertmacro CAPTUWURED_REAL_DIR "$APPDATA\${PRODUCTNAME}\covers"
      ${If} $0 = 1
        Delete "$APPDATA\${PRODUCTNAME}\covers\*.png"
        Delete "$APPDATA\${PRODUCTNAME}\covers\*.jpg"
        Delete "$APPDATA\${PRODUCTNAME}\covers\*.jpeg"
        Delete "$APPDATA\${PRODUCTNAME}\covers\*.webp"
        Delete "$APPDATA\${PRODUCTNAME}\covers\*.part"
        RMDir "$APPDATA\${PRODUCTNAME}\covers"
      ${EndIf}
      ; ShareX uploaders imported, their secrets left out: <name>.sxcu, written through .sxcu.part.
      !insertmacro CAPTUWURED_REAL_DIR "$APPDATA\${PRODUCTNAME}\uploaders"
      ${If} $0 = 1
        Delete "$APPDATA\${PRODUCTNAME}\uploaders\*.sxcu"
        Delete "$APPDATA\${PRODUCTNAME}\uploaders\*.sxcu.part"
        RMDir "$APPDATA\${PRODUCTNAME}\uploaders"
      ${EndIf}
      RMDir "$APPDATA\${PRODUCTNAME}"
    ${EndIf}

    ; %LOCALAPPDATA%\Captuwured: caches, logs, share copies, editor sessions (and, with the
    ; currentUser install, the program, already removed by the template at this point).
    !insertmacro CAPTUWURED_REAL_DIR "$LOCALAPPDATA\${PRODUCTNAME}"
    ${If} $0 = 1
      ; Thumbnails: <id>-<mtime_ms>.jpg, written through .jpg.part.
      !insertmacro CAPTUWURED_REAL_DIR "$LOCALAPPDATA\${PRODUCTNAME}\thumbs"
      ${If} $0 = 1
        Delete "$LOCALAPPDATA\${PRODUCTNAME}\thumbs\*.jpg"
        Delete "$LOCALAPPDATA\${PRODUCTNAME}\thumbs\*.jpg.part"
        RMDir "$LOCALAPPDATA\${PRODUCTNAME}\thumbs"
      ${EndIf}
      ; Icons of the games' executables: <key>.png, written through .png.part.
      !insertmacro CAPTUWURED_REAL_DIR "$LOCALAPPDATA\${PRODUCTNAME}\exe-icons"
      ${If} $0 = 1
        Delete "$LOCALAPPDATA\${PRODUCTNAME}\exe-icons\*.png"
        Delete "$LOCALAPPDATA\${PRODUCTNAME}\exe-icons\*.png.part"
        RMDir "$LOCALAPPDATA\${PRODUCTNAME}\exe-icons"
      ${EndIf}
      ; The app's icon in each theme, for its shortcuts: <theme>.ico, written through .ico.part.
      !insertmacro CAPTUWURED_REAL_DIR "$LOCALAPPDATA\${PRODUCTNAME}\icons"
      ${If} $0 = 1
        Delete "$LOCALAPPDATA\${PRODUCTNAME}\icons\*.ico"
        Delete "$LOCALAPPDATA\${PRODUCTNAME}\icons\*.ico.part"
        RMDir "$LOCALAPPDATA\${PRODUCTNAME}\icons"
      ${EndIf}
      ; Logs: app.<YYYY-MM-DD>.log, one a day.
      !insertmacro CAPTUWURED_REAL_DIR "$LOCALAPPDATA\${PRODUCTNAME}\logs"
      ${If} $0 = 1
        Delete "$LOCALAPPDATA\${PRODUCTNAME}\logs\app.*.log"
        RMDir "$LOCALAPPDATA\${PRODUCTNAME}\logs"
      ${EndIf}
      ; Share copies: shares\<share id>\.
      !insertmacro CAPTUWURED_REAL_DIR "$LOCALAPPDATA\${PRODUCTNAME}\shares"
      ${If} $0 = 1
        Push "$LOCALAPPDATA\${PRODUCTNAME}\shares"
        Call un.CaptuwuredCleanShares
        RMDir "$LOCALAPPDATA\${PRODUCTNAME}\shares"
      ${EndIf}
      ; Editor sessions: editor\<token>\.
      !insertmacro CAPTUWURED_REAL_DIR "$LOCALAPPDATA\${PRODUCTNAME}\editor"
      ${If} $0 = 1
        Push "$LOCALAPPDATA\${PRODUCTNAME}\editor"
        Call un.CaptuwuredCleanEditor
        RMDir "$LOCALAPPDATA\${PRODUCTNAME}\editor"
      ${EndIf}
      RMDir "$LOCALAPPDATA\${PRODUCTNAME}"
    ${EndIf}

    Pop $0
  ${EndIf}
!macroend
