; O app em Electron se instalava noutra pasta e noutra chave. Sem isto quem atualiza
; ficaria com os dois. A biblioteca não mora em nenhuma delas.
!define ELECTRON "bae0ff8e-caab-5f95-bcad-c88f205d4aaa"
Section
  ReadRegStr $R1 HKCU "Software\${ELECTRON}" "InstallLocation"
  ${If} $R1 != ""
  ${AndIf} ${FileExists} "$R1\Uninstall ${PRODUCTNAME}.exe"
    nsis_tauri_utils::KillProcess "${PRODUCTNAME}.exe"
    Pop $R2
    Sleep 500
    ; Com `_?=` ele roda no lugar e dá para esperar, mas não apaga a si mesmo.
    ExecWait '"$R1\Uninstall ${PRODUCTNAME}.exe" /currentuser /S _?=$R1'
    Delete "$R1\Uninstall ${PRODUCTNAME}.exe"
    RMDir "$R1"
  ${EndIf}
SectionEnd
