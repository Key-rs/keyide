# P6 产品化 MVP 切片计划

日期：2026-12-17
状态：已完成（P6.0–P6.5 均已完成；范围/验收以 PLAN §1 为准）

## 1. 目标与验收

P0–P5 已完成平台内核、真实文件、语言服务、工程模型/CMake 导入、运行/调试/Test Runner/VCS 与第二产品边界（平台 151 + 根包 239 = 390 passed）。P5 收尾时已补做真实 GDB DAP 验证（MinGW GCC DWARF 可执行文件 + CLion 自带 GDB 17.2 默认 `gdb --interpreter=dap`，见 P5 计划 §5）。

P6 的目标是把已打通的平台能力收成日常可用的产品主路径，**继续冻结 CLion 默认外观**（去 CLion 化/品牌替换/发布打包仍另立发布前阶段）：

1. **P6.1 Test Runner 产品化**：产品 `TestRuntime`（`WorkspaceSession` 实体）消费 `TEST_RUNNER_EP` + 内置可配置命令 runner（项目设置 key `test.command`，复用 `RunConfiguration` JSON 形状：name/program/args/working_directory/env）；后台执行真实测试命令、收集 `TestEvent`/结果/汇总，并把结果输出到 Run 控制台；新增 `RunTestsAction` 动作与键位；无 runner/无配置/失败路径可见降级。
2. **P6.2 设置 UI**：用 gpui-kit `Sheet` 实现设置抽屉（标题栏设置按钮 + 菜单/命令面板 `ShowSettings` 接线），消费 `SETTINGS_PAGE_EP` 列出现有页面（含假插件页），并内置运行配置、调试适配器、测试命令三个可编辑页面；写回走各自 Runtime/Project settings，不直接碰文件；默认外观与已有布局不变。
3. **P6.3 工作流联动**：保存后触发 `VcsRuntime` 刷新；Debug 面板断点行点击跳转/移除并同步持久化；Commit 面板选择与 Diff 面板状态一致；评估并落地编辑器 gutter 断点标记（若 gpui-kit gutter 钩子不足，记录缺口并保持 `Ctrl+F8` 主路径）。
4. **P6.4 终端真进程**：Terminal 面板接真实 shell/进程输出，复用平台执行/控制台管线（不新增 PTY 依赖时先做行缓冲命令会话，记录边界）。
5. **P6.5 验收与文档**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿；P6 实机截图 `.scratch/p6-*.png`；更新 PLAN §1.4/§5、CONVENTIONS 模块树/边界/决策记录；按切片提交。

**P6 不做**：插件市场/热加载、远程开发/协作、完整 Git 历史与 merge 编辑器、发布打包/安装器、去 CLion 品牌资产（发布前阶段）；不引入新 crate（除已验证必要且说明理由）；不破坏默认 CLion 布局/标题栏/主题尺寸。

## 2. 技术裁定

- **Test Runner 产品化（P6.1）**：平台 `test_runner` 契约保持中性（`TestRunner`/`TEST_RUNNER_EP`)。产品新增 `src/test_runtime.rs`（`TestRuntime` Entity，存入 `WorkspaceSession`）：
  - 打开/切换工程时读取项目设置 `test.command`（`RunConfiguration`），有配置则构造 `CommandTestRunner`；同时读取 `keyide_platform::test_runner::runners(application)` 的 EP runner；
  - `discover` 在 `TaskService` 后台执行并缓存 `Vec<TestSuite>`；`run` 在后台顺序跑全部 suite，把 `TestEvent` 收进报告（结果列表+汇总），完成回调更新 `TestRuntime` 并写 Run 控制台（`RunRuntime` 新增外部任务控制台方法）；
  - `CommandTestRunner` 真实启动 `<program> <args>`（工作目录默认工程根），退出码 0 为 `Passed`、非 0/启动失败为 `Failed { message }`，stdout/stderr 合并进 `TestResult.output`；取消令牌在启动前/运行后检查；
  - 动作 `RunTestsAction`（`src/test_actions.rs`，由 `Workspace` 消费并 reveal Run 面板）；键位 `ctrl-shift-f10`（与运行/调试键位同族，`shortcut_only` catalog 行，更新计数断言）；
  - 无 `test.command` 且无 EP runner / 无测试套件 / 命令缺失均显示可见失败/通知，不崩溃。
- **设置 UI（P6.2）**：`settings_pages::SettingsPageContribution` 保持元数据兼容（`id/title`）；`Settings` 抽屉视图从 `settings_pages::pages(application)` 读插件页，同时内置三页（运行配置 `run`、调试适配器 `debug`、测试命令 `test`）读取/写回 `RunRuntime`/`DebugRuntime`/`Project settings`。标题栏设置按钮与菜单 `ShowSettings` 统一派发 `ShowSettingsAction`（或复用 `ShowSettings` id 的插件动作）并打开 Sheet；默认不新增常驻面板/不占竖条。
- **工作流联动（P6.3）**：`Workspace` 保存成功后通知 `VcsRuntime::refresh`；Debug 面板断点行显示为可点击/可移除；gutter 断点需先核对 gpui-kit `Editor` gutter API，不够就不硬改库，记为缺口。
- **终端真进程（P6.4）**：Terminal 仍不引 VT/PTY 新依赖；以行模式命令会话接平台进程管线，真实回显 stdout/stderr/退出码，明确非完整交互式终端。

## 3. 子切片

1. **P6.0**：本计划 `docs/2026-12-17-p6-productization-mvp-plan.md` + PLAN §1.4 P6 行 + 回写 P5 真实 GDB 验证记录。
2. **P6.1 Test Runner 产品化**：`TestRuntime`/`CommandTestRunner`/Run 控制台集成/`RunTestsAction`/键位/单测与实机 `python -m unittest` 验证。
3. **P6.2 设置 UI**：设置 Sheet + 设置按钮/动作 + 内置页与插件页 + 单测与实机截图。
4. **P6.3 工作流联动**：保存触发 VCS 刷新、断点面板交互、gutter 评估、单测与实机验证。
5. **P6.4 终端真进程**：行模式命令会话 + 实机验证。
6. **P6.5 验收与文档**：全量门禁、文档更新、最终提交。

## 4. 风险与取舍

- **Test Runtime 后台执行**：`TestRunner::run` 为同步阻塞接口，产品在 `TaskService` 后台任务中调用（与 VCS git 调用同一模式）；真实进程/阻塞 IO 不放进 `#[gpui_kit::test]`，单测使用 fake/内存 runner 或快速命令，实机验证用真实 Python unittest。
- **Run 控制台复用**：测试结果写 Run 控制台会改动 Run 状态/输出；通过显式 `RunRuntime` 方法修改并保留原运行进程行为不变，避免并发运行/测试互相覆盖（测试运行时若已有运行进程则拒绝并提示）。
- **设置 UI 范围**：P6.2 先做右侧 Sheet 的只读页面列表 + 三个可编辑页，不做全局搜索、复杂表单校验与主题编辑器。
- **外观冻结**：设置抽屉/动作不改变默认首屏布局与标题栏令牌；新增面板如需 reveal 一律 `icon: None`。

## 5. 完成记录

### P6.0（2026-12-17）

- 新增本计划；PLAN §1.4 增加 P6 行。
- 回写 P5 真实 GDB DAP 验证：本机 CLion 自带 MinGW GCC 15.2 编译 `-g -O0` DWARF `demo.exe`，CLion GDB 17.2（PATH 注入，未设 `KEYIDE_DAP_SERVER`，产品默认 `gdb --interpreter=dap`）命中 `demo.c:12` 断点，Debug 面板显示 `C Demo 已暂停 · breakpoint · 线程 1`、帧 `main demo.c:12`、Locals `x=2 y=3 result=5`；`F8` 单步到 `demo.c:13`（`step`）；`F5` 继续结束 `调试结束：C Demo`（`.scratch/p6-gdb-*.png`）。

### P6.1（2026-12-17 完成）

提交 `1b5f737` `feat(keyide): 测试运行时产品化并把真实测试结果写入 Run 控制台`：

- 新增产品 `src/test_runtime/`：
  - `mod.rs`：`TestRuntime`（`WorkspaceSession` 实体）打开/切换工程时读取项目设置 `test.command`（`RunConfiguration` JSON 形状）构造 `CommandTestRunner`，再合并 `TEST_RUNNER_EP` 贡献的 runner；`TaskService` 后台发现与运行全部套件，收集 `TestEvent::CaseFinished` 结果与 `TestRunSummary` 汇总；`cancel` 发取消令牌；`suite_count/suite_names/case_names/results/summary/runner_names/state` 为测试与后续测试面板读取入口。
  - `command.rs`：`CommandTestRunner` 真实启动 `<program> <args>`（默认工程根目录，支持绝对/相对工作目录与 env），退出码 0 → `Passed`，非 0 → `Failed { message: "退出码 N" }`，启动失败 → `Failed { message: "无法启动 …" }`；stdout/stderr 合并进 `TestResult.output`；退出码决定单用例结果，命令输出保留 unittest 等框架的全部明细。
  - `report.rs`：`TestRunState`、内部套件/报告类型、`render_report_lines`（✓/✗/-/… 状态行 + 输出行）与 `test_error_to_task`。
  - `tests.rs`：命令 runner 真实执行/失败/缺失/取消；`TestRuntime` 合并 EP 与命令 runner、后台发现、运行并把结果写入 Run 控制台、已有运行进程拒绝测试；无 runner/无套件可见失败降级。
- `RunRuntime` 新增外部任务控制台接口（`begin_external_task`/`append_console`/`finish_external_task`/`fail_external_task`）；`pid == 0` 的 Running 状态在 Run 面板显示为 `正在运行 <标题>`（无 PID）；原内联测试拆入 `src/run/tests.rs`（`run.rs` 341 行）。`RunTestsAction`（`src/test_actions.rs`，`ctrl-shift-f10`，`shortcut_only` 静态 catalog 行）由 `Workspace` 消费、reveal Run 面板；`WorkspaceSession` 增加 `tests`；`app.rs` 声明 `TEST_RUNNER_EP`、创建并装配 `TestRuntime`，`workspace.rs::switch_folder` 同步切换；`app.rs` 内联测试拆入 `src/app/tests.rs`。
- 动作/键位计数更新：静态 catalog 35、装配 47、键位 17（`search` 候选仍 32 因 `shortcut_only` 不进候选）。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿；**平台 151 + 根包 242 = 393 passed**。实机 `tests-demo` 配置 `test.command` 为 `python -m unittest -v`，按 `Ctrl+Shift+F10` 后 Run 面板显示 `测试 Python unittest 已结束 · 退出码 1`、红色 `✗ Python unittest：退出码 1`、unittest 输出（含 `FAIL: test_expect_fail`、`AssertionError: 4 != 5`、`Ran 3 tests`、`FAILED (failures=1)`）与 `测试结束：通过 0 · 失败 1 · 跳过 0 · 取消 0`（`.scratch/p6-tests-output3.png`）。命令 runner 以整条测试命令为一个用例（不解析框架子用例数），子用例明细来自命令输出。

### P6.2 设置 UI（2026-12-17 完成）

提交 `c3bc288` `feat(keyide): 新增 CLion 风格设置对话框并接入运行/调试/测试配置编辑`：

- **入口**：新增 `src/settings_actions.rs`（`ShowSettingsAction`），`Workspace::on_show_settings` 调 `settings::open(window, cx)`；标题栏齿轮按钮改为派发 `ShowSettingsAction`（`pressable_action` 增加 `test_support` 以便无头点击）；catalog 的 `ShowSettings` 从 Stub 升为 Live（文件菜单与命令面板可用），键位新增 `ctrl-alt-s` -> `ShowSettings`（18 条绑定，快捷键显示 `Ctrl+Alt+S`）。
- **外观与 CLion 一致性**：新增 `theme::settings(cx)` / `Settings` 令牌（`clion-islands-dark.json` `keyide.settings.*` 20 项：1040×700 模态、260 侧栏、8px 圆角、`sidebar-bg=gray-10`、`content-bg=gray-20`、`footer-bg=gray-10`、`border=gray-30`、控件 `input-bg=gray-10` / `input-border=gray-50`、选中行 `blue-40`/`blue-60`、hover `#FFFFFF10`、强调 `blue-80`/hover `blue-90`、文本 `gray-130`/`gray-100`/`gray-120`、错误 `red-100`；值来源 ManyIslandsDark `dialog-bg`/`dialog-bg-inline`/`control-bg`/`control-border`/`blue-*`/`red-100` 等叶子；`unread_keys` 守卫覆盖新增键）。对话框用 gpui-kit `Dialog`（居中等尺寸、遮罩、Esc 关、不可点遮罩误关、禁默认关闭按钮）承载自定义 `SettingsView`：左侧栏（"设置"标题 + 搜索框 + 分组页列表 + 蓝色选中行）、右侧内容（小节/页标题 20px + 分组卡片 + 字段行左标签右输入框）、底部页脚（左消息、右 取消/应用/确定，应用无改动时禁用）。kit `Input` 用 `theme::settings` 覆盖背景/边框/文字并关闭刺眼 focus ring。
- **页面**：内置「运行配置 / 调试适配器 / 测试命令」三页（分组在「构建、执行与部署」）可编辑；动态消费 `SETTINGS_PAGE_EP`，插件页列在「插件设置」分组并展示插件 id/页面 id 元数据（测试用假插件页 `假插件设置`）。搜索框按标题/id/keywords 过滤页面，无匹配显示空态。
- **保存与校验**：`RunDraft`/`DebugDraft`/`TestDraft` 初始化自 Project settings（`run.configurations` / `debug.adapter` / `test.command`），字段用 `InputState` + `TextField` 基线比较脏状态；参数解析支持空格与单/双引号，环境变量解析 `KEY=VALUE; ...`。Apply 应用到全部脏页：运行配置经 `RunRuntime::save_configurations`（无 Runtime 时直接写工程设置），调试适配器写 `debug.adapter` 后 `DebugRuntime::reload_settings`，测试命令写 `test.command` 后 `TestRuntime::reload_project`；成功后消息「设置已应用」并重置基线。校验失败（如空名称/空程序/空调试命令/非法环境变量）切到出错页、页脚显示红色错误、保留对话框。确定 = Apply 成功后关 Dialog；取消/右上角 X/Esc 丢弃草稿；模块不出现 `std::fs`。
- **验证**：无头测试覆盖对话框几何（1040×700/侧栏 260/页脚 56）、标题栏齿轮打开与取消关闭、三内置页+插件页切换、Apply 持久化并 reload `RunRuntime`/`DebugRuntime`/`TestRuntime`、校验错误返回页面 id、搜索过滤与空态、`ShowSettings` Live + `Ctrl+Alt+S`。实机以 `settings-demo` 工程（预置运行/调试/测试配置）从标题栏齿轮打开对话框，验证默认外观与主题未变，页面渲染见 `.scratch/p6-settings-final.png`、`p6-settings-debug.png`、`p6-settings-test.png`。`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿：**平台 151 + 根包 246 = 397 passed**。
- **边界**：本轮只做文本输入类设置与只读插件页；不做下拉/开关类控件、配置列表多选、主题编辑器与设置的即时预览；深色主题令牌对齐参考 CLion，浅色主题仍落默认（后续主题）。

### P6.3 工作流联动（2026-12-17 完成）

- **保存刷新 VCS**：`Workspace::on_save_all` 在 `save_all` 返回任意 `Ok(path)` 后调用 `VcsRuntime::refresh`；`VcsRuntime::refresh` 重读状态，若原选中文件仍在变更列表中则重新 `select_file` 重读 unified diff（不在则清空选中/diff）。无文档保存成功（如干净状态 Ctrl+S）不触发 git 刷新。真实 git 仓库无头用例 `saving_a_dirty_document_refreshes_git_status_and_selected_diff`：打开已提交 README → 编辑 → `SaveAllAction` 后 VCS 显示 `README.md Modified` → 选中加载 diff → 再编辑保存后仍选中且 diff 同时包含两次新内容。
- **Debug 面板断点交互**：`DebugRuntime::remove_breakpoint`（已存在才切换，复用持久化/输出）；`DebugPanel` 断点行改红色圆点、hover 高亮、点击行调 `jump_to_location` 打开文件并把光标定位到断点行；行尾 ×（id `debug-breakpoint-remove`）`stop_propagation` 后移除并持久化，行随通知消失。测试 `breakpoint_row_jumps_to_source_and_remove_button_clears_it` 覆盖打开 `main.py` 光标落第 2 行与移除后 breakpoints 清空。
- **编辑器 gutter 断点标记**：评估 gpui-kit gutter API——`GutterDecorationCollection`/`GutterDecoration` 可给行/边界画 gutter 色条并随编辑跟踪、`GutterStyle` 可配置行号样式；但 gutter 左键只命中折叠图标/行号选行，没有公开的 gutter 点击/断点回调，且 `context_menu_hit` 仅右键提示。落地方式：`EditorState` 创建时 `gutter_decorations_width(px(6.))`；`EditorTab` 持 `gutter_marks: Option<GutterDecorationCollection>`；`EditorSession::apply_breakpoint_marks` 将调试断点 1 基行号映射为行内 UTF-8 范围（空行/文末空行用边界范围），空集合时 `dispose` 清理；`EditorPanel` 观察 `DebugRuntime` 与活动标签变化触发 `sync_breakpoint_gutter`，`EditorSession::active_tab_id` 用于识别切换。点击 gutter 切换断点记缺口，保留 `Ctrl+F8` 主路径（Debug 面板行可跳转/移除）。测试 `gutter_breakpoint_marks_follow_breakpoints_tabs_and_removal` 覆盖打开前已有断点、双标签（隔离开/共享标记）与移除后 `get_ranges` 清空。
- **验证**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿：**平台 151 + 根包 249 = 400 passed**。实机 `gdb-demo`（预置 `debug.breakpoints` demo.c:12）打开 `demo.c` 即在第 12 行行号左侧显示红色 gutter 标记；点击调试按钮后 Debug 面板显示红色断点行（带 × 移除按钮）、GDB 17.2 仍按 `demo.c:12` 命中并显示 `x=2 y=3 result=5`，见 `.scratch/p6-gutter-before.png`、`.scratch/p6-gutter-debug.png`。
- **缺口登记**：编辑器 gutter 左键回调未由 gpui-kit 暴露，暂不支持点击 gutter 切换断点；后续若库开放回调或允许自定义 gutter hitbox 再补。

### P6.4 终端真进程（2026-12-17 完成）

- **终端运行时**：新增 `src/terminal_runtime/`（`mod.rs` 334 行、`tests.rs` 164 行），`TerminalRuntime` 存入 `WorkspaceSession` 并在 `app::install_project` / `Workspace::switch_folder` 随工程切换 `open_project`。不引入 PTY/VT 依赖，做行模式命令会话：
  - `open_project` 结束旧命令（drop `ProcessHandle` 即 kill）、清空控制台、cwd 重置为工程根目录并写行模式说明；
  - `submit` 空行忽略；`cd`/`clear`/`cls` 为会话内建：`clear`/`cls` 清空控制台，`cd` 处理无参回根目录、绝对/相对路径、成对引号与 `.`/`..` 词法规范化，经平台 `LocalFileSystem.is_dir` 校验目录存在后切换 cwd 并把状态复位 Idle；
  - 其他非空行在单命令串行约束下经系统 shell 启动真实子进程：Windows 用 `COMSPEC`/`cmd.exe /C <line>`，其他用 `SHELL`/`sh -c <line>`，工作目录为会话 cwd，stdin 为 null；复用平台 `execution::spawn_process` 的 dedicated stdout/stderr/wait 管线与 `ProcessEventStream`，输出写入 `ConsoleBuffer`（stdout/stderr/system 分色）；
  - `TerminalStatus`：`Idle` / `Running { command, pid }` / `Exited { command, code }` / `Stopped { command }` / `Failed { message }`；运行中再次提交会写系统行并返回错误；`stop` 请求后写“正在停止命令…”，等 `Exited` 到达按 `stop_requested` 落 `Stopped` 并写“命令已停止”，正常退出写 `命令结束 · 退出码 N`/`命令结束 · 无退出码`；
  - 无 cwd 或启动失败写可见系统行并落 `Failed`；测试辅助 `test_begin_command`/`test_process_event` 注入状态，不在 `#[gpui_kit::test]` 里等待真实阻塞进程/管道 IO。
- **Terminal 面板**：新增 `src/dock/terminal.rs`（272 行）与 `tests.rs`（132 行），`Terminal` 插件改用 `terminal_factory` 并更新提示文案。面板观察 `TerminalRuntime`：顶部状态行（`terminal-status`，显示就绪 cwd / 运行中命令与 PID / 已结束退出码 / 已停止 / 失败），运行中右侧显示 `terminal-stop` 停止按钮；中部输出区显示最近 200 行并按 stdout/stderr/system 分色；底部 `terminal-input-row` 用 gpui-kit `InputState` 承载命令输入，回调和回车 `InputEvent::PressEnter` 提交，成功后清空并重聚焦、失败（运行中/cd 失败/启动失败）保留输入；根布局沿用现有 Tree 行高/内缩/前景色与面板默认布局，不新增主题令牌。
- **工厂签名**：`plugin::PanelFactory` 改为 `Fn(&mut Window, &mut App)`（与 gpui-kit `register_panel` 已有 `window` 参数对齐），`panels::handle`/`layout::group`/`locator::reveal`/测试夹具同步传入窗口；其他既有面板工厂闭包忽略窗口，行为不变。
- **验证**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿：**平台 151 + 根包 255 = 406 passed**（新增 6 条终端单测：平台 shell 封装与 cwd；内建 cd/clear/空行；忙态拒绝与缺失 cwd；进程事件分色与 Exited/Stopped/重开工程；面板状态与停止按钮点击；点击输入框回车驱动内建 `cd` 并清空输入，连续 `cd sub`/`cd ..` 验证 Enter 接线）。默认 CLion 外观/布局/面板计数不变。
- **实机验证**（`terminal-demo` 工程）：`Alt+F12` 显示终端面板；输入 `echo hello-terminal` 回车，输出 `hello-terminal`、状态 `echo hello-terminal 已结束 · 退出码 0`、`命令结束 · 退出码 0`；`exit /b 3` 显示退出码 3；`echo oops 1>&2` 的 `oops` 走 stderr 警告色；`cd sub` 更新 cwd 与提示符；`for /l %i in (1,1,999999999) do @rem` 运行中显示状态 `正在运行 …（PID …）` 与“停止”按钮，点击后状态 `… 已停止`、输出 `正在停止命令…`/`命令已停止`，系统进程已退出。截图：`.scratch/p6-terminal-output.png`、`p6-terminal-exit3.png`、`p6-terminal-running.png`、`p6-terminal-stopped.png`。
- **边界**：行模式终端不是完整交互式终端——不解析 ANSI/VT 转义，不提供交互 stdin，同一时间只运行一条命令，无历史/补全/多标签；shell 自身不保持跨命令状态（仅内建 `cd` 维护 cwd）；`stop` 只 kill 直接子 shell，Windows 孙进程树与 Job Object/真正 PTY 留后续。

### P6.5 验收与文档（2026-12-17 完成）

- **最终门禁**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo check`、`cargo test` 全部通过；**平台 151 + 根包 255 = 406 passed**，0 failed。无头覆盖补齐 P6 各切片（Test Runner/设置 UI/工作流联动/终端），新增终端 6 条后各切片计数：P6.1 393 → P6.2 397 → P6.3 400 → P6.4/6.5 406。
- **产品边界与外观**：静态 catalog 35、装配 47、键位 18（`Ctrl+Alt+S` 第 18 条、`Ctrl+Shift+F10` shortcut_only）、命令面板候选 32、窗口组 12；默认 13 面板、minimal 产品 3 面板；默认 CLion 标题栏/首屏/主题/布局保持冻结，`ProductState`/minimal 品牌边界不变。新增全局 `WorkspaceSession.terminal` 与 `plugin::PanelFactory(&mut Window, &mut App)`（P6.4），未引入新 crate，未在 `#[gpui_kit::test]` 中等待真实阻塞进程/管道/DAP IO。
- **P6 交付清单**：
  - P6.0：本计划、PLAN §1.4 P6 行、真实 GDB DAP 实机回写（`demo.c:12` 断点 + Locals + F8/F5）。
  - P6.1：`src/test_runtime/`（`TestRuntime`/`CommandTestRunner`/报告）与 `RunRuntime` 外部任务控制台接口、`RunTestsAction`；真实 `python -m unittest -v` 结果进 Run 控制台。
  - P6.2：`src/settings/` 设置对话框（1040×700、`theme::settings` 20 个 `keyide.settings.*` 令牌）、`ShowSettingsAction` + `Ctrl+Alt+S`；三内置页 + `SETTINGS_PAGE_EP` 插件页、搜索过滤、Apply/校验/取消与 Runtime reload。
  - P6.3：保存成功触发 `VcsRuntime::refresh` 并重读选中 diff；Debug 断点行点击跳转 + 行尾 × 移除持久化；编辑器 6px 红色 gutter 断点标记（`GutterDecorationCollection`），点击 gutter 切换断点缺口登记并保留 `Ctrl+F8` 主路径。
  - P6.4：`src/terminal_runtime/` 行模式真实终端 + `src/dock/terminal.rs` 面板；系统 shell 启动真实进程，stdout/stderr/退出码回显、内建 `cd`/`clear`/`cls`、忙态拒绝、停止按钮与 PID 状态；真实 `echo`/`exit /b 3`/`stderr`/`cd`/长命令停止实机验证。
- **实机截图（`.scratch/p6-*.png`，不入库）**：`p6-gdb-stopped2.png`、`p6-tests-output3.png`、`p6-settings-final.png`、`p6-gutter-before.png`、`p6-gutter-debug.png`、`p6-terminal-output.png`、`p6-terminal-exit3.png`、`p6-terminal-running.png`、`p6-terminal-stopped.png`。
- **已知边界**：测试命令 runner 以整条命令为单用例（子用例明细保留在输出）；设置 UI 仅文本输入 + 只读插件页，不做下拉/开关/配置多选/主题编辑器/即时预览；编辑器 gutter 左键回调未由 gpui-kit 暴露；终端为行模式而非 PTY/VT（无 ANSI 解析、交互 stdin、历史/补全/多标签，`stop` 只 kill 直接子 shell，Windows 孙进程树/Job Object 留后续）。发布前阶段（去 CLion 化/品牌替换/安装包分发与配置迁移）及 P6 不做项另排期。
- **仓库状态**：P6 各切片已按代码/文档分开提交，工作树干净；本文件、PLAN §1.4/§5 与 CONVENTIONS 已同步 P6 完成状态。
