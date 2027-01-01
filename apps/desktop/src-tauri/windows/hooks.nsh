; Adds the command to the user's PATH, and the app to "Open with" for the same
; files as in tauri.conf.json. It does not become the default for any of them.
!define APP "Software\Classes\Applications\plainview-app.exe"

!macro UPDATE_PATH action
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$INSTDIR\path.ps1" ${action} "$INSTDIR"'
  Pop $0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro UPDATE_PATH add
  ; The short command, if the app added it to an earlier version.
  ReadRegStr $0 SHCTX "${MANUPRODUCTKEY}" "ShortCommand"
  ${If} $0 == "1"
  ${OrIf} ${FileExists} "$INSTDIR\pv.exe"
    CopyFiles /SILENT "$INSTDIR\plainview.exe" "$INSTDIR\pv.exe"
  ${EndIf}
  DeleteRegValue SHCTX "${MANUPRODUCTKEY}" "ShortCommand"
  WriteRegStr SHCTX "${APP}" "FriendlyAppName" "plainview"
  WriteRegStr SHCTX "${APP}\shell\open\command" "" '"$INSTDIR\plainview-app.exe" "%1"'
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".txt" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".md" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".log" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".json" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".jsonc" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".yaml" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".yml" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".toml" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".ini" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".conf" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".env" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".js" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".mjs" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".cjs" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".ts" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".mts" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".cts" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".jsx" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".tsx" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".vue" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".svelte" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".css" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".scss" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".html" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".xml" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".rs" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".go" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".py" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".rb" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".php" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".java" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".kt" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".swift" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".c" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".h" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".cc" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".cpp" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".hpp" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".cs" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".sh" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".zsh" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".bash" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".fish" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".sql" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".lua" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".zig" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".ex" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".exs" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".diff" ""
  WriteRegStr SHCTX "${APP}\SupportedTypes" ".patch" ""
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; An update uninstalls the old version first, and adds everything again.
  !insertmacro UPDATE_PATH remove
  ${If} ${FileExists} "$INSTDIR\pv.exe"
    WriteRegStr SHCTX "${MANUPRODUCTKEY}" "ShortCommand" "1"
    Delete "$INSTDIR\pv.exe"
  ${EndIf}
  DeleteRegKey SHCTX "${APP}"
!macroend
