; PC Monitor installer hooks (Tauri NSIS), see bundle.windows.nsis.installerHooks.
;  - before install: warn when .NET Framework 4.8 (needed by PcmBridge.exe) is missing
;  - after install: offer to install the PawnIO driver (advanced sensors / fan control)
;  - before uninstall: take back the "Windows asks only once" task and its copy (approval.rs)
; Silent installs (/S) skip both prompts.

!define PCM_HOOKS_DIR "${__FILEDIR__}"
!define PCM_NET48_RELEASE 528040
!define PCM_NET48_URL "https://dotnet.microsoft.com/download/dotnet-framework/net48"
!define PCM_PAWNIO_URL "https://pawnio.eu"
!define PCM_APPROVED_DIR "$PROGRAMFILES64\PC Monitor Bridge"

!macro NSIS_HOOK_PREINSTALL
  SetRegView 64
  ClearErrors
  ReadRegDWORD $R0 HKLM "SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full" "Release"
  ${If} ${Errors}
    StrCpy $R0 0
  ${EndIf}
  SetRegView lastused
  ${If} $R0 < ${PCM_NET48_RELEASE}
    MessageBox MB_YESNO|MB_ICONEXCLAMATION ".NET Framework 4.8 was not found on this computer.$\r$\n$\r$\nPC Monitor will be installed and basic monitoring will work, but advanced sensors, fan control, FPS measurement and RGB lighting need .NET Framework 4.8.$\r$\n$\r$\nOpen the download page now?" /SD IDNO IDNO pcm_net48_done
    ExecShell "open" "${PCM_NET48_URL}"
    pcm_net48_done:
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  SetRegView 64
  ClearErrors
  ReadRegStr $R0 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO" "DisplayName"
  ${If} ${Errors}
    StrCpy $R0 ""
  ${EndIf}
  SetRegView lastused
  ${If} $R0 == ""
    MessageBox MB_YESNO|MB_ICONQUESTION "Advanced sensors (CPU core temperatures, motherboard fan control) need the PawnIO driver.$\r$\n$\r$\nDownload PawnIO from its author's official release (github.com/namazso/PawnIO.Setup) and install it? Windows will ask for administrator permission (UAC).$\r$\n$\r$\nIf not, you can install it later from ${PCM_PAWNIO_URL}." /SD IDNO IDNO pcm_pawnio_done
    DetailPrint "Downloading and installing PawnIO..."
    InitPluginsDir
    File "/oname=$PLUGINSDIR\pawnio-install.ps1" "${PCM_HOOKS_DIR}\pawnio-install.ps1"
    nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$PLUGINSDIR\pawnio-install.ps1" -Dir "$PLUGINSDIR"'
    Pop $R1
    ${If} $R1 == 0
      DetailPrint "PawnIO installed."
    ${ElseIf} $R1 == 183
      DetailPrint "PawnIO is already installed."
    ${ElseIf} $R1 == 3010
      DetailPrint "PawnIO installed; restart the computer to activate it."
      MessageBox MB_OK|MB_ICONINFORMATION "PawnIO is installed. Restart the computer to activate it." /SD IDOK
    ${Else}
      DetailPrint "PawnIO could not be installed (code $R1)."
      MessageBox MB_OK|MB_ICONEXCLAMATION "PawnIO could not be installed (code $R1).$\r$\nPC Monitor will work, but without advanced sensors. You can install PawnIO later from ${PCM_PAWNIO_URL}." /SD IDOK
    ${EndIf}
    pcm_pawnio_done:
  ${EndIf}
!macroend

; An update runs this too and must keep the approval.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
  ${AndIf} ${FileExists} "${PCM_APPROVED_DIR}\*.*"
    pcm_forget:
    ClearErrors
    ExecShellWait "runas" "$INSTDIR\${MAINBINARYNAME}.exe" "--bridge-forget" SW_HIDE
    ${If} ${Errors}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "PC Monitor was allowed to start its sensor bridge without asking. Taking that back needs administrator permission.$\r$\n$\r$\nIf you cancel, the folder ${PCM_APPROVED_DIR} and its scheduled task stay on this computer." /SD IDCANCEL IDRETRY pcm_forget
    ${EndIf}
  ${EndIf}
!macroend
