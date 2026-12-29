Unicode true
RequestExecutionLevel admin
ManifestDPIAware true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "Sections.nsh"
!include "x64.nsh"

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyIDE"
!define FOLDER_VERB "Software\Classes\Directory\shell\KeyIDE"
!define BACKGROUND_VERB "Software\Classes\Directory\Background\shell\KeyIDE"
!define APP_EXE "bin\KeyIDE.exe"

Var UserSid
Var UserToken
Var UserDesktopDir
Var UserProgramsDir
Var OwnedInstall

Name "KeyIDE ${APP_VERSION}"
OutFile "${SETUP_EXE}"

VIProductVersion "${FILE_VERSION}"
VIAddVersionKey /LANG=2052 "ProductName" "KeyIDE"
VIAddVersionKey /LANG=2052 "FileDescription" "KeyIDE 安装程序"
VIAddVersionKey /LANG=2052 "LegalCopyright" ""
VIAddVersionKey /LANG=2052 "FileVersion" "${FILE_VERSION}"
VIAddVersionKey /LANG=2052 "ProductVersion" "${APP_VERSION}"

!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_DIRECTORYPAGE_TEXT_TOP "KeyIDE 的程序、内置插件和 data 用户数据都放在这个安装根目录下。"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE OnDirectoryLeave
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

!macro Fail Message
    DetailPrint "${Message}"
    MessageBox MB_OK|MB_ICONSTOP "${Message}" /SD IDOK
    SetErrorLevel 1
    Abort
!macroend

; Resolve known folders using the same token as the per-user registry hive.
!macro GetUserFolder Guid Output
    System::Call 'shell32::SHGetKnownFolderPath(g "${Guid}", i 0x4000, p $UserToken, *p .r0) i.r1'
    ${If} $1 <> 0
        !insertmacro Fail "无法获取安装用户的 Windows 文件夹。"
    ${EndIf}
    System::Call '*$0(&w${NSIS_MAX_STRLEN} .r1)'
    System::Call 'ole32::CoTaskMemFree(p r0)'
    StrCpy ${Output} $1
!macroend

!macro DefineUserContext Prefix
Function ${Prefix}GetUserContext
    SetRegView 64
    ; Elevation can use another account's credentials. Prefer the desktop shell's
    ; TokenUser, and use setup's own TokenUser only when there is no desktop shell.
    System::Call 'user32::GetShellWindow() p.r0'
    ${If} $0 = 0
        System::Call 'kernel32::GetCurrentProcess() p.r2'
        System::Call 'advapi32::OpenProcessToken(p r2, i 0xE, *p .r1) i.r3'
    ${Else}
        System::Call 'user32::GetWindowThreadProcessId(p r0, *i .r1) i.r2'
        ${If} $2 = 0
            Goto identity_error
        ${EndIf}
        System::Call 'kernel32::OpenProcess(i 0x1000, i 0, i r1) p.r2'
        ${If} $2 = 0
            Goto identity_error
        ${EndIf}
        System::Call 'advapi32::OpenProcessToken(p r2, i 0xE, *p .r1) i.r3'
        System::Call 'kernel32::CloseHandle(p r2)'
    ${EndIf}
    ${If} $3 = 0
        Goto identity_error
    ${EndIf}
    StrCpy $UserToken $1
    System::Call 'advapi32::GetTokenInformation(p $UserToken, i 1, p 0, i 0, *i .r2)'
    ${If} $2 = 0
        Goto identity_error
    ${EndIf}
    System::Alloc $2
    Pop $0
    System::Call 'advapi32::GetTokenInformation(p $UserToken, i 1, p r0, i r2, *i .r2) i.r3'
    ${If} $3 <> 0
        System::Call '*$0(p .r1)'
        System::Call 'advapi32::ConvertSidToStringSidW(p r1, *p .r1) i.r3'
    ${EndIf}
    System::Free $0
    ${If} $3 = 0
        Goto identity_error
    ${EndIf}
    System::Call '*$1(&w${NSIS_MAX_STRLEN} .r2)'
    System::Call 'kernel32::LocalFree(p r1)'
    StrCpy $UserSid $2

    !insertmacro GetUserFolder "{B4BFCC3A-DB2C-424C-B029-7FE99A87C641}" $UserDesktopDir
    !insertmacro GetUserFolder "{A77F5D77-2E2B-44C3-A6A2-ABA601054A51}" $UserProgramsDir
    Return
identity_error:
    !insertmacro Fail "无法确定应接收 KeyIDE 安装和数据访问权限的 Windows 用户。"
FunctionEnd
!macroend

!insertmacro DefineUserContext ""
!insertmacro DefineUserContext "un."

Function OnDirectoryLeave
    IfSilent directory_confirmed
    MessageBox MB_OKCANCEL|MB_ICONINFORMATION "KeyIDE 安装根目录：$\r$\n$INSTDIR$\r$\n$\r$\n设置、插件、会话、缓存、日志、本地历史和恢复草稿将保存在：$\r$\n$INSTDIR\data$\r$\n$\r$\n升级不会覆盖 data 目录，普通卸载会保留 data。是否继续？" IDOK directory_confirmed
    Abort
directory_confirmed:
FunctionEnd

Function ValidateInstallRoot
    StrLen $0 $INSTDIR
    StrCpy $1 $INSTDIR 1 1
    ${If} $0 <= 3
    ${AndIf} $1 == ":"
        !insertmacro Fail "请选择一个专用安装目录，不要直接安装到磁盘根目录：$INSTDIR"
    ${EndIf}
    ${If} $OwnedInstall != ""
        Return
    ${EndIf}
    FindFirst $0 $1 "$INSTDIR\*"
    ${If} $0 == ""
        Return
    ${EndIf}
validate_loop:
    ${If} $1 == ""
        Goto validate_done
    ${EndIf}
    ${If} $1 == "."
        Goto validate_next
    ${EndIf}
    ${If} $1 == ".."
        Goto validate_next
    ${EndIf}
    ${If} $1 != "data"
        FindClose $0
        !insertmacro Fail "安装目录不是空目录，也不是已有的 KeyIDE 安装：$INSTDIR。请选择空目录，或先卸载旧的 KeyIDE 再选择新目录。"
    ${EndIf}
validate_next:
    FindNext $0 $1
    Goto validate_loop
validate_done:
    FindClose $0
FunctionEnd

!macro EnsureDataDirectory Directory
    ClearErrors
    CreateDirectory "$INSTDIR\data\${Directory}"
    ${If} ${Errors}
        !insertmacro Fail "无法创建 KeyIDE 数据目录：$INSTDIR\data\${Directory}"
    ${EndIf}
!macroend

Function ProvisionDataDirectory
    ; Reject filesystems that cannot enforce the per-user DACL before copying files.
    System::Call 'kernel32::GetVolumePathNameW(w "$INSTDIR", w .r0, i ${NSIS_MAX_STRLEN}) i.r1'
    ${If} $1 = 0
        Goto acl_error
    ${EndIf}
    System::Call 'kernel32::GetVolumeInformationW(w r0, p 0, i 0, p 0, p 0, *i .r2, p 0, i 0) i.r1'
    IntOp $2 $2 & 0x8 ; FILE_PERSISTENT_ACLS
    ${If} $1 = 0
    ${OrIf} $2 = 0
        Goto acl_error
    ${EndIf}

    ; SYSTEM/Admins get full control; only the intended user gets Modify. The
    ; protected ACL is confined to data and inherited by its files and folders.
    System::Call 'advapi32::ConvertStringSecurityDescriptorToSecurityDescriptorW(w "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1301bf;;;$UserSid)", i 1, *p .r7, p 0) i.r1'
    ${If} $1 = 0
        Goto acl_error
    ${EndIf}
    ; SECURITY_ATTRIBUTES for the x86 Unicode NSIS stub. New data directories
    ; are created with the private ACL, rather than opened up and then secured.
    System::Call '*(i 12, p r7, i 0) p.r0'
    System::Call 'kernel32::CreateDirectoryW(w "$INSTDIR\data", p r0) i.r1 ?e'
    Pop $2
    System::Free $0
    ${If} $1 <> 0
        Goto acl_done
    ${ElseIf} $2 <> 183 ; ERROR_ALREADY_EXISTS
        Goto acl_error
    ${EndIf}

    ; Open the directory itself, never the target of a junction/symlink. Checking an
    ; existing ACL only needs READ_CONTROL; WRITE_DAC is requested below only when
    ; the directory still needs to be secured.
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\data", i 0x20080, i 7, p 0, i 3, i 0x02200000, p 0) p.r8'
    ${If} $8 = -1
        Goto acl_error
    ${EndIf}
    System::Alloc 8
    Pop $0
    System::Call 'kernel32::GetFileInformationByHandleEx(p r8, i 9, p r0, i 8) i.r1'
    System::Call '*$0(i .r2)'
    System::Free $0
    IntOp $2 $2 & 0x410 ; directory, not a reparse point
    ${If} $1 = 0
    ${OrIf} $2 <> 0x10
        Goto acl_error
    ${EndIf}
    System::Call 'advapi32::GetSecurityDescriptorDacl(p r7, *i .r0, *p .r6, *i .r1) i.r4'
    ${If} $4 = 0
        Goto acl_error
    ${EndIf}
    System::Call 'advapi32::GetSecurityInfo(p r8, i 1, i 5, *p .r2, p 0, *p .r3, p 0, *p .r9) i.r4'
    ${If} $4 <> 0
        Goto acl_error
    ${EndIf}
    System::Call 'advapi32::GetSecurityDescriptorControl(p r9, *i .r0, *i .r1) i.r4'
    ${If} $4 = 0
        Goto acl_error
    ${EndIf}
    IntOp $0 $0 & 0x1000 ; SE_DACL_PROTECTED
    ${If} $0 <> 0
        ; A previously provisioned directory can only be reused by the same SID.
        ${If} $3 = 0
            Goto acl_error
        ${EndIf}
        System::Call '*$3(&i1, &i1, &i2 .r0)'
        System::Call '*$6(&i1, &i1, &i2 .r1)'
        ${If} $0 <> $1
            Goto acl_error
        ${EndIf}
        System::Call 'msvcrt::memcmp(p r3, p r6, p r0) i.r4 ?c'
        ${If} $4 <> 0
            Goto acl_error
        ${EndIf}
    ${Else}
        ; Adopt existing, non-provisioned data only if this user already owns it.
        System::Call 'advapi32::ConvertStringSidToSidW(w "$UserSid", *p .r0) i.r1'
        ${If} $1 = 0
            Goto acl_error
        ${EndIf}
        System::Call 'advapi32::EqualSid(p r0, p r2) i.r1'
        System::Call 'kernel32::LocalFree(p r0)'
        ${If} $1 = 0
            Goto acl_error
        ${EndIf}
        System::Call 'kernel32::CloseHandle(p r8)'
        System::Call 'kernel32::CreateFileW(w "$INSTDIR\data", i 0x60080, i 7, p 0, i 3, i 0x02200000, p 0) p.r8'
        ${If} $8 = -1
            Goto acl_error
        ${EndIf}
        System::Call 'advapi32::SetSecurityInfo(p r8, i 1, i 0x80000004, p 0, p 0, p r6, p 0) i.r4'
        ${If} $4 <> 0
            Goto acl_error
        ${EndIf}
    ${EndIf}
    System::Call 'kernel32::LocalFree(p r9)'
    System::Call 'kernel32::CloseHandle(p r8)'
acl_done:
    System::Call 'kernel32::LocalFree(p r7)'
    Return
acl_error:
    !insertmacro Fail "无法为 $INSTDIR\data 设置安全的用户访问权限。请选择支持 Windows 访问控制的安装位置，并确认现有数据属于当前用户。"
FunctionEnd

!macro FindOwnedInstall
    StrCpy $OwnedInstall ""
    ReadRegStr $0 HKU "$UserSid\${UNINSTALL_KEY}" "InstallLocation"
    ReadRegStr $1 HKU "$UserSid\${UNINSTALL_KEY}" "UninstallString"
    ${If} $0 == $INSTDIR
    ${AndIf} $1 == '"$INSTDIR\Uninstall.exe"'
    ${AndIf} ${FileExists} "$INSTDIR\Uninstall.exe"
        ReadRegStr $0 HKU "$UserSid\${UNINSTALL_KEY}" "DisplayIcon"
        ${If} $0 == "$INSTDIR\KeyIDE.exe"
            StrCpy $OwnedInstall "legacy"
        ${ElseIf} $0 == "$INSTDIR\${APP_EXE}"
            StrCpy $OwnedInstall "current"
        ${EndIf}
    ${EndIf}
    ${If} $OwnedInstall == ""
    ${AndIf} ${FileExists} "$INSTDIR\bin\keyide.install"
    ${AndIf} ${FileExists} "$INSTDIR\Uninstall.exe"
        StrCpy $OwnedInstall "current"
    ${EndIf}
!macroend

!macro RemoveOwnedMenuEntry Key Argument
    ReadRegStr $0 HKU "$UserSid\${Key}\command" ""
    ${If} $0 == '"$INSTDIR\${APP_EXE}" "${Argument}"'
    ${OrIf} $0 == '"$INSTDIR\KeyIDE.exe" "${Argument}"'
        ClearErrors
        DeleteRegKey HKU "$UserSid\${Key}"
        ${If} ${Errors}
            !insertmacro Fail "无法删除 KeyIDE 的资源管理器菜单。"
        ${EndIf}
    ${EndIf}
!macroend

!macro RegisterMenuEntry Key Argument
    WriteRegStr HKU "$UserSid\${Key}" "" "通过 Kide 打开"
    WriteRegStr HKU "$UserSid\${Key}" "Icon" '"$INSTDIR\${APP_EXE}",0'
    WriteRegStr HKU "$UserSid\${Key}\command" "" '"$INSTDIR\${APP_EXE}" "${Argument}"'
!macroend

!macro BeginShortcutOperation
    System::Call 'advapi32::ImpersonateLoggedOnUser(p $UserToken) i.r0'
    ${If} $0 = 0
        !insertmacro Fail "无法以安装用户身份访问快捷方式。"
    ${EndIf}
    ClearErrors
!macroend

!macro EndShortcutOperation
    StrCpy $1 0
    ${If} ${Errors}
        StrCpy $1 1
    ${EndIf}
    System::Call 'advapi32::RevertToSelf() i.r0'
    ${If} $0 = 0
    ${OrIf} $1 <> 0
        !insertmacro Fail "无法更新 KeyIDE 快捷方式。"
    ${EndIf}
!macroend

!macro DeleteInstalledExecutable File
    StrCpy $2 0
    ${While} ${FileExists} "$INSTDIR\${File}"
        System::Call 'kernel32::DeleteFileW(w "$INSTDIR\${File}") i.r1 ?e'
        Pop $0
        ${If} $1 <> 0
            ${ExitWhile}
        ${EndIf}
        ${If} $0 <> 32
        ${OrIf} $2 >= 20
            !insertmacro Fail "无法删除 ${File}。请关闭 KeyIDE 后重试。"
        ${EndIf}
        IntOp $2 $2 + 1
        Sleep 250
    ${EndWhile}
!macroend

Section "KeyIDE（必选）" App
    SectionIn RO
    !insertmacro FindOwnedInstall

    ; Never replace an old installation in another directory silently: the user
    ; would end up with two KeyIDE roots and two sets of shortcuts.
    ReadRegStr $0 HKU "$UserSid\${UNINSTALL_KEY}" "InstallLocation"
    ReadRegStr $1 HKU "$UserSid\${UNINSTALL_KEY}" "UninstallString"
    ${If} $0 != ""
    ${AndIf} $0 != $INSTDIR
    ${AndIf} $1 == '"$0\Uninstall.exe"'
    ${AndIf} ${FileExists} "$0\Uninstall.exe"
        !insertmacro Fail "检测到 KeyIDE 已安装在 $0。请先卸载旧版，或选择该目录进行升级。"
    ${EndIf}
    Call ValidateInstallRoot

    ClearErrors
    CreateDirectory "$INSTDIR"
    ${If} ${Errors}
        !insertmacro Fail "无法创建安装目录：$INSTDIR"
    ${EndIf}
    Call ProvisionDataDirectory
    !insertmacro EnsureDataDirectory "options"
    !insertmacro EnsureDataDirectory "plugins"
    !insertmacro EnsureDataDirectory "workspace"
    !insertmacro EnsureDataDirectory "cache"
    !insertmacro EnsureDataDirectory "log"
    !insertmacro EnsureDataDirectory "recovery"
    !insertmacro EnsureDataDirectory "LocalHistory"

    ${If} $OwnedInstall != ""
        ClearErrors
        RMDir /r "$INSTDIR\resources\i18n"
        RMDir /r "$INSTDIR\plugins"
        Delete "$INSTDIR\.keyide-install"
        ${If} ${Errors}
            !insertmacro Fail "无法替换旧版 KeyIDE 的程序资源。请关闭 KeyIDE 后重试。"
        ${EndIf}
    ${EndIf}

    ClearErrors
    SetOutPath "$INSTDIR"
    File "${REPO}\THIRD_PARTY_NOTICES.md"
    SetOutPath "$INSTDIR\resources\i18n\base"
    File /r "${REPO}\platform\i18n\base\*"
    SetOutPath "$INSTDIR\resources\i18n\keyide"
    File /r "${REPO}\platform\i18n\keyide\*"
    SetOutPath "$INSTDIR\plugins"
    File /r "${REPO}\platform\i18n\plugins\*"
    SetOutPath "$INSTDIR\bin"
    File /oname=KeyIDE.exe "${RELEASE_EXE}"
    File /oname=KeyIDE-updater.exe "${UPDATER_EXE}"
    File /oname=keyide-plugin-worker.exe "${WORKER_EXE}"
    ${If} ${Errors}
        !insertmacro Fail "无法写入 KeyIDE 程序文件。请关闭 KeyIDE 后重试。"
    ${EndIf}

    ClearErrors
    FileOpen $0 "$INSTDIR\bin\keyide.install" w
    ${If} ${Errors}
        !insertmacro Fail "无法写入 KeyIDE 安装标记。"
    ${EndIf}
    FileWrite $0 "${UPDATE_VERSION}"
    FileClose $0
    ${If} $OwnedInstall == "legacy"
        !insertmacro DeleteInstalledExecutable "KeyIDE.exe"
    ${EndIf}
    ClearErrors
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    WriteRegStr HKU "$UserSid\${UNINSTALL_KEY}" "DisplayName" "KeyIDE"
    WriteRegStr HKU "$UserSid\${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKU "$UserSid\${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKU "$UserSid\${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
    WriteRegStr HKU "$UserSid\${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKU "$UserSid\${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKU "$UserSid\${UNINSTALL_KEY}" "NoRepair" 1
    ${If} ${Errors}
        !insertmacro Fail "无法注册 KeyIDE 卸载程序。"
    ${EndIf}
    !insertmacro BeginShortcutOperation
    CreateShortcut "$UserProgramsDir\KeyIDE.lnk" "$INSTDIR\${APP_EXE}" "--welcome"
    ${If} $OwnedInstall != ""
    ${AndIf} ${FileExists} "$UserDesktopDir\KeyIDE.lnk"
        Delete "$UserDesktopDir\KeyIDE.lnk"
    ${EndIf}
    !insertmacro EndShortcutOperation

    !insertmacro RemoveOwnedMenuEntry "${FOLDER_VERB}" "%1"
    !insertmacro RemoveOwnedMenuEntry "${BACKGROUND_VERB}" "%V"
SectionEnd

Section "创建桌面快捷方式" DesktopShortcut
    !insertmacro BeginShortcutOperation
    CreateShortcut "$UserDesktopDir\KeyIDE.lnk" "$INSTDIR\${APP_EXE}" "--welcome"
    !insertmacro EndShortcutOperation
SectionEnd

Section /o "添加右键菜单：通过 Kide 打开" ContextMenu
    ClearErrors
    !insertmacro RegisterMenuEntry "${FOLDER_VERB}" "%1"
    !insertmacro RegisterMenuEntry "${BACKGROUND_VERB}" "%V"
    ${If} ${Errors}
        !insertmacro Fail "无法注册 KeyIDE 的资源管理器菜单。"
    ${EndIf}
SectionEnd

Section -RefreshExplorer
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

Function .onInit
    ${IfNot} ${RunningX64}
        !insertmacro Fail "此安装程序需要 64 位 Windows。"
    ${EndIf}
    Call GetUserContext
    ; Preserve an explicit /D= directory; otherwise use the same per-user
    ; registration as the former HKCU installer, then the user's local profile.
    ${If} $INSTDIR == ""
        ReadRegStr $INSTDIR HKU "$UserSid\${UNINSTALL_KEY}" "InstallLocation"
        ${If} $INSTDIR == ""
            !insertmacro GetUserFolder "{F1B32785-6FBA-4FCF-9D55-7B8E7F157091}" $0
            StrCpy $INSTDIR "$0\Programs\KeyIDE"
        ${EndIf}
    ${EndIf}
    ReadRegStr $0 HKU "$UserSid\${FOLDER_VERB}\command" ""
    ${If} $0 == '"$INSTDIR\${APP_EXE}" "%1"'
    ${OrIf} $0 == '"$INSTDIR\KeyIDE.exe" "%1"'
        !insertmacro SelectSection ${ContextMenu}
    ${EndIf}
FunctionEnd

Function un.onInit
    Call un.GetUserContext
FunctionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
    !insertmacro MUI_DESCRIPTION_TEXT ${App} "安装 KeyIDE 和运行所需的资源。"
    !insertmacro MUI_DESCRIPTION_TEXT ${DesktopShortcut} "将 KeyIDE 快捷方式添加到当前用户的桌面。"
    !insertmacro MUI_DESCRIPTION_TEXT ${ContextMenu} "在文件夹及其空白处的右键菜单添加「通过 Kide 打开」。Windows 11 可能需要先点「显示更多选项」。"
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
    !insertmacro FindOwnedInstall
    SetOutPath "$TEMP"
    !insertmacro DeleteInstalledExecutable "${APP_EXE}"
    !insertmacro DeleteInstalledExecutable "bin\KeyIDE-updater.exe"
    !insertmacro DeleteInstalledExecutable "bin\keyide-plugin-worker.exe"
    ClearErrors
    Delete "$INSTDIR\bin\keyide.install"
    Delete "$INSTDIR\.keyide-install"
    Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
    RMDir /r "$INSTDIR\resources\i18n"
    RMDir /r "$INSTDIR\plugins"
    ${If} ${Errors}
        !insertmacro Fail "无法删除 KeyIDE 程序文件。"
    ${EndIf}
    RMDir "$INSTDIR\bin"
    RMDir "$INSTDIR\resources"

    !insertmacro RemoveOwnedMenuEntry "${FOLDER_VERB}" "%1"
    !insertmacro RemoveOwnedMenuEntry "${BACKGROUND_VERB}" "%V"
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
    ${If} $OwnedInstall == "current"
        !insertmacro BeginShortcutOperation
        ${If} ${FileExists} "$UserProgramsDir\KeyIDE.lnk"
            Delete "$UserProgramsDir\KeyIDE.lnk"
        ${EndIf}
        ${If} ${FileExists} "$UserDesktopDir\KeyIDE.lnk"
            Delete "$UserDesktopDir\KeyIDE.lnk"
        ${EndIf}
        !insertmacro EndShortcutOperation
        ClearErrors
        DeleteRegKey HKU "$UserSid\${UNINSTALL_KEY}"
        ${If} ${Errors}
            !insertmacro Fail "无法删除 KeyIDE 的卸载注册信息。"
        ${EndIf}
    ${EndIf}
    !insertmacro DeleteInstalledExecutable "Uninstall.exe"
    ; Keep data (and therefore the install root) on uninstall.
SectionEnd
