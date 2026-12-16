# P2 真实文件最小闭环 · 切片计划

日期：2026-12-17
状态：已完成（PLAN §1.4 P2 的详细切片；范围/验收以 PLAN §1 为准）

## 1. 目标与验收

把 P1 的占位内容换成真实数据：真实文件夹 → VFS → 单文件夹工程模型 → 真实 Project 树 → 真实文本文件打开/编辑/保存/脏标记/多标签；文件夹导入走平台 `TaskService` + 工程级 `Readiness`（Importing → Ready）；示例假插件贡献一个真实动作（统计真实文件行数的后台任务）。

**验收**：

- 启动或通过 `文件 → 打开(O)…`（原生文件夹选择器）可打开真实文件夹；Project 面板显示真实目录/文件（懒加载子目录），行几何/颜色/图标仍与 CLion `Tree` 规范一致。
- 双击（或回车/调用会话 API）真实文本文件在编辑区打开为一个标签；编辑内容 → 标签显示脏标记（CLion 新 UI 蓝色圆点，替换关闭 ×）；`Ctrl+S` / `文件 → 全部保存(S)` 写回磁盘并清脏；可同时打开多个文件、切换标签保留各自内容/光标，关闭标签干净关闭，脏标签先确认。
- 重启后恢复上次打开的文件夹（应用设置 key `workspace.last-folder`）；布局 JSON 持久化保持；关闭工程释放扫描任务/服务无泄漏（测试验证）。
- 文件夹扫描任务在后台执行，`project.readiness()` 在扫描期间为 `Importing`、完成后回 `Ready`；取消/过期仍按 P1 TaskService 契约。
- 既有外观风格不漂移：项目树/编辑器标签沿用第 15 档/8c 档已有令牌与几何，新增令牌逐条写 `_note` 出处；启动与关键状态做无损抓图核对。
- 门槛：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿。

**P2 不做**：Tree-sitter/LSP、Git、CMake、运行/调试、符号索引、外部文件 watcher、标签压缩/溢出菜单/拖拽重排、二进制文件编辑、多窗口/多工程、CLion 视觉重做/去品牌化。

## 2. 参照与 UI 保真约束（用户 2026-12-17：UI 要和 CLion / IntelliJ Platform 一样）

- Project 树沿用 PLAN §2.5 第 15 档：行高 24、`Tree.border` 4,12,4,12、缩进 19、箭头 16@C+19d、图标 16@C+21+19d、文字 C+40+19d、选中块圆角 4；文件夹沿用 `folder_dark.svg` 双层渲染 + rust 沿用 `rustFile_dark.svg`；其余文件图标从本机 CLion `lib/intellij.platform.icons.jar` 的 `expui/fileTypes/*_dark.svg` 逐字节提取（text/c/cpp/h/json/markdown/toml/yaml/xml/shell/unknown），脚本 `tools/extract-platform-icons.py` 登记出处。真实行仅增加：真实排序（目录在前、同类大小写不敏感按名）、懒加载、展开/选中状态、根节点灰色完整路径。
- 编辑器标签条沿用 8c 档：带高 41（40 + 1 hairline）、chip 高 28、上下留 6、首个 chip 左 5、圆角 3、1px 描边、图标 16、文字 13、文字起点相对 chip 左 29。多标签按 `IslandsTabPainter.paintTab`（`hOffset=4` 两侧内缩 → 相邻 chip 间距 8）排；选中 chip 根据窗口激活态用已有 `EditorTabs.underlinedTabBackground/Border`（激活）或 `inactiveUnderlinedTab*`（非激活）；未选中 chip 透明底无边框，文字/图标按 `unselectedBlend=0.7` / `unselectedAlpha=0.75` 变淡（`EditorTabbedContainer.kt:1001-1013`）。
- 脏标记：按 `CloseTab.kt:187-228` 的 `DotIcon`（`IconBadge.INFORMATION` 色、直径 6、13×13 盒内缩 3.5）与 `JBUI.java:948` 的暗档默认 `#548AF7`；脏时在右侧动作位显示蓝点（替换关闭 ×），干净时显示 `expando general/closeSmall_dark.svg` 关闭图标（`closeSmall_dark.svg` 墨迹约 7.4px，吻合真值图 x581..588 的 8px 墨迹）；已知 GPUI 字体 advance 偏宽（D1）会让标签宽多 3~6px。
- 新建文件类型图标/关闭图标/`IconBadge.infoBackground` 数值、新尺寸逐条写主题 JSON `_note` 与 PLAN 新一档（第 17 档）。

## 3. 平台内核扩展

**`crates/keyide-platform/src/vfs.rs`**

- `FileKind { File, Directory }`；`FileType`（Rust / C / Cpp / Header / Text / Json / Markdown / Toml / Yaml / Xml / Shell / Unknown，`from_path` 按扩展名小写；目录不在其中）。
- `VfsEntry { path, name, kind, file_type }`；`LocalFileSystem`（ZST，`Clone + Copy + Send + Sync`）：
  `read_dir(&Path) -> Result<Vec<VfsEntry>, VfsError>`（目录在前、同类按名称忽略大小写排序；包含隐藏项）、`read_text(&Path) -> Result<String, VfsError>`（UTF-8、拒绝 NUL → `NotText`）、`write_text(&Path, &str) -> Result<(), VfsError>`、`metadata/exists/is_dir`（按需）。
- `VfsEvent { DirectoryRefreshed { path }, FileWritten { path } }`、`VFS_EVENTS: Topic<VfsEvent>`。
- `VfsService`（Clone，持 `MessageBus` + `LocalFileSystem`）：`read_dir`（纯读）、`refresh_dir`（读并发布 DirectoryRefreshed）、`read_text`、`write_text`（写后发布 FileWritten）、`subscribe(handler) -> Subscription`。事件供后续 watcher/编辑器刷新消费，P2 至少测试可订阅。
- 错误 `VfsError { NotFound, Io, NotDirectory, NotText }` 手写 Display。

**`crates/keyide-platform/src/document.rs`**

- `Document { path, name, text, saved_text }`：`new(path, text)`、`path()`、`name()`、`text()`、`set_text(impl Into<String>) -> bool`（内容变化返回 true）、`is_dirty()`（text != saved_text）、`save(&VfsService) -> Result<(), DocumentError>`（调用 VFS 写入成功后 `saved_text = text`；失败保持脏）、`reload_from(&VfsService)`（可选，供外部刷新）。

**`application.rs`**

- `Project` 增加 `root: Option<PathBuf>` 与 `vfs: VfsService`（在 `open_project` 中 root=None；`open_folder` 中 canonicalize 后取目录名/路径并去掉 Windows `\\?\` 前缀）；`Project::{root, vfs, is_folder}`。
- `Application::open_folder(&Path) -> Result<Project, ProjectError>`：校验目录存在；错误 `ProjectError { NotFound, NotDirectory, Io }` + Display；项目设置目录仍走 `projects/<sanitized name>/settings`。
- `TaskService` 增加 `spawn_with_completion(cx, label, work, on_complete)`：完成回调在前台通过 `AsyncApp::update` 调用，签名 `FnOnce(&mut App, Option<&T>, &TaskOutcome)`；`spawn` 委托它（空回调）。用于文件夹扫描结束后更新树状态/释放 ReadinessGuard。
- `ReadinessTracker` 保持现有 API（Rc<RefCell> 主线程），守卫在回调闭包中 drop。

## 4. 产品层

**新增 `src/workspace_session.rs`（GPUI Global）**

- `WorkspaceSession { editor: Entity<EditorSession>, tree: Entity<FileTreeState> }`，`app::init*` 里创建并 `set_global`；提供 `editor(cx)` / `tree(cx)` 克隆句柄。

**新增 `src/editor_session.rs`**

- `EditorSession`（Entity）持有 `Vec<EditorTab>` 与 `active: Option<usize>`；`EditorTab { id, document: Document, editor: Entity<EditorState>, _subscription }`。
- `open_file(path, vfs, window, cx) -> Result<(), String>`：已打开则切到该标签；VFS `read_text`；`Document::new`；`EditorState::new(window, cx).default_value(text).line_number(true).folding(false).soft_wrap(false)`；订阅 `InputEvent::Change` 同步 `editor.value()` → `document.set_text`，内容变化 `cx.notify()`。文件读取/非文本错误返回可展示消息（不 panic）。
- `set_active(index, cx)`、`save_all(vfs) -> Vec<Result<PathBuf, String>>`、`save_active`、`close_tab(index, cx)`、`has_dirty()`、`clear(cx)`；测试用 `tab_count/active/document` 访问器。

**新增 `src/file_tree.rs`（`FileTreeState` Entity）**

- 状态：`root: Option<PathBuf>`、`children: HashMap<PathBuf, Vec<VfsEntry>>`、`expanded: HashSet<PathBuf>`、`selected: Option<PathBuf>`、`load_error: Option<String>`、`_scan_task: Option<TaskHandle<FolderScan>>`。
- `open_folder(root, project, cx)`：重置；root 展开且选中；用 `TaskService::spawn_with_completion` 后台 `LocalFileSystem::read_dir(root)`；开始时 `project.readiness().begin(Importing)`，完成回调（含失败）更新 children/load_error、drop guard → Ready、`cx.notify()`；任务句柄存字段防 drop 取消。
- `visible_rows() -> Vec<TreeRow>`：根行（label=文件夹名、path_hint=完整路径、depth=0、Expanded）+ 递归展开的子行（目录/文件、Collapsed/Expanded/Leaf、depth）；根目录优先、文件按 VFS 排序。
- `select(path, cx)`、`toggle_dir(path, vfs, cx)`（展开时同步 `vfs.refresh_dir` 缓存/加载错误，折叠移除 expanded）、`refresh_dir`（重新 `vfs.refresh_dir` 已加载目录，用于手工刷新）；纯方法尽量可脱开 UI 单测（状态 + VFS 临时目录）。

**`src/dock/tree.rs` 改造（保持视觉）**

- `ProjectTreePanel` 从 `WorkspaceSession.tree` 取 `Entity<FileTreeState>`，`cx.observe` 重绘；无项目时空白面板。
- 行渲染复用现有 `row_lefts`/令牌/文件夹双层图标；文件按 `FileType` 映射新提取图标（rust 用现掩模；其余 `img(ImageFormat::Svg)` 保留多色）；`TreeRow.path_hint` 灰色路径沿用。
- 交互：整行单击选择（`tree-row-<index>` id）；双击文件调用 `EditorSession::open_file`（错误经窗口通知显示）；双击目录或点击 16×16 箭头区切换展开；光标/焦点保持面板句柄；不要破坏现有独立面板测试夹具（无 `WorkspaceSession` 时显示空态/测试构造 fallback）。

**`src/dock/editor.rs` 改造（保持视觉 + 真实编辑）**

- `EditorPanel` 从 `WorkspaceSession.editor` 取会话并观察重绘。没有标签时显示空编辑区（标签条 + 面板底色，不造假文档）。
- 标签条：横向 chip 行（首 chip 左 5，chip 间距 `tab_gap=8`，chip 高 28、圆角 3、边框 1、`pl=chip_icon_offset(9)`、`pr=tab_action_trailing(4)`、内部 icon 16 + gap 4 + 文件名 + gap 4 + 动作 16）；选中按窗口激活态着色，未选中用 dim blend；脏时动作位显示蓝色圆点（6px），否则显示 `closeSmall_dark.svg`；点击 chip 切换活动并聚焦其编辑器；点击动作：干净直接关，脏则用 `window.open_alert_dialog`（危险按钮「不保存并关闭」/取消）确认后关闭。
- 内容：活动标签的 `Entity<EditorState>` 直接渲染 `KitEditor::new(editor).readonly(false).bordered(false).appearance(false).line_height(line_pitch).gutter_style(...)`；保留 `separator` 竖线与 `CONTENT_ID`；移除 8c 的 `occlude` 指针锁与「焦点弹回」守卫（真实编辑必需）；空标签时内容区只留底色。
- 主题新增令牌（写入内置 JSON + `_note` + `Editor` 结构/resolve/KEYS/单测）：
  `keyide.editor.tab-gap=8`、`keyide.editor.tab-action-size=16`、`keyide.editor.tab-action-gap=4`、`keyide.editor.tab-action-trailing=4`、`IconBadge.infoBackground`（palette `badge-info` = `#548AF7`，`JBUI.java:948` 暗档默认）。保留旧 `chip-width` 作为基准/兼容，不再硬编码单标签宽（动态宽度由内容决定）。

**动作与启动**

- 新 `src/workspace_actions.rs`：`OpenFolderAction`、`SaveAllAction`（GPUI Action 无字段）；`catalog.rs` 把 `OpenFile` / `SaveAll` 从 Stub 改为 `Entry::live`（文本/组槽不变）；`action/keymap.rs` 增加 `ctrl-s` → `SaveAll`（`$default.xml:855-857`）。
- `Workspace` 消费：`OpenFolderAction` 用 `cx.prompt_for_paths(PathPromptOptions{files:false,directories:true,multiple:false,prompt:Some("打开")})`（GPUI 原生文件夹对话框）；若会话有脏文档先通知阻止并提示保存（P2 不做丢弃确认）；选择目录后 `open_folder`：`Application::open_folder` 建新 Project、替换 `KernelState.project`、旧 Project dispose、`settings().save_json("workspace.last-folder", &path)`、清空编辑器会话、`tree.open_folder(...)`、`cx.notify()`（标题栏工程名/头像随 Project.name 更新）。`SaveAllAction` → `EditorSession::save_all(project.vfs())`，失败通知。
- `app.rs`：`init`/`init_with_plugins` 保持现有测试语义（不自动开目录，rootless "keyide"）；新增 `launch(cx, cli_folder, extra_plugins)` 供 `main.rs`：CLI 参数 > `KEYIDE_PROJECT_DIR` > `settings` 的 `workspace.last-folder` > `current_dir()` 作为初始文件夹，`Application::open_folder` 成功后建 Project 并设置 tree；`main.rs` 解析首个 CLI 参数传递。`Workspace::render` 标题工程名取当前 Project.name（已有）。
- `app::init_with_folder(cx, folder, extra_plugins)` 测试入口（等同 launch 但显式 folder、不读 env/last）。

**假插件 P2 验收**：新增/扩展无头测试（可在 kernel.rs 或 file_tree/editor_session 测试模块）：临时目录建真实文件（多行）→ `app::init_with_folder` → 断言 Readiness Importing 后 `run_until_parked` 变 Ready、树行含真实文件 → 双击/打开文件进 EditorSession → 编辑文本（或设置 `set_text`）脏标记 → `save_all` 写回磁盘并清脏 → 假插件动作经 TaskService 统计真实文件行数返回期望值；打开第二个文件多标签切换保留内容/光标；关闭标签；重启（重新 init 同一 config）读出上次文件夹。

## 5. 子切片与提交

1. **P2.0**：本计划文档。
2. **P2.1 平台模型**：`vfs.rs`、`document.rs`、`application::open_folder`、`TaskService::spawn_with_completion` + 单测。
3. **P2.2 产品文档/树/编辑器**：`editor_session.rs`、`file_tree.rs`、`workspace_session.rs`、`dock/editor.rs`、`dock/tree.rs`、主题新令牌/图标提取、动作与启动接线、Workspace 打开/保存、假插件验收测试；同步 `PLAN.md` §2.5 第 17 档、§4/§5、`CONVENTIONS.md` 模块树。
4. 验证：fmt/clippy/test 全绿；实机打开临时真实文件夹，抓图核对树/标签/脏点/多标签/重启；`git status` 清洁后提交。

## 6. 已知取舍（P2 记录）

- 标签过宽/过多时暂不做 CLion 的压缩/滚动算法（先裁剪溢出），留后续切片。
- 子目录展开同步读取（本地目录快；已记风险）；外部文件变更无 watcher，手动刷新/重新打开目录后生效。
- 关闭脏文件有确认；退出应用/切换文件夹暂无全局未保存提示（后续切片）。
- 文件系统写入直接覆盖（保留文件权限），不走原子替换（源码文件不适合 rename 换 inode）。

## 7. 完成记录（2026-12-17）

- **平台内核**：`vfs.rs`（9 项单测）、`document.rs`（7 项）、`application::open_folder`（+1）、`tasks::spawn_with_completion`（+1 + 回调测试），平台合计 101 项（原 81 → +20）。`VfsService::write_text/refresh_dir` 发布 `VFS_EVENTS`；`read_text` 拒绝 NUL/非法 UTF-8 返回 `NotText`。
- **产品层**：`workspace_session.rs`、`editor_session.rs`（3 项测试）、`file_tree.rs`（3 项测试）、`workspace_actions.rs`；`dock/tree.rs` 真实行 + 11 枚新文件图标 + 双击/箭头交互；`dock/editor.rs` 真实多标签（动态 chip、间距 8、焦点两态、dim blend/alpha、closeSmall、脏蓝点、AlertDialog 确认、可编辑且去除 occlude/焦点守卫）；`app::{launch,launch_in,init_with_folder,init_with_folder_in}` + `kernel::replace_project` + `Workspace::{on_open_folder,on_save_all,switch_folder}`；`catalog` OpenFile/SaveAll 升 Live、`keymap` 增 `ctrl-s`。
- **主题/资产**：新增令牌 `keyide.editor.tab-gap/tab-action-size/tab-action-gap/tab-action-trailing/dirty-dot-size`、`EditorTabs.unselectedBlend/Alpha`、`IconBadge.infoBackground`，`theme::blend_colors_in_rgb` 还原 `ColorUtil.blendColorsInRgb`；`tools/extract-platform-icons.py` 追加 12 个 jar 条目（11 个 `fileTypes/*_dark.svg` + `closeSmall_dark.svg`）；既有 30 枚 SVG 逐字节未动。PLAN §2.5 第 17 档登记几何/颜色/偏差。
- **验收证据**：
  - 端到端无头用例 `kernel::tests::a_real_folder_flows_through_tree_editor_save_and_plugin_tasks`：真实文件夹 → Importing→Ready → 树双击打开 README、编辑变脏、点箭头展开 src、双击 main.rs 开第二标签、编辑 → `SaveAllAction` 落盘清脏 → 脏文档时 OpenFolder 不弹选择器 → 保存后原生选择器模拟选新文件夹 → 旧工程 dispose/标签清空/树重置/last-folder 持久化 → 假插件 `Fake.CountLines` 对真实工程后台统计（Done，1 文件 2 行）。
  - `kernel::tests::launch_restores_the_last_folder_from_settings`：新 App 从 `workspace.last-folder` 恢复文件夹并扫描。
  - 实机（`KEYIDE_CONFIG_DIR` 临时隔离，1384×992 客户区）：`.scratch/p2-startup.png`（真实树/多色文件图标/根行灰路径）、`p2-open-readme2.png`（激活态蓝底标签 + 行号正文）、`p2-postchar.png`（编辑后脏蓝点替换 ×）、`p2-dirty-dialog.png`（脏关闭确认框）、`p2-after-save.png`（Ctrl+S 落盘并清脏）、`p2-two-tabs.png`/`p2-expanded.png`（懒加载展开 + 双标签/未选中 dim）、`p2-relaunch.png`（无参数重启按 last-folder 恢复）。
  - 门槛：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿：**根包 200 + 平台 101 = 301 passed**。
- **留待后续**：标签 hover 换 `closeSmallHovered`、标签溢出压缩/滚动/拖拽重排、外部文件 watcher、退出/切换全局未保存确认、关闭工程任务释放的专门泄漏探针（当前由 dispose + TaskHandle drop 取消覆盖）；下一阶段为 PLAN §1.4 P3（Tree-sitter + LanguageService/LSP）。
