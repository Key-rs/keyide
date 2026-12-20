# keyide UI 框架补齐计划（G 系列，2026-12-21）

> 目标：在 R3 余项/R4/R5 像素返工之前，把 `keyide-ui` 从“骨架 + 基础实现”补到能稳定支撑
> IDEA Community 级完整可见 UI 的中粒度框架；不重写内核、不改 `keyide-platform` 既有中性契约
> （仅新增 DTO/EP/服务）、不改 gpui-kit/gpui-base。每个切片代码与文档分开提交、全量门禁绿。

## 测试基线（G 系列完成后）

- 全量：**1091 passed / 5 ignored / 0 failed**（G 系列前基线 1031 passed / 5 ignored）
  - 根包 349、`keyide-language-pack-core` 21、`keyide-platform` 429 + 5 ignored、
    真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 66、
    `keyide-product-minimal` 5、`keyide-ui` 211（158 → 211，+53）
- 可见占位扫描：`TOTAL 5`（内部日志/expect 3 + 测试断言 2，**可见 = 0**）
- 门禁：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、
  `cargo check --workspace --all-targets`、`cargo test --workspace -j 2` 全绿。

## G-1 组件/UI DSL 与测试基建（完成，`99faf7f`）

- 组件（`crates/keyide-ui/src/components/{controls,models,forms,gallery,mod}.rs`）：
  - 新控件：`UiSpinner`（上下限/步长/禁用/at_min/at_max/回调）、`UiSlider`（归一化/夹取/非有限值）、
    `UiSegmentedButton`（互斥/禁用项/回调）、`UiCollapsibleRow`、`UiDetailsComponent`、
    `UiPathField`（InputState + Browse 回调/错误态）、`UiColorField`（`#RRGGBB` 解析/hex/禁用/错误）、
    `UiKeymapRecorder`（开始/录制/归一化 `Ctrl+Shift+K`/取消/无效态）与 `UiValidationState`。
  - 模型：`UiTableModel`（列定义/行选择/多选/禁用行/过滤/可排序/虚拟窗口/空态/加载态）、
    `UiListModel`、`UiTreeModel`（按 parent 层级/展开/过滤自动展开/选择/虚拟窗口/空态/加载态），
    均带 gpui-kit 渲染。
  - `FormBuilder`/`FormRow`：`enabled`/`visible`/`control_width`/`comment_above`/`validator` +
    `FormLinkage`（enabled_if/visible_if/hide_if）求值、字段校验、spacing；`UiDsl` 增加
    `column`、`row_with_comment`、`disabled_row`、`rows_range`、`spacing`。
  - `UiComponentStyle::from_settings` / `from_theme` / `with_metrics` 统一走设计令牌与 `UiMetrics`。
- 视觉回归基建：
  - `components::gallery`：`(component, state, theme)` 全矩阵 fixture（25 组件 × 9 态 × 暗/亮）、
    `render_entry` headless 渲染、`RgbaImage`/`diff_rgba` 像素差异统计（与工具同口径）；
  - `tools/ui_regression.py`：可复用截图 `diff`/`sample`/`crop`/`size` 工具（阈值、bbox、样本、JSON）。
- 真实消费者：产品通用设置页（`settings_pages/generic.rs`）使用 `FormSection/FormRow/FormBuilder`、
  `UiCheckBox`/`UiTextField` 与 `UiComponentStyle`；R3-05 测试覆盖渲染。
- 测试：控件/模型/DSL/联动/gallery/差异度量 + 边界测试全绿（`keyide-ui` 158 → 190）。

## G-2 Settings 框架完整模型（完成，`b106269`）

- 平台 `ui::settings`：`SettingsOptionValue`(Bool/Int/Text)、`SettingsOptionControl`
  (CheckBox/RadioGroup/ComboBox/Text/Password/Integer{min,max}/Path)、`SettingsOptionDescriptor`
  （id/标签/描述/帮助/默认值/作用域/持久化 key/关键词/校验/启用/可见/linked_to），
  `ConfigurableEP.options`/`with_option(s)`/`help_link`，校验重复选项/非法默认值/悬空联动。
- `keyide-ui::settings`：
  - `options::SettingsOptionsModel`：schema raw 注册（`SettingsService::register_raw`，幂等）、加载、
    设置值校验/禁用联动（递归环保护）、脏态、错误集合、`validate`、`apply` 事务写盘、
    `apply_to_persistence` 自定义后端、`mark_saved`、`restore_saved/reset`、`reload`、选项级搜索；
  - `providers`：`ConfigurableProvider`/`FnConfigurableProvider`/`ConfigurableProviderRegistry`
    （懒创建/缓存/释放/重建/生命周期计数/卸载）、`CompositeConfigurable`、`BoundCompositeConfigurable`、
    `BeanConfigurable<T>`（typed SettingKey 读写/校验/reset）、`TabbedConfigurable`、`TabbedConfigurable`
    标签页选择、`SettingsEditorGroup`；
  - `SettingsCatalog`：选项级搜索命中（`option_id`）、递归动态 EP 子页、分组图标、帮助链接、
    页路径同步、范围徽标 `scope_badge`。
- 真实消费者：`keyide-product-idea::settings_pages::generic` 每页以 `SettingsOptionsModel` 注册 schema、
  加载/同步选项值/标记保存并提供 `option_model`/`option_search`；R3-05 测试直接查询 Maven/编辑器页模型。
- 测试：provider 懒创建/缓存/释放/重建、组合/标签/Bean 生命周期、选项级校验/联动/作用域/持久化/
  重置/自定义持久化失败重试/搜索、目录嵌套子页/选项搜索/图标/帮助链接。

## G-3 Action/Menu 完整语义（完成，`f3ca072`）

- 平台 `ui::action`：`ActionContribution` 增加 `hidden`/`override_existing`；
  `ActionGroupContribution` 增加 `hidden`/`dynamic`；`ShortcutSet::normalized_keystrokes`/`conflicts_with`/`push`；
  `DefaultActionGroup` 支持 `DynamicChildrenFn` 动态子项、`remove`。
- `keyide-ui::actions`：
  - `ActionManagerImpl`：`hide_action/unhide_action/is_action_hidden`、`hide_group/unhide_group`、
    `override_action`、`set_dynamic_members/dynamic_members`、隐藏项从菜单/未挂载动作剔除、
    动态组成员合并；ingest 处理 hidden/override 声明；ActionSink 校验允许 override/hidden；
  - `ToolbarModel`：`overflow_limit`/`custom_buttons`（`ToolbarCustomButton` 状态/图标/快捷键/toggle）、
    `split()`、`overflow_menu()`、`toolbar_model_with_limit`；
  - `shortcuts`：助记符 `extract_mnemonic`/`strip_mnemonic`、录制结果校验 `shortcut_set_from_recording`、
    `find_shortcut_conflicts`（动作间 + `KeymapService` 有效绑定）；
  - `search::candidates_from_nodes` 与菜单树共用索引。
- 测试：隐藏/覆盖/动态组/相对锚点/多 place 可见性、工具栏溢出/自定义按钮、快捷键冲突/助记符、
  平铺/空组/错序负向菜单 fixture、搜索候选与菜单树一致。

## G-4 主题/设计系统底层原语（完成，`9ef7fe5`）

- `design::color`：`UiColor` RGBA8/hex/亮度/对比度/HSL 调整；`ColorUtil` source-over alpha 合成、
  对比度、可读前景、明暗；`UiUtil` 命名色回退链与 surface/panel/accent/text/muted/border/
  selection/hover/pressed/disabled/focus 派生；`UiFocusRing`/`UiShadow`/`UiGradient`；
  `DarculaUIUtil`（焦点环/outline/error/warning/disabled/selected_background/shadow/gradient/readable_on）。
- `design::metrics`：`UiScale::from_dpi`、`UiMetrics::from_dpi`/`line_height`。
- `design::system`：`ColorSchemePreference`/`SystemAccent`/`SystemAppearanceSnapshot`/
  `SystemAppearanceProvider` 注入与 `current_system_appearance` 降级；`effective_theme_kind`。
- `design::theme`/`icons`：`UITheme::validate_metadata`/`validate_with_registry`、
  `IconThemeMetadata::validate`/`validate_against_registry`。
- 真实消费者：`UiComponentStyle::from_theme` 改用 `UiUtil` 派生；组件状态矩阵绑定令牌。
- 测试：alpha 合成/对比度/hex 往返、暗/亮 Islands 令牌派生与九态矩阵、焦点环/阴影/渐变/DPI、
  provider 注入、主题与图标主题元数据校验。

## G-5 Dialog/Popup/Notification/Modality 行为框架（完成，`0b13f8e`）

- 平台 `ui::dialog`：`ModalityState`（层级/ANY/NON_MODAL/blocked_by/is_equivalent）、
  `TransactionTracker`/`TransactionGuard`（Drop 幂等释放）。
- `keyide-ui`：
  - `dialogs::modality`：`ModalityStack`/`ModalGuard`（模态/非模态层、输入拦截、焦点归还、
    层级重算、生命周期计数）；
  - `DialogWrapper`：`DefaultButton`/`DialogWrapperSize`、Enter/Esc/帮助/焦点/尺寸、校验失败保留；
  - `popups`：`PopupKind`/`PopupAnchor`/`PopupPlacement::resolve`（翻转/夹取/限高）、
    `PopupStack`（堆叠/去重/锚定清理/外点关闭/模态输入路由）、`ListPopup` 搜索过滤/键盘导航/多选激活；
  - `notifications`：`BalloonStack`（上限/最新在前/同 id 去重/淘汰）、`NotificationCenter::balloon_stack`/
    `close_all_balloons`/`is_history_empty`。
- 测试：模态层级阻塞/焦点归还/异常关闭、事务守卫、对话框默认按钮/Esc/帮助/校验、放置翻转、
  弹层堆叠/外点/输入、列表搜索/多选、气泡堆叠淘汰。

## G-6 窗口/工具窗/编辑器可见契约与横切（完成，`76be6ca`）

- 平台：`ToolWindowRect` + `ToolWindowState` 新增 floating/windowed/auto_hide/compact/rect
  （serde default 向后兼容）；`ui::host` 新增 `DisplayInfo`/`WindowFrameState`/`WindowState` 多显示器
  + DPI 恢复与序列化。
- `keyide-ui::tool_windows::manager`：`ToolWindowPresentation`、`set_floating/set_windowed/set_auto_hide/
  set_compact/set_rect/presentation`（互斥、非法矩形拒绝、快照往返）。
- `editor::visible`：`FindReplaceBar`（匹配/大小写/全词/循环导航/状态/渲染）、`EditorPopupModel`
  （Completion/Hover/ParameterInfo/Documentation，导航/禁用/接受/渲染）、`RenameBubble`、
  `GutterMarkModel`、`EditorBannerStack`、`DiffEditorView`、`tab_strip_layout`/`render_tab_strip`
  （固定标签/预览/溢出 `›`/活动标签必显）。
- 横切：`i18n::{NlsString, DynamicBundle}` 统一 i18n API（解析/fallback/参数）；
  `components::access`：`ClientProperties`、`UiThreadGuard`、`UiDisposeScope`（平台 Disposer 包装）、
  `AccessibleRole`/`AccessibilityNode`/`AccessibilityTree`（焦点遍历/校验）。
- 测试：工具窗模式/矩形/旧布局兼容、窗口帧多显示器/DPI/越界恢复、编辑器可见模型全量、i18n、
  线程守卫/属性/作用域级联/无障碍树。

## 真实消费者与边界

- `keyide-ui` 生产源码零产品/生态词，无 `std::fs`/`include_*`，仅 `gpui_kit` 公开 API（边界测试全绿）。
- 产品消费者：通用设置页（G-1/G-2）、设置侧栏范围徽标与搜索（R3-02）、产品设置页状态机沿用
  `SettingsSession`/`SettingsPagesController`；菜单/工具栏/命令面板沿用 `ActionManagerImpl` 单一树模型。

## 后续（R 系列）

- R3 余项：已补齐 Community 语言/构建/Editor 子页并删除 `spec.rs` 88 个残留臂；需继续实拍复验
  （新增页后设置树/滚动/范围徽标）与 85 通用页逐页选项对照/实拍。
- R4-01..06 与 R5-01：见 `docs/2026-12-21-ui-pixel-parity-rework.md` 总账；本轮未完成桌面实拍类条目，
  按连续执行规则在上下文检查点保持诚实状态（未把无实拍条目标计入完成）。
