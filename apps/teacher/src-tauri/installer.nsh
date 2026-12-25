; Lets the computers of the students reach the application (8.6.3).

!macro RemoveLinorRule
  nsExec::ExecToLog '"$SYSDIR\netsh.exe" advfirewall firewall delete rule name="Linor Teacher"'
  Pop $0
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; An update must not add a second rule.
  !insertmacro RemoveLinorRule
  nsExec::ExecToLog '"$SYSDIR\netsh.exe" advfirewall firewall add rule name="Linor Teacher" dir=in action=allow program="$INSTDIR\linor-teacher.exe" protocol=UDP'
  Pop $0
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  !insertmacro RemoveLinorRule
  ; The person asked to delete the data: the keys, the database and the logs (V09C-14).
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RmDir /r "$LOCALAPPDATA\Linor\Teacher"
    RmDir /r "$APPDATA\Linor\Teacher"
    SetShellVarContext all
  ${EndIf}
!macroend
