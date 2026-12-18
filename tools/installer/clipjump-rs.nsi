; Clipjump Rust setup (PLAN.md section 3, v0.7, and decision 21).
;
; Build it with tools\installer\build.ps1, which defines:
;   VERSION       x.y.z, from Cargo.toml
;   VERSION4      x.y.z.0, for the version resource
;   PORTABLE_EXE  the release exe: installed just for you
;   UIACCESS_EXE  the exe built with --features uiaccess, unsigned: installed
;                 for all users and signed there, on the computer (sign.ps1)
;   REPO          the repository folder (LICENSE, NOTICE, icon)
;   OUTFILE       the setup to write
;
; The setup always starts as the user. "For all users" runs a second copy of
; the setup as administrator (one UAC prompt) for the machine-wide steps only,
; and waits for it: where Windows asks for a separate administrator account,
; that copy runs as the other account, so nothing of the user's own (HKCU,
; %APPDATA%, starting the app) is done there.
;
; Command line:
;   /S                  silent
;   /CurrentUser        just for me (the default when nothing is installed)
;   /AllUsers           for all users (asks for elevation unless elevated)
;   /D=<folder>         another folder; for all users it must be in Program Files
; Uninstaller: /S, and /DeleteData to delete %APPDATA%\clipjump-rs as well.
; Exit codes: 0 done, 1 cancelled, 2 failed.
; Internal: /ElevatedInstall, /ElevatedRemove and /ShowErrors start the
; elevated copy.

!macro REQUIRE NAME
  !ifndef ${NAME}
    !error "${NAME} is not defined: build the setup with tools\installer\build.ps1."
  !endif
!macroend
!insertmacro REQUIRE VERSION
!insertmacro REQUIRE VERSION4
!insertmacro REQUIRE PORTABLE_EXE
!insertmacro REQUIRE UIACCESS_EXE
!insertmacro REQUIRE REPO
!insertmacro REQUIRE OUTFILE

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma
RequestExecutionLevel user

!define APP "Clipjump Rust"
!define EXE "clipjump-rs.exe"
!define UNINSTALLER "uninstall.exe"
!define MARKER "clipjump-rs.installed"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\clipjump-rs"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define RUN_VALUE "clipjump-rs"
!define DIR_NAME "Clipjump Rust"
!define POWERSHELL "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"

; Exit codes of the elevated copy (besides 0, 1 and 2).
!define EXIT_IN_USE 10
!define EXIT_SIGN_FAILED 11
!define EXIT_BAD_FOLDER 12
; ShellExecuteEx's error when the UAC prompt is declined.
!define ERROR_CANCELLED 1223

!define SEE_MASK_NOCLOSEPROCESS 0x40
!define SEE_MASK_NOASYNC 0x100

Name "${APP}"
OutFile "${OUTFILE}"
; Chosen in .onInit (and on the mode page) unless /D= gives one.
InstallDir ""
BrandingText "${APP} ${VERSION}"

VIProductVersion "${VERSION4}"
VIFileVersion "${VERSION4}"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "droidgren"
VIAddVersionKey "LegalCopyright" "Copyright 2026 droidgren. Licensed under the Apache License 2.0."
VIAddVersionKey "Comments" "Rust port of Clipjump, originally made by Avi Aryan in AutoHotkey."

!include MUI2.nsh
!include nsDialogs.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include WinMessages.nsh
!include x64.nsh

Var Mode            ; "user" or "machine"
Var ModeGiven       ; 1 if /CurrentUser or /AllUsers was given
Var DirGiven        ; 1 if /D= was given
Var UserDir         ; where it is installed just for you, or ""
Var MachineDir      ; where it is installed for all users, or ""
Var UserVersion
Var MachineVersion
Var Elevated        ; 1 if this process runs as administrator
Var Child           ; "", "install" or "remove": the elevated copy
Var ShowErrors      ; 1: the elevated copy shows its errors itself
Var DeleteData      ; uninstaller: 1 to delete %APPDATA%\clipjump-rs
Var FinishText
Var RadioUser
Var RadioMachine

!define MUI_ICON "${REPO}\res\clipjump-rs.ico"
!define MUI_UNICON "${REPO}\res\clipjump-rs.ico"
!define MUI_ABORTWARNING

Page custom ModePage ModePageLeave
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TEXT "$FinishText"
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "&Start ${APP}"
!define MUI_FINISHPAGE_RUN_FUNCTION StartApp
!define MUI_PAGE_CUSTOMFUNCTION_SHOW FinishShow
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; ---------------------------------------------------------------------------
; Shared by the setup and the uninstaller (UN is "" or "un.").

!macro SHARED_FUNCTIONS UN

; $Elevated = 1 if this process has an administrator token.
Function ${UN}DetectElevated
  StrCpy $Elevated 0
  UserInfo::GetAccountType
  Pop $0
  ${If} $0 == "Admin"
    StrCpy $Elevated 1
  ${EndIf}
FunctionEnd

; Starts a program through the shell and waits for it.
; In: $R0 verb ("open" or "runas"), $R1 file, $R2 parameters.
; Out: $R3 its exit code, or "" if it didn't start; $R4 the shell's error then
; (${ERROR_CANCELLED}: the UAC prompt was declined).
; ShellExecuteEx, unlike CreateProcess, also starts an exe that asks for UI
; access, and "runas" asks for elevation.
Function ${UN}ShellExecWait
  Push $0
  Push $1
  Push $2
  Push $3
  StrCpy $R3 ""
  StrCpy $R4 0
  System::Call '*(&l4, i ${SEE_MASK_NOCLOSEPROCESS}|${SEE_MASK_NOASYNC}, p $HWNDPARENT, w R0, w R1, w R2, p 0, i ${SW_SHOWNORMAL}, p, p, p, p, i, p, p) p .r0'
  System::Call 'shell32::ShellExecuteExW(p r0) i .r1 ?e'
  Pop $2
  ${If} $1 = 0
    StrCpy $R4 $2
  ${Else}
    System::Call '*$0(i, i, p, p, p, p, p, i, p, p, p, p, i, p, p .r3)'
    ${If} $3 <> 0
      System::Call 'kernel32::WaitForSingleObject(p r3, i -1)'
      System::Call 'kernel32::GetExitCodeProcess(p r3, *i .r1)'
      System::Call 'kernel32::CloseHandle(p r3)'
      StrCpy $R3 $1
    ${EndIf}
  ${EndIf}
  System::Free $0
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; $R1 = 1 if the exe $R0 exists and can't be written: it is running
; (perhaps for another user).
Function ${UN}ExeInUse
  StrCpy $R1 0
  ${If} ${FileExists} $R0
    ClearErrors
    FileOpen $R2 $R0 a
    ${If} ${Errors}
      StrCpy $R1 1
    ${Else}
      FileClose $R2
    ${EndIf}
  ${EndIf}
FunctionEnd

; Runs sign.ps1 (extracted to $PLUGINSDIR\sign). In: $R0 phase, $R1 exe,
; $R2 thumbprint to keep. Out: $R3 "OK" or not, $R4 its line of output.
Function ${UN}RunSign
  SetOutPath "$PLUGINSDIR\sign"
  File "/oname=sign.ps1" "sign.ps1"
  System::Call 'kernel32::SetEnvironmentVariableW(w "CJRS_SCRIPT", w "$PLUGINSDIR\sign\sign.ps1")'
  System::Call 'kernel32::SetEnvironmentVariableW(w "CJRS_PHASE", w R0)'
  System::Call 'kernel32::SetEnvironmentVariableW(w "CJRS_EXE", w R1)'
  System::Call 'kernel32::SetEnvironmentVariableW(w "CJRS_KEEP", w R2)'
  DetailPrint "PowerShell: $R0"
  nsExec::ExecToStack '"${POWERSHELL}" -NoProfile -NonInteractive -Command "Invoke-Expression (Get-Content -Raw -LiteralPath $$env:CJRS_SCRIPT)"'
  Pop $R3
  Pop $R4
  ; One line: drop the line break.
  ${Do}
    StrCpy $R5 $R4 1 -1
    ${If} $R5 == "$\n"
    ${OrIf} $R5 == "$\r"
      StrCpy $R4 $R4 -1
    ${Else}
      ${Break}
    ${EndIf}
  ${Loop}
  DetailPrint "  $R4"
  ${If} $R3 == 0
    StrCpy $R3 "OK"
  ${ElseIf} $R4 == ""
    StrCpy $R4 "PowerShell could not run ($R3)."
  ${EndIf}
  SetOutPath $TEMP
FunctionEnd

; Shows an error of the elevated copy, which nobody else can show in full.
Function ${UN}ChildError
  ${If} $ShowErrors == 1
    MessageBox MB_OK|MB_ICONSTOP|MB_TOPMOST|MB_SETFOREGROUND "$0"
  ${EndIf}
FunctionEnd

; Removes the copy installed for all users from $INSTDIR, as administrator:
; files, Start menu entry, uninstall entry and the trust in its certificates.
; Out: $R9 an exit code.
Function ${UN}RemoveMachine
  SetShellVarContext all
  StrCpy $R0 "$INSTDIR\${EXE}"
  Call ${UN}ExeInUse
  ${If} $R1 == 1
    StrCpy $0 "${APP} is still running, perhaps for another user. Exit it there, then try again."
    Call ${UN}ChildError
    StrCpy $R9 ${EXIT_IN_USE}
    Return
  ${EndIf}
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$INSTDIR\${UNINSTALLER}"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKLM "${UNINST_KEY}"
  StrCpy $R0 "remove"
  StrCpy $R1 ""
  StrCpy $R2 ""
  Call ${UN}RunSign
  ${If} $R3 != "OK"
    ; The files are gone; a certificate left trusted can't sign anything.
    StrCpy $0 "${APP} was removed, but its certificate is still trusted on this computer:$\r$\n$\r$\n$R4"
    Call ${UN}ChildError
  ${EndIf}
  StrCpy $R9 0
FunctionEnd

; Removes the copy installed just for you from $INSTDIR, as the user.
Function ${UN}RemoveUser
  SetShellVarContext current
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$INSTDIR\${MARKER}"
  Delete "$INSTDIR\${UNINSTALLER}"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${UNINST_KEY}"
FunctionEnd

!macroend

!insertmacro SHARED_FUNCTIONS ""
!insertmacro SHARED_FUNCTIONS "un."

!macro WRITE_UNINSTALL_KEY ROOT
  WriteRegStr ${ROOT} "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr ${ROOT} "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr ${ROOT} "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${EXE},0"
  WriteRegStr ${ROOT} "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr ${ROOT} "${UNINST_KEY}" "UninstallString" '"$INSTDIR\${UNINSTALLER}"'
  WriteRegStr ${ROOT} "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINSTALLER}" /S'
  WriteRegStr ${ROOT} "${UNINST_KEY}" "Publisher" "droidgren"
  WriteRegStr ${ROOT} "${UNINST_KEY}" "URLInfoAbout" "https://github.com/droidgren/clipjump-rs"
  WriteRegStr ${ROOT} "${UNINST_KEY}" "Comments" "Rust port of Clipjump, originally made by Avi Aryan in AutoHotkey"
  WriteRegDWORD ${ROOT} "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD ${ROOT} "${UNINST_KEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD ${ROOT} "${UNINST_KEY}" "EstimatedSize" $0
!macroend

; ---------------------------------------------------------------------------
; Setup

Function .onInit
  SetRegView 64
  InitPluginsDir
  Call DetectElevated
  ${GetParameters} $R0

  ClearErrors
  ${GetOptions} $R0 "/ShowErrors" $0
  ${IfNot} ${Errors}
    StrCpy $ShowErrors 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/ElevatedInstall" $0
  ${IfNot} ${Errors}
    StrCpy $Child "install"
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/ElevatedRemove" $0
  ${IfNot} ${Errors}
    StrCpy $Child "remove"
  ${EndIf}
  ${If} $Child != ""
    ; The section does the work, with no pages.
    SetSilent silent
    ${If} $Elevated != 1
    ${OrIf} $INSTDIR == ""
      SetErrorLevel 2
      Quit
    ${EndIf}
    Return
  ${EndIf}

  ${IfNot} ${Silent}
    StrCpy $ShowErrors 1
  ${EndIf}

  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "${APP} needs 64-bit Windows." /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}

  ${If} $INSTDIR != ""
    StrCpy $DirGiven 1
  ${EndIf}

  ; What is installed already. A copy in Program Files without an uninstall
  ; entry is one installed by M9's install.ps1: updated like ours.
  SetShellVarContext current
  ReadRegStr $UserDir HKCU "${UNINST_KEY}" "InstallLocation"
  ReadRegStr $UserVersion HKCU "${UNINST_KEY}" "DisplayVersion"
  ReadRegStr $MachineDir HKLM "${UNINST_KEY}" "InstallLocation"
  ReadRegStr $MachineVersion HKLM "${UNINST_KEY}" "DisplayVersion"
  ${If} $MachineDir == ""
  ${AndIf} ${FileExists} "$PROGRAMFILES64\${DIR_NAME}\${EXE}"
    StrCpy $MachineDir "$PROGRAMFILES64\${DIR_NAME}"
    StrCpy $MachineVersion "(installed by a script)"
  ${EndIf}

  ; The mode: from the command line, else the one installed, else just for me.
  ClearErrors
  ${GetOptions} $R0 "/CurrentUser" $0
  ${IfNot} ${Errors}
    StrCpy $Mode "user"
    StrCpy $ModeGiven 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/AllUsers" $0
  ${IfNot} ${Errors}
    StrCpy $Mode "machine"
    StrCpy $ModeGiven 1
  ${EndIf}
  ${If} $Mode == ""
    ${If} $MachineDir != ""
    ${AndIf} $UserDir == ""
      StrCpy $Mode "machine"
    ${Else}
      StrCpy $Mode "user"
    ${EndIf}
  ${EndIf}

  ; Running as administrator, "me" may be the administrator account, not
  ; the person using the computer: only an update of this account's own copy
  ; is done just for it.
  ${If} $Elevated == 1
  ${AndIf} $Mode == "user"
  ${AndIf} $UserDir == ""
    ${If} $ModeGiven == 1
      MessageBox MB_OK|MB_ICONSTOP "The setup runs as administrator. To install ${APP} just for you, start it without $\"Run as administrator$\"." /SD IDOK
      SetErrorLevel 2
      Quit
    ${EndIf}
    StrCpy $Mode "machine"
  ${EndIf}

  Call SetDefaultDir
FunctionEnd

; $INSTDIR for $Mode, unless /D= gave one.
Function SetDefaultDir
  ${If} $DirGiven == 1
    Return
  ${EndIf}
  ${If} $Mode == "user"
    ${If} $UserDir != ""
      StrCpy $INSTDIR $UserDir
    ${Else}
      StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${DIR_NAME}"
    ${EndIf}
  ${Else}
    ${If} $MachineDir != ""
      StrCpy $INSTDIR $MachineDir
    ${Else}
      StrCpy $INSTDIR "$PROGRAMFILES64\${DIR_NAME}"
    ${EndIf}
  ${EndIf}
FunctionEnd

Function ModePage
  ${If} $Child != ""
    Abort
  ${EndIf}
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}

  ; One copy installed, and no other mode asked for: an update, no choice.
  ${If} $ModeGiven != 1
  ${AndIf} $UserDir != ""
  ${AndIf} $MachineDir == ""
    !insertmacro MUI_HEADER_TEXT "Update ${APP}" "Installed just for you"
    ${NSD_CreateLabel} 0 0 100% 60u "${APP} $UserVersion is installed just for you, in $UserDir.$\r$\n$\r$\nThe setup updates it to version ${VERSION}. Your settings and clips stay as they are."
    Pop $0
  ${ElseIf} $ModeGiven != 1
  ${AndIf} $MachineDir != ""
  ${AndIf} $UserDir == ""
    !insertmacro MUI_HEADER_TEXT "Update ${APP}" "Installed for all users"
    ${NSD_CreateLabel} 0 0 100% 60u "${APP} $MachineVersion is installed for all users, in $MachineDir.$\r$\n$\r$\nThe setup updates it to version ${VERSION}. Windows asks for an administrator, as when it was installed. Your settings and clips stay as they are."
    Pop $0
  ${Else}
    !insertmacro MUI_HEADER_TEXT "Choose how to install" "${APP} ${VERSION}"
    ${NSD_CreateRadioButton} 0 0 100% 12u "&Just for me"
    Pop $RadioUser
    ${NSD_CreateLabel} 12u 13u -12u 26u "Installs in your user folder, without administrator rights. In programs running as administrator, Ctrl+V pastes as usual there, without paste mode."
    Pop $0
    ${NSD_CreateRadioButton} 0 44u 100% 12u "For &all users (needs an administrator)"
    Pop $RadioMachine
    ${NSD_CreateLabel} 12u 57u -12u 48u "Paste mode also works in programs running as administrator. For that, the setup signs ${APP} on this computer with a new certificate, trusts that certificate and destroys its key, so nothing else can be signed with it. Some organizations don't allow adding trusted certificates: check first."
    Pop $0
    ${If} $UserDir != ""
    ${AndIf} $MachineDir != ""
      ${NSD_CreateLabel} 0 110u 100% 24u "${APP} is installed both just for you and for all users. The setup updates the one you choose and removes the other, so only one copy starts."
      Pop $0
    ${EndIf}
    ${If} $Elevated == 1
    ${AndIf} $UserDir == ""
      EnableWindow $RadioUser 0
      ${NSD_CreateLabel} 0 110u 100% 24u "The setup runs as administrator, so it can only install for all users. To install just for you, start it without $\"Run as administrator$\"."
      Pop $0
    ${EndIf}
    ${If} $Mode == "user"
      ${NSD_Check} $RadioUser
    ${Else}
      ${NSD_Check} $RadioMachine
    ${EndIf}
    ${NSD_OnClick} $RadioUser ModeClicked
    ${NSD_OnClick} $RadioMachine ModeClicked
  ${EndIf}

  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${WM_SETTEXT} 0 "STR:$(^InstallBtn)"
  Push 0
  Call ModeClicked
  nsDialogs::Show
FunctionEnd

; The Install button shows the UAC shield when it will ask for elevation.
Function ModeClicked
  Pop $0 ; the clicked control, when called by nsDialogs (ignored)
  StrCpy $1 0
  ${If} $RadioMachine != ""
    ${NSD_GetState} $RadioMachine $2
    ${If} $2 == ${BST_CHECKED}
      StrCpy $1 1
    ${EndIf}
  ${ElseIf} $Mode == "machine"
    StrCpy $1 1
  ${EndIf}
  ${If} $Elevated == 1
    StrCpy $1 0
  ${EndIf}
  GetDlgItem $0 $HWNDPARENT 1
  SendMessage $0 ${BCM_SETSHIELD} 0 $1
FunctionEnd

Function ModePageLeave
  ${If} $RadioMachine == ""
    Return
  ${EndIf}
  ${NSD_GetState} $RadioMachine $0
  ${If} $0 == ${BST_CHECKED}
    StrCpy $Mode "machine"
  ${Else}
    StrCpy $Mode "user"
  ${EndIf}
  Call SetDefaultDir
FunctionEnd

; Asks a running copy to exit, with the new exe's --exit, which every
; version that understands it answers (the old ones are asked by hand).
Function AskRunningCopyToExit
  SetOutPath "$PLUGINSDIR\exit"
  File "/oname=${EXE}" "${PORTABLE_EXE}"
  SetOutPath $TEMP
  ${Do}
    StrCpy $0 "error"
    ClearErrors
    ExecWait '"$PLUGINSDIR\exit\${EXE}" --exit' $0
    ${If} ${Errors}
      ; It couldn't run (blocked?): the check of the installed exe below
      ; still finds a copy that runs.
      DetailPrint "Could not ask a running ${APP} to exit."
      ${Break}
    ${EndIf}
    ${If} $0 == 0
      ${Break}
    ${EndIf}
    ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP} is running and didn't exit when asked.$\r$\n$\r$\nExit it from its tray menu (right-click its icon in the notification area, then Exit), then press Retry." /SD IDCANCEL IDCANCEL`
      SetErrorLevel 1
      Abort "${APP} is still running."
    ${EndIf}
  ${Loop}
FunctionEnd

; Installs the portable build just for you, as the user.
Function InstallUser
  SetShellVarContext current
  ${Do}
    StrCpy $R0 "$INSTDIR\${EXE}"
    Call ExeInUse
    ${If} $R1 != 1
      ${Break}
    ${EndIf}
    ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$INSTDIR\${EXE} is in use: ${APP} is still running, perhaps for another user.$\r$\n$\r$\nExit it, then press Retry." /SD IDCANCEL IDCANCEL`
      SetErrorLevel 2
      Abort "${APP} is still running."
    ${EndIf}
  ${Loop}

  SetOutPath $INSTDIR
  SetOverwrite on
  File "/oname=${EXE}" "${PORTABLE_EXE}"
  File "/oname=LICENSE.txt" "${REPO}\LICENSE"
  File "/oname=NOTICE.txt" "${REPO}\NOTICE"
  ; Tells the app it is installed: settings and clips go to %APPDATA%.
  FileOpen $0 "$INSTDIR\${MARKER}" w
  FileWrite $0 "Installed just for you by the ${APP} setup. Settings and clips are in %APPDATA%\clipjump-rs.$\r$\n"
  FileClose $0
  WriteUninstaller "$INSTDIR\${UNINSTALLER}"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0 SW_SHOWNORMAL "" "${APP} clipboard manager"
  !insertmacro WRITE_UNINSTALL_KEY HKCU
  SetOutPath $TEMP
FunctionEnd

; Installs the UI-access build for all users and signs it, as administrator.
; Nothing goes into Program Files until Windows accepts the signature, and
; older certificates stop being trusted only once the new exe is in place.
; Out: $R9 an exit code.
Function InstallMachine
  SetShellVarContext all

  ; Windows grants UI access only to an exe in a protected folder.
  StrLen $0 "$PROGRAMFILES64\"
  StrCpy $1 $INSTDIR $0
  ${If} $1 != "$PROGRAMFILES64\"
    StrCpy $0 "For all users, ${APP} must be installed in $PROGRAMFILES64, not $INSTDIR: Windows grants UI access only there."
    Call ChildError
    StrCpy $R9 ${EXIT_BAD_FOLDER}
    Return
  ${EndIf}
  StrCpy $R0 "$INSTDIR\${EXE}"
  Call ExeInUse
  ${If} $R1 == 1
    StrCpy $0 "${APP} is still running, perhaps for another user. Exit it there, then run the setup again."
    Call ChildError
    StrCpy $R9 ${EXIT_IN_USE}
    Return
  ${EndIf}

  ; Sign a copy in this account's own temporary folder.
  SetOutPath "$PLUGINSDIR\machine"
  File "/oname=${EXE}" "${UIACCESS_EXE}"
  StrCpy $R0 "sign"
  StrCpy $R1 "$PLUGINSDIR\machine\${EXE}"
  StrCpy $R2 ""
  Call RunSign
  ${If} $R3 != "OK"
    StrCpy $0 "${APP} could not be signed on this computer, so it was not installed for all users.$\r$\n$\r$\n$R4"
    Call ChildError
    StrCpy $R9 ${EXIT_SIGN_FAILED}
    Return
  ${EndIf}
  ; "OK <thumbprint>"
  StrCpy $R8 $R4 "" 3

  CreateDirectory $INSTDIR
  ClearErrors
  CopyFiles /SILENT "$PLUGINSDIR\machine\${EXE}" "$INSTDIR\${EXE}"
  ${If} ${Errors}
    StrCpy $0 "Could not copy ${EXE} to $INSTDIR."
    Call ChildError
    StrCpy $R9 2
    Return
  ${EndIf}
  SetOutPath $INSTDIR
  SetOverwrite on
  File "/oname=LICENSE.txt" "${REPO}\LICENSE"
  File "/oname=NOTICE.txt" "${REPO}\NOTICE"
  ; The UI-access build always keeps its data in %APPDATA%.
  Delete "$INSTDIR\${MARKER}"
  WriteUninstaller "$INSTDIR\${UNINSTALLER}"
  ; The same path as M9's install.ps1 used, so that one is replaced.
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0 SW_SHOWNORMAL "" "${APP} clipboard manager"
  !insertmacro WRITE_UNINSTALL_KEY HKLM
  SetOutPath $TEMP

  StrCpy $R0 "cleanup"
  StrCpy $R1 ""
  StrCpy $R2 $R8
  Call RunSign
  ${If} $R3 != "OK"
    DetailPrint "Older certificates are still trusted: $R4"
  ${EndIf}
  StrCpy $R9 0
FunctionEnd

; The machine-wide steps: here if this process is elevated, else in an
; elevated copy of the setup. $R0 "/ElevatedInstall" or "/ElevatedRemove".
; Aborts with a message unless they succeed.
Function RunMachinePart
  ${If} $Elevated == 1
    ${If} $R0 == "/ElevatedInstall"
      Call InstallMachine
    ${Else}
      Call RemoveMachine
    ${EndIf}
    StrCpy $R3 $R9
    StrCpy $R4 0
  ${Else}
    StrCpy $2 ""
    ${IfNot} ${Silent}
      StrCpy $2 "/ShowErrors "
    ${EndIf}
    DetailPrint "Asking for an administrator..."
    StrCpy $R2 "/S $R0 $2/D=$INSTDIR"
    StrCpy $R0 "runas"
    StrCpy $R1 "$EXEPATH"
    Call ShellExecWait
  ${EndIf}

  ${If} $R3 == 0
    Return
  ${EndIf}
  ${If} $R3 == ""
    ${If} $R4 = ${ERROR_CANCELLED}
      SetErrorLevel 1
      Abort "Cancelled: Windows didn't get an administrator's permission."
    ${EndIf}
    SetErrorLevel 2
    Abort "The setup could not start as administrator (error $R4)."
  ${EndIf}
  ${If} $R3 = ${EXIT_IN_USE}
    StrCpy $0 "${APP} is still running, perhaps for another user."
  ${ElseIf} $R3 = ${EXIT_SIGN_FAILED}
    StrCpy $0 "${APP} could not be signed on this computer."
  ${ElseIf} $R3 = ${EXIT_BAD_FOLDER}
    StrCpy $0 "For all users, ${APP} must be installed in $PROGRAMFILES64."
  ${Else}
    StrCpy $0 "The part that needs an administrator failed (code $R3)."
  ${EndIf}
  SetErrorLevel 2
  Abort "$0"
FunctionEnd

Section "Install"
  SetRegView 64

  ; The elevated copy: the machine-wide steps only.
  ${If} $Child == "install"
    Call InstallMachine
    SetErrorLevel $R9
    Quit
  ${ElseIf} $Child == "remove"
    Call RemoveMachine
    SetErrorLevel $R9
    Quit
  ${EndIf}

  Call AskRunningCopyToExit

  ${If} $Mode == "user"
    DetailPrint "Installing just for you in $INSTDIR"
    Call InstallUser
    ; Then the copy for all users, so only one copy starts.
    ${If} $MachineDir != ""
      DetailPrint "Removing ${APP} installed for all users"
      Push $INSTDIR
      StrCpy $INSTDIR $MachineDir
      StrCpy $R0 "/ElevatedRemove"
      Call RunMachinePart
      Pop $INSTDIR
    ${EndIf}
    StrCpy $FinishText "${APP} is installed just for you. It is in the Start menu, and once it runs, its icon is in the notification area of the taskbar.$\r$\n$\r$\nIn programs running as administrator, Ctrl+V pastes as usual, without paste mode. Installing for all users changes that."
  ${Else}
    DetailPrint "Installing for all users in $INSTDIR"
    StrCpy $R0 "/ElevatedInstall"
    Call RunMachinePart
    ${If} $UserDir != ""
      DetailPrint "Removing ${APP} installed just for you"
      Push $INSTDIR
      StrCpy $INSTDIR $UserDir
      Call RemoveUser
      Pop $INSTDIR
    ${EndIf}
    StrCpy $FinishText "${APP} is installed for all users. It is in the Start menu, and once it runs, its icon is in the notification area of the taskbar.$\r$\n$\r$\nPaste mode also works in programs running as administrator."
  ${EndIf}
  SetErrorLevel 0
SectionEnd

Function FinishShow
  ; Started from an elevated setup, it would run as the administrator.
  ${If} $Elevated == 1
    SendMessage $mui.FinishPage.Run ${BM_SETCHECK} ${BST_UNCHECKED} 0
    ShowWindow $mui.FinishPage.Run ${SW_HIDE}
  ${EndIf}
FunctionEnd

Function StartApp
  ; Through the shell: the exe for all users asks for UI access.
  ExecShell "open" "$INSTDIR\${EXE}"
FunctionEnd

; ---------------------------------------------------------------------------
; Uninstaller ($INSTDIR is the folder it is in)

Function un.onInit
  SetRegView 64
  InitPluginsDir
  Call un.DetectElevated
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/ShowErrors" $0
  ${IfNot} ${Errors}
    StrCpy $ShowErrors 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/ElevatedRemove" $0
  ${IfNot} ${Errors}
    StrCpy $Child "remove"
    SetSilent silent
    ${If} $Elevated != 1
      SetErrorLevel 2
      Quit
    ${EndIf}
    Return
  ${EndIf}
  ${IfNot} ${Silent}
    StrCpy $ShowErrors 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/DeleteData" $0
  ${IfNot} ${Errors}
    StrCpy $DeleteData 1
  ${EndIf}
  ; Installed just for you if the marker is there.
  ${If} ${FileExists} "$INSTDIR\${MARKER}"
    StrCpy $Mode "user"
  ${Else}
    StrCpy $Mode "machine"
  ${EndIf}
FunctionEnd

Section "Uninstall"
  SetRegView 64
  ${If} $Child == "remove"
    Call un.RemoveMachine
    SetErrorLevel $R9
    Quit
  ${EndIf}

  ; The running copy exits first.
  ${Do}
    StrCpy $R0 "open"
    StrCpy $R1 "$INSTDIR\${EXE}"
    StrCpy $R2 "--exit"
    Call un.ShellExecWait
    ${If} $R3 != 1
      ${Break}
    ${EndIf}
    ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP} is running and didn't exit when asked.$\r$\n$\r$\nExit it from its tray menu (right-click its icon in the notification area, then Exit), then press Retry." /SD IDCANCEL IDCANCEL`
      SetErrorLevel 1
      Abort "${APP} is still running."
    ${EndIf}
  ${Loop}

  ${If} $DeleteData != 1
    ${If} ${Cmd} `MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete your clips and settings?$\r$\n$\r$\nThey are in $APPDATA\clipjump-rs: the clips, the history and the settings file. Other users' are left alone." /SD IDNO IDYES`
      StrCpy $DeleteData 1
    ${EndIf}
  ${EndIf}

  ${If} $Mode == "user"
    Call un.RemoveUser
  ${ElseIf} $Elevated == 1
    Call un.RemoveMachine
    ${If} $R9 != 0
      SetErrorLevel 2
      Abort "${APP} is still running, perhaps for another user."
    ${EndIf}
  ${Else}
    DetailPrint "Asking for an administrator..."
    StrCpy $2 ""
    ${IfNot} ${Silent}
      StrCpy $2 "/ShowErrors "
    ${EndIf}
    StrCpy $R0 "runas"
    StrCpy $R1 "$EXEPATH"
    StrCpy $R2 "/S /ElevatedRemove $2_?=$INSTDIR"
    Call un.ShellExecWait
    ${If} $R3 == ""
      ${If} $R4 = ${ERROR_CANCELLED}
        SetErrorLevel 1
        Abort "Cancelled: Windows didn't get an administrator's permission."
      ${EndIf}
      SetErrorLevel 2
      Abort "The uninstaller could not start as administrator (error $R4)."
    ${ElseIf} $R3 = ${EXIT_IN_USE}
      SetErrorLevel 2
      Abort "${APP} is still running, perhaps for another user."
    ${ElseIf} $R3 != 0
      SetErrorLevel 2
      Abort "The part that needs an administrator failed (code $R3)."
    ${EndIf}
  ${EndIf}

  ; Start at logon: the Run entry, if it starts this copy.
  ReadRegStr $0 HKCU "${RUN_KEY}" "${RUN_VALUE}"
  StrCpy $1 '"$INSTDIR\${EXE}"'
  StrLen $2 $1
  StrCpy $3 $0 $2
  ${If} $3 == $1
    DeleteRegValue HKCU "${RUN_KEY}" "${RUN_VALUE}"
  ${EndIf}

  ${If} $DeleteData == 1
    DetailPrint "Deleting $APPDATA\clipjump-rs"
    RMDir /r "$APPDATA\clipjump-rs"
  ${EndIf}
  SetErrorLevel 0
SectionEnd
