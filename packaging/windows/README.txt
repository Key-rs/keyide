KeyIDE Windows x64 安装程序
===========================

双击 KeyIDE-<版本>-windows-x64-Setup.exe。安装程序会请求管理员权限，用于写入所选的
安装目录并配置数据目录访问权限。KeyIDE 本体仍以当前用户的普通权限运行。

在选择目录页可以指定 KeyIDE 安装根目录（例如 D:\Programs\KeyIDE）。KeyIDE 的程序、
内置插件以及设置、用户插件、缓存、日志等数据都位于这个根目录内；安装前会显示根目录与
数据目录并请求确认。默认根目录为当前用户 LocalAppData\Programs\KeyIDE。

目录结构：
  bin\KeyIDE.exe          主程序
  bin\KeyIDE-updater.exe  更新辅助程序（退出后静默运行安装器并重启）
  resources\              随程序发布的资源（本地化基础资源等）
  plugins\                随安装包发布的内置插件（例如本地化语言包）
  data\options\           用户设置、键位、主题、插件状态
  data\plugins\           用户安装的插件（每个插件一个目录，例如 <插件 ID>\plugin.json）
  data\workspace\         窗口/工程会话和工程设置
  data\cache\             索引等可重建的缓存
  data\log\               日志和崩溃报告
  data\recovery\          未保存编辑的恢复草稿
  data\LocalHistory\      本地历史
  Uninstall.exe           卸载程序

在选择组件页可以勾选「创建桌面快捷方式」（默认勾选）和「添加右键菜单：通过 Kide 打开」
（默认不勾选）。从桌面或开始菜单的快捷方式启动会显示欢迎页，不会自动打开上次的工程。
菜单适用于文件夹和文件夹内的空白处；Windows 11 上可能需要先点「显示更多选项」。

升级只会替换程序和内置插件，不会覆盖 data 目录。旧版本扫描到 KeyIDE 的旧注册位置时
优先原地升级；要改到另一个安装根目录，请先卸载旧版。首次启动新版时会把旧版存放在
%APPDATA%\keyide 的数据复制到 data；旧数据保留作为备份，不覆盖 data 中已有文件。

可在 Windows「设置 → 应用 → 已安装的应用」中卸载 KeyIDE。普通卸载会保留 data 目录。
卸载或迁移前请先关闭正在运行的 KeyIDE。

构建：安装 NSIS 3，将 makensis.exe 加入 PATH 后运行 tools\package-windows.ps1。
也可以使用 -Makensis 指定编译器路径，或使用 -SkipBuild 打包现有的 release 二进制。
安装程序和 SHA-256 校验文件默认生成在 dist\。发行版需同时传入 -UpdateManifestUrl 与
-UpdatePublicKey（或设置对应环境变量）以嵌入更新源；完整发布与 GitHub 更新流程见
docs\updates.md。
