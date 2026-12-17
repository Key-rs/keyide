# P5 运行/调试/测试 + VCS + 第二产品验证 · 切片计划

日期：2026-12-17
状态：完成（2026-12-17；完成记录见 §5；范围/验收以 PLAN §1 为准）

## 1. 目标与验收

在 P1–P4 的平台内核、真实文件、语言服务与工程模型之上，补齐「可运行、可调试、可测试、可提交」的 IDE 主干，并验证第二个产品不改核心即可组装：

1. **Run Configuration / Execution / Console 框架 + 进程管理**：平台定义持久化运行配置（id/name/program/args/working_directory/env）、控制台缓冲（stdout/stderr/system 行）、执行状态与真实子进程管理（stdout/stderr 独立读取、退出码、kill/Drop 清理、阻塞 IO 走 GPUI dedicated 任务）；产品 `RunRuntime`（GPUI Entity）读工程级配置（Project settings key `run.configurations`）、启动/停止/重跑真实进程、消费输出事件并写控制台；真实 Run 工具窗口显示配置、状态、输出与退出码；标题栏绿色运行/调试按钮与 `Shift+F10` / `Ctrl+F2` / `Shift+F9` 键位接线。
2. **Test Runner 框架**：平台中性测试模型（套件/用例/状态/结果/输出事件）与 `TestRunner` trait/扩展点，支持后台运行、取消、结果事件流；至少用一个真实/假 runner 验证事件与结果；产品侧提供运行入口与可测试 API（结果可进 Run 控制台或测试服务，不新增独立测试 UI 资产）。
3. **调试（DAP 适配器）**：平台抽出共享 JSON 消息 framing 供 LSP 与 DAP 复用，定义中性调试类型与 `DebugSession`（initialize/launch/setBreakpoints/configurationDone/continue/next/stepIn/stepOut/pause/stackTrace/scopes/variables/disconnect），断点/栈帧/变量/单步/输出/终止事件、取消与崩溃降级；`DapClient` 纯状态机支持 fake transport 单测，`DapServer` 真实子进程走 dedicated IO。产品 `DebugRuntime` + Debug 面板：断点（编辑器当前行 `Ctrl+F8` 切换，工程级 `debug.breakpoints` 持久化）、启动调试（active run config + `KEYIDE_DAP_SERVER` 适配器覆盖，默认探测 `gdb --interpreter=dap` 或配置）、显示停止位置/线程/栈帧/作用域/变量/输出、单步动作；真实 gdb DAP 断点调试验证。
4. **VCS 抽象 + Git 插件 + 差异/合并**：平台 `vcs` 模块（`VcsProvider` trait、`VCS_EP`、`FileStatus`/`VcsChange`/`VcsChangeList`、统一 diff 模型 `UnifiedDiff`/`FileDiff`/`Hunk`/`DiffLine` 解析与冲突标记 `MergeConflict` 解析）；产品 Git 插件（`plugins/git.rs`，`git status --porcelain` / `git diff`，命令可用 `KEYIDE_GIT` 覆盖）贡献 `VCS_EP`；`VcsRuntime` 后台刷新状态、Commit 面板显示分支与真实变更列表、点击文件生成 unified diff 并显示在 Diff 面板；真实 Git 仓库验证状态/变更/差异。
5. **产品包/主题边界 + 第二最小 IDE 产品**：产品描述符（`src/product.rs`）持有 id/显示名/Home 标题/logo/内置插件集合与启动入口；默认 CLion 参考产品保持现有外观不变；新增 `minimal` 产品包（自带非 JetBrains 自绘 logo、独立插件表：真实文件树 + 多标签编辑器 + 命令面板 + 设置页 + 通知 + 工具窗口，不加载 CLion/CMake 专属单元），通过 `KEYIDE_PRODUCT=minimal` 或在测试里显式选择组装；核心 `app/bootstrap`、面板工厂、编辑器、动作层不为此加产品分支；实机抓图验证最小 IDE 的标题/logo/插件表与真实文件编辑。

**验收**：
- 一例真实工程（临时目录 Rust/git/CMake 或文件夹）可配置运行、Run 面板显示真实 stdout/stderr 与退出码；可配置调试、断点命中、查看栈帧/变量并单步；
- Test Runner 框架有单测/无头用例（事件、取消、结果）；
- 真实 Git 仓库：Commit 面板显示分支/变更状态，选中文件 Diff 面板显示 unified diff；冲突标记解析有单测；
- 第二个最小 IDE 产品不改平台/产品核心代码即可通过产品表 + 自有插件/品牌组装并启动；默认 CLion 产品外观与既有测试不回归；
- `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿；实机抓图 `.scratch/p5-*.png`。

**P5 不做**：插件市场/热加载/远程协作/远程开发；完整覆盖率/性能分析；内嵌终端仿真；复杂 Git 历史/merge 编辑器（冲突标记解析与服务模型即可）；嵌入式目标板调试（用本机 gdb DAP 对原生可执行文件验证）；发布前去 CLion 化/正式替换参考产品品牌资产（只提供第二产品并建立边界）。

## 2. 技术裁定

- **执行管线（`crates/keyide-platform/src/execution/`）**：`config.rs`（`RunConfiguration` + `RunConfigurationList`，serde 往返）、`console.rs`（`ConsoleBuffer` 有上限行缓冲，`OutputStream::{Stdout,Stderr,System}`）、`process.rs`（`ProcessHandle::spawn(&BackgroundExecutor, &RunConfiguration)`；`Command` 配 stdin null/stdout/stderr piped、Windows `CREATE_NO_WINDOW`；stdout/stderr/wait 三个阻塞任务走 `scheduler_executor().spawn_dedicated`，wait 任务用 `try_wait` 短轮询以便 `kill` 能安全拿锁；事件 `ProcessEvent::{Stdout,Stderr,Exited{code}}` 经 unbounded channel 暴露 `ProcessEventStream`；Drop kill + 结束任务）。
- **产品运行（`src/run.rs`、`src/dock/run.rs`）**：`RunRuntime` Entity 存入 `WorkspaceSession`；打开/切换工程读 `RunConfigurationList`；`start_active(cx)` 按 active 配置 spawn、记录状态与输出行、用 `cx.spawn` 消费事件流、结束更新退出码；`stop(cx)` kill；`save_configurations(project, list, cx)` 写 `run.configurations` 并刷新；无配置/启动失败给出可见失败状态。Run 面板观察 `RunRuntime`：标题行（配置名 + 状态/退出码）、可滚动/截断显示控制台行（stdout/stderr/系统行用不同 token 色）；面板通过 `projection` 在 `platform` 插件注册（`icon: None`，由动作 `reveal` 弹出，不改默认布局）。产品动作 `RunActiveConfigAction` / `StopActiveRunAction`（快捷键 `shift-f10` / `ctrl-f2`，`shortcut_only` catalog 行），`Workspace` 消费并调用 `locator::reveal(area, PanelName("run"))`；标题栏运行/调试按钮点击派发对应动作。
- **测试框架（`crates/keyide-platform/src/test_runner.rs`）**：`TestCase { id, name, path? }`、`TestSuite { id, name, cases }`、`TestStatus::{Queued,Running,Passed,Failed{message},Skipped,Cancelled}`、`TestResult { case_id, status, duration_ms, output }`、`TestEvent::{CaseStarted,CaseFinished,SuiteFinished}`、`TestRunSummary`、`TestRunner` trait（`discover(&self, root) -> Vec<TestSuite>`、`run(&self, root, cancel, progress, emit) -> Result<TestRunSummary, TestRunError>` 或简化的事件回调）；`TestRunnerContribution` + `TEST_RUNNER_EP`（Application 级）；单测用 fake runner 验证发现、运行、取消/失败与事件顺序、汇总计数。产品侧 `RunRuntime::run_tests` 或独立 `TestRunRuntime` 可把输出送入 Run 控制台，保留 API 供后续测试面板。
- **DAP/调试（平台 `json_transport.rs` + `debugger/{mod,protocol_dap,client,server,types}.rs`）**：把 LSP `protocol.rs` 的 Content-Length framing 提为平台 `json_transport`（LSP `protocol` 改为 re-export 保持公开 API）；`debugger` 中性类型（`DebugAdapterConfig`、`Breakpoint`、`StackFrame`、`Scope`、`Variable`、`ThreadInfo`、`StoppedEvent`、`DebugEvent`、`DebugError`、`DebugFuture`）；`DapClient` 纯状态机（request id/oneshot/response 解析/adapter 反向请求最小拒绝/事件→中性 `DebugEvent`），`DapServer` spawn 适配器进程 + dedicated writer/reader/stderr；`DebugSession` 包装 `DapClient` 暴露中性方法并支持 `set_breakpoints/resume/step/pause/stack_trace/scopes/variables/disconnect`。产品 `DebugRuntime` Entity（`WorkspaceSession`）+ Debug 面板：读工程设置 `debug.breakpoints`（按文件路径存行号，0 基或 1 基内部统一 1 基）与 active run config；`KEYIDE_DAP_SERVER` 优先，否则用 `debug.adapter` 设置/默认 `gdb --interpreter=dap`；启动流程 initialize → launch → `initialized` 事件后 setBreakpoints + configurationDone → continue（`stopOnEntry=false`）；停止事件刷新 threads/stackTrace/scopes/variables；动作 `DebugActiveAction`（`shift-f9`）、`ToggleLineBreakpointAction`（`ctrl-f8`，编辑器当前行）、`DebugContinueAction`/`DebugStepOverAction`（`f5`/`f8`，通过 Debug 面板按钮/键位也可）；调试会话结束/切换工程清理。
- **VCS/Git/差异（平台 `vcs.rs`、`diff.rs`；产品 `git.rs`、`vcs_runtime.rs`、`dock/commit.rs`、`dock/diff.rs`）**：`VcsProvider: Send + Sync`（`id/display_name/can_handle(root)` / `status(root, cancel) -> Result<VcsChangeList, VcsError>` / `diff(root, path, cancel) -> Result<String, VcsError>`），`VCS_EP` + `contribute/systems/detect`（同 External System 模式）；`UnifiedDiff::parse` 解析 `diff --git`/`---`/`+++`/`@@`/`+`/`-`/` ` 行与 hunk，`MergeConflict::parse` 解析 `<<<<<<< / ======= / >>>>>>>`；`GitVcs` 通过 `git`（`KEYIDE_GIT` 覆盖）执行 `status --porcelain=v1 -b` 与 `diff --no-color -- <file>`，后台 TaskService 运行、失败/缺失 git 降级为空列表+可见状态；`VcsRuntime` Entity 存 branch/changes/selected/diff/status，Commit 面板（替换占位）列分支与变更行（M/A/D/?/R 标记 + 路径），点击文件调 `diff` 并在 Diff 面板显示统一 diff；两者 observe `VcsRuntime`；Git 插件在 `plugins/git.rs` 贡献 `GitVcs` 并注册到 `BUILTIN_PLUGINS`。
- **产品边界（`src/product.rs` + `src/plugins/minimal.rs` + branding global）**：`ProductProfile { id, display_name, home_title, logo: &'static [u8], plugins: &'static [&'static dyn Plugin] }`；`product::active()` 默认 `CLION`，环境变量 `KEYIDE_PRODUCT=minimal` 选第二产品；`app::bootstrap` 使用 profile 的 plugins 表（替代硬编码 BUILTIN_PLUGINS）并设置 `ProductState` Global；`chrome/title_bar.rs` 从 Global 读 home title 与 logo（默认 CLion 保持现有字节/文案不变），登录/窗口标题按产品名；`minimal` 插件表不加载 CLion 专属单元（vcs-github/terminal/cmake/git），由 `MinimalPlugin` 贡献自己的项目树/通知两个面板（真实工厂、非 JetBrains 自绘标题/图形 logo 在 `product.rs` 内联 SVG）并保留核心 editor 贡献；动作/键位/命令面板/设置页/通知/编辑器是核心共享能力，不改它们；测试验证默认产品与默认注册表字节不变、minimal 产品启动后注册表只含最小面板、标题栏 logo/home title 来自 product 全局、真实文件夹可打开编辑。

## 3. 子切片

1. **P5.0**：本计划文档 + `PLAN.md` §1.4 P5 标「进行中」。
2. **P5.1 平台执行/控制台 + 产品运行**：execution 模块、RunRuntime/Run 面板、动作/键位/标题栏运行按钮接线、单测与无头用例。
3. **P5.2 平台 Test Runner 框架**：test_runner 模块与单测；产品运行入口（可选接到 RunRuntime 输出）。
4. **P5.3 平台 DAP + 产品调试**：json_transport 抽取、debugger 模块、DebugRuntime/Debug 面板/断点/单步动作、无头与 fake DAP 用例。
5. **P5.4 平台 VCS/diff + 产品 Git/Commit/Diff 面板**：vcs/diff 模块、git 插件、VcsRuntime/Commit/Diff 面板、单测与无头用例。
6. **P5.5 产品边界 + minimal 产品**：product 模块、title bar branding 注入、minimal 插件/产品、测试。
7. **P5.6 验证与文档**：fmt/clippy/test；真实工程运行/调试（gdb DAP）、Git 仓库状态/差异、minimal 产品截图的实机验证；更新 PLAN §5、CONVENTIONS、本文件完成记录；按切片提交。

## 4. 风险与取舍

- **进程/DAP 阻塞 IO 的专用线程**：沿用 P3 `scheduler_executor().spawn_dedicated` 封装（registry gpui 0.3.0）；Run 的 wait 用短轮询 `try_wait` 以便 stop 能拿锁 kill，避免 wait 持锁饿死 stop；退出码/停止状态竞争以事件流先到者为准，Drop 兜底 kill。
- **真实调试器环境**：本机无 `clang++/lldb-dap`，可用 CLion 自带 GDB 17.2（`KEYIDE_DAP_SERVER` 指向 `gdb --interpreter=dap`）调试 rustc 生成的带调试信息可执行文件；产品不硬编码路径，默认 `gdb --interpreter=dap` 可被设置/环境变量覆盖；DAP 只实现核心请求/事件，未覆盖的适配器反向请求回复失败。
- **断点 UI 最小化**：本轮断点通过 `Ctrl+F8` 对活动编辑器光标行切换并持久化到 `debug.breakpoints`，Debug 面板列出；未做 gutter 图标/条件断点/日志断点（后续切片）。
- **Git 范围**：status/diff/分支名与变更列表 + unified diff 显示，不做 commit 执行、stage/unstage、历史/merge 编辑器；`MergeConflict` 仅解析与单测。Git 命令缺失/非仓库时状态为空并显示原因，不阻塞 UI。
- **产品边界不改默认外观**：默认 CLion profile 的 logo/Home 标题/插件表/布局保持不变；minimal profile 只作为第二产品验证路径（`KEYIDE_PRODUCT=minimal` 或测试显式选择），品牌替换正式工作仍留发布前。
- **新增工具窗口**：Run/Debug/Diff/Commit 真实内容面板不进入默认布局（`icon: None` 者靠 action reveal 打开），默认首屏布局不变；仅 Commit 替换既有占位内容（保留面板名/位置/令牌）。

## 5. 完成记录（2026-12-17）

P5 全部完成并按切片提交：

- `902d85b` P5 计划；`1a68241` 平台执行/控制台/进程 + 测试框架；`0591a5f` 产品 `RunRuntime`/Run 面板/动作/键位/标题栏运行按钮；
- `b6c1a9e` 平台共享 `json_transport` + `debugger`（`DapClient` 纯状态机拆分 `client/requests.rs`、`DapServer` dedicated IO）；`0a620fc` 产品 `DebugRuntime`/断点持久化/Debug 面板/单步动作；
- `ef77e91` 平台 `vcs`/`diff` 与冲突解析；`6d6bff6` 产品 Git 插件、`VcsRuntime`（单测拆入 `src/vcs/tests.rs` 保持单文件 ≤400）、Commit 与 Diff 面板；
- `d78e3f0` 产品描述符/`ProductState`、`minimal` 第二产品插件表、标题栏品牌注入与默认布局跳过空侧栏。

实际落地与验收：

1. **运行**：平台 `execution/` 配置/控制台/真实进程；产品 `RunRuntime` 读工程级 `run.configurations`、真实进程 stdout/stderr 入 `ConsoleBuffer`、退出码与状态更新、`stop`/kill。标题栏绿色运行按钮与 `Shift+F10`/`Ctrl+F2` 接线；Run 面板按需 reveal。实机用 `py-demo` 验证：Run 按钮 → Run 面板显示 `Python Demo 已结束 · 退出码 0`、命令行、stdout `total=5`、`进程结束 · 退出码 0`（`.scratch/p5-run-output.png`）；另用 stderr+非零退出配置验证黄色 stderr 行与 `退出码 3`（`.scratch/p5-run-stderr.png`）。
2. **测试框架**：平台 `test_runner.rs`（套件/用例/状态/结果/事件流/取消/`TestRunner` trait/`TEST_RUNNER_EP`）与 fake runner 单测完成；按计划不新增独立测试 UI，产品运行入口留后续接线。
3. **调试**：平台 `json_transport` + `debugger/`（DAP 状态机、请求转换、事件、server 进程与关闭/缺失降级）；产品 `DebugRuntime`、`DebugBreakpoints`（`debug.breakpoints`）、`debug.adapter`/`KEYIDE_DAP_SERVER`、Debug 面板与断点/单步动作。实机先验证真实 DAP over stdio 的 Python 适配器夹具：标题栏调试按钮命中 `main.py:8` 断点（`Python Demo 已暂停 · breakpoint · 线程 1`、帧 `main main.py:8`、Locals `x=2 y=3`），`F8` 单步到 `main.py:9` 且 `result=5`，`F5` 继续至 `调试结束：Python Demo`（`.scratch/p5-debug-*.png`）。P6.0 补做真实 GDB 验证：本机 CLion 自带 MinGW GCC 15.2 编译 `-g -O0` DWARF 可执行文件 `demo.exe`，PATH 注入 CLion GDB 17.2 且不设 `KEYIDE_DAP_SERVER`（走产品默认 `gdb --interpreter=dap`），断点命中 `demo.c:12`（Debug 面板 `C Demo 已暂停 · breakpoint · 线程 1`、帧 `main demo.c:12`、Locals `x=2 y=3 result=5`），`F8` 单步到 `demo.c:13`，`F5` 继续至 `调试结束：C Demo`（`.scratch/p6-gdb-stopped2.png`、`p6-gdb-stepped.png`、`p6-gdb-finished.png`）。
4. **VCS/Git/差异**：平台 `vcs.rs` + `diff.rs`（unified diff 与冲突标记解析及单测）；产品 `GitVcs` 插件（`git status --porcelain=v1 -b` / `git diff --no-color -- <file>`，`KEYIDE_GIT` 可覆盖）、`VcsRuntime`（后台刷新、选中文件取 diff）、Commit 面板真实分支/变更列表、Diff 面板渲染 unified diff；真实 git 仓库验证 `Git · master · 2 项变更`、`M README.md`、`? notes.txt`、点选后 Diff 面板显示 `@@ -1,2 +1,3 @@` 与绿色新增行（`.scratch/p5-git-*.png`）。
5. **产品边界与 minimal**：`src/product.rs`（`ProductProfile`/`CLION`/`MINIMAL`/`ProductState`）、`plugins/minimal.rs`、`app::bootstrap_for` 按 `profile.plugins` 装载、标题栏 logo/Home 标题与原生窗口标题读产品全局；`minimal` 独立插件表仅真实项目树 + 通知面板（+核心 editor），不加载 platform/cmake/git/terminal/vcs-github 单元。测试覆盖默认产品 logo 字节/Home 标题/插件表不变、默认 13 面板注册表不变、minimal 产品仅 3 块面板、标题栏 minimal logo/Home 标题、真实文件夹打开并编辑；实机以 `KEYIDE_PRODUCT=minimal` 启动：原生标题 `Keyide Minimal`、自绘蓝白 logo、左/右竖条仅项目/通知、真实树打开 `hello.py`/`README.md` 双标签可编辑、通知面板可 reveal（`.scratch/p5-minimal-*.png`）。
6. **质量门禁**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿；最终 **平台 151 + 根包 239 = 390 passed**。

已知边界/取舍：

- 实机调试适配器已验证两条真实 DAP over stdio 链路：Python 适配器夹具 + CLion 自带 GDB 17.2（默认 `gdb --interpreter=dap`，配 MinGW GCC DWARF 可执行文件）；GDB DAP 仍不支持 rustc MSVC PDB，原生调试需要 DWARF 符号工具链。产品可用 `debug.adapter` 或 `KEYIDE_DAP_SERVER` 覆盖适配器。
- P5 时 Test Runner 仅平台框架与单测，未接独立测试 UI（P6.1 补产品化）；Git 只做状态/分支/变更/unified diff，不做 commit/stage/历史/merge 编辑器；`MergeConflict` 仅解析模型。
- GPUI 测试 scheduler 的 `spawn_dedicated` 是协作式任务，真实阻塞进程/DAP IO 不进入 `#[gpui_kit::test]`；真实运行/调试/差异/最小产品均以实机窗口验证。
