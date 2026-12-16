# P4 工程模型扩展 + 构建导入（CMake 优先）· 切片计划

日期：2026-12-17
状态：已完成（2026-12-17；PLAN §1.4 P4 的详细切片；范围/验收以 PLAN §1 为准）

## 1. 目标与验收

在 P1–P3 的文件夹工程、真实文件与语言服务之上，把「一个文件夹」升级为可被外部构建系统导入的工程模型：

1. **平台工程模型**：`Module` / `ModuleKind` / 内容根 / 源码根（Main/Test）/ 排除目录 / 依赖项 `OrderEntry` / `Library` / `Sdk`；`ProjectModel` 作为 Project 级服务持有当前快照，变更通过 MessageBus Topic 广播；`ProjectFileIndex` 按路径反查 Module、内容根、源码根与排除状态。
2. **External System 导入接口**：平台定义 `ExternalProjectSystem` trait、中性 `ImportRequest` / `ImportOptions` / `ImportResult` / `ImportError` 与 `EXTERNAL_SYSTEM_EP` 扩展点（沿用 `LANGUAGE_EP` 模式，平台核心不点名 CMake）；`ImportOptions`（构建目录 / 额外参数 / 环境）经工程级 `SettingsStore` 持久化。
3. **CMake 插件**：`plugins/cmake` 贡献一个外部系统实现：检测 `CMakeLists.txt`；轻量声明式解析 `project()` / `add_executable` / `add_library` / `add_subdirectory` / `target_sources` / `target_link_libraries` / `set()` 与常见变量展开，产出 Module/目标、源码根与模块依赖；后台调用 `cmake -S <root> -B <build_dir> -DCMAKE_EXPORT_COMPILE_COMMANDS=ON` 生成 `compile_commands.json`（命令可用 `KEYIDE_CMAKE` 覆盖）；`cmake` 缺失时保留解析模型并给出警告，配置失败时返回失败并降级为文件夹工程。
4. **产品接线**：`ProjectImportState`（GPUI Entity）在工程打开时用 `TaskService` 后台导入并持 `ReadinessKind::Importing` guard；成功后写入 `ProjectModel` 服务、刷新 Project 树按 Module/源码目录分组、更新 CMake Targets 面板并通知 `LanguageRuntime`；`LanguageRuntime` 为 `c`/`cpp` 的 clangd 参数追加 `--compile-commands-dir=<build_dir>` 并在导入完成后重启会话；非 CMake 文件夹工程保持现有文件夹树与行为。

**验收**：
- 打开真实 CMake 工程：Project 树按 CMake 目标（Module）分组显示源码目录与文件；Targets 面板列目标、依赖、编译数据库状态；`compile_commands.json` 生成，clangd 启动参数带 `--compile-commands-dir`；
- 工程级导入选项持久化：重启后仍用上次的构建目录/参数；
- `cmake` 缺失或配置失败：不崩溃，工程退回文件夹树，状态可见；
- 不改平台核心即可通过 `EXTERNAL_SYSTEM_EP` 接入假外部系统（无头测试验证模型写入、树/面板更新、Readiness 释放）；
- 既有 P2/P3 文件夹行为与外观不回归；`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿。

**P4 不做**：完整 CMake 语言解析/求值（条件、函数、generator expression 全语义）；Gradle/Maven；完整构建/运行/调试（P5）；CMake 工具窗口重做；工程设置编辑 UI（本轮提供持久化 API 与默认值，设置页 UI 后续接）；外观改动。

## 2. 技术裁定

- **工程模型归平台**：`crates/keyide-platform/src/project_model/`。`ProjectModel` 是 Project 级服务（`Project::services().get::<ProjectModel>()`），内部 `RefCell` 保存 `ProjectModelSnapshot`，`replace`/`clear` 递增 revision 并在 `PROJECT_MODEL_CHANGED` Topic 发布变更。`ProjectFileIndex` 由快照构建，按最长前缀匹配内容根、源码根、排除目录，返回 `FileLocation { module_id, module_name, content_root, source_root, excluded }`。`Application::open_project_inner` 为每个 Project 注册 `ProjectModel`。
- **External System 归平台**：`crates/keyide-platform/src/external_system/`。`ExternalProjectSystem: Send + Sync`（导入在 `TaskService` 后台执行，贡献以 `Arc<dyn ExternalProjectSystem>` 保存）；`EXTERNAL_SYSTEM_EP: ExtensionPoint<ExternalSystemContribution>` 为 Application area；`systems(application)` 按 `(order, 注册序)` 取贡献，`detect(application, root)` 取第一个 `can_import(root)` 为真的系统。`ImportOptions` 派生 `Serialize/Deserialize`，由产品在 `project.settings()` 的 `external.import.options` 键读写。
- **CMake 插件归产品**：`src/plugins/cmake.rs` + `src/plugins/cmake/parser.rs`。解析器是纯函数（无 IO、可单测）：词法扫描命令/引号/注释/多行，递归 `add_subdirectory`，展开 `${PROJECT_SOURCE_DIR}`/`${CMAKE_CURRENT_SOURCE_DIR}`/`${PROJECT_NAME}`/`${CMAKE_CURRENT_LIST_DIR}` 与 `${VAR}` 简单变量；每个 target 映射为 `Module`（`Executable`/`Library`/`Unknown`），内容根 = 目标源文件所在目录（去重、排序），每个内容根带 Main 源码根；`target_link_libraries` 中命中其它 target 名字的记为 `OrderEntry::Module` 依赖。配置命令默认 `cmake`，环境变量 `KEYIDE_CMAKE` 可覆盖；配置成功后若 `<build_dir>/compile_commands.json` 存在则返回路径，并尝试从 `CMakeCache.txt` 的 `CMAKE_CXX_COMPILER` 填 `Sdk`；`cmake` 不存在时返回解析模型 + 警告（`compile_commands: None`）；非零退出返回 `ImportError::Failed`（带 stderr 尾部）。
- **产品导入编排**：`src/project_import.rs` 的 `ProjectImportState` Entity 放进 `WorkspaceSession`（与 editor/tree/language 并列）。`open_project(root, project, cx)` 先清空状态与模型，读取 `ImportOptions`，通过 `external_system::detect` 选系统；无系统直接 Idle。有系统时取 `ReadinessKind::Importing` guard，`TaskService::spawn_with_completion` 后台调用 `system.import(&request, &cancel)`；完成回调在前台 drop guard、写入 `ProjectModel` 服务、更新自身 `status/model/compile_commands`、调用 `FileTreeState::set_project_model`、`LanguageRuntime::set_compile_commands_dir`（并重启 `c`/`cpp` 会话）、`cx.notify()`；失败时清空模型、状态记 Failed、树退回文件夹视图。
- **Project 树按模型组织**：`TreeRow` 增加 `module: Option<String>`。模型为空时 `visible_rows()` 完全走 P2 文件夹树；模型非空时根下先列 Module 行（可折叠，按 `expanded_modules` 记录），展开后列每个内容根目录（相对工程根的路径标签），目录内继续复用 VFS 懒加载缓存与现有行几何/图标/点击语义；`dock/tree.rs` 对模块行点击切换模块展开而非 VFS 目录。Targets 面板（`src/dock/targets.rs`）观察 `ProjectImportState`：Running / Failed / Ready（模块列表 + 依赖 + 编译数据库路径）/ 无系统 四态，沿用 Tree 令牌不新增外观资产。
- **clangd 编译数据库**：`LanguageRuntime` 保存 `compile_commands_dir: Option<PathBuf>`；`ensure_server` 组装配置时对 `c`/`cpp` 追加 `--compile-commands-dir=<dir>`（已有同参数不重复）；`set_compile_commands_dir` 清除/重启 `c`/`cpp` 槽位，使后续打开的文件使用新数据库；切换工程时 `set_root` 重置该目录。
- **验证**：平台单测（模型/索引/服务事件、External System EP 与 fake 导入）；CMake 插件单测（解析 fixtures、变量/子目录/目标依赖、配置命令参数、fake runner 写 compile_commands、缺失 cmake 降级、配置失败）；产品无头测试（fake external system → Importing→Ready、模型入服务/树模块分组/Targets 面板观察、设置持久化、失败降级、clangd 参数装配、切换工程清空）；实机用真实 CMake 工程（PATH 有 cmake，clangd 用 `KEYIDE_LANGUAGE_SERVER_CPP` 指向本机 CLion 自带）验证生成 `compile_commands.json`、树分组、Targets 面板与 clangd 命令行参数并抓图。

## 3. 子切片

1. **P4.0**：本计划文档 + `PLAN.md` §1.4 P4 状态改为「进行中」。
2. **P4.1 平台工程模型**：`crates/keyide-platform/src/project_model/`（`mod.rs`、`index.rs` 或合并在 250–400 行以内）；`ProjectModel` 注册进 `Application::open_project_inner`；`lib.rs` 导出；单测。
3. **P4.2 平台 External System 接口**：`crates/keyide-platform/src/external_system.rs`（或目录）；`EXTERNAL_SYSTEM_EP`、贡献/检测、请求/选项/结果/错误；单测 fake 系统；`lib.rs` 导出。
4. **P4.3 CMake 内置插件**：`src/plugins/cmake.rs` 贡献 EP；`src/plugins/cmake/parser.rs` 轻量解析；配置调用与 compile_commands/CMakeCache 读取；单测；`app.rs` 声明 `EXTERNAL_SYSTEM_EP`。
5. **P4.4 产品接线**：`src/project_import.rs`、`workspace_session.rs`、`app.rs`、`workspace.rs`、`file_tree.rs`、`dock/tree.rs`、`dock/targets.rs`、`dock/panels.rs`、`language/runtime.rs`、`plugins/cmake.rs` Targets 工厂；无头测试。
6. **P4.5 验证与文档**：`fmt` / `clippy` / `test` 全绿；真实 CMake 工程 + clangd 命令行验证与抓图；更新 `PLAN.md` §5、`CONVENTIONS.md` 模块树/边界/决策、本文件完成记录；按切片拆分提交。

## 4. 风险与取舍

- **CMake 解析不是完整解释器**：只支持常见声明式子集；条件分支、函数、generator expression、`file(GLOB)` 不展开，解析不到的来源会退化（compile_commands 仍由真实 cmake 生成供 clangd 使用，模型只服务导航/目标列表）。
- **配置期间取消**：`TaskService` 的取消令牌在调用前后检查；无法中断正在阻塞的 cmake 子进程（取消后丢弃结果）。阻塞调用跑在 `background_spawn` 后台线程，不占前台；如需强取消后续可把 cmake 进程纳入专用 IO 管理。
- **`--compile-commands-dir` 依赖 clangd**：只对 `c`/`cpp` 描述符追加；非 clangd 的语言服务器不会被加该参数（当前默认 c/cpp→clangd）。导入前已打开的 C++ 标签保留旧服务实例，新打开/重启后的文件使用新库；导入完成时 `LanguageRuntime` 会重启后续槽位。
- **项目树分组只在导入出模型后启用**：非 CMake/导入失败仍使用 P2 文件夹树，避免回归。
- **工程设置编辑 UI 不在 P4.4**：本轮落盘 API + 默认 `<root>/build`，CLion 风格 CMake 设置页留给后续设置 UI 切片。

## 5. 完成记录（2026-12-17）

- **P4.1 平台工程模型**：`crates/keyide-platform/src/project_model/{types,index,mod}.rs`；`ProjectModel` 在 `Application::open_project_inner` 注册为 Project 级服务，变更通过 `PROJECT_MODEL_CHANGED` 广播；单测覆盖文件索引（最长内容根、源码根 Main/Test、排除目录）、快照查询、服务 `replace`/`clear` 与 revision 事件。
- **P4.2 External System 接口**：`crates/keyide-platform/src/external_system/mod.rs`；`EXTERNAL_SYSTEM_EP` + `ExternalSystemContribution` + `contribute`/`systems`/`detect`；`ImportOptions` 派生 Serialize/Deserialize 并实现相对/绝对/默认构建目录解析；单测用 fake 插件走 `PluginHost` 贡献并验证检测、导入结果形状、取消与无系统返回 `None`。
- **P4.3 CMake 插件**：`src/plugins/cmake.rs` + `src/plugins/cmake/parser.rs` + `parser/lexer.rs`；5 项单测覆盖 CMakeLists 目标/变量/子目录/include/依赖解析、配置参数、fake runner 写 `compile_commands.json`/`CMakeCache.txt` 产出 SDK、缺失 cmake 降级、配置失败与预先取消。`parser/lexer.rs` 为词法扫描，`parser.rs` 为解析/建模型，主文件均 ≤400 行。
- **P4.4 产品接线**：`src/project_import.rs`、`workspace_session.rs`、`app.rs`、`workspace.rs`、`file_tree.rs`、`dock/tree.rs`、`dock/targets.rs`、`dock/panels.rs`、`language/runtime.rs`。无头用例验证：fake external system 导入后 Importing→Ready、模型写服务/树按模块分组/`LanguageRuntime` 得到编译数据库目录/Targets 面板渲染；`update_options` 持久化到工程 settings 并重启 `Application` 可读回且触发重导；失败导入释放 Readiness、清空模型、树退回文件夹、Targets 面板显示失败提示；纯文件夹无系统保持 Idle。
- **P4.5 验证**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿：平台 135 + 根包 226 = **361 passed**。实机：临时 CMake 工程（`cmake` 4.4.3 + Ninja + `arm-none-eabi-g++`，经 `CC`/`CXX`/`CMAKE_GENERATOR` 提供环境）由 `CMakeSystem` 后台配置生成 `build/compile_commands.json`；Project 树显示 `demo_app → src/app`、`geometry → include / src/lib`；Targets 面板显示 `构建系统 CMake`、`编译数据库 build/compile_commands.json`、`geometry 库`、`demo_app 可执行 → geometry`；打开 `main.cpp` 后实测 clangd 命令行带 `--compile-commands-dir=...\cmake-demo\build`。抓图 `.scratch/p4-startup2.png`、`.scratch/p4-tree-crop3.png`、`.scratch/p4-cpp-open.png`。
- **与计划的偏差 / 已知边界**：
  - 工程的 `ProjectFileIndex` 已实现并单测，产品树当前用模块内容根分组而非按索引过滤（索引供后续搜索/导航/查找使用）。
  - CMake 解析只展开简单变量和常见命令，不处理 `if()`/函数/`file(GLOB)`/generator expression；真实编译数据库仍由 cmake 生成，因此 clangd 分析不受轻量解析子集限制。
  - 导入发生在 `TaskService` 后台任务内，取消在调用前后检查，无法中断正在运行的 cmake 子进程；配置失败不替换模型并退回文件夹树。
  - 导入前已打开的 C++ 标签保留旧 provider 服务实例；导入完成后重新打开/后续标签使用新 `--compile-commands-dir`。
  - 工程级设置目前只有持久化 API 与默认 `<root>/build`，未做设置页编辑 UI；`ProjectImportState::reimport`/`update_options` 已备好入口。
  - 真实验证用临时 CMake 工程在仓库外，不入库；`.scratch` 截图不入库。
