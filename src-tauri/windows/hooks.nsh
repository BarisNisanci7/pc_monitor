; PC Monitor installer hooks (Tauri NSIS), see bundle.windows.nsis.installerHooks.
;  - before install: warn when .NET Framework 4.8 (needed by PcmBridge.exe) is missing
;  - after install: offer to install the PawnIO driver (advanced sensors / fan control)
; Silent installs (/S) skip both prompts.

!define PCM_HOOKS_DIR "${__FILEDIR__}"
!define PCM_NET48_RELEASE 528040
!define PCM_NET48_URL "https://dotnet.microsoft.com/download/dotnet-framework/net48"
!define PCM_PAWNIO_URL "https://pawnio.eu"

!macro NSIS_HOOK_PREINSTALL
  SetRegView 64
  ClearErrors
  ReadRegDWORD $R0 HKLM "SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full" "Release"
  ${If} ${Errors}
    StrCpy $R0 0
  ${EndIf}
  SetRegView lastused
  ${If} $R0 < ${PCM_NET48_RELEASE}
    MessageBox MB_YESNO|MB_ICONEXCLAMATION "Bu bilgisayarda .NET Framework 4.8 bulunamadı.$\r$\n$\r$\nPC Monitor kurulacak ve temel izleme çalışacak; ancak gelişmiş sensörler, fan kontrolü, FPS ölçümü ve RGB aydınlatma için .NET Framework 4.8 gerekir.$\r$\n$\r$\nİndirme sayfası şimdi açılsın mı?" /SD IDNO IDNO pcm_net48_done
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
    MessageBox MB_YESNO|MB_ICONQUESTION "Gelişmiş sensörler (CPU çekirdek sıcaklıkları, anakart fan kontrolü) için PawnIO sürücüsü gerekir.$\r$\n$\r$\nPawnIO, yazarının resmi sürümünden (github.com/namazso/PawnIO.Setup) indirilip kurulsun mu? Yönetici izni (UAC) istenecek.$\r$\n$\r$\nİstemezseniz daha sonra ${PCM_PAWNIO_URL} adresinden kurabilirsiniz." /SD IDNO IDNO pcm_pawnio_done
    DetailPrint "PawnIO indiriliyor ve kuruluyor..."
    InitPluginsDir
    File "/oname=$PLUGINSDIR\pawnio-install.ps1" "${PCM_HOOKS_DIR}\pawnio-install.ps1"
    nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$PLUGINSDIR\pawnio-install.ps1" -Dir "$PLUGINSDIR"'
    Pop $R1
    ${If} $R1 == 0
      DetailPrint "PawnIO kuruldu."
    ${ElseIf} $R1 == 183
      DetailPrint "PawnIO zaten kurulu."
    ${ElseIf} $R1 == 3010
      DetailPrint "PawnIO kuruldu; etkinleşmesi için bilgisayarı yeniden başlatın."
      MessageBox MB_OK|MB_ICONINFORMATION "PawnIO kuruldu. Etkinleşmesi için bilgisayarı yeniden başlatmanız gerekiyor." /SD IDOK
    ${Else}
      DetailPrint "PawnIO kurulamadı (kod $R1)."
      MessageBox MB_OK|MB_ICONEXCLAMATION "PawnIO kurulamadı (kod $R1).$\r$\nPC Monitor çalışır, ancak gelişmiş sensörler gelmez. PawnIO'yu daha sonra ${PCM_PAWNIO_URL} adresinden kurabilirsiniz." /SD IDOK
    ${EndIf}
    pcm_pawnio_done:
  ${EndIf}
!macroend
