# Third-Party Notices

This project includes or depends on third-party open-source software. The original
copyright and license notices apply to those components.

## Settings directory descriptors (SET-2, 2026-12-21)

`ui/core/src/settings/builtin/` stores neutral settings-page
metadata (page ids, titles, descriptions, keywords, scope, parent/group placement,
weights, source module/plugin ids, i18n keys) derived from the locally installed
IntelliJ IDEA Community OSS build (`IC-271.SNAPSHOT`, Apache-2.0) descriptor XMLs and
its bundled Community resources, with Chinese display labels sampled from the local
`localization-zh` language pack. No Ultimate/proprietary assets or plugin pages are
included; Java-ecosystem plugin pages and promo pages are excluded. The data is
transcribed into Rust tables (`descriptors.rs`) and is not a compiled copy of IDEA
code; IntelliJ Community (Apache-2.0) remains the behavior/tree-semantics reference.

> 2026-12-22 设置页架构重设计迁移：核心描述符现位于 `ui/core/src/settings/builtin/`，公共设置页位于 `ui/core/src/settings/pages/`，VCS/Git/GitHub 插件页位于 `plugins/{vcs,git,vcs-github}/src/settings/`；`plugins/vcs` 为新增 VCS 核心插件 crate。

SET-8D D2 references the same installation's Community debugger and run widget
configurables for labels, initial values, control dependencies, and provider
availability. The UI and runtime behavior are implemented in Rust; no JVM code
or additional assets are distributed.

SET-8D D3 derives the default analysis exclusion patterns from Community's
`AnalysisIgnoreDefaults` and uses the Community template-data, external-diff,
startup-task, and live-preview configurables as references for controls and
behavior. The implementations are Rust; no JVM code, Ultimate assets, or
Community screenshots are distributed.

SET-8E records the Community `database.data.views.appearance` configurable
metadata from the bundled grid plugin (`DataGridAppearanceConfigurable`). The
metadata identifies the existing Rust page; this slice ships no new assets.

SET-8B B4 stage 1 records the Community Mermaid settings configurable
(`Settings.Mermaid` / `MermaidSettingsConfigurable`) and its `MermaidSettingsState.Theme`
option names, default, labels and application-scoped theme semantics from the
locally installed bundled `com.intellij.mermaid` plugin jar and zh localization
bundle (Apache-2.0). The page is implemented in Rust; no JVM code, plugin
binaries or additional assets are distributed. The existing reference IDEA
instance has the Mermaid plugin disabled, so no current IDEA screenshot is
included.

## Vendored PSI local-query assets (PSI-2, 2026-12-19)

The following query files are derived from the `nvim-treesitter` project
(https://github.com/nvim-treesitter/nvim-treesitter), licensed under the
Apache License 2.0 (https://www.apache.org/licenses/LICENSE-2.0):

- `language-packs/core/src/psi/queries/rust.locals.scm` — derived from
  `queries/rust/locals.scm` (moved from `src/language/psi/queries/` in F-9).
- `language-packs/core/src/psi/queries/c.locals.scm` — derived from `queries/c/locals.scm`.
- `language-packs/core/src/psi/queries/cpp.locals.scm` — derived from `queries/cpp/locals.scm`.

Copyright nvim-treesitter contributors. Local modifications: SPDX license header and
attribution comments; the C++ query is concatenated with the C query by the PSI
provider instead of using Neovim's `; inherits: c` directive; queries are executed by
keyide's own neutral PSI locals collector. Each file retains its SPDX header.

## Runtime parser and grammar dependencies

- `tree-sitter` — MIT License.
- `tree-sitter-rust`, `tree-sitter-c`, `tree-sitter-cpp` — MIT License.
- `futures` — MIT/Apache-2.0 (used for LSP request/timeout racing in the language feature router).

These are used by the product Tree-sitter PSI provider and syntax layer; their full
license texts are distributed with their crates.

## Runtime JSON Schema and Grazi libraries (SET-9, 2026-12-25)

- `jsonschema` 0.67.0 and `referencing` 0.67.0 — MIT License
  (https://github.com/Stranger6667/jsonschema). Used for JSON Schema Draft
  4/6/7/2019-09/2020-12 validation, format assertions, and local/remote `$ref`
  resolution.
- `ureq` 3.6.0 — MIT OR Apache-2.0 (https://github.com/algesten/ureq), with
  `native-tls` 0.2.18 — MIT OR Apache-2.0
  (https://github.com/rust-native-tls/rust-native-tls). Used for bounded
  blocking HTTPS download of remote JSON Schema mappings on Windows.
- `harper-core` 3.2.0 and `harper-brill` 3.2.0 — Apache License 2.0
  (https://github.com/Automattic/harper). Used as the offline English
  grammar/spelling engine for the Grazi runtime; includes the Harper curated
  dictionary data shipped by those crates.
- `spellbook` 0.4.2 — MPL-2.0 (https://github.com/helix-editor/spellbook),
  used to recognize words in user-supplied Hunspell dictionaries, and
  `encoding_rs` — (Apache-2.0 OR MIT) AND BSD-3-Clause, used to decode them.
  KeyIDE does not bundle any additional Hunspell dictionaries.
- `serde-saphyr` 1.3.0 — MIT OR Apache-2.0
  (https://github.com/bourumir-wyngs/serde-saphyr). Used for YAML parsing and
  source locations in Schema diagnostics.
- Additional transitive licenses and full texts are distributed with the
  corresponding crates. The libraries are consumed as unmodified crates; no
  source code is copied into this repository.

## SchemaStore catalog and implicit JSON Schema data (2026-12-26)

- `products/idea/resources/json_schema/implicit_schemas.json` is derived from
  the Apache-2.0 IntelliJ Community OSS 271 resource
  `intellij.json.backend.jar!/jsonSchema/implicitSchemas.json` (JetBrains),
  reduced to the `name`, `fileMatch`, and `url` fields. It is used for
  implicit filename-to-schema matching; the schema documents themselves remain
  remote SchemaStore entries and are not bundled.
- `ui/core/src/settings/ui/controls.rs` (`WEB_SVG`) uses the globe outline from
  IntelliJ Community `expui/codeInsight/inlayGlobe_dark.svg` (Apache-2.0,
  JetBrains), tinted with the settings page icon color.
- SchemaStore catalog parsing, `fileMatch` matching, implicit provider priority,
  and the remote schema URL chooser behavior reference IntelliJ Community
  `JsonSchemaCatalogManager.java`, `JsonSchemaCatalogEntryFileMatcher.kt`,
  `JsonSchemaCatalogImplicitProviderFactory.kt`, `JsonSchemaCatalogConfigurable.kt`,
  and `JsonSchemaMappingsView.java` / `JsonSchemaMappingsViewUi.kt` (Apache-2.0),
  implemented independently in Rust without embedding JVM code.

## Design and code reuse references

- IntelliJ Community (Apache-2.0) — referenced for IntelliJ Platform UI
  architecture/contracts (DataContext/Action/Presentation/ToolWindow/Settings/
  Editor/StatusBar/Welcome/PSI/StubIndex concepts). Per user direction
  (2026-12-20), Apache-2.0-compatible source may be directly adapted/copied in
  future UI-foundation slices with original copyright/license headers retained;
  each adapted file/section will be registered here with source paths.
- gpui-kit (Apache-2.0, local path dependency) — UI components/host/runtime
  patterns and examples may be directly referenced/adapted.
- Helix editor queries (MPL-2.0) — reviewed for comparison while selecting PSI-2/3
  query behavior; no Helix files are currently vendored.
- rust-analyzer / rowan (MIT/Apache-2.0) — architecture ideas only; not a dependency.
- GitHub stack-graphs (MIT/Apache-2.0, archived upstream) — conceptual reference only;
  not a dependency.

## UI foundation slices (F-0/F-1, 2026-12-20)

- `platform/src/contracts/ui/host.rs` and `ui/core/src/host/mod.rs`
  implement host-service DTO/traits/globals following IntelliJ Platform's
  Application/Project/Window/DataContext service-boundary model; no JVM source
  file was copied verbatim in F-1. Future adapted files will be listed here.

## UI foundation slices (F-10.2, 2026-12-20)

F-10.2 finalized the root crate consolidation (`src/` top level only
`main.rs`/`app.rs`/`product.rs`/`plugins/` plus test-only `tests/`): existing
keyide product adapters moved to `keyide-product-idea` and existing generic
host/startup wiring moved to `keyide-ui` (`host::{ProductHooks,root}`,
`runtime::workspace`, `setup`), with tests relocated to `src/tests/`. No new
third-party source, dependency, or asset was introduced. IntelliJ Community
(Apache-2.0) remains the architecture reference for the IntelliJ Platform UI
service boundaries (DataContext/Action/ToolWindow/Settings/Editor/Host
Services) already registered above; no Kotlin/Java source was copied.

## UI foundation slices (F-10.1, 2026-12-20)

F-10.1 moved existing keyide product placeholder descriptors/factories into
`keyide-product-idea` (`placeholders.rs`) using the product package's already
present extracted SVG assets (`database_dark.svg`,
`pythonConsoleToolWindow@20x20_dark.svg`, `rust@20x20_dark.svg`), moved the
tree-panel icon projection into `keyide-product-idea::tree_panel`, and moved
generic panel data services into `keyide-ui::panels`; no new third-party source
or asset was introduced.

## UI foundation slices (F-9, 2026-12-20)

F-9 moved the existing keyide Tree-sitter/PSI/Markdown language pack and
gpui-kit LSP provider seam into the independent `keyide-language-pack-core`
crate without copying new third-party source. It uses the same Apache-2.0
`nvim-treesitter` locals queries listed above (now under
`language-packs/core/src/psi/queries/`) and depends on the
already-declared `tree-sitter`, `tree-sitter-rust`, `tree-sitter-c`,
`tree-sitter-cpp` (MIT), `lsp-types` (MIT/Apache-2.0) and `anyhow`
(MIT/Apache-2.0) crates; `lsp-types`/`anyhow` are only used at the
gpui-kit provider seam, and the test-only dev-dependency uses the existing
local `gpui-kit` path crate for `#[gpui_kit::test]`. IntelliJ Community
(Apache-2.0) ParserDefinition/PSI/FileViewProvider/StubIndex concepts remain
the architecture reference for the platform PSI core and the moved
providers; no JVM source was copied.

## UI foundation slices (F-8.2, 2026-12-20)

F-8.2 migrated existing keyide runtime/window-session code into `keyide-ui`
and `keyide-platform` without copying JVM source; the following IntelliJ
Community (Apache-2.0) sources are recorded as architecture/behavior
references for the generic pieces:

- `platform/ide-core/src/com/intellij/openapi/wm/WindowManager.kt` /
  `window/WindowInfo` concepts (window-scoped runtime identity, active window
  vs per-window state) referenced by
  `ui/core/src/runtime/window.rs`,
  `ui/core/src/runtime/window_sessions.rs` and
  `ui/core/src/runtime/workspace.rs`.
- `platform/platform-impl/src/com/intellij/openapi/wm/impl/IdeFrameImpl.kt`
  and `ProjectFrameHelper.kt` (per-frame project/session binding and
  project-switch rebinding semantics) referenced by
  `ui/core/src/runtime/workspace.rs`.
- `platform/platform-impl/src/com/intellij/ide/plugins/PluginManager.kt` /
  `DynamicPluginManager` lifecycle boundaries (host activation, stop/restart,
  failure withdrawal) referenced by
  `ui/core/src/runtime/extension_host.rs`.

No Kotlin/Java source was copied verbatim; only architecture, sizing and
interaction semantics were translated into Rust + gpui-kit. Existing keyide
code moved between crates retains its original repository authorship.

## UI foundation slices (F-6, 2026-12-20)

F-6 migrated existing keyide dock/chrome/workspace code into `keyide-ui`
without copying JVM source; the following IntelliJ Community (Apache-2.0)
sources are recorded as architecture/behavior references for the migrated
generic pieces:

- `platform/platform-impl/src/com/intellij/openapi/wm/impl/ToolWindowManagerImpl.kt`
  and `ToolWindowPane.kt` — window-scoped tool-window layout/state and
  primary/split stripe grouping referenced by
  `ui/core/src/tool_windows/dock/{layout_state,locator,layout}.rs`.
- `platform/platform-impl/src/com/intellij/openapi/wm/impl/status/ToolWindowDragHelper.kt`
  and `AbstractDroppableStripe` — drop-target halves/rail preview and drag
  feedback referenced by `ui/core/src/tool_windows/dock/dnd/`.
- `ToolWindowHeader` / `IslandsTabPainter` / `SquareStripeButtonLook` —
  panel-header band, tab selection, and stripe cell geometry referenced by
  `ui/core/src/tool_windows/dock/skin/` and
  `ui/core/src/chrome/rail/`.
- `platform/platform-impl/src/com/intellij/openapi/wm/impl/ToolWindowStripeButton.kt`
  and `ToolWindowPaneNewButtonManager.kt` — stripe slot ordering/placement
  semantics referenced by `ui/core/src/chrome/rail/`.
- IntelliJ Platform `DataContext` / action-system / `ToolWindowManager` service
  boundaries referenced by `ui/core/src/workbench/ide_frame/` and the
  `FrameHost` / `StatusBarHost` provider seams.

No Kotlin/Java source was copied verbatim; only architecture, sizing and
interaction semantics were translated into Rust + gpui-kit. Existing keyide
geometry/pixel tests remain the visual acceptance evidence.

## UI foundation slices (F-7, 2026-12-20)

- `platform/src/language/{text,edits,router}.rs` and
  `ui/core/src/editor/{highlighter,session,popups}.rs`,
  `ui/core/src/panels/editor/mod.rs` are adaptations of existing
  keyide product-core code (F-7 boundary migration). Telemetry-free generic
  layering follows IntelliJ Platform's Editor/FileEditorManager/LanguageService
  seams; `com.intellij.openapi.fileEditor.FileEditorManager` and
  `com.intellij.openapi.editor.Editor` concepts are referenced for the
  `EditorHost`/`EditorPanelHost` provider split. No JVM source was copied.


## 像素级 UI 返工（2026-12-21，R2-01..03 / 7fffd44）

- `products/idea/assets/icons/` 新增 13 个明暗 expui 图标（`copy/cut/delete/export/menuSaveAll/menuSearch/menuSettings/paste/print/redo/refresh/undo`），
  由 `tools/extract-menu-icons.py` 从本机 IntelliJ IDEA Community (OSS) 安装包
  `lib/intellij.platform.icons.jar` 逐字节抽取（Apache-2.0，JetBrains）；`icon_table.rs` 同步登记。
- `products/idea/src/menu_data.rs` 的 12 组主菜单目录由
  `.scratch/ui-parity-rework/_tools/extract_menus.py` + `gen_menu_data.py` 生成：
  结构/动作 id/默认快捷键来自 IntelliJ IDEA Community (OSS) 安装包 action XML 与
  `intellij.platform.resources.jar!/keymaps/$default.xml`（Apache-2.0），中文显示文本参考
  IDEA 2026.3 中文语言包（仅作为文本参考数据，不随仓库分发语言包文件）；文件菜单逐行按
  IDEA 2026.3.1 实拍截图核对。`ui/core/src/actions/expanded_menu.rs` 的弹出菜单
  像素几何/行高/内距/两行项参考 `_ref/intellij-community` 的 `ActionMenu.kt`、
  `IdeJMenuBar.kt`、`DarculaMenuItemBorder.java`、`MainMenuWithButton.kt`（Apache-2.0）翻译为
  Rust + gpui-kit，未复制 JVM 源码。
- Home 标题栏渐变中心色 `#48314A` 取自用户本机 IDEA Community 2026.3 Home 实拍截图逐像素拟合
  （算法仍为 `_ref` `IslandsGradientPainter.kt` 的 Apache-2.0 语义）。

## 像素级 UI 返工（2026-12-21，R2-07 菜单层级/多级子菜单）

- `products/idea/assets/icons/` 新增 18 个 Git/VCS 菜单 expui 图标
  （`gitCommit/gitPush/gitUpdate/gitFetch/gitMerge/gitBranch/gitPatch/gitStash/gitClone/gitGithub/gitGitlab/gitWorktree/gitLog/gitAdd/gitRemove/gitTag/gitRollback/gitAnnotate`），
  由 `tools/extract-menu-icons.py` 从本机 IntelliJ IDEA Community (OSS) 安装包
  `lib/intellij.platform.icons.jar`、`vcs-git.jar` 相关 `intellij.vcs.*.jar` 逐字节抽取
  （Apache-2.0，JetBrains；GitHub/GitLab logo 来自 OSS 安装包 `vcs/vendors/github*.svg`、
  `gitLabLogo.svg`）；`icon_table.rs` 由 `tools/rebuild-icon-table.py` 重建并登记。
- `products/idea/src/menu_data.rs` 12 组主菜单树由
  `.scratch/ui-parity-rework/_tools/extract_menus.py`（只把显式 `popup="true"` 的组保留为子菜单，
  其余 `<group>` 容器按 IDEA 语义拍平并入父级）与 `gen_menu_data.py` 生成：
  View 菜单对照 `.scratch/idea-ref/view-menu-idea-vs-keyide.png`（IDEA Community 2026.3）
  与 `_ref/intellij-community` `PlatformActions.xml`；Git 菜单的
  `Git.MainMenu` / `Git.MainMenu.MergeActions` / `Git.MainMenu.RebaseActions` /
  `Patch.MainMenu` / `Git.MainMenu.LocalChanges` / `Git.MainMenu.FileActions` /
  `GitHub.MainMenu` / `GitLab.Main.Group` 组结构取自 IDEA Community (OSS) `vcs-git.jar`
  的 `META-INF/plugin.xml` 与其他 OSS vcs 插件 XML（Apache-2.0），中文标题参考
  IDEA 2026.3 中文语言包；CLion Git 菜单实拍仅作结构对照。
  `ui/core/src/actions/expanded_menu.rs` 递归多级子菜单/翻转/滚动裁切按
  IDEA `ActionMenu.kt`、`ExpandableMenu.kt` 语义重写为 Rust + gpui-kit，未复制 JVM 源码。

- 设置页「更新」专用页（`ui/core/src/settings/pages/updates_page.rs`）行为/布局参考
  IntelliJ Community (Apache-2.0) `UpdateSettingsConfigurable.kt`、`UpdateOptions.kt` 与
  `UpdateSettingsUIProvider` 扩展；`products/idea/assets/icons/toolbox.svg` 由本机
  IntelliJ IDEA Community (OSS) 安装包 `lib/intellij.platform.icons.jar!/nodes/toolbox.svg`
  逐字节抽取（Apache-2.0，JetBrains），用于设置页推荐区 40×40 彩色图标。

- 设置页「数据共享」专用页（`ui/core/src/settings/pages/privacy_page.rs`）布局/行为参考
  IntelliJ Community (Apache-2.0) `ConsentConfigurable.java`、`ConsentSettingsBody.kt`、
  `ConsentSettingsUi.java`、`UsageStatisticsConsentUi.kt`、`AiDataCollectionConsentUi.kt`；
  三项同意的名称与正文取自本机 IDEA Community (OSS) 安装包
  `lib/intellij.platform.resources.jar!/consents.json`（Apache-2.0，JetBrains），中文说明/标题参考
  `IdeBundle.properties` 与本机 localization-zh 资源。

- 设置页「HTTP 代理」专用页（`ui/core/src/settings/pages/http_proxy_page.rs`）行为/布局参考
  IntelliJ Community (Apache-2.0) `ProxySettingsUi.kt`、`HttpProxyConfigurable.java`、
  `OverrideCapableProxySettings.kt`、`HttpConfigurable.java`；中文文案/校验错误取自本机
  IDEA 2026.3 中文语言包的 `UIBundle.properties` / `IdeBundle.properties`；外链箭头、展开箭头与
  spinner 三角为独立绘制的 Rust/gpui-kit 矢量图形，未复制 JVM 源码。

- 设置页「密码」专用页（`ui/core/src/settings/pages/passwords_page.rs`）行为/布局参考
  IntelliJ Community (Apache-2.0) `PasswordSafeConfigurable.kt`、`PasswordSafeSettings.kt`；
  中文文案/校验错误取自本机 IDEA 2026.3 中文语言包 `CredentialStoreBundle.properties`；
  `ui/core/src/settings/ui/controls.rs` 中齿轮图标路径取自本机 IDEA Community (OSS)
  安装包 `lib/intellij.platform.icons.jar!/expui/general/settings.svg`（Apache-2.0，JetBrains）
  并重新着色为单色掩码；文件夹/角标/其余图标为独立绘制。

- 设置页「文件颜色」专用页（`ui/core/src/settings/pages/file_colors_page.rs`）行为/布局参考
  IntelliJ Community (Apache-2.0) `FileColorsConfigurable.kt`、`FileColorsModel.java`、
  `FileColorManagerImpl.java`；暗色颜色值对齐本机 IDEA 主题导出
  `.scratch/idea-ref/ManyIslandsDark-from-idea-2026.3.theme.json` 的 `FileColor.*`；中文文案/作用域名参考
  本机 IDEA 2026.3 中文语言包 `IdeBundle/AnalysisBundle/ProjectConceptBundle` 资源；工具栏与帮助图标为
  独立绘制的 gpui-kit 矢量图形，未复制 JVM 源码。

- 设置页「作用域」专用页（`ui/core/src/settings/pages/scopes_page.rs`）行为/布局参考
  IntelliJ Community (Apache-2.0) `ScopeChooserConfigurable.java`、`ScopeConfigurable.java`；中文文案/校验错误参考
  本机 IDEA 2026.3 中文语言包 `IdeBundle/LangBundle/ProjectBundle/AnalysisBundle/ProjectConceptBundle` 资源；
  工具栏图标为独立绘制的 gpui-kit 矢量图形，未复制 JVM 源码。

- 设置页「通知」专用页（`ui/core/src/settings/pages/notifications_page.rs`）行为/布局参考
  IntelliJ Community (Apache-2.0) `NotificationsConfigurable.java`、`NotificationsConfigurableUi.kt`、
  `NotificationsConfigurablePanel.java`、`NotificationSettingsUi.kt`、`NotificationSettings.kt`、
  `DoNotAskConfigurableUi.kt`、`NotificationsConfigurationImpl.java`、`NotificationLocation.kt`；中文文案参考
  本机 IDEA 2026.3 中文语言包 `IdeBundle/IdeCoreBundle.properties`；通知位置四枚 16×16 图标与 16×16
  播放声音图标取自本机 IDEA Community (OSS) 安装包 `lib/intellij.platform.icons.jar` 的
  `expui/actions/notifications{TopRight,BottomRight,TopLeft,BottomLeft}_dark.svg` 与
  `expui/actions/playSound_dark.svg`（Apache-2.0，JetBrains；播放图标重着色为单色掩码）。

- 设置页「数据编辑器和查看器」专用页（`ui/core/src/settings/pages/data_editors_page.rs`）
  行为/布局参考 IntelliJ Community (Apache-2.0) 内置 `com.intellij.grid` 插件
  `DataGridAppearanceConfigurable`、`DataGridAppearanceConfigurableKt`、`DataGridFontOptionsPanel`、
  `DataGridAppearanceSettingsImpl`、`TableAndTextCsvFormatPreview`（20 行预览示例即其 `DUMMY_HEADER`/
  `DUMMY_DATA` 数据）及平台 `AbstractFontOptionsPanel.java`、`EditorFontsConstants.java`；中文标签参考本机
  IDEA 2026.3 中文语言包 `IdeBundle/DataGridBundle` 资源；排序三角与复选勾图标为独立绘制的矢量图形，
  未复制 JVM 源码或图标资产。

- 设置页「快速列表」专用页（`ui/core/src/settings/pages/quick_lists_page.rs`）行为/布局参考
  IntelliJ Community (Apache-2.0) `QuickListsPanel.java`、`QuickListsUi.java`、`QuickListPanel.java`、
  `QuickListContent.kt`、`QuickListsManager.kt`、`QuickList.java`、`ChooseActionsDialog.java`、
  `ListModelEditor.java`、`ListModelEditorBase.java`；中文文案参考本机 IDEA 2026.3 中文语言包
  `IdeBundle/KeyMapBundle/UIBundle` 资源；`+`/`−`/分隔符/上移/下移/复选勾图标为按测量独立绘制的矢量图形，
  未复制 JVM 源码或图标资产；动作选择弹层展示 keyide 自身 `ActionRegistry` 的真实动作分组与标题。

- 设置页「必需插件」专用页（`ui/core/src/settings/pages/required_plugins_page.rs`）
  行为/布局参考 IntelliJ Community (Apache-2.0) `ExternalDependenciesConfigurable.java`、
  `ExternalDependenciesManagerImpl.java`、`ExternalDependenciesManager.java`、`DependencyOnPlugin.java`、
  `ExternalDependenciesConfigurableProvider.java`；中文文案参考本机 IDEA 2026.3 中文语言包
  `IdeBundle/UIBundle/LangBundle` 资源；`+`/`−`/编辑铅笔与通用插件 Logo 为按像素测量独立绘制的矢量图形，
  未复制 JVM 源码或图标资产；插件下拉展示 keyide 自身内置与运行时 Extension Host 的真实插件描述符。

- 设置页「受信任的位置」专用页（`ui/core/src/settings/pages/trusted_locations_page.rs`）
  行为/布局参考 IntelliJ Community (Apache-2.0) `TrustedHostsConfigurable.kt`、`TrustedPathsSettings.kt`、
  `TrustedPaths.kt`；中文文案参考本机 IDEA 2026.3 中文语言包 `IdeBundle/UIBundle/LangBundle` 资源；
  `+`/`−`/↑/↓ 图标为按测量独立绘制的矢量图形，未复制 JVM 源码或图标资产。

- 设置页「路径变量」专用页（`ui/core/src/settings/pages/path_variables_page.rs`）
  行为/布局参考 IntelliJ Community (Apache-2.0) `PathMacroConfigurable.java`、`PathMacroListEditor.java`、
  `PathMacroListEditorUI.kt`、`PathMacroTable.java`、`PathMacroEditor.kt`、`PathMacrosImpl.kt`、
  `PathMacrosCollector.kt`；中文文案参考本机 IDEA 2026.3 中文语言包 `messages/ApplicationBundle` 与
  `messages/IdeBundle` 资源；`+`/`−`/编辑铅笔图标为按测量独立绘制的矢量图形，未复制 JVM 源码或图标资产。


- 设置页「Presentation Assistant」专用页（`ui/core/src/settings/pages/presentation_assistant_page.rs`）
  行为/布局参考 IntelliJ Community (Apache-2.0) `PresentationAssistantConfigurable.kt`、`PresentationAssistantSettings.kt`、
  `PresentationAssistant.kt`、`KeymapKind.kt`、`ShortcutPresenter.kt`、`ActionInfoPopupGroup.kt`；中文文案参考本机
  IDEA 2026.3 中文语言包 `messages/IdeBundle`；下拉箭头与菜单为独立绘制的 gpui-kit 控件，未复制 JVM 源码或图标资产。

- 设置页「按键映射」专用页（`ui/core/src/settings/pages/keymap.rs`、`keymap_data.rs`）行为/布局参考
  IntelliJ Community (Apache-2.0) `KeymapPanel.java`、`KeymapPanelUi.java`、`KeymapSchemeManager.java`、`KeymapScheme.java`、
  `KeymapImpl.kt`、`KeymapManagerImpl.kt`、`AbstractSchemesPanel.java`、`KeymapSelector.java`、`EditableSchemesCombo.java`、
  `ActionsTree.java`、`KeyboardShortcutDialog.java`、`ActionTreeGroupUtil.kt`；中文文案参考本机 IDEA 2026.3 中文语言包
  `KeyMapBundle`/`IdeBundle`/`ApplicationBundle`/`ActionsBundle`/`ExternalSystemBundle`/`CommonBundle`；图标与键帽为按测量
  独立绘制的矢量图形，未复制 JVM 源码或图标资产；动作树数据取自 keyide 自身真实 `ActionRegistry`/`menu_data`。

## G 系列 UI 框架补齐（2026-12-21）

G-1..G-6（记录于 `PLAN.md` 当前总计划/历史提交；旧版硬化计划文档已清理）参考 IntelliJ Community
（Apache-2.0）公开的 UI 框架概念/行为契约（ActionGroup/Presentation/ShortcutSet/
ConfigurableProvider/Configurable/OptionsEditorContext/ModalityState/TransactionGuard/
Inspections/FindReplace/DialogWrapper/Popup/Balloon/NlsString/DynamicBundle 等）并以
Rust + gpui-kit 独立重写；本轮未逐字复制 JVM/Kotlin 源码或资产。R3-02 设置目录分类与
中文名称参考本机 IDEA Community 2026.3 安装包的公开插件描述符与 localization-zh 资源
（标签/名称数据），未复制 Ultimate 或闭源内容；`spec.rs` 新增页面选项为独立编写的通用
设置模型。


## 设置页新页面与公共框架补充（2026-12-21，提交 `5f6f4d8`）

- 设置页「Backup and Sync」（`ui/core/src/settings/pages/backup_sync_page.rs`）行为/布局参考
  IntelliJ Community (Apache-2.0) `SettingsSyncConfigurable.kt`；中文文案参考本机 IDEA 2026.3 中文语言包
  `SettingsSyncBundle`；页面为未接线占位状态的真实说明行/登录按钮，未复制 JVM 资产。

- 设置页「路径导航 / Breadcrumbs」（`breadcrumbs_page.rs`）行为/布局参考 IntelliJ Community (Apache-2.0)
  `BreadcrumbsConfigurable.java`、`BreadcrumbsConfigurableUI.kt`、`BreadcrumbsProvider.java`、
  `EditorSettingsExternalizable.java`；中文文案/校验参考本机中文语言包；控件为独立绘制的 gpui-kit 组合。

- 设置页「编辑器控制台」（`editor_console_page.rs`）行为/布局参考 IntelliJ Community (Apache-2.0)
  `ConsoleConfigurable.java`、`ConsoleConfigurableUI.kt`、`ConsoleEncodingComboBox.kt`、
  `ConsoleFoldingSettings.java`、`ConsoleBuffer.java`、`EditorSettingsExternalizable.java`、
  `EncodingManagerImpl.java`、`UISettings.kt`；默认栈折叠规则与中文文案参考本机 IDEA 2026.3 安装包/语言包；
  控件图标独立绘制，未复制 JVM 源码或图标资产。

- 设置页「粘性行 / Sticky Lines」（`sticky_lines_page.rs`）行为/布局参考 IntelliJ Community (Apache-2.0)
  `StickyLinesConfigurable.kt`、`StickyLinesConfigurableUI.kt`、`StickyLinesProviderConfigurable.kt`、
  `EditorSettingsExternalizable.java`；中文文案参考本机中文语言包；语言列表来自 keyide 自身真实
  `LanguageRegistry`，未硬编码 IDEA 参考语言资产。

- 设置页「代码折叠 / Code Folding」（`editor_folding_page.rs`）行为/布局参考 IntelliJ Community (Apache-2.0)
  `CodeFoldingConfigurable.kt` 与 6 个 provider 的真实选项/中文文案（本机 IDEA OSS jar/localization-zh）；
  控件与图标独立绘制，未复制 JVM 源码或图标资产。

- 设置页「自动导入 / Auto Import」（`editor_import_page.rs`）行为/布局参考 IntelliJ Community (Apache-2.0)
  `AutoImportOptionsConfigurable.kt`、`ImportTable.java`、`JavaAutoImportOptions.kt`、`ListTableWithButtons.java`、
  `XmlAutoImportOptionsProvider.kt`、`XmlSettings.java`（Java/XML 实现类从本机 IDEA OSS jar 反汇编核实）；
  中文文案参考本机 `localization-zh` 的 `JavaBundle/ApplicationBundle/XmlBundle/ProjectConceptBundle`；图标独立绘制。

- 设置页「实时模板 / Live Templates」（`live_templates_page.rs`）行为/布局参考 IntelliJ Community (Apache-2.0)
  `LiveTemplatesConfigurable.java`、`TemplateListPanel.java`、`LiveTemplateTree.java`、`TemplateSettings.java`、
  `LiveTemplateSettingsEditor.java`；内嵌默认模板数据（7 组 339 条文本/变量/上下文/描述与中文描述）取自
  本机 IDEA Community OSS 安装包内置 Live Template 定义/中文语言包资源（Apache-2.0，JetBrains），
  仅作为页面默认模板目录数据使用；页面图标与交互控件独立绘制，未复制 JVM 图标资产。

- 设置页「保存时的操作 / Actions on Save」（`actions_on_save_page.rs`）行为/布局参考 IntelliJ Community
  (Apache-2.0) `ActionsOnSaveConfigurable.java`、`ActionOnSaveColumnInfo.kt`、`ActivatedOnColumnInfo.kt`、
  `FormatOnSaveActionInfoProvider`/`BuildOnSaveInfoProvider` 等；中文文案参考本机 IDEA 2026.3 中文语言包；
  文件类型选项来自 keyide 自身真实 `FileTypeRegistry`，图标/控件独立绘制。

- 设置页「控制台字体 / Console Font」（`console_font_page.rs`）行为/布局参考 IntelliJ Community (Apache-2.0)
  `ColorAndFontOptions.java`、`FontOptions.java`、`AbstractFontOptionsPanel.java`、`SchemesPanel`、
  `EditorFontsConstants.java`、`consoleColorScheme.kt`、`ColorAndFontOptions.ConsoleFontConfigurableFactory`；
  中文文案参考本机 `ApplicationBundle/IdeBundle`；Scheme 列表来自 keyide 真实界面主题，预览/图标独立绘制，
  未复制 JVM 源码或图标资产。

- 设置页「外部工具 / External Tools」（`external_tools_page.rs`）行为/布局参考 IntelliJ Community (Apache-2.0)
  `com.intellij.tools.*`（`ToolConfigurable`、`BaseToolsPanel`、`ToolsPanel`、`Tool`、`ToolManager`、
  `ToolsProcessor`、`ToolEditorDialog`、`ToolEditorDialogPanel`、`FilterInfo`）；中文文案参考本机
  `ToolsBundle.properties`；工具栏/弹层图标按测量独立绘制，未复制 JVM 图标资产。

- 设置页「阅读器模式 / Reader Mode」（`reader_mode_page.rs`）行为/布局参考 IntelliJ Community (Apache-2.0)
  `ReaderModeConfigurable.kt`、`ReaderModeSettings.kt`、`ReaderModeSettingsImpl.kt`、
  `VisualFormattingSchemesCombo.kt`、`ReaderModeProviders.kt`、`ReaderModeListener.kt`；中文文案参考本机
  IDEA 2026.3 中文语言包 `LangBundle/IdeBundle/ApplicationBundle`；控件与文字排版独立实现，未复制 JVM 资产。
  页面复用了新公共框架 `widgets.rs`/`form.rs`/`raw_keys.rs`/`registry.rs`（均为独立编写的 Rust/gpui-kit 实现）。

- 新页面公共框架 `widgets.rs`/`raw_keys.rs`/`form.rs`/`registry.rs`/测试底座 `support.rs` 为通用 UI/表单/
  持久化/测试基础设施；组件几何/配色规则参考 IDEA 设置页 Islands Dark 实测与公开主题令牌，SVG 图标均为
  独立绘制的矢量图形（不含从 JAR 复制的图标/字节码资产）。


## VCS 设置区（2026-12-22 开始推进）

- VCS hub 总览 / `vcs.changelist` / `vcs.issue-navigation` 的页面行为、布局、文案与校验规则参考
  IntelliJ Community（Apache-2.0）`VcsManagerConfigurable.java`、`ChangelistConflictConfigurable.kt`、
  `VcsApplicationSettings.java`、`VcsConfiguration.java`、`ChangelistConflictTracker.java`、
  `IssueNavigationConfigurable.kt`、`IssueNavigationConfiguration.java`、
  `IssueLinkConfigurationDialog.kt`、`ConfigurableEditor.java`、`ConfigurablesListPanel.kt`；
  中文文案取自本机 IDEA 2026.3 中文语言包 `messages/VcsBundle`/`messages/UIBundle`；
  页面图标（+ / 铅笔 / 减号）与控件为独立绘制的 gpui-kit 组合，未复制 JVM 图标资产；
  `regex` 依赖经 `keyide-platform::regex_support` 中性封装使用（Apache-2.0/MIT 开源 crate）。

- `vcs.confirmation` 的页面行为、布局、文案与持久化语义参考 IntelliJ Community（Apache-2.0）
  `VcsGeneralSettingsConfigurable.kt`、`VcsGeneralEditorOptionsExtension.kt`、`OptionsAndConfirmations.java`、
  `VcsConfiguration.java`、`VcsContentAnnotationSettings.java`、`ReadonlyStatusHandlerImpl.java`、
  `VcsApplicationSettings.java`，以及本机 IDEA Community OSS 安装包中的
  `GitVcsApplicationSettings`/`GitLogCommitEditingConfigurable` 字节码与描述符；
  中文文案取自本机 IDEA 2026.3 中文语言包 `messages/VcsBundle`/`messages/GitBundle`/
  `messages/ApplicationBundle`；下拉 chevron、spinner 三角与复选控件为独立绘制的 gpui-kit 组合，
  未复制 JVM 图标资产。

- `vcs.log` 的页面行为、布局、文案与持久化语义参考 IntelliJ Community（Apache-2.0）
  `VcsLogConfigurable.kt`、`VcsLogApplicationSettings.kt`、`VcsLogSharedSettings.java`、
  `FileHistoryUiProperties.kt`、`VcsLogDefaultColumn.kt`、`VcsLogColumnUtil.kt`；
  中文文案取自本机 IDEA 2026.3 中文语言包 `messages/VcsLogBundle`、`messages/UIBundle`、
  `messages/ApplicationBundle` 与 `messages/GitBundle`（GPG 签名列名）；控件为独立绘制的
  gpui-kit 组合，未复制 JVM 图标资产。

- `vcs.shelf` 的页面行为、布局、文案与位置弹层语义参考 IntelliJ Community（Apache-2.0）
  `ShelfProjectConfigurable.kt`、`ShelfStorageConfigurationDialog.java`、
  `ShelfStorageConfigurationUi.kt`、`ShelveChangesManager.kt`、`VcsConfiguration.java`；
  中文文案取自本机 IDEA 2026.3 中文语言包 `messages/VcsBundle`；弹层与控件为独立绘制的
  gpui-kit 组合，未复制 JVM 图标资产。

- `vcs.mapping` 的页面行为、布局、文案与目录映射/弹层语义参考 IntelliJ Community（Apache-2.0）
  `VcsMappingConfigurable.kt`、`VcsDirectoryConfigurationPanel.kt`、
  `VcsMappingConfigurationDialog.kt`、`SuggestedVcsComparator.kt`、`VcsDirectoryMapping.java`、
  `NewMappings.java`、`VcsSharedProjectSettings.kt`；中文文案取自本机 IDEA 2026.3 中文语言包
  `messages/VcsBundle`/`messages/UIBundle`；表格/工具栏/弹层与控件为独立绘制的 gpui-kit 组合，
  未复制 JVM 图标资产。

- `vcs.commit` 的页面行为、布局、文案与提交检查/消息检查语义参考 IntelliJ Community（Apache-2.0）
  `CommitDialogConfigurable.kt`、`CommitMessageInspectionsPanel.kt`、
  `CommitMessageInspectionDetails.kt`、`SubjectBodySeparationInspection.java`、
  `BodyLimitInspection.kt`、`SubjectLimitInspection.kt`、`VcsConfiguration.java`、
  `CommitMessageInspectionProfile.java`、`RunConfigurationBeforeCommitHandlerFactory.kt`、
  `TodoCheckinHandler.kt`；中文文案取自本机 IDEA 2026.3 中文语言包 `messages/VcsBundle`、
  `messages/UIBundle`、`messages/InspectionsBundle`、`messages/ApplicationBundle`、
  `messages/SmRunnerBundle`、`messages/CopyrightBundle`；警告三角/下拉/微调三角/复选等控件为
  独立绘制的 gpui-kit 组合，未复制 JVM 图标资产。


- `vcs.file-status-colors` 的页面行为、布局、文案与颜色面板语义参考 IntelliJ Community（Apache-2.0）
  `FileStatusColorsConfigurable.kt`、`FileStatusColorsTableModel.java`、`FileStatusColorsTable.java`、
  `FileStatusColorDescriptor.java`、`FileStatusFactory.java`、`FileStatusImpl.java`、`ColorPanel.java`；
  中文文案取自本机 IDEA 2026.3 中文语言包 `messages/ApplicationBundle`/`messages/LangBundle`/
  `messages/PlatformEditorBundle`/`messages/UIBundle`/`messages/VcsBundle`；控件与颜色弹层为独立绘制的
  gpui-kit 组合，未复制 JVM 图标资产。


- `vcs.git` 的页面行为、布局、文案与持久化语义参考 IntelliJ Community（Apache-2.0）及本机
  Community OSS `vcs-git` 模块反编译所见的 `GitVcsPanel`、`GitExecutableSelectorPanel`、
  `GitVcsOptions`、`GitVcsSettings`、`GitVcsApplicationSettings`、`GitSharedSettings`、
  `GpgSignConfigurableRow` 等类行为；中文文案取自本机 IDEA 2026.3 中文语言包
  `messages/GitBundle`/`messages/VcsBundle`/`messages/DvcsBundle`；文件夹/展开箭头/复选/spinner 控件
  复用独立绘制的 gpui-kit 组合，未复制 JVM 图标资产。


- `vcs.github` 与 `vcs.gitlab` 的页面结构、文案与空态/复选布局参考 IntelliJ Community（Apache-2.0）
  `GithubSettingsConfigurable`、`GitLabSettingsConfigurable` 页面行为及本机 IDEA 2026.3 实测参考帧；
  中文标签为对应英文文案的中文界面表述；表格/工具栏/复选/输入控件为独立绘制的 gpui-kit 组合，
  未复制 JVM 图标资产。

## IDEA-compatible English message resources (2026-12-23)

- `platform/i18n/base/messages/` contains English `.properties` message bundles copied from
  the `Key-rs/programs` workspace's read-only `_ref/intellij-community` checkout at revision
  `7f5226889` plus matching resources from the local IntelliJ IDEA installation. Sources include
  platform `IdeBundle`, `UIBundle`, `ApplicationBundle`, `PlatformEditorBundle`, `DiffBundle`,
  `XDebuggerBundle`, `VcsBundle`, `ActionsBundle`, `LanguageAndRegionBundle`,
  `NonModalWelcomeScreenBundle`, and `LocalHistoryBundle`. The Community source
  files are Apache-2.0; preserve their `bundle:key` identity and this attribution when adapting
  translations. The properties loader handles Java escapes and continuation lines.
- `platform/i18n/plugins/localization-zh/lib/localization-zh.jar` is the JetBrains bundled
  Chinese language pack (`com.intellij.zh`, `languageBundle locale="zh-CN"`), loaded as a
  read-only data plugin. `platform/i18n/keyide/zh-CN/KeyideBundle_zh_CN.properties` is the
  keyide-authored overlay for strings absent from the official pack. English fallback values
  come from the Apache-2.0 Community source bundles in `platform/i18n/base/messages/`.
- Locale compatibility uses the IntelliJ `LocalizationStateService` component and
  `selectedLocale` option in `options/ide.general.xml`, but the file is written only under keyide's
  own config directory. The user's IDEA configuration directory is not read or modified.

- The code completion Popup settings use the Apache-2.0 IntelliJ Community
  `CodeCompletionConfigurable`, `CodeInsightSettings` and `CommandCompletionConfigurable`
  as references for option order, defaults and linkage. The Java exclusion link and HTML
  section follow the local Community UI. Controls use shared KeyIDE widgets; no JVM classes,
  plugin language-pack resources or icons are bundled for this page.

- The advanced editor settings layouts and behaviors reference IntelliJ Community
  `InspectionToolsConfigurable`, `AllFileTemplatesConfigurable`, `FileEncodingConfigurable`,
  `FileTypeConfigurable`, `InlaySettingsConfigurable`, `IntentionSettingsConfigurable`,
  and the installation's IntelliLang Settings dialog. The default ignore patterns mirror
  the Apache-2.0 Community `FileTypeManagerImpl.DEFAULT_IGNORED` list. No JetBrains templates,
  inspection catalogs, injection definitions, language-pack files, or plugin icons were copied.
