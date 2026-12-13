; Hooks of the Tauri NSIS installer (bundle > windows > nsis > installerHooks).
;
; The template's "Delete app data" box only removes the folders named after the identifier
; ($APPDATA\com.raidtech.clipper, $LOCALAPPDATA\com.raidtech.clipper: WebView2 data). The app keeps
; its own data under its product name: settings, profiles and the media index in
; %APPDATA%\Raidtech Clipper, thumbnails and logs in %LOCALAPPDATA%\Raidtech Clipper. Remove them on
; the same condition (box ticked, not an update). The clips and screenshots themselves (the library
; folder, %USERPROFILE%\Videos\Raidtech Clipper by default) are never touched.

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "$APPDATA\${PRODUCTNAME}"
    RmDir /r "$LOCALAPPDATA\${PRODUCTNAME}"
  ${EndIf}
!macroend
