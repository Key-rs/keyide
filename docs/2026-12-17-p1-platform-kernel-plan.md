# P1 平台内核 + 假插件验证 · 切片计划

日期：2026-12-17
状态：已完成（2026-12-17；验收与实现记录见文末 §6）
上游：`PLAN.md` §1.2（D-P1–D-P4）、§1.4 P1；`docs/2026-12-17-intellij-platform-functional-survey.md`

## 1. 目标与验收

把现有单二进制 CLion 参考外壳内里的「平台内核」拆出来：新增可被产品依赖的库 crate `keyide-platform`，提供 Application/Project 作用域、Service/Disposable、通用 Extension Point 与编译期插件描述符/加载、轻量 MessageBus、Settings/State 持久化、GPUI 后台 TaskService（取消/generation/进度/工程级 Readiness）；产品侧把插件（工具窗口）、动作、设置页注册接到新内核，并用假插件验证「不改核心即可贡献工具窗口、动作、设置页、后台任务」。

**验收**：

- 现有 189 项测试全绿，启动外观不变（不改 `chrome/`、`theme/` 视觉与 `TITLE_PROJECT` 展示值）。
- 假插件不改核心即可注册：工具窗口、动作（可派发 + 可被命令面板检索）、设置页、后台任务；由无头测试验证。
- 平台库单测覆盖：Disposer 释放树、Service 容器、EP 声明/贡献/排序/area/错误、插件加载（依赖顺序/缺失/重复/禁用/循环）、MessageBus 订阅/退订/隔离、Settings 读写/损坏/非法 key/原子写、paths 解析、CancelToken/generation/进度/Readiness、TaskService 成功/取消/失败。
- 门槛：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿。

**P1 不做**：真实 VFS/文件、Document/Editor 改造、Tree-sitter/LSP、Git、CMake、运行/调试、外观与品牌改动、多窗口/多工程 UI、动态插件加载、插件市场、WASM。

## 2. 边界与原则

- 平台库 `crates/keyide-platform`（包名 `keyide-platform`，lib 名 `keyide_platform`）不得依赖产品 crate 的模块、CLion 资产、主题/图标。产品 crate `keyide` 依赖平台库，反向禁止。
- 平台库只依赖现有 `gpui-kit`（任务/执行器需要）与已获批的 `serde`/`serde_json`；不新增第三方依赖（不引 tokio/rayon/wasmtime）。
- 插件公开契约不暴露 `App`/`Window`/GPUI `Entity`/渲染组件：本轮 `Plugin`/`PluginHost`/EP 均为纯数据与窄接口；产品侧动作回调（`&mut Window, &mut App`）只存在产品层 EP 值里，平台内核不知道。
- 状态只在前台（GPUI 主线程）；后台任务只收 `Send` 数据/快照并返回数据；不照搬 IntelliJ EDT/读写锁。
- 参考开源实现方式（只借模式，不引代码）：
  - 本机 GPUI `grep` 实证：`Task` drop 即取消（协作式、await 点生效）、`.detach()` 只跑不收结果、`BackgroundExecutor::spawn` / `ForegroundExecutor::spawn` / `dedicated().name(..)`；测试调度器驱动 `background_spawn` 与虚拟 timer。
  - gpui-kit 现有 Global/Entity/Subscription 生命周期写法（见 `src/workspace.rs`、`src/action/carrier.rs`）。
  - IntelliJ Platform 的 Service/EP/describe 语义（见功能调查报告 D1/D2/D3）。

## 3. 平台 crate 模块与 API 轮廓

```
crates/keyide-platform/
  Cargo.toml
  src/lib.rs            pub mod 导出
  src/disposer.rs       Disposable trait + Disposer（Rc 树、LIFO、幂等、已释放后注册立即执行、create_child）
  src/services.rs       ServiceContainer（TypeId→Rc<dyn Any>，register/get/get_or_init，绑定 scope Disposer）
  src/extensions.rs     ExtensionArea{Application,Project}、ExtensionPoint<T>、ExtensionRegistry、
                        ExtensionEntry<T>{plugin,order,value}、ExtensionError；declare/register/items/descriptors
  src/plugin.rs         PluginId(&'static str)、PluginDescriptor{id,name,version,dependencies,enabled}、
                        Plugin trait{descriptor, contribute(&mut PluginHost)}、PluginHost、
                        PluginFailure、PluginLoadReport、load_plugins(&Application, &[&dyn Plugin])
  src/bus.rs            Topic<T>{name}、MessageBus(Clone handle)、Subscription(drop 自动退订)、publish/subscribe
  src/paths.rs          resolve_config_dir(var)、config_dir()（KEYIDE_CONFIG_DIR > %APPDATA%\keyide / XDG/HOME > .keyide）
  src/settings.rs       SettingsStore（root、path_for 校验 key、load_json/save_json/remove；JSON、原子 .tmp+rename）
  src/readiness.rs      ReadinessKind{Ready,Indexing,Importing,Building}、ReadinessState{kind,active_tasks,revision}、
                        ReadinessTracker(Clone handle)、ReadinessGuard(Drop 释放)
  src/tasks.rs          CancelToken、Generation/GenerationCounter、TaskError{ Cancelled, Failed(String) }、
                        ProgressState/ProgressReporter/Snapshot、TaskId、TaskStatus、TaskHandler、TaskService、
                        TaskHandle<T>{id,status,progress,cancel,is_finished,outcome/take_outcome}
  src/application.rs    Application(Clone handle){config_dir, disposer, services, bus, extensions, settings,
                        tasks(TaskService)}、Project(Clone handle){name, disposer(子), services, bus, settings,
                        readiness}、Application::{new, load_plugins, open_project, close_project, shutdown, ...}
```

关键语义：

- **Extension Point**：`ExtensionPoint<T>` 以 `&'static str` id + `ExtensionArea` 标识；必须先 `declare`，后 `register(point, PluginId, order, value)`；`items` 每次现算按 `(order, 注册序号)` 升序返回 `ExtensionEntry<T>`；重复声明/未声明注册/类型不匹配/area 不符分别报错，不静默。插件可声明自己的 EP 并让依赖它的插件贡献。
- **插件加载**：`load_plugins` 校验重复 id、依赖顺序（拓扑、稳定按声明序）、缺失/禁用依赖、循环依赖；禁用插件不调用 contribute、不加载；贡献错误进 `PluginFailure` 不打断其它插件；`PluginHost` 提供 `declare_extension_point` / `register_extension` / `register_service` / `fail` / `application()` / `plugin_id()`。
- **Application/Project**：`Application` 是 `Rc` 句柄；`new(config_dir)` 建根 Disposer/ServiceContainer/MessageBus/ExtensionRegistry/SettingsStore(root=`config_dir/settings`) 并注册 `Rc<TaskService>`；`open_project(name)` 建 Project（子 Disposer、自己的 services/bus/readiness、设置目录 `config_dir/projects/<sanitized name>/settings`）；`close_project` 释放项目 disposer；`shutdown` 释放根 disposer（级联项目）。
- **TaskService**：`spawn(&self, cx: &App, label, work)`，其中 `work: FnOnce(CancelToken, ProgressReporter) -> Fut`、`Fut: Future<Output=Result<T, TaskError>> + Send + 'static`、`T: Send + 'static`。实现用 `cx.background_spawn(work(...))` 跑后台，用 `cx.foreground_executor().spawn(async move { let outcome = bg.await; ... })` 回前台写任务记录与结果槽，前景 Task 存在 `TaskHandle` 里；`TaskHandle` drop 时取消 token 并把未完成任务标为 `Cancelled`。`TaskHandle::cancel()` 设置 token；未完成前 `outcome()` 为 `None`。`TaskService::{task, tasks, active_count, subscribe?}` 提供只读快照（P1 不接状态栏 UI，留快照/修订号给 P2）。`ProgressReporter` 为 `Arc<Mutex<ProgressState>>`（Send+Sync 可克隆进后台闭包），`set_stage` / `set_progress(done,total)` / `set_message` 更新最新快照（只保存最新值，天然合并；UI 侧按需读，不逐项发事件）；`ProgressSnapshot{stage,done,total,message}`。`GenerationCounter` 在主线程提供单调递增 `Generation`（`next/current/is_current`），用于丢弃过期请求。
- **SettingsStore**：key 只允许 ASCII 字母数字 `_` `-` `.`，非空且 ≤128；对应 `<root>/<key>.json`。`save_json` 写同目录 `.tmp` 后 rename；`load_json` 返回 `Result<Option<T>, SettingsError>`（Missing→Ok(None)，坏 JSON/IO→Err，不吞）；`remove` 删除并返回是否存在。`SettingsError` 实现 `Display`。
- **路径**：`resolve_config_dir` 语义与现有 `dock/persistence.rs` 一致；`dock/persistence.rs` 改为复用它。

## 4. 产品侧接线（不改外观）

新增 `src/kernel.rs`：`KernelState { application: Application, project: Project }` 作为 GPUI `Global`（安装于 `app::init`）；提供 `state/application/project` 只读访问。

`app::init` 拆成 `init_with_plugins(cx, extra_plugins: &[&dyn Plugin])` + `init(cx)`（后者 extra 为空，保持现有调用不变）：

1. `gpui_kit::init` / 深色 / 主题装载 / overlay 偏移 / 编辑区高亮（原样）。
2. `Application::new(paths::config_dir())`；声明产品 EP：`plugin::TOOL_WINDOW_EP`、`action::ACTION_EP`、`settings_pages::SETTINGS_PAGE_EP`。
3. `application.load_plugins(BUILTIN_PLUGINS + extra_plugins)`；失败逐条 `eprintln!`。
4. 核心编辑区贡献以 `PluginId("core")` 直接注册进 `TOOL_WINDOW_EP`。
5. `plugin::Registry::from_extensions(&application)` 校验并投影为产品 `Registry`，`cx.set_global(registry)`（保持 `Registry::global(cx)` 对 dock/action/rail 的现有接口）。
6. `kernel::install(cx, application, project)`；`project = application.open_project("keyide")`（展示名仍为 `keyide`，外观不变）。
7. `panels::register(cx)`、`action::install(cx)`、`action::state::install`、`keymap::install` 顺序保持；`action::install` 追加读取 `ACTION_EP` 贡献，`settings_pages` 只入注册表（本轮无设置 UI）。

产品 EP 与假插件验收：

- **工具窗口**：`ToolWindowContribution` 保留现有字段/工厂；`plugin::contribute_tool_window(host, contribution)` 写入 `TOOL_WINDOW_EP`（order 取 contribution.order）；`Registry::from_extensions` 用 EP 条目里的 plugin id 覆盖贡献的 `plugin` 字段并做旧有两条不变量校验（名字唯一、同 anchor order 唯一）。
- **动作**：`action::ACTION_EP` 的值 `ActionContribution { id, text, places, handler: Rc<dyn Fn(&mut Window, &mut App)> }`；`action::install` 把它登记为 `Entry::live`（构造通用 `InvokePluginAction(SharedString)`）+ 存 handler；`Workspace` 根加 `.on_action(cx.listener(Self::on_invoke_plugin_action))`，按 id 取 handler 调用。`tree(Place::ActionSearch)` 在原有组树后追加未挂进组、但 `places` 含 `ActionSearch` 的可见条目（去重；无插件时不得改变现有 29 条候选与顺序）。
- **设置页**：新增 `src/settings_pages.rs`：`SettingsPageContribution { id: &'static str, title: &'static str }`、`SETTINGS_PAGE_EP`、`declare_extensions`、`contribute(host, page)`、`pages(application)`；本轮无 UI，只供插件贡献与测试查询。
- **后台任务**：假插件的动作 handler 里用 `kernel::state(cx).application.tasks().spawn(cx, ...)` 启动后台计算并保存 `TaskHandle`；测试验证完成后结果可读、进度快照更新。

**假插件验收测试**（无头）：测试内定义 `FakePlugin`（id `example.fake`，依赖 `platform`），在 `contribute` 里：注册一个工具窗口贡献（`fake-panel`）、一个 `ActionContribution`（`Fake.PluginAction`，handler 启动后台任务）、一个设置页、一个服务；`app::init_with_plugins(cx, &[&FakePlugin])` 后断言：

- `Registry::global(cx).find("fake-panel")` 存在且 `plugin == "example.fake"`；
- 动作已登记、`present` 可见、`search::candidates` 含它；在打开的 Workspace 窗口派发 `InvokePluginAction("Fake.PluginAction")` 后 `run_until_parked`，后台任务完成且结果/进度符合；
- `settings_pages::pages(application)` 含假插件设置页；
- `application.services().get::<FakeService>()` 可取到插件服务。

## 5. 子切片与提交

- **P1.0 文档**：本计划（一并更新 PLAN §5 进度 P0→P1 开工？完成时一并记）。
- **P1.1 平台 crate**：`crates/keyide-platform` 全模块 + 单测；根 `Cargo.toml` 加 workspace/依赖；`cargo test` 跑两包。
- **P1.2 产品接线 + 假插件**：`kernel.rs`、`plugin`/`plugins`/`action`/`app`/`workspace` 改造、`settings_pages`、`dock/persistence` 复用 paths、假插件无头测试；同步 `CONVENTIONS.md` 模块树/GPUI 约定与 `PLAN.md` §5；保留现有 189 项语义并跑全套门槛。

不做项：上述「P1 不做」全部；不为拆而拆地搬动 `chrome/`/`theme/`/`dock/` 文件；不改任何视觉令牌、图标、文案。

## 6. 完成记录（2026-12-17）

- **平台 crate**：`crates/keyide-platform`（`keyide_platform`）落地全部模块与 81 项单测；根 `Cargo.toml` 升为 workspace（默认成员根包 + 平台包），`cargo test` 同时跑两包。
- **产品接线**：`src/kernel.rs` 的 `KernelState` 持 Application/Project；`app::init_with_plugins` 声明 `TOOL_WINDOW_EP` / `ACTION_EP` / `SETTINGS_PAGE_EP`、装载内置+额外插件、以 `PluginId("core")` 注册编辑区、由扩展点投影 `plugin::Registry`；`plugins/*` 改为实现 `keyide_platform::plugin::Plugin`（vcs-github/terminal/cmake 依赖 platform）；`action` 新增 `ActionContribution`/`InvokePluginAction`/handler 表与 `tree(ActionSearch)` 的未挂组可搜索动作追加；`Workspace` 根处理 `InvokePluginAction`；`dock/persistence.rs` 改走 `SettingsStore`（key `dock-layout`，文件仍是 `<config>/dock-layout.json`）；路径解析统一到 `keyide_platform::paths`。
- **假插件验收**：`kernel::tests::a_fake_plugin_registers_core_surfaces_without_touching_the_core`：`example.fake` 依赖 `platform`，贡献工具窗口 `fake-panel`、动作 `Fake.PluginAction`（handler 经 `TaskService::spawn` 启动后台任务）、设置页 `fake.settings`、服务 `FakeService`；无头测试验证工具窗口入注册表、动作入表/可见/进命令面板候选、经 Workspace 派发后返回 77 且进度 2/2、设置页与服务可取。
- **验证**：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿：根包 189 + 平台 81 = **270 passed**。实机启动（干净 `KEYIDE_CONFIG_DIR`，`.scratch/p1-startup2.png`）与 P0 基线 `font12-closed.png` 逐像素比对 **0 changed**（曾有一次差异是鼠标悬停在底栏「构建」标签造成 hover 背景，移开即归零）。
- **与计划的偏差/取舍**（已同步 `PLAN.md` §4）：
  - `PluginId` 取 `&'static str`（编译期插件）；运行时插件 id 未来改用 intern/String 或句柄。
  - `TaskService` 进度采用 `ProgressReporter` 最新快照合并（无定时事件）；接状态栏 UI 时按帧/50–100ms 读 `revision`/快照节流刷新。
  - `PluginHost` 的 `declare_extension_point`/`register_extension` 记录失败不返回 `Result`（失败进 `PluginFailure` 清单，与 `load_plugins` 报告合并）；`ExtensionRegistry::register` 本身仍返回 `Result`。
