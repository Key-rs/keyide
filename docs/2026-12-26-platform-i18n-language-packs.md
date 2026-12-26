# 平台 i18n 与语言包插件（2026-12-26）

## 目标与决策

- 英文是基础语言与默认回退；内置 JetBrains 官方中文语言包，原样作为纯数据插件加载。
- 语言资源全部位于平台旁路目录 `platform/i18n/`，不放在 `products/`，也不复用 `language-packs/`（后者是编程语言支持）。
- 全新安装首次启动读取一次系统 UI 语言：系统语言主语言为 `zh` 时选择已启用的 `zh-CN` 官方包，否则选择 `en`；结果持久化到 `options/ide.general.xml`，之后启动不再用系统语言覆盖用户选择。
- 设置中切换语言只更新 `selectedLocale` 并标记需要重启；当前界面保持旧语言，确认重启后新进程生效。
- 官方包能覆盖的 key 使用官方包；KeyIDE 独有文案放在极小的 `KeyideBundle` overlay；不修改官方 jar。

## 目录布局

```tree
platform/i18n/
├── base/messages/                         # 英文基础 bundle（含官方 bundle 与 KeyideBundle）
├── plugins/localization-zh/
│   ├── lib/localization-zh.jar            # JetBrains 官方中文包（原样保留）
│   └── SHA256SUMS
└── keyide/zh-CN/KeyideBundle_zh_CN.properties  # Keyide 独有文案中文 overlay
```

- 官方包 `plugin.xml` 声明 `com.intellij.zh` 与 `<languageBundle locale="zh-CN" displayName="Chinese (Simplified) 简体中文" />`。
- 运行时的资源根解析顺序：`KEYIDE_I18N_DIR` → `<exe>/resources/i18n` → 开发树 `platform/i18n`。
- 平台源码不通过 `include_str!`/`include_bytes!` 内嵌语言资源；`platform/src/boundary_tests.rs` 的资产边界保持不变。
- 本机系统用户语言可由测试/验收通过 `KEYIDE_SYSTEM_LOCALE` 覆盖；默认读取 Windows 系统 UI 语言（`sys-locale`）。

## 平台内核

`platform/src/contracts/i18n.rs` 与 `platform/src/contracts/i18n/{properties,language_pack,state}.rs`：

- `LocaleTag`：规范化 `en`/`zh-CN` 等 BCP-47 标签，兼容历史 `en-US`/`zh_CN` 别名。
- `LanguagePackDescriptor`：从官方 `META-INF/plugin.xml` 解析 id、locale、displayName、version、since/until build、资源源（jar/目录）；只读数据，不启动进程。
- `.properties` 解析：UTF-8 与 Java `\uXXXX`、续行、冒号/等号分隔、转义。
- `MessageFormat` 子集：`{0}`、number/integer/percent、choice（`#`/`<`）、单引号字面量与 `'{...}'`；兼容现有命名占位符调用。
- 查找顺序：启用语言包的资源 → 平台内嵌区域级/语言级资源 → 英文基础 bundle；缺 key 回退英文并记录诊断。
- `I18nService`：`RwLock<Arc<Catalog>>` 不可变快照；`bootstrap`、`text*`、`format*`、`locales`、`available_locale_info`、`select_locale`、`selected_locale`、`restart_required`、`language_packs`。
- `LocalizationStateService`：`options/ide.general.xml` 的 `LocalizationStateService` 组件保存 `selectedLocale`/`lastSelectedLocale`；`restartRequired` 仅内存。
- 发现内置包与 `<config>/plugins/<id>/lib/*.jar` 用户包；禁用插件 id 时不加载该 pack，若已选语言无可用 pack 则回退英文并重置状态。
- `install_language_pack(config_dir, archive)` 校验并复制本地 `.jar/.zip` 到用户插件目录（纯数据，不执行代码）。

## 启动与重启

`app/src/app.rs::bootstrap_for` 在 UI 初始化前调用 `I18nService::bootstrap`：

1. 读取旧 `AppearanceSettings.language` 作为一次性迁移值（字段标记 `skip_serializing`，不再写出）；
2. 读取 `options/ide.general.xml`；
3. 首次启动按系统语言选择 `zh-CN`/`en` 并写盘；
4. 已有状态按持久化选择构建 catalog；缺失/禁用 pack 回退英文；
5. 再初始化动作、外观、窗口。

`ui/core/src/design/appearance.rs` 删除 i18n 双写与 `install_i18n`；`set_language` 只调用 `I18nService::select_locale` 并返回 `LocaleSelection`。语言页 `after_apply` 在需要重启时通过 `open_confirm` 显示重启确认，确认后调用 `keyide_platform::restart::relaunch_current_process()` 并以同一可执行文件、参数、环境、工作目录启动新实例，再退出旧实例。

## 纯数据语言包插件

- `PluginOrigin::LanguagePack` 加入 `platform/src/extension_host/plugin/catalog.rs`；`ExtensionHostService::unified_catalog` 合并 `application.i18n().language_packs()`。
- `load_plugins` 跳过非 `Builtin` 来源，语言包永远不会作为进程插件装载。
- 插件页增加「语言包 / Language Packs」分区，显示 locale、版本、来源（内置/已安装）、启停按钮；启停复用 `plugins.disabled` 设置，重启后生效。
- `Language and Region` 语言下拉来自 `available_locale_info`（English + 已启用语言包），「获取更多语言…」跳转插件页（有未保存草稿时仍遵循设置页的离开确认）。

## 首批 UI 迁移

- Home：面板标题、Open/New/Clone Repository、搜索占位、最近项目空态、三个快捷操作、底部 Plugins/Theme/Keymap 前缀与项目操作菜单使用官方 bundle / Keyide overlay。
- 通用项目切换菜单：New/Open/Clone/Recent/Open Projects、子菜单项与当前语言标题按官方 bundle / overlay 本地化。
- 主菜单：`ui/core/src/actions/tree.rs` 按 action/group id 查 `ActionsBundle`、`LocalHistoryBundle`、`VcsBundle`、`IdeBundle` 并去除 mnemonic；未映射的 KeyIDE 静态项保留原数据（后续可补菜单索引）。
- Language and Region 页：标签、区域名、语言显示名、重启提示、文档链接、更多语言、帮助提示均来自官方包/overlay。
- 插件页：语言包分区与内置/运行时卡片的状态、字段、按钮使用 Keyide overlay。
- 删除 `products/idea/src/i18n.rs`、`products/idea/resources/i18n/`、产品 `i18n_bundles()` 和 `AppearanceHost` 的 i18n 回调。

## 资源清单

`platform/i18n/base/messages/`：

- 原有 7 个官方 bundle：`IdeBundle`、`ApplicationBundle`、`UIBundle`、`PlatformEditorBundle`、`DiffBundle`、`XDebuggerBundle`、`VcsBundle`；
- 新引入官方 bundle：`LanguageAndRegionBundle`、`NonModalWelcomeScreenBundle`、`ActionsBundle`、`LocalHistoryBundle`；
- `KeyideBundle`：KeyIDE 独有英文 overlay 基础。

`tools/i18n_check.py` 验证：

- 官方 jar 存在且 SHA-256 与 `SHA256SUMS` 一致；`plugin.xml` 声明 `languageBundle locale="zh-CN"`；
- 11 个官方基础 bundle 均存在于 jar；
- 官方包缺失翻译计入 warning（回退英文），不视为构建失败；
- Keyide overlay 中英文 key 对称、占位符一致、且不与任何官方 key 重叠；
- `products/idea/resources/i18n` 不得复活。

## 已知边界

- 官方中文包本身缺少若干基础 key（脚本输出 warning 列表），这些 key 按计划显示英文。
- 主菜单中少数历史静态项没有 `action.<id>.text`/`group.<id>.text`（不在已导入官方 bundle 中）时仍保留 `menu_data.rs` 原静态标题；未修改官方包补齐。
- 本地语言包安装 API 已实现并测试，但插件页暂未提供文件选择器安装按钮；用户可将语言包 jar 放入 `<config>/plugins/<id>/lib/`，重启后进入插件页启停。
- 设置页既有部分页面仍使用原有中文 fallback 字面量（官方 key 覆盖时优先官方译文）；本轮未重写所有历史页面常量。
- 未新增 `xtask` 二进制；`tools/i18n_check.py` 与 `platform` 资源结构测试共同承担质量门。

## 验证记录

- `cargo fmt --all -- --check`：通过。
- `python tools/i18n_check.py`：通过（11 个官方基础 bundle，Keyide overlay 184 个 key；官方包缺失译文按 warning 列出并回退英文）。
- `python tools/settings_placeholder_scan.py`：`0 unreviewed, 4 reviewed`（470 Rust 文件 / 13 i18n bundle）。
- `cargo clippy --workspace --all-targets -j 2 -- -D warnings`：通过。
- `cargo test --workspace -j 2`：全部通过（0 failed；组合根 558、`keyide-platform` 400 + 5 ignored、`keyide-ui` 239、`keyide-ui-model` 12，其余 crate 与 doc-tests 均通过）。
- `cargo build -p keyide --bin keyide -j 2`：通过。
- Windows 原生验收（隔离配置，`.scratch/home-parity-smoke/`，不入库）：
  - 中文系统全新配置首次启动：Home 与主菜单为中文（官方包译文）；`options/ide.general.xml` 写入 `selectedLocale=zh-CN`、`lastSelectedLocale=zh-CN`。
  - 全新配置 + `KEYIDE_SYSTEM_LOCALE=en-US`：首次启动为英文；已有 `selectedLocale=en` 配置在中文系统上重启仍为英文，确认系统语言不会覆盖已持久化选择。
  - 最终构建中文插件页：显示「语言包 1」分区，内置 `Chinese (Simplified) Language Pack`（`com.intellij.zh`，版本 `263.8311.190`），可启停。
  - 最终构建英文 File 菜单：顶部菜单、Recent Projects、Connect to Remote、Settings、Plugins、Create CMakeLists.txt、New Project Settings、Save File as Template、Export 等均为英文；Home 快捷按钮与状态栏标题为英文。
- 回归修复：语言包进入统一插件目录后，必需插件页的插件下拉原本会把语言包当作可选依赖；已按 `PluginOrigin::LanguagePack` 过滤，保持原页面行为与几何测试。
- 边界调整：平台生产代码移除 `com.intellij.zh` 常量与 `<idea-version>` 标签硬编码（语言包 id 由 `plugin.xml` 发现，`languageBundle` 为唯一解析约定）；UI 生产代码改用 KeyideBundle 语义 key/资源承载产品标题与欢迎按钮文案，双方生产边界测试保持通过。
