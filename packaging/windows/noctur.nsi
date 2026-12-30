; Noctur's installer for Windows, built on the Mac by scripts/package-windows.sh with makensis:
;   makensis -DVERSION=1.6.0 -DNUMBERS=1.6.0 -DBUILD=154 -DSTAGE=<folder> -DICON=<icon.ico> \
;     -DFILES=<files.nsh> -DOUT=<installer.exe> noctur.nsi
; VERSION is the version's name ("1.6.0-beta.1" for a beta), NUMBERS its numbers, which the file version needs.
; FILES holds the macro EachFile, which inserts the macro it is given once for every file that is installed.
;
; It installs for all users into C:\Program Files\Noctur, without a choice of folder: only administrators can
; write there, so the launcher the administrator task runs, and the app it starts, cannot be replaced by a
; program of the user. Noctur 1.5 found on the computer is uninstalled first with its
; own uninstaller, keeping its data folder, which 1.6 takes over. The installer makes the
; administrator task (Noctur.exe --renew-tasks), so the first start asks nothing.
;
; The update helper runs it as "/S --updated": silent, as an update. 1.5's adds "--force-run", for the app to be
; opened when done; 1.6's opens it itself. A silent installation that gives up ends with exit code 2.

Unicode true
ManifestDPIAware true
RequestExecutionLevel admin
SetCompressor /SOLID lzma

!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh
!include WordFunc.nsh
!include x64.nsh
!include "${FILES}"

!define APP "Noctur"
!define EXE "Noctur.exe"
!define UNINSTALLER "Uninstall Noctur.exe"
; Beside the install folder, on the same disk and with the same rights: where the app keeps an update until it is
; installed, and where the new files wait and the replaced ones go.
!define UPDATES "$INSTDIR Update"
!define NEW "${UPDATES}\new"
!define OLD "${UPDATES}\old"
; The 64-bit PowerShell: the installer is a 32-bit program, and the 32-bit PowerShell it would start by name
; cannot read the paths of 64-bit programs, so it would not find Noctur running.
!define POWERSHELL "$WINDIR\sysnative\WindowsPowerShell\v1.0\powershell.exe"
; The entry in Settings, Apps, under Noctur 1.5's key, which electron-builder names after the app id
; app.noctur.desktop: 1.5's installer, going back from 1.6, finds 1.6 there, runs its uninstaller and writes
; its own entry in its place, so there is one entry either way. NSIS_MARK tells 1.6's entry from 1.5's.
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\a1ee9d6a-8e4c-5e4b-836d-c5beddae35a8"
!define NSIS_MARK "NocturInstaller"
; Noctur 1.5's folder entry, also electron-builder's.
!define OLD_INSTALL_KEY "Software\a1ee9d6a-8e4c-5e4b-836d-c5beddae35a8"

Name "${APP}"
OutFile "${OUT}"
InstallDir "$PROGRAMFILES64\${APP}"
BrandingText "${APP} ${VERSION}"
VIProductVersion "${NUMBERS}.${BUILD}"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "CompanyName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} installer"
VIAddVersionKey "FileVersion" "${NUMBERS}.${BUILD}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright © 2026 Noctur. GPL-3.0."

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION OpenNoctur
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"
!insertmacro MUI_LANGUAGE "SimpChinese"

; The first file that could not be replaced.
Var failed
Var updated
Var forceRun
; Whether Noctur 1.5, about to be uninstalled, started at login, and whether it had a shortcut on the desktop.
Var atLogin
Var onDesktop

LangString StillRunning ${LANG_ENGLISH} "Noctur is running. Quit it from its icon by the clock, then press Retry."
LangString StillRunning ${LANG_RUSSIAN} "Noctur запущен. Выйдите из него через значок у часов и нажмите «Повтор»."
LangString StillRunning ${LANG_SIMPCHINESE} "Noctur 正在运行。请通过任务栏时钟旁的图标将其退出，然后点击“重试”。"
LangString OldStays ${LANG_ENGLISH} "Noctur 1.5 could not be uninstalled. Quit it and press Retry, or cancel and uninstall it from Settings, Apps."
LangString OldStays ${LANG_RUSSIAN} "Не удалось удалить Noctur 1.5. Выйдите из него и нажмите «Повтор» или отмените и удалите его в Параметрах, Приложения."
LangString OldStays ${LANG_SIMPCHINESE} "无法卸载 Noctur 1.5。请退出 Noctur 1.5 后点击“重试”，或取消安装，并在“设置 > 应用”中将其卸载。"
LangString FileHeld ${LANG_ENGLISH} "Noctur was not installed: another program is using $failed. Close that program and press Retry."
LangString FileHeld ${LANG_RUSSIAN} "Noctur не установлен: файл $failed занят другой программой. Закройте её и нажмите «Повтор»."
LangString FileHeld ${LANG_SIMPCHINESE} "未能安装 Noctur：$failed 正被其他程序占用。请关闭该程序，然后点击“重试”。"
LangString Only64 ${LANG_ENGLISH} "Noctur needs 64-bit Windows."
LangString Only64 ${LANG_RUSSIAN} "Для Noctur нужна 64-разрядная Windows."
LangString Only64 ${LANG_SIMPCHINESE} "Noctur 需要 64 位 Windows。"

; Any program of the user can set the user's environment variables, and this program's children, which run as
; administrator too, get them. Some make a .NET program such as PowerShell load a library or a module from a
; place such a program can write to, so they go before the first one is started. The app and its launcher do the
; same (crates/noctur-core/src/platform/environment.rs).
!macro CleanEnvironment un
Function ${un}CleanEnvironment
  System::Call 'kernel32::GetEnvironmentStringsW() p .r0'
  StrCpy $1 $0
  ${Do}
    ; "NAME=value" one after the other, and an empty text after the last.
    System::Call 'kernel32::lstrlenW(p r1) i .r2'
    ${If} $2 == 0
      ${ExitDo}
    ${EndIf}
    System::Call 'kernel32::lstrcpynW(w .r3, p r1, i ${NSIS_MAX_STRLEN})'
    IntOp $1 $1 + $2
    IntOp $1 $1 + $2
    IntOp $1 $1 + 2
    StrCpy $4 $3 4
    StrCpy $5 $3 7
    StrCpy $6 $3 8
    StrCpy $7 $3 18
    ${If} $4 == "COR_"
    ${OrIf} $5 == "DOTNET_"
    ${OrIf} $6 == "COMPlus_"
    ${OrIf} $6 == "CORECLR_"
    ${OrIf} $7 == "APPDOMAIN_MANAGER_"
      ${WordFind} $3 "=" "+1" $4
      System::Call 'kernel32::SetEnvironmentVariableW(w r4, p 0)'
    ${EndIf}
  ${Loop}
  System::Call 'kernel32::FreeEnvironmentStringsW(p r0)'
  System::Call 'kernel32::SetEnvironmentVariableW(w "SystemRoot", w "$WINDIR")'
  System::Call 'kernel32::SetEnvironmentVariableW(w "windir", w "$WINDIR")'
  System::Call 'kernel32::SetEnvironmentVariableW(w "PSModulePath", w "$WINDIR\System32\WindowsPowerShell\v1.0\Modules")'
FunctionEnd
!macroend
!insertmacro CleanEnvironment ""
!insertmacro CleanEnvironment "un."

; Takes back the system proxy or PAC address that a Noctur which could not end by itself left behind: one on this
; computer where nothing answers any more, for every account that is signed in, as each can have a Noctur open.
; Another program's that runs is left alone, and so is any PAC address that does not have the form of Noctur's (crates/noctur-core/src/sysproxy/pac.rs).
!macro TakeBackProxy un
Function ${un}TakeBackProxy
  nsExec::Exec `"${POWERSHELL}" -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "function Gone($$port) { try { (New-Object Net.Sockets.TcpClient).Connect('127.0.0.1', $$port); $$false } catch { $$true } }; foreach ($$u in Get-ChildItem Registry::HKEY_USERS | Where-Object { $$_.PSChildName -match '^S-1-5-21-[\d-]+$$' }) { $$k = $$u.PSPath + '\Software\Microsoft\Windows\CurrentVersion\Internet Settings'; $$p = Get-ItemProperty $$k -ErrorAction SilentlyContinue; if ($$p.ProxyServer -match '^127\.0\.0\.1:(\d+)$$' -and (Gone $$Matches[1])) { Set-ItemProperty $$k -Name ProxyEnable -Value 0 }; if ($$p.AutoConfigURL -match '^http://127\.0\.0\.1:(\d{5})/([0-9a-f]{32}/)?pac$$' -and (Gone $$Matches[1])) { Remove-ItemProperty $$k -Name AutoConfigURL } }"`
  Pop $2
FunctionEnd
!macroend
!insertmacro TakeBackProxy ""
!insertmacro TakeBackProxy "un."

; Waits until no program from the install folder runs (the app and its core). Noctur 1.6 is asked to quit
; first; for what still runs (1.5, or a 1.6 that does not answer), by hand the user is asked to quit Noctur,
; and silently whatever still runs from there is stopped after 20 seconds. The script's exit code is the number of programs still running.
!macro CloseNoctur un
Function ${un}CloseNoctur
  ; Noctur 1.6 ends cleanly on a close request to its hidden window "NocturSession": its core stops and the
  ; proxy it set goes. A few tries, for more than one copy; whatever still runs after that is handled below.
  StrCpy $3 0
  close:
    FindWindow $2 "NocturSession"
    ${If} $2 != 0
    ${AndIf} $3 < 5
      SendMessage $2 ${WM_CLOSE} 0 0 /TIMEOUT=10000
      IntOp $3 $3 + 1
      Sleep 500
      Goto close
    ${EndIf}
  again:
    ${If} ${Silent}
      StrCpy $1 20
    ${Else}
      StrCpy $1 5
    ${EndIf}
    StrCpy $0 "$$d = '$INSTDIR\'; $$end = (Get-Date).AddSeconds($1); do { $$p = @(Get-Process | Where-Object { $$_.Path -and $$_.Path.StartsWith($$d, 'OrdinalIgnoreCase') }); if ($$p.Count -eq 0) { exit 0 }; Start-Sleep -Milliseconds 500 } while ((Get-Date) -lt $$end); exit $$p.Count"
    nsExec::Exec '"${POWERSHELL}" -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$0"'
    Pop $2
    ${If} $2 == "0"
      Return
    ${EndIf}
    ${If} ${Silent}
      ; The app first: stopped after its core, it would start the core again. Stopped this way Noctur cannot
      ; take back the system proxy it set.
      nsExec::Exec `"${POWERSHELL}" -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$all = { Get-Process | Where-Object { $$_.Path -and $$_.Path.StartsWith('$INSTDIR\', 'OrdinalIgnoreCase') } }; & $$all | Where-Object { $$_.Name -eq 'Noctur' } | Stop-Process -Force; Start-Sleep 1; & $$all | Stop-Process -Force"`
      Pop $2
      Call ${un}TakeBackProxy
      Return
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(StillRunning)" IDRETRY again
    Abort
FunctionEnd
!macroend
!insertmacro CloseNoctur ""
!insertmacro CloseNoctur "un."

; Puts a new file in place and the old one aside; both are renamed, so neither is ever half written. After a
; failure the rest is left.
!macro Replace file
  ${If} $failed == ""
    ${GetParent} "${OLD}\${file}" $0
    CreateDirectory "$0"
    ${GetParent} "$INSTDIR\${file}" $0
    CreateDirectory "$0"
    ClearErrors
    ${If} ${FileExists} "$INSTDIR\${file}"
      Rename "$INSTDIR\${file}" "${OLD}\${file}"
    ${EndIf}
    ; Fails too when the old file is still there.
    Rename "${NEW}\${file}" "$INSTDIR\${file}"
    ${If} ${Errors}
      StrCpy $failed "${file}"
    ${EndIf}
  ${EndIf}
!macroend

; Undoes Replace.
!macro PutBack file
  ${IfNot} ${FileExists} "${NEW}\${file}"
    Rename "$INSTDIR\${file}" "${NEW}\${file}"
  ${EndIf}
  ${If} ${FileExists} "${OLD}\${file}"
    Rename "${OLD}\${file}" "$INSTDIR\${file}"
  ${EndIf}
!macroend

; Finds out whether a file could be replaced, and changes nothing.
!macro Try file
  ${If} $failed == ""
  ${AndIf} ${FileExists} "$INSTDIR\${file}"
    ClearErrors
    Rename "$INSTDIR\${file}" "$INSTDIR\${file}.try"
    ${If} ${Errors}
      StrCpy $failed "${file}"
    ${Else}
      Rename "$INSTDIR\${file}.try" "$INSTDIR\${file}"
    ${EndIf}
  ${EndIf}
!macroend

; Noctur 1.5 is uninstalled before the new files take their places, so there would be nothing to go back to: a file
; that is held ends the installation here, while 1.5 is whole.
Function WaitForFiles
  StrCpy $R1 0
  retry:
    StrCpy $failed ""
    !insertmacro EachFile Try
    ${If} $failed == ""
      Return
    ${EndIf}
    IntOp $R1 $R1 + 1
    ${If} $R1 < 10
      Sleep 1000
      Goto retry
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(FileHeld)" /SD IDCANCEL IDRETRY retry
    Abort "$(FileHeld)"
FunctionEnd

; Every file of the new version takes the place of the old one, or none does: a program that holds one, such as a
; scanner, would otherwise leave a mix of two versions, with the old launcher or core running as administrator.
Function ReplaceFiles
  StrCpy $R1 0
  retry:
    StrCpy $failed ""
    !insertmacro EachFile Replace
    ${If} $failed == ""
      Return
    ${EndIf}
    !insertmacro EachFile PutBack
    IntOp $R1 $R1 + 1
    ${If} $R1 < 10
      Sleep 1000
      Goto retry
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(FileHeld)" /SD IDCANCEL IDRETRY retry
    Abort "$(FileHeld)"
FunctionEnd

; Noctur 1.5, if installed: its own uninstaller removes its files and its entry in Settings, Apps; its data
; folder stays (/KEEP_APP_DATA) and 1.6 takes it over. Its uninstaller also deletes its scheduled tasks (with
; --updated, which would keep them, it stops with exit code 2 and uninstalls nothing), so whether 1.5 started
; at login is noted first and the app makes that task again.
Function RemoveNoctur15
  ReadRegStr $1 HKLM "${UNINSTALL_KEY}" "UninstallString"
  ReadRegStr $2 HKLM "${OLD_INSTALL_KEY}" "InstallLocation"
  ReadRegStr $3 HKLM "${UNINSTALL_KEY}" "${NSIS_MARK}"
  ${If} $1 == ""
  ${OrIf} $2 == ""
  ${OrIf} $3 != ""
    Return
  ${EndIf}
  Call WaitForFiles
  nsExec::Exec '"$SYSDIR\schtasks.exe" /query /tn "noctur"'
  Pop $3
  ${If} $3 == "0"
    StrCpy $atLogin 1
  ${EndIf}
  ; Its uninstaller removes the shortcut, and an update makes none by itself.
  SetShellVarContext current
  ${If} ${FileExists} "$DESKTOP\${APP}.lnk"
    StrCpy $onDesktop 1
  ${EndIf}
  SetShellVarContext all
  ${If} ${FileExists} "$DESKTOP\${APP}.lnk"
    StrCpy $onDesktop 1
  ${EndIf}
  StrCpy $4 0
  retry:
    IntOp $4 $4 + 1
    ClearErrors
    ExecWait '$1 /S /KEEP_APP_DATA _?=$2' $3
    ${If} ${Errors}
    ${OrIf} $3 != "0"
      ; It closes the app first, and the app can still hold its files for a moment.
      ${If} $4 < 5
        Sleep 1000
        Goto retry
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(OldStays)" /SD IDCANCEL IDRETRY retry
      Abort "$(OldStays)"
    ${EndIf}
  ; Run in place (_?=), the uninstaller cannot delete itself.
  Delete "$2\Uninstall Noctur.exe"
  RMDir "$2"
FunctionEnd

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "$(Only64)" /SD IDOK
    Abort
  ${EndIf}
  SetRegView 64
  SetShellVarContext all
  Call CleanEnvironment
  ${GetParameters} $R0
  StrCpy $updated 0
  StrCpy $forceRun 0
  StrCpy $atLogin 0
  StrCpy $onDesktop 0
  ClearErrors
  ${GetOptions} $R0 "--updated" $R1
  ${IfNot} ${Errors}
    StrCpy $updated 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "--force-run" $R1
  ${IfNot} ${Errors}
    StrCpy $forceRun 1
  ${EndIf}
FunctionEnd

Function OpenNoctur
  Exec '"$INSTDIR\${EXE}"'
FunctionEnd

Section "Noctur"
  ; All of the new version first, while the old one is whole and may still run: a full disk ends it here.
  RMDir /r "${NEW}"
  RMDir /r "${OLD}"
  SetOutPath "${NEW}"
  AllowSkipFiles off
  File /r "${STAGE}\*.*"
  WriteUninstaller "${NEW}\${UNINSTALLER}"
  SetOutPath "${UPDATES}"
  Call CloseNoctur
  Call RemoveNoctur15
  Call ReplaceFiles
  SetOutPath "$INSTDIR"
  RMDir /r "${NEW}"
  RMDir /r "${OLD}"
  ; Stays while it holds an update.
  RMDir "${UPDATES}"

  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "Publisher" "${APP}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${EXE},0"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\${UNINSTALLER}"'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINSTALLER}" /S'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "${NSIS_MARK}" "${VERSION}"
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "EstimatedSize" $0

  ; Links that open Noctur, as 1.5's.
  !macro Scheme name
    WriteRegStr HKLM "Software\Classes\${name}" "" "URL:${name}"
    WriteRegStr HKLM "Software\Classes\${name}" "URL Protocol" ""
    WriteRegStr HKLM "Software\Classes\${name}\DefaultIcon" "" "$INSTDIR\${EXE},0"
    WriteRegStr HKLM "Software\Classes\${name}\shell\open\command" "" '"$INSTDIR\${EXE}" "%1"'
  !macroend
  !insertmacro Scheme "noctur"
  !insertmacro Scheme "clash"
  !insertmacro Scheme "mihomo"

  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}"
  ${If} $updated == 0
  ${OrIf} $onDesktop == 1
    CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}"
  ${EndIf}

  ; The administrator task, so that the first start asks nothing; the app keeps it pointing here.
  ${If} $atLogin == 1
    nsExec::ExecToLog '"$INSTDIR\${EXE}" --renew-tasks --start-at-login'
  ${Else}
    nsExec::ExecToLog '"$INSTDIR\${EXE}" --renew-tasks'
  ${EndIf}
  Pop $0
SectionEnd

Function .onInstSuccess
  ${If} $forceRun == 1
    Call OpenNoctur
  ${EndIf}
FunctionEnd

; Also after Abort, with which a silent installation ends with exit code 2.
Function .onInstFailed
  SetOutPath "${UPDATES}"
  RMDir /r "${NEW}"
FunctionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all
  Call un.CleanEnvironment
  ${GetParameters} $R0
  StrCpy $updated 0
  ClearErrors
  ${GetOptions} $R0 "--updated" $R1
  ${IfNot} ${Errors}
    StrCpy $updated 1
  ${EndIf}
FunctionEnd

; Removes the program, its downloaded cores, its links, its tasks and its firewall rules. The data folder in
; the user's AppData stays, as in 1.5.
;
; With --updated it is Noctur 1.5's installer that runs it, going back from 1.6, and the tasks and firewall
; rules stay. Both tasks, "noctur" at login and "noctur-run", through which 1.5 opens as administrator, are pointed
; at 1.5's launcher in the data folder, as 1.5 writes them: 1.5 only checks that they are there, and with one
; that starts 1.6's launcher, removed here, it would not open at all. 1.5 puts its launcher in the data folder at
; each start, so if it is not there yet (1.6 was installed without 1.5 before it), a login before 1.5's first
; start starts nothing.
Section "Uninstall"
  Call un.CloseNoctur
  Call un.TakeBackProxy
  ${If} $updated == 1
    ; \" is a quote that reaches PowerShell.
    nsExec::Exec `"${POWERSHELL}" -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$$l = Join-Path $$env:APPDATA 'noctur\tasks\noctur-run.exe'; $$a = New-ScheduledTaskAction -Execute ('\"' + $$l + '\"') -Argument '\"$INSTDIR\${EXE}\"'; foreach ($$n in 'noctur', 'noctur-run') { if (Get-ScheduledTask -TaskName $$n -ErrorAction SilentlyContinue) { Set-ScheduledTask -TaskName $$n -Action $$a | Out-Null } }"`
    Pop $0
  ${Else}
    nsExec::Exec '"$SYSDIR\schtasks.exe" /delete /tn "noctur-run" /f'
    Pop $0
    nsExec::Exec '"$SYSDIR\schtasks.exe" /delete /tn "noctur" /f'
    Pop $0
    nsExec::Exec `"${POWERSHELL}" -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "Remove-NetFirewallRule -Group 'Noctur' -ErrorAction SilentlyContinue; Remove-NetFirewallRule -DisplayName 'noctur','noctur mihomo','noctur mihomo-alpha' -ErrorAction SilentlyContinue"`
    Pop $0
  ${EndIf}
  ; Also the user's own entries, which 1.5 wrote for the same program.
  !macro RemoveScheme name
    ReadRegStr $0 HKLM "Software\Classes\${name}\shell\open\command" ""
    ${If} $0 == '"$INSTDIR\${EXE}" "%1"'
      DeleteRegKey HKLM "Software\Classes\${name}"
    ${EndIf}
    ReadRegStr $0 HKCU "Software\Classes\${name}\shell\open\command" ""
    ${If} $0 == '"$INSTDIR\${EXE}" "%1"'
      DeleteRegKey HKCU "Software\Classes\${name}"
    ${EndIf}
  !macroend
  !insertmacro RemoveScheme "noctur"
  !insertmacro RemoveScheme "clash"
  !insertmacro RemoveScheme "mihomo"
  Delete "$SMPROGRAMS\${APP}.lnk"
  Delete "$DESKTOP\${APP}.lnk"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\app.noctur.desktop"
  DeleteRegKey HKLM "${UNINSTALL_KEY}"
  RMDir /r "$INSTDIR"
  RMDir /r "${UPDATES}"
SectionEnd
