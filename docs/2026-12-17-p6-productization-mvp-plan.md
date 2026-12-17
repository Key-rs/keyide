# P6 产品化 MVP 切片计划

日期：2026-12-17
状态：进行中（P6.0–P6.1 已完成；范围/验收以 PLAN §1 为准）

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

### P6.2–P6.5（待做）
