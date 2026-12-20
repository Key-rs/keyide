# keyide 构建计划

**2026-12-17 平台化改版**：设计目标从「用 gpui-kit 重写 IDEA」改为 **「做一个 IntelliJ Platform 式的通用 IDE 基础设施」**——平台提供应用/工程宿主、插件与扩展点、VFS/文档/编辑器、工程模型、语言服务接入、后台任务、设置与 UI 基础设施；产品（包括 IDEA）是平台上的插件/主题/配置组合。

IDEA 降为**第一个参考产品/产品包**；现有 IDEA 外壳、主题、图标、动作层、停靠布局作为种子资产保留，**现阶段冻结外观**，去 IDEA 化/品牌化/资产替换推迟到发布前。

本文件是**做什么、按什么顺序做、做到什么程度算完**的唯一出处；平台目标、技术裁定与 P 系列切片在 §1。
IDEA 外壳的布局真值、历史里程碑 M1–M5 与逐日进度保留在 §2–§5，作为参考产品资产的依据；与 §1 冲突时以 §1 为准。
怎么写代码（分层、命名、错误处理、提交门槛）在 [CONVENTIONS.md](CONVENTIONS.md)；平台功能调查全文在 [docs/2026-12-17-intellij-platform-functional-survey.md](docs/2026-12-17-intellij-platform-functional-survey.md)。

改范围先改这里，再改代码。里程碑状态每完成一项当场更新，不留"回头再补"；真实构建中发现更合适的取舍，允许先改本节再继续，但必须写明原因与影响面。

## 1. 目标与边界

### 1.1 平台目标与验收标准

- **目标**：做一套「不改核心代码就能组装不同 IDE」的通用 IDE 平台（Rust + gpui-kit 实现，交互语义/功能参照 IntelliJ Platform，不搬 Java/Swing 代码）。
- **平台判定标准**：
  1. **第二个产品验证**：不改核心代码，仅通过插件/主题/产品配置，能组装出一个与 IDEA 不同的最小 IDE（真实文件夹、文件树、多标签文本编辑器、命令面板、设置页、通知）。
  2. **插件扩展验证**：示例/假插件能声明扩展点，并贡献工具窗口、动作、设置页、后台任务；核心不点名任何具体产品/面板/语言/构建系统。
  3. **真实生产力验证**：真实文件夹 → VFS/工程模型 → 真实文件打开、编辑、保存；语言能力由 LSP 接入；验证过程允许先用假插件/示例插件覆盖扩展点。
- **第一版不做 / 本阶段边界**：
  - **不改现有外观**：标题栏、竖条、停靠皮肤、主题令牌、IDEA 图标/logo/常量/文案保持现状；平台内部改造不能造成视觉漂移。去 IDEA 化、示例 IDE 品牌化、产品包物理迁移留到发布前。
  - 不做插件市场、插件动态下载安装、热加载、WASM 宿主、dylib 通用 ABI（见 §1.2 D-P1）。
  - 不做原生 PSI/自研语言前端（见 §1.2 D-P2）；语言服务器二进制不随平台内置，由环境/插件配置。
  - 不做多人协作、远程开发、vim/emacs 输入方案、主题市场（沿用旧边界）。
  - 多工程/多窗口暂不实现；P1 的 Application/Project 作用域设计必须为它留位置，但一期只开一个工程/窗口。

### 1.2 已定技术路线（2026-12-17 用户确认）

**D-P1 插件模型：编译期插件内核起步，外部插件未来走进程外**

- 第一阶段（P1 起）：**编译期 Rust 插件** + 通用插件内核：
  - **插件描述符**：id、版本、依赖、启用状态、贡献清单；内置插件、IDEA 参考产品、示例/假插件走同一入口。用 Rust 构建期描述（结构体/清单/macro 在 P1 定；字段语义对齐 id/依赖/扩展点），暂不解析 `plugin.xml`。
  - **通用 Extension Point**：interface 型与 bean/数据型两类；插件可以**声明**新扩展点，别的插件贡献实现；支持应用级/工程级 area、排序、动态读取（每次枚举，不缓存实例）、失败诊断清单。
  - **Service 容器**：应用级、工程级服务；懒创建；`Disposable`/`Disposer` 父子释放树；插件随工程关闭释放自己的订阅与任务。
  - **扩展契约**：窄接口 + 数据对象；**不把 `App`/`Window`/GPUI `Entity`/具体渲染组件写进公开插件 API**；需要 UI 的贡献以「声明/工厂 + 宿主提供上下文」表达，以便未来换宿主。
  - **消息总线**：轻量应用级/工程级 `Topic` 发布订阅（P1 可只做本进程 typed 订阅）。
- 以后：外部/第三方插件优先 **进程外 Extension Host**（独立进程 + IPC；语言走 LSP、调试走 DAP、通用贡献走 JSON-RPC/声明式 UI，由宿主渲染）；轻量受限插件再评估 WASM；**不做动态库通用 ABI**（Rust 无稳定 ABI、GPUI 类型不能安全跨 DLL、崩溃无法隔离、Windows 锁文件）。
- 本阶段不做：热加载/热卸载、插件市场/仓库、版本下载、依赖自动解析到二进制、插件权限沙箱；描述符与 EP 契约先稳定。

**D-P2 语言智能：LSP 为主 + Tree-sitter 本地语法层 + 平台自有模型（C 方案）**

- 平台自己负责：VFS、Project/Module、Document/Editor、FileType、文件索引/文本搜索、设置/任务/就绪状态。
- 本地语法层：**Tree-sitter**（增量解析）→ 语法高亮、括号匹配、折叠、结构大纲、简单本地符号；不依赖语言服务器即可显示/浏览/编辑文本。
- 语义层：**LSP 客户端**（语言服务器独立进程）→ 诊断、补全、hover、跳转定义/实现、引用、文档符号、工作区符号、重命名、code action、格式化等；按服务器 capability 协商，缺能力自动降级。
- 平台定义自己的 `LanguageService` 接口；LSP 只是第一个适配器，**不把 LSP 的 JSON 类型/协议细节泄露到 UI 或插件 API**；以后可加原生 PSI/其他后端而不改上层。
- 构建/调试不归 LSP：工程模型与构建导入走 External System 抽象（IDEA 目标先做 CMake 导入，产出 `compile_commands.json` 供 clangd，P4）；调试走 DAP 适配器；运行/测试走平台 Run Configuration/Execution 框架（P5）。
- 初期不做：原生 PSI/AST 语义模型、全量符号索引、自研 C/C++/Rust 前端；语义符号先以 LSP 结果为准，文件级索引/文本搜索先落地。

**D-P3 后台任务、取消、进度与降级：GPUI 执行器 + 平台 TaskService**

- 执行模型（不照搬 IntelliJ EDT/读写锁）：
  - **前台**：GPUI 主线程；`Entity`/`Window`/视图状态只在前台读写；用 `cx.spawn` / `cx.spawn_in(window, …)` 编排 UI 状态、await 后台结果后 `entity.update` + `cx.notify()`。
  - **后台**：`cx.background_spawn` / `cx.background_executor().spawn` 跑 `Send + 'static` 的纯数据工作（VFS 扫描、解析、索引、语言服务器 IO 等）；只接收不可变输入/`Arc<T>` 快照，返回 `Send` 数据/新快照，**不碰 Entity**。
  - **专用线程**：只对线程亲和或阻塞调用用 `background_executor().dedicated().name(..).spawn(..)`；禁止自建 `std::thread` 池、不引 tokio/rayon（遵守 GPUI AGENTS）。
  - **长任务保活**：`Task` 存实体字段；drop `Task` 即取消（协作式，只在 `.await` 点生效）；`.detach()` 只用于不关心结果的任务；CPU 长循环必须在分片/检查点检查取消标志并让出。
- **TaskService（平台服务）**：
  - `spawn_background` → `TaskHandle<T>`（任务 id、状态、进度、取消令牌、结果/错误）；长任务注册可见，支持取消/观察。
  - **取消**：`CancelToken`（`Arc<AtomicBool>` + 通知）协作取消 + **generation/修订号** 丢弃过期请求结果；取消是正常结果 `Cancelled`，不弹错误。
  - **进度**：`ProgressSink`（阶段、确定/不确定进度、消息、可取消）；后台节流上报（约 50–100ms 或按批量，禁止逐项刷 UI）；统一由状态栏/通知渲染。
  - **状态**：`Queued → Running → Done / Cancelled / Failed`；失败进日志/通知，含错误来源任务。
  - **工程级 Readiness**（替代 IntelliJ 全局 dumb mode）：每个 Project 维护 `Ready / Indexing / Importing / Building`（活动任务计数 + 修订号）；动作、面板、语言功能可声明依赖 Ready，未就绪时自动禁用或排队，完成后重新评估并通知。P1 先做最小骨架，P2/P3 接入扫描与语言服务。
  - **测试**：用 GPUI test scheduler / `#[gpui_kit::test]` 驱动 `background_spawn` 和 timer，确定性验证取消、过期结果、进度合并；禁止 sleep/墙钟断言。
- 结果与缓存：耗时结果优先落不可变快照/磁盘缓存供前台读；前台不阻塞做全量计算。

**D-P4 产品边界与治理**

- IDEA = 第一个参考产品/产品包；平台核心不点名 IDEA 的面板、主题、图标、语言、构建系统。
- 当前阶段外观冻结：现有 `chrome/`、`theme/`（含 `idea-islands-dark.json` 与提取图标）、`TITLE_PROJECT` 等产品常量原样保留；后续拆分产品包/替换品牌资产/去 IDEA 化只在发布前做，且单独排期。
- **视觉取证规则的适用范围**：`PLAN.md` §2「布局唯一出处是 IDEA 屏幕」只约束参考产品/IDEA 外壳的视觉；平台内核的 API、语义、行为以 §1 + IntelliJ Platform 功能调查/平台约定为准，不靠截图取证。
- 后续记录：每个 P 切片开工前在 `docs/` 出详细切片计划（含改动面、验收、不做项），先改本文件再动代码。

### 1.3 目标分层与现有资产归属

```
产品层（发布前再物理拆出）   IDEA 参考产品：IDEA 外壳/主题/图标/菜单抄表/内置插件组合/默认布局
                            示例最小 IDE（第二产品验证，发布前）
        │ 通过插件清单 + 主题 + 产品配置组合，不改核心
平台能力层（P3–P5）          LanguageService(LSP/Tree-sitter)、External System(CMake)、Run/Debug/Test、VCS/Diff
平台模型层（P2 起）          VFS、Document/Editor、Project/Module/源码根、FileType、文件索引/搜索
平台内核层（P1 起）          Application/Project、Service/Disposable、ExtensionPoint/Plugin、
                             MessageBus、Settings/Persistence、TaskService/Progress/Readiness、Paths/Log
平台表现层（沿用并泛化）      Action/Keymap、ToolWindow/Dock、Dialog/Notification/StatusBar、
                             Settings UI、Theme/ColorScheme、Editor UI
```

现有代码的去向（方向，物理拆分随切片落地，不为拆而拆）：

| 现有资产 | 平台化去向 |
| --- | --- |
| `action/` 内核 + `carrier`/`expanded_menu`/`palette` | 升级为平台 Action/Keymap/菜单系统；插件可贡献动作/分组/键位；`catalog.rs` 的 IDEA 抄表归参考产品 |
| `plugin/` + `plugins/` | `plugin/` 升级为通用 EP + Service + 描述符内核；`plugins/` 与 IDEA 面板归参考产品内置插件，假插件/示例插件用于验证 |
| `dock/`、`chrome/` | 停靠/工具窗口/竖条泛化为平台 UI 能力；IDEA 尺寸与皮肤保持现状；`SAMPLE_SOURCE`/`DEMO_ROWS` 由 P2 真实数据替换（不改样式） |
| `theme/` | 解析/令牌机制留平台主题服务；`idea-islands-dark.json`、提取图标、渐变参数归参考产品主题（发布前处理品牌替换） |
| `dock/persistence.rs` | 升级为通用 Settings/State 持久化服务的一个消费者（保留原子写/版本/降级语义） |
| 布局持久化、189 项单测与无头验证方式 | 保留；新切片继续 TDD + 无头测试 + 手动/截图验证（外观不变由现有 189 测试与基线图守护） |

### 1.4 里程碑与切片顺序（P 系列）

每个 P 开始前出 `docs/YYYY-MM-DD-p-slice-plan.md` 细化子切片与改动面；P1–P5 均已完成（P5 于 2026-12-17 完成，记录见 §5 与 `docs/2026-12-17-p5-run-debug-vcs-product-plan.md`）；P6 产品化 MVP 已完成（2026-12-17，记录见 §5 与 `docs/2026-12-17-p6-productization-mvp-plan.md`）；P7 设置系统已完成（2026-12-17，记录见 §5 与 `docs/2026-12-17-p7-settings-system-plan.md`），后续阶段开工前仍按此流程。

| 阶段 | 内容 | 验收（做到什么算完） | 不做 |
| --- | --- | --- | --- |
| **P0 调查与定案** ✅ 2026-12-17 | IntelliJ Platform 功能调查（13 域）+ 对比现状；用户确认目标与三项技术路线；§1 重写 | 调查文档落盘；本文件 §1 生效；未改代码/外观 | 不改代码 |
| **P1 平台内核 + 假插件验证** ✅ 2026-12-17 | 拆分可被产品依赖的平台库 API（产品二进制在外，至少在模块边界上核心不依赖 IDEA 资产）；Application/Project 作用域与生命周期；Service/Disposable；通用 ExtensionPoint + 插件描述符/加载（编译期）；轻量 MessageBus；Settings/State 持久化；TaskService（取消/generation/进度/Readiness 骨架）；把现有主题/停靠/动作注册接到新内核 | 现有 189 项测试全绿且启动外观不变；假插件不改核心即可注册工具窗口、动作、设置页、后台任务，并被无头测试验证；服务/扩展点/设置/任务各自有单测；`fmt`/`clippy -D warnings`/`cargo test` 全绿 | 真实 VFS/文件、Editor 改造、语言服务、外观改动、多窗口、动态插件 |
| **P2 真实文件最小闭环** ✅ 2026-12-17 | 本地 VFS（文件/目录/刷新/事件/文件类型）与单文件夹工程模型；Project 树读真实 VFS（保持现有样式）；Document 模型接编辑器：打开真实文本文件、编辑、保存、脏标记、多标签；TaskService 接入文件夹扫描/导入 Readiness（Importing→Ready）；示例假插件贡献一个真实动作（如统计行数后台任务） | 启动后能打开真实文件夹：树显示真实文件、点击打开真实文件、编辑并保存回磁盘、可开多个标签；重启后布局仍正常；关闭工程释放任务/服务无泄漏（测试验证）；既有外观不漂移 | Tree-sitter/LSP、Git、CMake、运行/调试、符号索引 |
| **P3 语法层 + 语言服务接口 + LSP** ✅ 2026-12-17 | 定义平台 `LanguageService` 接口（诊断/补全/hover/定义/引用/符号/格式化/code action，capability 协商）；LSP 客户端适配器与语言服务器进程生命周期（启动/重启/日志/取消）；Tree-sitter 语法层（高亮/折叠/大纲）；`FileType`→语言→服务器/语法配置扩展点；Readiness 接入语言服务 | 打开真实 Rust/C++ 项目：无服务器也有 Tree-sitter 高亮/折叠/大纲；配置 clangd 或 rust-analyzer 后出现诊断、补全、跳转；服务器崩溃/缺失时可降级不拖垮 UI；LSP 类型不出现在 UI/插件 API；模型层单测 + 无头/实机验证 | 原生 PSI/全量符号索引、内置语言服务器二进制、深度重构 |
| **P4 工程模型扩展 + 构建导入（CMake 优先）** ✅ 2026-12-17 | 完善 Module/源码根/依赖库/SDK 模型与 External System 导入接口；CMake 插件导入工程/目标并产出 `compile_commands.json` 喂 clangd；Project View 按工程模型组织；工程级设置 | 打开真实 CMake 工程：Module/目标/源文件识别正确；clangd 使用生成的编译数据库工作；工程配置持久化；不改核心换一个非 CMake 项目也能打开 | 完整 CMake 语法模型、Gradle/Maven（后续插件） |
| **P5 运行/调试/测试 + VCS + 第二产品验证** ✅ 2026-12-17 | Run Configuration/Execution/Console 框架 + 进程管理；DAP 调试适配器接入（断点/栈/变量/单步）；Test Runner 框架；VCS 抽象 + Git 插件 + 差异/合并；产品包/主题边界；发布前再做去 IDEA 化、示例 IDE 品牌化 | 一例真实工程可配置运行、控制台输出、断点调试；Git 状态/变更/差异；第二个最小 IDE 产品不改核心即可组装；发布前替换 IDEA 品牌资产 | 插件市场/热加载/远程协作/远程开发 |
| **P6 产品化 MVP** ✅ 2026-12-17 | 把已打通能力收成产品主路径（外观继续冻结）：Test Runner 产品化（可配置命令 runner/真实测试输出进 Run 控制台）、设置 UI（消费 SETTINGS_PAGE_EP，内置运行/调试/测试配置页）、保存触发 VCS 刷新与断点交互、终端行模式真进程；发布前再去 IDEA 化/打包 | 真实测试命令（如 `python -m unittest`）在 Run 控制台给出结果/汇总；设置抽屉可看/改项目运行/调试/测试配置；断点/差异/保存联动可用；终端能跑真实命令；无头+实机截图，门禁全绿；默认 IDEA 外观不变 | 插件市场/热加载、远程开发、完整 Git 历史/merge 编辑器、发布打包与去 IDEA 品牌（发布前另排期） |
| **P7 设置系统** ✅ 2026-12-17 | 设置窗口对齐 IDEA 2026.3：独立模态窗口（自绘深色标题栏 `设置 - keyide`、1040×700、最小 900×700、单实例）、完整分类树（按 IDEA 注册与中文本地化，213 静态节点：34 分组 + 176 占位页 + 3 内置页，另有插件“其他设置”组）、侧栏搜索、总览页链接、后退/前进/展开折叠/侧栏切换/pin/帮助、页脚 `确定/取消/应用(A)`；保留运行配置/调试适配器/测试命令与 `SETTINGS_PAGE_EP` 插件页可编辑并写回 Runtime | 左树与总览页对标 IDEA；分组/占位页可见，未实现页明确占位；已接通三页与插件页仍可保存/校验/reload；独立窗口关闭恢复主窗；无头测试+实机截图，门禁全绿；默认主窗外观不变 | 逐页实现 IDEA 全部设置项、真正帮助系统、Float/Window 双模式、多项目设置窗口、发布前品牌替换 |
| **P8 主窗口 UI 逐像素补齐** 🔄 2026-12-17（P8.1、P8.3 完成） | 对照 IDEA 2026.3 Islands 截图与主题补齐主窗口壳层：P8.1 Islands 4px 缝隙/10px 圆角/`#26282C` 窗口底、面板头 28 高 chip + `⋮`/`−`、状态栏分支/面包屑 + `Cargo Check`、终端 JetBrains Mono；P8.3 gpui-kit opt-in `set_bottom_dock_spans_sides`（PR #4852）让底栏横跨左右工具窗下方；P8.2+ 顶部渐变底/真圆角、右竖条数据库/Python/Rust 占位与状态栏最右图标、标题栏运行态、左竖条独立工具窗 | 视觉与 IDEA 截图逐像素对齐（已落地项实机截图 + 无头几何断言）；既有功能与全量测试不回退；未实现仍为占位；上游 PR 默认关闭、keyide 打开 | AI 聊天/数据库/Python 实际功能、产品去 IDEA 化、Float/Window 设置模式 |

（P1/P2 的具体子切片——如 crate 拆分、Service/EP 类型签名、假插件验收清单、VFS/Document/编辑会话接线——分别在 `docs/2026-12-17-p1-platform-kernel-plan.md` 与 `docs/2026-12-17-p2-real-files-plan.md` 里定；P3 见 `docs/2026-12-17-p3-syntax-language-plan.md`，P4 见 `docs/2026-12-17-p4-project-model-cmake-plan.md`，P5 见 `docs/2026-12-17-p5-run-debug-vcs-product-plan.md`。本表是范围与顺序的唯一出处。）

### 1.4.1 平台基础设施阶段（INF-P0 / INF-P1 / INF-P2，2026-12-18 起）

依据 `docs/2026-12-18-keyide-platform-infrastructure-gap-report.md`，现有 P1–P8 纵向切片之后进入平台基础设施阶段；详细切片、子切片与验收见 `docs/2026-12-18-platform-infrastructure-plan.md`。为避免与历史 P0–P8 重名，基础设施阶段记作 **INF-P0 / INF-P1 / INF-P2**。

| 阶段 | 子切片 | 目标 |
| --- | --- | --- |
| **INF-P0** 必须先行 | P0.1 内核契约 / P0.2 配置状态 v2 / P0.3 数据主干 / P0.4 索引搜索 / P0.5 横切服务 | 工程身份与作用域、插件契约收口、typed settings/迁移、VFS/FileType/DocumentService、索引与 Search Everywhere contributor、工程任务作用域/统一进程/通知日志 |
| **INF-P1** 功能框架 | P1.1 Run/Debug/Test / P1.2 工程模型与 External System / P1.3 Language/LSP / P1.4 VCS/Diff/History / P1.5 UI 平台层 / P1.6 测试与可观测性 | 插件可定义配置类型/执行器/调试器/构建同步/语言能力/VCS/动作菜单/设置页；平台 test-support 与性能/诊断基线 |
| **INF-P2** 规模化 | P2.1 多工程多窗口 / P2.2 进程外 Extension Host / P2.3 安全与运维 | 多工程会话、运行时插件宿主、凭据加密/更新/遥测/崩溃恢复 |

每个 INF 切片开工前同步更新计划文档的施工记录与 `PLAN.md`。**2026-12-18 进度**：INF-P0.1 内核契约已完成（P0.1a 工程身份/作用域 `06a1799`、P0.1b 插件宿主/状态持久化/依赖诊断 `f33f624`、P0.1c 平台命令契约/去 GPUI 适配/假产品验证 `7b775ba`），INF-P0.2a Settings v2 核心 API 已完成（`9c52e65`），INF-P0.2b 产品设置迁移与 Configurable 已完成（`1cf12e5`），INF-P0.2c 工程状态与凭据已完成（`b4b8e7e`），INF-P0.3a VFS 升级已完成（`94400ce`），INF-P0.3b FileTypeRegistry 与语言映射已完成（`800dc18`），INF-P0.3c DocumentService 已完成（`9a52ba2`），INF-P0.3d 编辑会话后台化已完成（`a7585b2`：DocumentEventStream 驱动语法/LSP、后台 Tree-sitter 取消/版本丢弃、高亮器动态快照、大文件/长行预算、LSP 增量同步与 120ms 防抖），INF-P0.4a Index/Cache 核心已完成（`d659926`：文件/文本/符号索引 trait、后台构建/取消/增量失效、Readiness/进度、磁盘缓存 schema 版本、VFS/模型/设置失效驱动与产品 120ms 防抖索引运行时），INF-P0.4b 搜索与 contributor 已完成（`9407821`：SearchScope + SearchService 作用域文件/文本/符号 API、统一结果/高亮/动作/取消/空态模型、SearchEverywhereContributor EP、内置 Actions/Files/Symbols/Text/Settings 与插件类别、命令面板复用统一结果并支持文件/选区/设置页跳转），INF-P0.4c 符号与规模已完成（`1dbeae1`：LSP workspace symbols 中性类型/请求转换与符号索引覆盖层合并去重、产品 LanguageRuntime Running 后异步拉取与 generation 防过期、VfsWatcher/模型排除一致性测试、10k 磁盘与 100k 快照规模基准）；平台 215 passed + 2 ignored、根包 304 passed = 519 passed，INF-P0.5a 任务与就绪已完成（`206af93`：Project 作用域任务组随 dispose 自动取消、TaskGroup 父子取消/优先级/并发上限/清理策略、取消唤醒与进度合并节流订阅/状态栏任务区/取消入口、Readiness 订阅/等待/availability 与动作禁用门禁）；平台 228 passed + 2 ignored、根包 307 passed = 535 passed，INF-P0.5b ProcessService 已完成（`5d21fb9`：统一 `ProcessService` 进程配置/stdio/编码/事件流/退出原因/超时/停止/强杀/取消，`ProcessHandle` + 原始协议管道 + 同步 `run_capture`，Windows Job Object/Unix 进程组进程树清理，`CancelToken::on_cancel` 同步取消回调；LSP/DAP/Run/Test/Terminal/CMake 全部迁移并去除 dedicated 等待线程 sleep 轮询；Run/Terminal 切换工程终止进程树测试）；平台 239 passed + 2 ignored、根包 309 passed = 548 passed，INF-P0.5c Notification/Log 已完成（`9a77247`：平台 `NotificationService` 分组/级别/动作/去重/有界历史/静音/事件流与服务替换，`LogService` 结构化字段/线程内 span/可替换 sink/有界历史，`DiagnosticBundle` 日志+通知+工程/插件状态导出目录包与 `ErrorBoundary` 去重报告/panic 捕获；产品真实通知中心面板 + `NotificationRuntime` 事件驱动、动作/关闭/清除历史/分组静音，全部 UI 警告/提示走服务且静音抑制 toast，`debug_log` 接入统一日志并迁移错误输出，构建导入失败走错误边界）；平台 252 passed + 2 ignored、根包 313 passed = 565 passed，INF-P0 全部完成，INF-P1.1a Run 配置与执行框架已完成（`9b1ddf0`：ConfigurationType/Factory 与模板校验、RunManager 工程持久化/模板创建/活动选择/执行计划、RunExecutor + ProgramRunner + BeforeRunTask 扩展点、`$PROJECT_DIR$`/`$PROJECT_NAME$`/`${NAME}` 宏与环境变量替换、内置程序类型/本地执行器；产品 RunRuntime 接入规划与宏展开、前置任务输出，设置草稿保留 type_id；平台 257 passed + 2 ignored、根包 314 passed = 571 passed，INF-P1.1b 调试增强已完成（`f660f78`：平台 BreakpointService 条件/日志/命中/异常过滤/事件流与旧 JSON 兼容、DAP evaluate/attach/setExceptionBreakpoints/反向请求处理器、DEBUG_ADAPTER_EP 调试适配器扩展点；产品高级断点/异常过滤器持久化、附加调试/求值入口与插件适配器列表）；平台 261 passed + 2 ignored、根包 315 passed = 576 passed，INF-P1.1c 测试框架已完成（`b86c44b`：TestRunnerCapabilities、嵌套套件树形报告 TestRunReport/TestSuiteReport/TestCaseReport、TestRunnerProvider/TEST_RUNNER_PROVIDER_EP 与 runners_for_project、产品 report_tree/缩进控制台渲染与发现/运行取消；命令/Python unittest runner 与 GDB 适配器迁移为 platform 插件贡献）；平台 263 passed + 2 ignored、根包 316 passed = 579 passed，INF-P1.1 Run/Debug/Test 完成，INF-P1.2a WorkspaceModel 持久化与编辑已完成（`3d6225d`：工程模型 serde/Generated 源码根、WorkspaceModel/ToolchainRegistry 结构化编辑、`project.model` 持久化、ProjectModel 事件流；产品导入保存/重开恢复 Tree/Targets/LanguageRuntime 并响应模型事件）；平台 265 passed + 2 ignored、根包 317 passed = 582 passed，INF-P1.2b External System 同步服务已完成（`1adc152`：平台 ExternalSystemService 状态机/任务/进度/取消/重试/结构化诊断与生成排除目录、WorkspaceModel 持久化目录与 IndexService 排除过滤、产品 ProjectImportState 消费同步服务与 Targets 诊断/目录展示、CMake 进度/诊断/配置失败重试联合）；平台 268 passed + 2 ignored、根包 321 passed = 589 passed，INF-P1.2c 目标与构建动作/一致性收口已完成（`ebbfbd8`：BuildTarget/selected_target 持久化、平台 BuildService 状态机/输出事件/取消/Readiness、CMake build_command、产品 BuildRuntime/Build 面板/构建动作与快捷键、Targets 当前目标选择与构建状态、VfsService event_stream 驱动树刷新与排除目录过滤、LanguageRuntime/ProjectImportState 订阅模型事件、树/索引/语言一致性闭环）；平台 273 passed + 2 ignored、根包 329 passed = 602 passed，INF-P1.2 工程模型/External System 收官，INF-P1.3a Language/LSP 能力对齐与编辑器 provider 落地已完成（`228d811`：LanguageCapabilities/LanguageService 补齐 completion resolve/rename/signature/inlay/semanticTokens/documentHighlight/pull diagnostics，LSP 能力协商/转换/服务适配与测试，产品编辑器 codeAction/inlayHint/semanticTokens provider、Running 刷新缓存与 pull diagnostics 打开/运行两条路径）；平台 274 passed + 2 ignored、根包 333 passed = 607 passed，INF-P1.3b 语言服务器配置/健康退避/多服务器与多根已完成（`a4f24d3`：`language.servers` typed schema 应用/工程两层覆盖与校验、`SettingsService::get_in`、设置页语言服务器表单与健康/日志/重启入口、运行时按服务器槽位热重载/健康快照/日志环/指数退避/重启重绑、LSP 日志事件与多根 workspaceFolders/didChangeWorkspaceFolders、额外服务器与 CompositeLanguageService 多服务器路由）；平台 280 passed + 2 ignored、根包 339 passed = 619 passed，INF-P1.3c 编辑器交互与同步收口已完成（`aad297f`：`EditorSession` 文档高亮 `RangeDecorationCollection` Read 填充/Write 描边与 60ms 防抖、参数信息自动/显式请求与 90ms 防抖、重命名 `prepareRename`→IDEA 风格锚定弹层→Enter/Esc/按钮确认取消→`WorkspaceEdit` 跨文件应用（UTF-16 换算/校验、打开标签编辑器+Document 更新并触发节流 LSP 同步、光标映射、未打开文件 VFS 落盘与失败回滚）；补全 provider 对缺文档/详情且带 `data` 的项预取 `completionItem/resolve`（上限 16）；自定义锚定弹层沿用 IDEA Islands 令牌/圆角 8/微软雅黑 12px/等宽签名/活动参数蓝色加粗，gpui-kit popover/border/list_active/list_hover/accent/blue/link/selection/caret 映射到 IDEA Settings 令牌；新增 `RenameSymbolAction`（Shift+F6）、`ShowParameterInfoAction`（Ctrl+P）、`HighlightUsagesInFileAction`（Ctrl+Shift+F7）并接入 Workspace 派发，动作表 42/装配 57/键位 23）；平台 280 passed + 2 ignored、根包 354 passed = 634 passed，fmt/clippy/check/test 全绿；INF-P1.3 Language/LSP 收官，INF-P1.4a VCS 核心与 IDEA 提交工具窗口已完成（`9849fdb`：平台 `VcsCapabilities`/`CommitRequest`/`CommitResult`/`VcsRevision`/`VcsAnnotationLine`/`VcsProvider` 操作默认实现、`VcsRoot`/`VcsDirectoryMapping`/`VcsRootMap` 多根多 provider 映射、`ChangeListManager` 本地变更列表/包含状态保留/刷新事件流；`GitVcs` 全能力 stage/unstage/commit/amend/push/rollback/history/annotate；`VcsRuntime` 根映射与 WorkspaceModel 内容根、变更列表/包含、提交/修正/提交并推送（推送失败保留提交与错误）/回滚/暂存；主题 `theme::Vcs` 按 IslandSchemeDark 精确定义文件状态/差异行/提交编辑区色并新增 IDEA expui 图标；Commit 工具窗口按 IDEA NonModalCommitPanel/ChangesView 对齐 60/40 分割、变更树三态复选框与折叠、单击 diff/双击打开、刷新/显示差异/回滚确认、提交消息等宽编辑区 #2B2D30/焦点蓝框/Ctrl+Enter、修正提交与图例、主「提交」+「提交并推送…」+齿轮选项弹层；平台 282 passed + 2 ignored、根包 361 passed = 643 passed，fmt/clippy/check/test 全绿）；INF-P1.4b Diff/Merge 服务与 IDEA Diff 查看器已完成（`a96cbff`：平台 `diff` 子模块 Myers 行差异/并排与内联变化区间/单块应用（`TextDiff`/`TextDiffOptions`/`DiffChange`/`SideBySideRow`）、合并冲突解决（`MergeResolution::{Left,Right,Both}`、CRLF 与末尾换行保留）、`DiffContentSource: Send + Sync` + 内容来源扩展点常量与 `DiffService`（Project 服务 `Project::diff()`、来源列表可进异步任务）、`VcsProvider::file_content` 默认 Unsupported 与 `GitVcs::file_content`；产品 `WorkspaceContentSource`/`VcsRevisionContentSource` 贡献与真实装配、`VcsRuntime` 按文件状态构造结构化请求并有空左/工作区右回退、`diff_result()` 与按忽略空白策略定位的单块还原（VFS 写盘/CRLF/重载文档/刷新）、Diff 工具窗口重写为 IDEA Islands 风格（40px 圆角 6 工具栏岛、Shift+F7/F7 导航滚动、差异状态文字、并排/统一分段切换、齿轮弹层高亮单词/忽略空格及 Esc/外点关闭、HEAD/工作区/空 内容标题、22px 行高 13px 等宽并排/统一行、Modified 蓝/Inserted 绿/Deleted 灰/78% 对齐填充与内联变化高亮、gutter 还原箭头与 Ctrl+Alt+R、无选中/干净/错误/兜底态）、主题 7 个 Diff 令牌与 5 个 IDEA 图标；平台 286 passed + 2 ignored、根包 375 passed = 661 passed，fmt/clippy/check/test 全绿）；INF-P1.4c 本地历史服务与 IDEA 本地历史窗口已完成（`e5c50dd`：平台 `local_history` 模块 `LocalHistoryService`（Project 服务 `Project::local_history()`、`HistoryRevision`/`HistoryChangeKind`、`HistoryLabel`/`HistoryLabelKind`、`LocalHistoryLimits` 容量修剪与去重、JSON 持久化与坏存储回退、内存模式、`LocalHistoryEvent` 事件流、基线有界扫描与 VFS 创建/修改/删除/重命名自动记录、`local-history` 内容来源并加入 Project `DiffService`）；产品 `src/local_history.rs` IDEA Local History 对话框（独立 Dialog 1000×680、自绘深色标题栏、30% 左侧时间线/搜索/标签输入、右侧并排差异预览与 IDEA Diff 令牌、确认还原写 VFS/重载文档/刷新 VCS/事件驱动刷新、单实例复用）；`File > 本地历史记录(U)` 的 `LocalHistory` 升 Live（活动文件历史/工程最近更改），菜单契约测试同步；平台 289 passed + 2 ignored、根包 378 passed = 667 passed，fmt/clippy/check/test 全绿；INF-P1.4 VCS/Diff/History 收官）；INF-P1.5a 动作上下文/多载体与键位方案编辑已完成（`0fd8e4d`：平台 `CommandPlace::MainToolbar`、`CommandToggle`、`CommandContribution` update/checkbox/radio、`CommandContext::place/data` 与数据键；平台 `keymap` 模块（方案继承/`KEYMAP_EP`/用户覆盖/冲突检测/归一化/`KeymapService` 及 `Application::keymap()`）；产品键位服务装载默认 23 条+插件贡献+`keymap.settings`、GPUI 运行时 NoAction 抑制旧键并重绑；标题栏工具栏插件动作、编辑器 NativeMenu 右键（内置三条编辑器动作+插件）、工具窗 `⋮` 弹层（插件动作+动态隐藏）；设置窗口按键映射页（方案切换/动作列表/内联编辑/移除重置/冲突三选一/即时持久化）；平台 296 passed + 2 ignored、根包 381 passed = 677 passed，fmt/clippy/check/test 全绿）；INF-P1.5b 主题切换/语法配色/图标主题/i18n 已完成（`7211941`：平台 `appearance` 主题/图标主题扩展点与 `i18n` 消息包合并/回退/占位符格式化、`Application::i18n()`；产品 `appearance` 运行时（主题/语法配色/图标主题/语言即时切换与 `appearance.settings` 持久化）与运行装配顺序重排；内置 IDEA Islands Dark/Light 主题、`syntax` 调色板解析与 `HighlightTheme` 注入；图标主题内置 dark/light 与插件包、65 逻辑图标/57 浅色图标提取并接入标题栏/状态栏/设置/树/编辑器/Commit/Diff/本地历史；`src/i18n.rs` 内置 zh-CN/en-US 消息包+插件合并，设置「外观」页真实切换与按键映射页/外观文案 i18n，设置入口菜单直达主题/按键映射页；平台 299 passed + 2 ignored、根包 386 passed = 685 passed，fmt/clippy/check/test 全绿）；下一棒 INF-P1.5c 通用 Dialog/Notification/StatusBarWidget/ToolWindow 扩展、SettingsPage/Configurable 框架与物理分层；INF-P1.5c 已完成（`3c30a36`：平台新增 `dialogs`（`DialogService` 队列/响应历史/事件流/回调与 `DIALOG_EP`、`Application::dialogs()`）、`status_bar`（`StatusBarWidget`/`STATUS_BAR_WIDGET_EP` 排序与侧别）、`tool_windows`（中性 `ToolWindowDescriptor`/`ToolWindowExtensions`/`TOOL_WINDOW_EP`，含 floating/maximizable/windowed 能力）、`settings_pages`（`Configurable`/`SettingsField` schema 字段/父组/校验/重置上移平台）；`notifications` 增加分组与动作处理器扩展点及装配、`SettingsService` 增加按 schema 校验的 raw get/set/reset 与事务 API；产品新增 workspace 成员 `crates/keyide-ui`（`DialogRuntime` 宿主呈现平台对话框请求并回写响应、`NotificationRuntime` 迁入），`src/dialogs.rs` 登记确认动作回调；Commit 回滚、本地历史还原及通用插件对话框都经 `DialogService` + 宿主呈现，状态栏渲染插件小组件并派发插件命令，插件工具窗口贡献不再携带 GPUI 工厂（`Registry` + `panels::factory_for` 投影并保留扩展能力），设置窗口消费 `Configurable` schema 字段草稿/Apply 事务/校验/重置与父组挂靠；平台 308 passed + 2 ignored、根包 387 passed、`keyide-ui` 0 = 695 passed，fmt/clippy/check/test 全绿）；INF-P1.6 测试/可观测性已完成（`36c3b1c`：平台新增 `test-support` feature 与 `test_support` 模块（TempProject/TempSettings/InMemoryVfs=MemoryFileSystem with_file/with_dir/FakeLanguageService/FakeVcs/FakeTestRunner/FakeProcessService+FakeProcess/EventRecorder/PluginHarness/Deferred 确定性异步夹具/`ProcessEventStream::from_events`），假实现覆盖语言/VCS/测试运行器/进程契约；`ExtensionRegistry::diagnostics()` 提供扩展点贡献计数；诊断包 schema 升至 v2（`recent_errors`/`crashes`/扩展点与设置摘要、`with_*` 补充 API），新增 `crash` 崩溃上报骨架与生产 `launch_in` panic hook；产品 `app::diagnostic_bundle`/`export_diagnostics` 补充真实停靠布局摘要；新增 3 个 `#[ignore]` 关键路径基准（启动/插件装载、50k 快照文件/文本/符号搜索、100 任务提交与完成；连同既有 2 个索引规模基准共 5 ignored，已手动运行通过）；平台 321 passed + 5 ignored、根包 388 passed、`keyide-ui` 0 = 709 passed，fmt/clippy/check/test 全绿；INF-P1 全部收官，下一阶段 INF-P2 多工程/多窗口与会话恢复、进程外 Extension Host、凭据加密/更新器/遥测开关/远程开发）；INF-P2.1a 多工程窗口会话注册表与重启恢复已完成（`cb5128d`：平台新增 `window_sessions`（`WindowSessionService`/`WindowSession`/`WindowGeometry`/`WindowId`、`Application::window_sessions()`、`window-sessions.json` 原子持久化与损坏/版本不符/重复 id/无效几何清洗、`project_for_root`、同根 `open_folder` 复用同一 Project、`ProjectId` serde）；产品 `src/window_sessions.rs` 窗口绑定（沿用同工程旧窗口 id/几何，新窗口写当前几何）、尺寸恢复夹取、bounds 观察即时写几何、`on_app_quit` 持久化、切换工程重绑且状态目录隔离；启动候选顺序扩展 CLI > env > 已保存活动窗口工程根 > last-folder > cwd；INF-P2.1b 每窗口独立工作区运行时与多工程多窗口恢复已完成（`08edcf6`：产品 `src/workspace_runtime.rs`（WorkspaceHandle/WorkspaceRuntime/RuntimeMap/待恢复队列/兼容镜像、每窗口 WorkspaceSession 实体与每窗口工具窗口布局）、EditorSession/FileTreeState/ProjectImportState/LanguageRuntime/TestRuntime 持有窗口 handle/消费者引用且切换工程 rebind、面板工厂/竖条/定位/拖拽/状态栏/动作上下文（for_window）/搜索宿主（for_project）/设置与本地历史按窗口运行时解析、WorkspaceRuntime::bind_project 与仅在无其它运行时引用时 dispose 旧工程、`app::open_startup_windows` 按 WindowSessionService::windows() 恢复多工程多窗口（活动窗口最后打开，恢复逻辑窗口 id/尺寸/标签/布局）；`src/p2_1b_tests.rs` 3 项多窗口集成（两工程隔离/同工程共享文档且布局隔离/重启恢复全部窗口）；根包 393 passed、平台 324 passed + 5 ignored、`keyide-ui` 0 = 717 passed，fmt/clippy/check/test 全绿；INF-P2.1 收官；INF-P2.2a 进程外 Extension Host 基础层已完成（`9075a43`：平台 `extension_host` 模块清单/版本区间/依赖拓扑解析、JSON-RPC 2.0 协议与客户端状态机、基于 ProcessService 原始 stdio + GPUI dedicated 任务的真实子进程承载、权限校验后原子装配 COMMAND_EP/SETTINGS_PAGE_EP/LANGUAGE_EP/DEBUG_ADAPTER_EP 与设置 raw 同步/诊断快照，`PluginId::interned` 与 `SettingsService::register_raw`；夹具宿主二进制与 3 项真实进程集成；产品 bootstrap 从 `<config>/extensions/*.json` 载入清单并写入诊断包 `runtime_plugins`，`src/p2_2_tests.rs` 2 项产品集成；根包 395 passed、平台 337 passed + 5 ignored、进程集成 3、`keyide-ui` 0 = 735 passed，fmt/clippy/check/test 全绿），下一棒 INF-P2.2b 产品宿主生命周期（自动启动/重启/关闭）、动态命令刷新与设置 UI 状态；INF-P2.2b 已完成（`a54d77f`：平台 `withdraw_contributions` 原子撤回扩展点贡献/动态设置 schema/恢复语言覆盖，`SettingsService::unregister`、`LanguageRegistry::unregister`；产品 `src/extension_host_runtime.rs` 自动启动启用宿主、initialize 握手装配、Closed/崩溃撤回+Failed、依赖失败阻断、stop/restart/shutdown_all 与退出关闭；`action::refresh_application_actions` 重建动作表+`ActionState::bump` 动态刷新命令面板/载体；设置窗口「插件」页升级为实时宿主状态页（汇总/插件卡/最近错误/停止重启按钮/Global 订阅刷新）与动态 SETTINGS_PAGE_EP 页随装配出入；`src/p2_2b_tests.rs` 2 项真实夹具进程集成覆盖自动启动/缺失宿主隔离/动态命令/设置页状态与崩溃撤回/重启/停止/退出生命周期；根包 397 passed、平台 338 passed + 5 ignored、进程集成 3、`keyide-ui` 0 = 738 passed，fmt/clippy/check/test 全绿），下一棒 INF-P2.2c 运行时插件持久化启用/禁用与管理入口、更新管理与 OS 权限沙箱；INF-P2.2c 已完成（`880b46a`：平台 `ExtensionHostService::with_state_path` 持久化 `<config>/extensions-state.json` 的 installed 版本表与升级/降级 `RuntimePluginUpdate` 记录、原子写与损坏/版本不符降级保留 `state_error`、诊断 `updates`/`installed`/`state_error`；`sandbox.rs` `HostSandboxPolicy`/`HostCapability` 从清单权限构建能力白名单，`ExtensionHostClient::set_request_handler` 在客户端读线程裁决反向请求 `host/requestPermission`，未声明的 processSpawn/network/fileSystem 返回 `-32003`；产品 `extension_host_runtime::set_enabled` 持久化 `plugins.disabled` 并同步宿主启停、`start_host` 安装沙箱策略、`restart_host` 拒绝已禁用插件；设置「插件」页已禁用汇总/禁用启用切换按钮/更新行/清单禁用状态；夹具新增 `fixture/checkPermission` 反向权限探针；平台新增 2 项单测与 `src/p2_2c_tests.rs` 3 项真实夹具进程产品集成覆盖持久化禁用启动跳过与切换启停落盘、清单更新记录/状态文件/诊断/设置页更新行、真实宿主 fileSystem 放行与 network/processSpawn 拒绝且宿主保持健康；根包 400 passed、平台 340 passed + 5 ignored、进程集成 3、`keyide-ui` 0 = 743 passed，fmt/clippy/check/test 全绿），INF-P2.2 收官，下一棒 INF-P2.3 安全与运维（凭据加密存储完善、更新器/静默更新开关、遥测开关、崩溃上报接入与远程开发接口边界）；INF-P2.3 已完成（`d7ec8b6`：平台 `EncryptedFileCredentialStore` Windows DPAPI 密文保险库（秘密仅密文 hex、原子写、损坏/篡改报错）与 `SystemCredentialStore` 并存、`TelemetryService` 默认关闭且只记事件名/有界队列/抑制/跨线程安全、`UpdaterService` 频道过滤/本地 `<config>/updates/feed.json`/版本比较/静默暂存状态、`remote` 提供者 EP 与目标/连接委托接口边界（无传输实现）；`CrashReporter` 唯一序号文件名/有界保留/`crash.reported` 遥测；产品 `operations.rs` 与 `security.settings`/`telemetry.settings`/`updater.settings`、bootstrap 同步与更新检查通知（静默不弹）、崩溃 hook 元数据+遥测、Extension Host 生命周期遥测事件与重启代际隔离修复；设置「高级设置」升级为真实安全与运维页（凭据后端/遥测开关统计/更新频道静默检查/崩溃摘要/远程边界摘要）；测试平台 10 项单测 + `src/p2_3_tests.rs` 2 项产品集成覆盖凭据切换真实加密读写、更新静默/非静默通知、崩溃保留与诊断、远程提供者连接、真实宿主事件受遥测开关控制；根包 402 passed、平台 350 passed + 5 ignored、进程集成 3、`keyide-ui` 0 = 755 passed，fmt/clippy/check/test 全绿），INF-P2 收官。

### 1.4.2 语言中立化与模块解耦（2026-12-19 起）

用户批准的三切片方案：切片 A 平台语言中立基线（已完成，提交 `4ce46bd`），切片 B 模块解耦（待施工），切片 C 产品边界（待施工）。记录见 `docs/2026-12-18-platform-infrastructure-plan.md` §5。

- **切片 A 已完成**：平台 `FileType` 改为中性字符串 id；`FileTypeRegistry`/`LanguageRegistry` 默认空表、移除 `builtin()` 与 `descriptor_for_path`；`SyntaxEngine` 改为可注册 `SyntaxLanguage` 契约，平台移除 `tree-sitter*` 依赖与 `language/syntax/{queries,outline}.rs`；`DebugAdapterConfig` 移除 `Default`/`gdb()`。产品新增 `src/language/syntax/`（Tree-sitter Rust/C/C++ grammar/query/折叠/大纲）、`src/language_pack.rs`（经 `FILE_TYPE_EP`/`LANGUAGE_EP` 贡献默认 12 文件类型/8 语言/默认服务器并注册语法；CMake 插件贡献 `cmake` 文件类型）与 `src/workspace_policy.rs`（默认索引/本地历史忽略目录列表）；产品 GDB 默认改由 `src/debug::default_debug_adapter_config()` 提供；LSP `clientInfo` 改由产品 `language::language_client_info()` 注入 `keyide`+产品版本。平台 `ImportResult`/`SyncSnapshot`/`WorkspaceModel` 将 `compile_commands` 泛化为中性 `artifacts` 表（产品约定 key `compile_commands`）；`RemoteKind` 改为提供者定义字符串；新增 `WorkspaceScanPolicy`（默认空表）注入索引/本地历史扫描；`UnifiedDiff::parse` 改为标准统一差异解析（不识别 `diff --git`、路径原样保留，hunk 行数边界）；平台 fake/测试与注释中性化。门禁全绿：根包 412 passed、平台 351 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = 766 passed。
- **下一棒**：切片 B/C 的模块边界并入 2026-12-19 新计划 PLG 系列（见 §1.4.3），先完成契约/执行器/贡献流水线，再收口产品边界；同时启动语言 PSI 平台化路线。

### 1.4.3 插件模型与语言 PSI 平台化（2026-12-19 起）

详细计划见 `docs/2026-12-19-plugin-model-and-language-psi-plan.md`。总体路线：**微内核 + 单一插件契约 + 静态/动态双形态 + 统一贡献流水线**；语言层在现有语法快照与 LSP 之外，新增中性 **PSI（Program Structure Interface）风格语义层**，平台提供机制与数据契约，具体语言解析/语义由静态语言插件提供，LSP 继续做富语义协作/回退。

| 切片 | 主题 | 依赖 |
| --- | --- | --- |
| PLG-0 | 契约层/中性执行器/Application 装配拆分/依赖边界检查（承接原切片 B 地基） | 切片 A 已完成 |
| PLG-1 | 统一 PluginCatalog/PluginContext/PluginScope、ContributionPipeline + sinks、owner/回滚、SyntaxEngine 注册表服务化 | PLG-0 |
| PLG-2 | 运行时插件协议 v2：manifest 静态贡献、延迟激活、结构化权限、宿主状态与真实夹具集成 | PLG-1 |
| PLG-3 | 产品静态插件边界与组合根、minimal 组合裁剪、架构检查收口（承接原切片 C） | PLG-1，可与 PLG-2 并行 |
| PSI-1 | 中性 PSI 树/`PsiService`/版本缓存/解析 Provider；Rust/C/C++ Tree-sitter PSI provider 与 Structure/索引真实消费者 | PLG-0（建议 PLG-1 后） |
| PSI-2 | 符号/作用域/引用解析、Stub 索引（LightStubBuilder + `PsiStamps`/overlay）、定义/引用/重命名本地回退与索引/编辑器真实接线 | PSI-1 |
| PSI-3 | LSP 统一增强路由（能力矩阵、LSP 优先/失败回退 PSI）、结果来源与诊断合并去重 | PSI-2 |
| PSI-4 | FileViewProvider/多语言注入区域映射与聚合消费者 | PSI-2/PSI-3 |
| PSI-5 | PSI 编辑/重构/检查与快速修复框架（按需推进） | PSI-2 |

里程碑 M1 = PLG-0 + PLG-1；M2 = PLG-2 + PLG-3；M3 = PSI-1 + PSI-2（已完成）；M4 = PSI-3/PSI-4/PSI-5 按需推进。每切片仍需真实消费者、契约测试、产品集成测试、全量门禁绿、代码/文档分开提交。

**2026-12-19 进度：PLG-0 已完成（提交 `342f34a`）**：平台新增 `contract`（稳定插件形状 + `TaskRuntime`/`ProcessLauncher`/`FileSystem`/`SettingsAccess`/`EventSink` 窄能力 trait 及实现）、`runtime`（`RuntimeExecutor`/`Runtime`/`RuntimeContext`/`RuntimeTask`）与共享 `version.rs`；`TaskService`/`ProcessService`/`LspServer`/`DapServer`/`ExtensionHostProcess`/`IndexService`/`ExternalSystemService`/`BuildService` 公开签名改收中性 `&Runtime`，平台正式依赖移除 `gpui-kit`（仅 dev-dependency 服务既有 GPUI 单测夹具）；`keyide-ui::runtime` 提供 `GpuiRuntime` 与 `TaskServiceGpuiExt`，产品 `bootstrap_for` 通过 `Application::with_runtime` 注入并由 Build/Index/ProjectImport/ExtensionHost 运行时消费；`application.rs` 拆出 `application/assembly.rs`（`PlatformServices::install` + `ProjectServicesBuilder`），`open_project_inner` 只做身份/生命周期编排；新增 `boundary_tests.rs` 执行公共 API 无 GPUI 类型、平台无产品/生态硬编码、模块单向依赖与 Cargo 依赖方向检查（含注入违规自测）。门禁全绿：根包 412 passed、平台 360 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **775 passed**。

**2026-12-19 进度：PLG-1 已完成（提交 `233672e`）**：平台 `plugin.rs` 拆为 `plugin/{descriptor,catalog,context,scope,mod,tests}.rs`，`PluginCatalog` 统一解析内置/运行时描述符（重复/禁用/API 版本/依赖/optional/版本区间/循环），`ExtensionHostService::resolve_with_application` 与产品 runtime/设置页/诊断使用混合目录；`PluginContext` 去掉裸 `Application`/`Project` 访问并保留 `PluginHost` 别名，`PluginScope` 持有清理回调/资源，`Application`/`Project` 管理本人插件 scope 且重装先释放旧 scope；新增 `contribution.rs` 贡献流水线与六类 sink（Command/Settings/Language/FileType/Syntax/DebugAdapter，`PlatformServices::install` 注册），校验全部通过才应用、失败按回执逆序回滚、按 owner 恢复覆盖项；运行时 HostContributions 与 `AppliedContributions`/withdraw 走流水线，删除 `app.rs` 的 fileType/language 投影旁路与 `extension_host` 直接 apply 写入，`language_pack` 改走流水线（owner `core`）；新增可克隆 `SyntaxRegistry` 服务（owner 栈，`SyntaxSink` 注册，旧 `SyntaxEngine` 仅兼容 facade），`IndexService` 构建请求与产品 `EditorSession` 后台任务持有克隆句柄，`language_pack` 支持撤回/重装清理；新增目录/流水线/scope/混合解析/语言包回滚等契约与产品集成测试。门禁全绿：根包 414 passed、平台 368 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **785 passed**；下一棒 PLG-2（运行时插件协议 v2）或 PLG-3（产品静态插件边界），PSI-1 随后启动。

**2026-12-19 进度：PLG-2 已完成（提交 `355f8df`）**：`extension_host/manifest.rs` 增 `schema_version`/`api_version` 双版本（v1=1 缺省兼容，v2=2）、`contributes` 静态贡献（命令/设置/语言/文件类型/调试适配器）与 `activation` 规则（`onStartup`/`onCommand:<id>`/`onLanguage:<id>`/`onWorkspaceContains:<glob>`），`RuntimePermissionGrant`/`PermissionConstraints` 支持 `process.exec`/`fs`/`network.http`/`command`/`language` 结构化约束并保留字符串权限写法；v2 顶层未知字段/约束严格拒绝，静态贡献去重、权限匹配与约束 ids 校验，v1 精确保持旧协议/隐式启动；`PluginCatalog::resolve_supported` 兼容 v1+v2，服务默认解析混合版本；`ExtensionHostService` 物化 v2 静态贡献为 `Inactive` 快照、握手对账（精确重复去重、冲突拒绝、动态增量经 `ContributionPipeline` 应用）、动态回滚后重新物化静态贡献（保留磁盘设置值）、设置 sink 合并同 owner 静态+动态页；`HostSandboxPolicy` 支持结构化能力裁决，`ProcessConfig`/`ExtensionHostProcess` 使用最小环境白名单+清单 env、显式 cwd/进程组隔离，诊断写入口径进程隔离非强沙箱；产品 `ExtensionHostRuntime` 安装 `ActivationHook`，按 v1/`onStartup`/工作区 glob/静态命令首次调用/`EditorSession::open_file` 语言触发激活，命令排队待握手冲刷、语言/工作区自动触发失败退避、手动重试绕过；`keyide-extension-host-fixture` 增 `--v2`/`--emit-dynamic`/`fixture/info`/`fixture/env`；设置「插件」页补激活方式/静态贡献/结构化权限/未激活与最近激活/错误/重试；新增平台 v2 契约测试与产品 `p2_2d_tests.rs` 真实夹具进程集成。门禁全绿：根包 416 passed、平台 372 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **791 passed**（5 ignored）；下一棒 PLG-3（产品静态插件边界）或 PSI-1（PSI 核心与文档视图）。

**2026-12-19 进度：PLG-3 已完成（提交 `eb2c8ff`）**：平台/`keyide-ui` 中性收口（`ProgramConfigurationFactory` 去 `"python"` 默认、`DapClient` 增可注入 `DebugClientInfo` 与中性默认、`DapServer` 去品牌前缀、平台残留产品化注释清理、生态词表扩展）；平台 `diff::VcsRevisionContentSource` 抽出供产品 Git 插件经契约复用；产品新增 `product_conventions.rs`（`compile_commands` 产物 key、`test.command` 设置 key、默认产品 GDB 适配器配置），`platform` 单元自包含 GDB 与 `platform/command_runner.rs`（命令测试 runner/provider 迁移，删除 `test_runtime/command.rs`），全部静态插件改为直接经 `keyide_platform` 公共契约/EP 贡献、不再引用产品核心内部；`boundary_tests.rs` 扩展扫描产品静态插件单元（禁止跨插件 `crate::plugins::*`/兄弟 `super::*`、GPUI/UI 宿主与绕过契约的产品内部引用）与产品核心/UI 源码（禁止引用具体插件模块，组合根 `product.rs`/`plugins/mod.rs` 除外），并含注入违规自测；`minimal` 真实组合测试扩展断言无 GDB/命令测试 runner/Git VCS/CMake 外部系统贡献且核心语言包/命令/设置/文件树/编辑器/通知仍可用，IDEA 默认资产与布局不回退。门禁全绿：根包 416 passed、平台 374 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **793 passed**（5 ignored）；M2（PLG-2+PLG-3）达成，下一棒 PSI-1（PSI 核心与文档视图）。

**2026-12-19 进度：PSI-1 已完成（提交 `0e54b83`）**：参考 IntelliJ Community PSI（`PsiElement/PsiFile/FileViewProvider/PsiReference/StubTree/StubIndex/PsiModificationTracker/LighterAST/DumbService/MultiHostInjector`）设计轻量不可变 arena PSI 方案并落平台 `language/psi/`（`PsiNodeId`/`PsiByteRange`/`PsiNode`/`PsiSymbol`/`PsiDiagnostic`/`PsiFile`/`PsiElementRef`、`PsiLanguageProvider`/`PsiParseInput`/`PsiParseOutcome`/`PsiProviderRegistry` owner 覆盖栈、Project 级 `PsiService` 版本化缓存/LRU/失效/取消/`parse_uncached`、`PsiSink` 接入统一流水线 `ContributionKind::Psi`，`PlatformServices::install`/`ProjectServicesBuilder`/`Application::psi_registry`/`Project::psi` 接线，架构测试禁止 `language/psi` 依赖 tree_sitter/lsp_types/gpui）；产品新增 `src/language/psi.rs` Tree-sitter provider（Rust/C/C++ 单次解析生成 PSI arena + 符号 side table + 语法诊断 + `SyntaxSnapshot` 兼容桥，经语言包 owner `core` 贡献并可撤回/重装）；`EditorSession` 后台语法解析优先 PSI 并以旧 `SyntaxRegistry` 回退，`IndexService::with_psi` 符号索引优先消费 PSI symbols（`parse_uncached` 不污染文档缓存），Structure 面板通过兼容快照保持不回退。调研确定开源复用策略：优先移植 Helix/nvim-treesitter 查询（保留 MPL-2.0/Apache-2.0 归属）、借鉴 rust-analyzer/rowan 思路、不依赖已归档 stack-graphs、IntelliJ 只借设计不搬代码。门禁全绿：根包 420 passed、平台 379 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **802 passed**（5 ignored）；下一棒 PSI-2（Stub 索引、符号/作用域/引用解析与本地回退）与 PSI-3（LSP 增强路由/诊断合并）。

**2026-12-19 进度：PSI-2 已完成（提交 `74b59e1`）**：按 IntelliJ PSI `PsiReference`/`PsiPolyVariantReference`/`ResolveResult`/`PsiScopeProcessor`/`StubTree`/`StubIndex` 修订方案落地平台语义层：`types.rs` 增 `PsiScope`/`PsiLocalDefinition`/`PsiLocalReference`/`PsiTarget`/`PsiResolveResult`/`PsiReferenceMatch`/`PsiTextEdit`/`PsiRenamePlan` 与 `PsiFile` 作用域 side table；`provider.rs` 增窄能力 trait `PsiSymbolProvider`/`PsiResolveProvider`/`PsiReferenceProvider`/`PsiRenameProvider`/`PsiStubProvider`；新增 `stub.rs`（`PsiStub`/`PsiStubTree`/`PsiStubRef`/`PsiStubIndex` 按名字/语言路由并可替换/删除/清空/generation、`PsiStamps` 文件/provider/index 戳）；`PsiService` 增 stub index/stamps/known_files/overlay、`with_file_reader`/`source_text`/`build_stub_tree`/`refresh_stubs_from_text`/`lookup_stubs`/`search_stubs`/`remove_file` 与 `definition_at`/`references_at`/`prepare_rename_at`/`rename_at`（局部作用域遮蔽 + Stub/符号回退 + soft/poly variant + 多文件引用扫描 + 字节重命名计划，provider revision 变化/撤回自动剔除陈旧条目）；产品 `src/language/psi.rs` 移植 nvim-treesitter Rust/C/C++ `locals.scm`（`src/language/psi/queries/*.locals.scm`，Apache-2.0 SPDX 声明并登记 `THIRD_PARTY_NOTICES.md`），实现轻量 `PsiStubProvider::stub_tree`（直接 tree-sitter + tags 查询，不建 PSI arena）与 Rust/C/C++ 新名校验；`IndexService` 符号索引改消费 `refresh_stubs_from_text` 并同步清理 PSI 文件状态；`language/providers.rs` 新增 `PsiDefinitionProvider`/`FallbackDefinitionProvider`（LSP 优先、失败/空结果回退 PSI；无 LSP 时 `EditorSession` 安装 PSI 定义 provider）；`EditorSession` 文档高亮/`Shift+F6` 重命名在无 LSP/不支持时回退 PSI 引用与重命名并复用跨文件 `apply_workspace_edit`；Structure/语言包撤回重装行为不回退。测试：平台 4 条 PSI-2 契约测试（Stub 索引、LightStubBuilder 不触发 parse、局部作用域遮蔽/引用/重命名/取消/软失败、跨文件 Stub/poly variant/局部遮蔽跳过/overlay/移除）并在缓存测试补 stub revision 失效；产品 2 条 provider locals/stub 测试、1 条 `language_pack` 集成（IndexService 填充 Stub + Rust/C 无 LSP 跨文件定义/局部/引用/重命名）、1 条 providers 路由回退测试、2 条 `EditorSession` 集成（无 LSP 跨文件 PSI 重命名/定义 provider 安装、PSI 用法高亮）。门禁全绿：根包 426 passed、平台 383 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **812 passed**（5 ignored）；M3（PSI-1+PSI-2）达成，下一棒 PSI-3（LSP 统一增强路由与诊断合并）与 PSI-4（文件视图/多语言注入）。

**2026-12-19 进度：PSI-3 已完成（提交 `f8535e7`）**：产品新增 `src/language/router.rs` 统一 `LanguageFeatureRouter`：`FeatureSource::{Lsp,Psi,Builtin}`、`LanguageFeature` 能力矩阵（补全/hover/签名/格式化/code action/语义诊断 LSP-only；大纲/折叠/高亮/语法诊断 PSI/内置；定义/引用/重命名/文档高亮 LSP 优先失败回退 PSI；工作区符号 PSI stub 优先合并 LSP 覆盖层）、`RouteMeta`/`FeatureStamp { document_version, provider_revision, index_generation }`、`run_lsp_request` 超时竞速（`futures` 直接依赖并登记 `THIRD_PARTY_NOTICES.md`）与 `definition`/`references`/`document_highlights`/`prepare_rename`/`rename` 异步路由；诊断合并 `psi_file_diagnostics`（来源 `keyide.psi` 保留 code）与 `merge_diagnostics`（同范围或归一化消息去重、LSP 优先且源字段透传）。真实消费者：`providers.rs` 定义跳转改为 `RoutedDefinitionProvider`，`EditorSession` 文档高亮/重命名全部走 router（`RenamePromptView.source` 暴露来源、版本戳随文档版本），后台语法解析把 PSI 语法诊断即时写入标签并维护 `lsp_diagnostics`/`psi_diagnostics`/`merged_diagnostics` 三表，`apply_diagnostics` 合并刷新编辑器 `DiagnosticSet`（LSP 清空后 PSI 诊断仍在），`all_diagnostics`/`jump_to_text_range` 服务 Problems 面板；`LanguageRuntime` 服务器停止/失败清空 LSP 诊断并保留 PSI，事件仍走合并入口；新增真实 `src/dock/problems.rs` 面板（显示来源/消息、点击跳转）并接入 `panels::factory_for("problems")`，平台工具窗提示更新。测试：router 4 条（矩阵、定义优先/空/超时、引用/预备/重命名/高亮回退、诊断合并去重来源）、Problems 面板集成、EditorSession PSI+LSP 诊断合并/清空集成、LanguageRuntime 诊断事件合并/停服保留 PSI 集成，既有 providers/高亮/重命名/运行时回归保持。门禁全绿：根包 433 passed、平台 383 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **819 passed**（5 ignored）；PSI-3 达成（真实外部 rust-analyzer/clangd 进程验证按环境可用性执行），下一棒 PSI-4（文件视图与多语言注入）。

**2026-12-19 进度：PSI-4 已完成（提交 `a30ae38`）**：平台新增 `language/psi/view.rs`：`PsiInjectionRegion`、`PsiInjectedFile`（host_range/container_range/host_start_line/独立 `PsiFile`+`SyntaxSnapshot`+provider_revision、局部↔宿主偏移与范围映射/容器与内容命中）、`PsiFileView`（注入集合、`aggregate_syntax` 映射注入高亮/折叠/大纲并以 `[language]` detail 标记来源、`injected_diagnostics_in_host`）与 `PsiFileViewProvider::build_view`（范围/字符边界/非重叠/空内容校验、`MAX_PSI_INJECTIONS=64`、深度 1 注入解析、取消传播、`view_is_current`）；`PsiInjectionProvider` 纳入 `PsiLanguageProvider` 窄能力；`register_owned_batch`+`PsiSink` 批次跨贡献语言去重支持同 owner 多 provider；`PsiDocument` 增 `view: Arc<PsiFileView>`，`PsiService` 构建视图并把聚合快照写回 `syntax`、缓存校验宿主+注入 provider revision、`file_view` 入口；`PsiStub.source_language` 与 `from_file_view` 合并注入声明 stub（宿主字节范围、`[language]` detail），`build_stub_tree`/`refresh_stubs_from_text` 消费视图 stub。产品新增 `src/language/markdown_psi.rs`（CommonMark 围栏/别名/未闭合围栏扫描、Markdown 标题大纲与围栏折叠、`markdown.fenced_code` 注入、语言包 `core` 批次与 Tree-sitter provider 并行注册；Markdown 描述符补 `syntax="markdown"`）；`router::psi_view_diagnostics` 映射注入诊断至宿主并并入 `keyide.psi`，`EditorSession` 后台解析消费；`Structure` 显示注入 detail `[rust]` 并点击映射回宿主代码块位置；`IndexService` 符号搜索命中 Markdown 内注入 Rust 符号并带 `[rust]` 详情。注入片段为只读展示/导航/映射，写回留待显式编辑 API。测试：平台 2 条视图契约（偏移/命中/聚合高亮折叠大纲/诊断/stub、注入 provider revision/撤回/宿主 revision/remove_file 缓存失效与清理）；产品 Markdown 扫描单测、`language_pack` Markdown 集成与 Structure 面板注入大纲点击测试。门禁全绿：根包 436 passed、平台 385 passed + 5 ignored、真实进程集成 3、`keyide-ui` 0 = **824 passed**（5 ignored）；PSI-4 达成，下一棒 PSI-5（PSI 编辑、重构与检查框架，按需推进）。

### 1.4.4 UI 框架 IntelliJ 对标（2026-12-19 起）

详细计划见 `docs/2026-12-19-ui-framework-intellij-plan.md`（1:1 照搬 IntelliJ Platform UI 框架架构/接口/职责/生命周期/扩展点/数据流；**gpui-kit 优先，gpui 仅 `keyide-ui::gpui_ext/` 受限兜底并登记例外**）。目标分层：`keyide-platform::ui`（无 gpui-kit/gpui 类型）→ `keyide-ui`（gpui-kit 实现）→ `keyide-product-idea`（产品包）；根 `src/` 最终只留启动/组合根；`minimal` 作为第二产品验证复用。

**地基补齐计划**见 `docs/2026-12-20-ui-foundation-plan.md`：先补 Host Services（`keyide_ui::host` + platform DTO）、工具窗注册表/面板工厂反转、产品品牌/外观/工具栏内容外置，再依次迁移 ActionHost/动作框架、SettingsHost/设置窗口、Dock/ToolWindow/Chrome/Workspace、EditorSession/编辑器面板、领域运行时、语言基础设施，最后完成剩余产品占位与根包最终收口（F-0..F-10，每片独立门禁/回滚）。

| 切片 | 主题 | 依赖 | 里程碑 |
| --- | --- | --- | --- |
| UIF-0 | 基线与照搬清单（边界测试、parity checklist、视觉/几何基线、命名/API 规则、模块骨架文档） | — | M1 |
| UIF-1 | Core UI API + DataContext + Action/Presentation/多载体 | UIF-0 | M1 |
| UIF-2 | 设计系统 + 组件/UI DSL + Dialog/Popup 基础 | UIF-0/1 | M1 |
| UIF-3 | Workbench + ToolWindow 框架 | UIF-1/2 | M2 |
| UIF-4 | Editor 区框架 | UIF-3 | M2 |
| UIF-5 | Settings 框架全 EP 化 | UIF-2/3 | M2 |
| UIF-6 | Notification / StatusBar / Welcome + 通用面板 | UIF-3/5 | M3 |
| UIF-7 | IDEA 产品包 + 根包收口 + minimal | UIF-3..6 | M3 |
| UIF-8 | AI/插件 UI 扩展与生态（后续） | UIF-7 | 后续 |

里程碑 M1 = UIF-0..UIF-2；M2 = UIF-3..UIF-5；M3 = UIF-6..UIF-7。每切片要求真实消费者、契约/产品集成测试、注入违规边界测试、IDEA 默认外观/资产不回退、全量门禁绿、代码/文档分开提交，并同步 `CONVENTIONS.md`、计划 §10.1 施工记录、`docs/2026-12-19-ui-framework-parity-checklist.md` 与（如有新增）计划 §10.2 gpui 例外登记表。

**2026-12-19 进度：UIF-0 已完成**：基线 `0e9faf6`，未改生产行为/主题/资产/布局；新增 `crates/keyide-ui/src/boundary_tests.rs` 6 项边界测试（产品/生态/根包引用扫描、gpui-kit 优先/`gpui` 仅已登记 `gpui_ext/` 白名单、资产/`std::fs` 禁止、Cargo 依赖方向、注入违规自测、根包生产源码无直接 `gpui`），`REGISTERED_GPUI_EXT_FILES` 当前为空；新增 `crates/keyide-platform/src/ui/mod.rs` 文档骨架（`lib.rs` 导出 `pub mod ui;`）、`keyide-ui/src/lib.rs` 模块骨架文档、`keyide-ui/src/gpui_ext/mod.rs` 隔离层骨架；落盘 `docs/2026-12-19-ui-framework-parity-checklist.md`（命名/API/impl 规则、UI 现状→目标归属表、全部 parity 行与状态）与 `docs/2026-12-19-ui-framework-uif0-baseline.md`（测试/视觉/几何基线、`.scratch` 截图证据与冻结规则）。门禁全绿：根包 436 passed、平台 385 passed + 5 ignored、真实进程集成 3、`keyide-ui` 6 = **830 passed**（5 ignored）；下一棒 UIF-1（Core UI API + DataContext + Action/Presentation/载体）。

**2026-12-19 进度：UIF-1 已完成（提交 `5ed9564`）**：平台新增 `ui::data`（`DataKey`/`DataSink`/`DataSnapshot`/`DataProvider`/`DataContext`/`UiDataProvider`/`UiDataRule`/`keyide.uiDataRule` EP、常用 typed keys、显式空值/懒值/规则只补缺失）与 `ui::action`（`AnAction`/`ActionGroup`/`Presentation`/`AnActionEvent`/`ActionUpdateThread`/`ActionManager`/`ActionToolbar`/`ActionPopupMenu`/`ActionPlaces`/`ActionPromoter`/`AnActionWrapper`/`ShortcutSet`/`ActionContribution`/`ActionGroupContribution`/`AddToGroup`、`keyide.action`/`keyide.actionGroup`/`keyide.actionPromoter` EP 与 `ContributionPipeline` Action sink）；`keyide-ui` 新增 `data`/`context`/`actions`：`SimpleDataContext`/`CustomizedDataContext`/`DataManager`/`UiContext`、`ActionManagerImpl`（呈现/组树/内联/空槽/分隔线/未挂组动作/add-to-group 锚点/readiness 门禁）、`ActionToolbarImpl`/`ActionPopupMenuImpl`/`ActionPromoterImpl`、`ActionUpdateSession` + `SendDataContext`（后台更新/代际丢弃/取消）、`LegacyCommandAction`/`DeclarativeAction`、`carriers::{menu_bar,popup}` 投影；产品根 `ActionRegistry` 持 `ActionManagerImpl`，`present` 经 `UiContext` 计算，IDEA 目录新增 `action_contributions()`/`group_contributions()` DTO 注册到 `ACTION_EP`/`ACTION_GROUP_EP`，根菜单/弹出项投影改走 `keyide-ui::actions::carriers`，`Workspace` 30+ 动作处理器拆到 `src/workspace_action_handlers.rs`（`workspace.rs` 缩 600+ 行），旧 `COMMAND_EP` 兼容。门禁全绿：根包 437 passed、平台 397 passed + 5 ignored、真实进程集成 3、`keyide-ui` 22 = **859 passed**（5 ignored）；下一棒 UIF-2（设计系统 + 组件/UI DSL + Dialog/Popup 基础）。

**2026-12-19 进度：UIF-2 已完成（提交 `1bc3482`）**：平台新增 `ui::theme`（`ThemeTokenMetadata`/`TokenKind`/`TokenScope`/`IconDescriptor`/`IconSource`、`keyide.themeTokenMetadata`/`keyide.iconDescriptor` EP）与 `ui::dialog`（`ValidationInfo`/`Modality`），`ThemePackage`/`IconThemePackage` 扩 parent/version/metadata/descriptors；`keyide-ui` 新增 `design`（`UITheme`/`LafManager` 父子继承/监听/失败、`UIThemeProviderListManager`、`ThemeMetadataRegistry`、`UiColor`/`NamedColor`/`ColorUtil`/`UiUtil`、`UiMetrics`/`UiScale`/`UiValue`/`UiInsets`/`UiBorders`/`CurrentTheme`、`IconRegistry`/`IconLoader`/`IconPathPatcher`/`SvgColorPatcher`/`AllIcons`、`EditorColorsScheme`/`EditorColorsManager`）、`components`（`UiComponentStyle` + 21 个 `Ui*` 薄封装 + `FormBuilder`/`UiDsl`/`ComponentValidator`/`DialogValidation`）、`dialogs`（`DialogWrapper`/`DialogWrapperPeer`/`DialogPanel`/`Messages`/`AlertSpec`）、`popups`（`JBPopupFactory`/`ListPopup`/`PopupChooserBuilder`/`Balloon`）；产品 `theme::ui_theme`/`ui_theme_metadata`/`ui_component_style`/`ui_icon_registry` 适配 IDEA 主题与图标表并注册元数据 EP，插件设置页迁到 `FormBuilder`/组件，`DialogRuntime` 迁到 `Messages::present_alert`。门禁全绿：根包 440 passed、平台 399 passed + 5 ignored、真实进程集成 3、`keyide-ui` 42 = **884 passed**（5 ignored）；下一棒 UIF-3（Workbench + ToolWindow 框架）。

**2026-12-19 进度：UIF-3 已完成（提交 `22f827e`）**：平台新增 `ui::toolwindow`（`ToolWindowEP`/`LayoutProfileDescriptor`/`LayoutApplyMode`/`ContentState`/`ToolWindowState`/`DesktopLayout`/`ToolWindowManager` 契约、`keyide.toolWindow.framework`/`keyide.toolWindowLayoutProfileProvider` EP，旧 `keyide.toolWindow`/`ToolWindowDescriptor` 兼容）；`keyide-ui` 新增 `tool_windows`（`ToolWindowManagerImpl` 懒创建/多内容 tabs/owner 清理/事件/快照/apply、`ToolWindowFactory`/`ToolWindowContent`、`ToolWindowLayoutProfileService` SeedOnly/ForceOnce/migration、`ProjectFrameToolWindowLayout`+`LayoutStorage`、Stripe/Pane/Header/DnD 语义模型）与 `workbench`（`WorkbenchConfig`、`WindowManager`/`WindowManagerImpl`、`IdeFrame`/`IdeFrameEx`、`ProjectFrameHelper`、`IdeRootPane`、`IdeGlassPane` 模态栈、`Workbench` 多 frame）；产品 `ProductProfile::workbench_config()`（IDEA/minimal）、`PanelFactoryTable` 注册式工厂表、`finish_install` 校验 WorkbenchConfig 并注册产品默认布局 profile DTO。门禁全绿：根包 441 passed、平台 401 passed + 5 ignored、真实进程集成 3、`keyide-ui` 51 = **896 passed**（5 ignored）；下一棒 UIF-4（Editor 区框架）。

**2026-12-19 进度：UIF-4 已完成（提交 `3d0314a`）**：平台新增 `ui::editor`（`FileEditorProviderDescriptor`/`EditorNotificationProviderDescriptor`/`EditorKind`/`EditorTabState`/`EditorWindowState`/`FileEditorState`/`EditorAreaState`/`OpenFileDescriptor`/配色元数据、`keyide.fileEditorProvider`/`keyide.editorNotificationProvider` EP）；`keyide-ui` 新增 `editor`（`FileEditorManagerImpl` provider 选择/懒创建/多标签/分屏/状态恢复/导航历史/取消与代际/事件/通知、`FileEditor`/`TextEditor`/`FileEditorProvider`/`EditorNotificationProvider`、`SimpleTextEditor`、`EditorTabbedContainer`/`EditorTabs`/`EditorWindow`/`EditorsSplitters`、`Editor`/`EditorEx`/`EditorFactory` 与 Caret/Selection/Folding/Markup/Inlay/SoftWrap/Scrolling/Indents/事件/动作/高亮器模型）；产品 `EditorSession` 增 `editor_area_state()`/`tabbed_container()` 投影，`dock/editor.rs` 标签模型由通用 `EditorTabbedContainer` 驱动，`app` 声明编辑区 EP 并注册 text/diff provider descriptor。门禁全绿：根包 442 passed、平台 403 passed + 5 ignored、真实进程集成 3、`keyide-ui` 61 = **909 passed**（5 ignored）；下一棒 UIF-5（Settings 框架全 EP 化）。

**2026-12-19 进度：UIF-5 已完成（提交 `50a32ed`）**：平台新增 `ui::settings`（`ConfigurableEP` 全属性/`ConfigurablePageKind`/`ConfigurableGroupDescriptor`/`SearchableOptionContribution`/`SettingsEditorDescriptor`、`keyide.applicationConfigurable`/`keyide.projectConfigurable`/`keyide.settingsGroup`/`keyide.search.optionContributor`/`keyide.settingsEditor` EP，旧 `SETTINGS_PAGE_EP` 兼容）；`keyide-ui` 新增 `settings`（`SettingsCatalog` 目录树/搜索/EP 与旧页合并、`Configurable` trait + `SchemaConfigurable` + `ConfigurableWrapper`、`OptionsEditorContext`/`OptionsEditorColleague`、`SettingsSession` apply_all/取消/重置、`SettingsDialog`/`SettingsNonModalDialog`/Factory/`ShowSettingsUtil`、`SettingsEditor` + 注册表）；产品 `settings::generic_catalog` 投影 IDEA 目录树与插件/EP 页并在 `SettingsView::new` 消费，`app` 声明设置框架 EP。门禁全绿：根包 443 passed、平台 404 passed + 5 ignored、真实进程集成 3、`keyide-ui` 65 = **915 passed**（5 ignored）；下一棒 UIF-6（Notification / StatusBar / Welcome + 通用面板）。

**2026-12-19 进度：UIF-6 已完成（提交 `592a101`）**：平台新增 `ui::status_bar`（`StatusBarWidgetFactoryDescriptor` + `keyide.statusBarWidgetFactory` EP）、`ui::notifications`（`NotificationGroupDescriptor`/`NotificationGroupManager` + `keyide.notificationGroup` EP + `NotificationService` 描述符/显示类型扩展）、`ui::welcome`（`WelcomeScreenProviderDescriptor`/动作/onboarding + `keyide.welcomeScreen` EP）；`keyide-ui` 新增 `notifications`（`NotificationGroupRegistry`/`NotificationCenter`/`BalloonNotification`）、`status_bar`（`StatusBar`/`StatusBarWidgetsManager`/工厂与实例/可用性/用户显隐与持久化/旧 widget 适配）、`welcome`（`WelcomeScreen`/`WelcomeScreenProvider`/`WelcomeScreenManager`/onboarding）、`panels`（`GeneralPanelDescriptor`/`GeneralPanelRegistry`/`GeneralPanelModel`）；产品声明新 EP 并注册 `ProductProfile::notification_groups()`/`welcome_provider()`，`push_request` 按显示类型弹气泡、通知面板消费 `NotificationCenter`、状态栏消费通用宿主模型、面板工厂表由通用面板描述符派生。门禁全绿：根包 445 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-ui` 76 = **931 passed**（5 ignored）；下一棒 UIF-7（IDEA 产品包 + 根包收口 + minimal）。

**2026-12-19 进度：UIF-7 阶段 1 已落地（提交 `5d3a033` 品牌统一、`4fbb3b8` 资产迁出、`caa9b26` 产品包骨架）**：全仓旧参考产品字样统一为 IDEA/idea（id `idea`/显示名 `IDEA`/主题 `IDEA Islands Dark/Light`/资产 `crates/keyide-product-idea/assets`）；新建 `crates/keyide-product-idea` 与 `crates/keyide-product-minimal`（正式依赖仅 `keyide-ui`+`keyide-platform`，不直接依赖 gpui-kit/gpui；`keyide-ui::kit` 统一暴露 gpui-kit 公开 API）；产品品牌/logo/内置主题 JSON/默认 `WorkbenchConfig`/欢迎屏 provider/通知分组数据迁入产品包，根 `src/product.rs` 委托产品包、`src/theme/loader.rs` 消费产品包主题常量；边界测试新增产品包依赖/无直接 gpui-kit 检查（7 项）。门禁全绿：根包 445 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-product-idea` 3、`keyide-product-minimal` 1、`keyide-ui` 77 = **936 passed**（5 ignored）。待续：产品专属面板/设置目录/动作目录/主题适配代码迁产品包、通用视图/面板实现迁 keyide-ui、根 `src/` 收口为启动/组合根与 minimal 独立验证。

**2026-12-19 进度：UIF-7 阶段 2 已落地（提交 `f3f3715`）**：Git/CMake/Terminal/GitHub 拆为独立插件 crate（`keyide-plugin-{git,cmake,terminal,vcs-github}`，仅依赖 `keyide-platform`，后续迁 UI 时加 `keyide-ui`，不直接依赖 gpui-kit/gpui）；根 `src/plugins/{git,cmake,terminal,vcs_github}.rs` 保留薄 re-export；CMake 同步 gpui 集成测试留在根包 `src/plugins/cmake_sync_tests.rs`；边界测试扩展覆盖 4 个插件 crate。分类决策：设置目录/专属页/schema、菜单动作、快捷键、设置入口、默认布局、通用设置、通用面板（含 build/search）归通用内容；自定义主题（JSON/解析/渐变/图标资产）与语言包（i18n 内置文案 + language_pack）归产品专属；语言基础设施与非 UI 领域运行时归通用/产品核心。门禁全绿：根包 438 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 3、`keyide-product-minimal` 1、`keyide-ui` 77 = **936 passed**（5 ignored）；下一阶段：插件 UI 面板/通用设置菜单动作布局/主题语言包物理迁移与根 `src/` 收口。

**2026-12-19 进度：UIF-7 阶段 3a 已落地（提交 `9a68c77`）**：`keyide-ui::panels` 新增 `PanelKind::Build` 与 `build` 通用面板描述符（通用面板 9 项，含 Build/Search）；`MinimalPlugin` 迁入 `keyide-product-minimal`；内置 i18n 语言包迁入 `keyide-product-idea::i18n_bundles()`；122 个图标资产迁入 `keyide-product-idea/assets/icons/`（插件专属图标落各插件 crate assets，根 `icon_table`/`tree`/`platform` 与工具脚本路径同步更新）。门禁全绿：根包 438 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 3、`keyide-product-minimal` 2、`keyide-ui` 77 = **937 passed**（5 ignored）；下一阶段：插件 UI 面板、通用设置/菜单/动作/布局、主题适配/语言包与根 `src/` 收口。

**2026-12-19 进度：UIF-7 阶段 3b 已落地（提交 `48bf6ed`、`fbdfab2`）**：`PlatformPlugin`/命令测试 runner 迁入独立 `keyide-plugin-platform`（本地图标资产，根 `src/plugins/platform.rs` 薄 re-export）；产品插件清单 ID 数据化（`keyide-product-idea::PLUGIN_IDS`/`keyide-product-minimal::PLUGIN_IDS`）；`src/theme/gradient.rs` 渐变主题算法迁入 `keyide-product-idea::gradient`（使用 `keyide_ui::kit`，4 项像素测试随迁）。门禁全绿：根包 434 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 7、`keyide-product-minimal` 2、`keyide-ui` 77 = **937 passed**（5 ignored）；下一阶段：插件 UI 面板、通用设置/菜单/动作/布局、主题解析/语言包与根 `src/` 收口。

**2026-12-19 进度：UIF-7 阶段 3c 已落地（提交 `a99fc2a`）**：新增 `keyide-product-idea::language_pack`（默认文件类型与语言/语法/LSP 描述数据），根 `src/language_pack.rs` 委托产品包数据并保留贡献装配/回滚逻辑。门禁全绿：根包 434 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 8、`keyide-product-minimal` 2、`keyide-ui` 77 = **938 passed**（5 ignored）；下一阶段：插件 UI 面板、通用设置/菜单/动作/布局、主题解析与根 `src/` 收口。

**2026-12-19 进度：UIF-7 阶段 3d 已落地（提交 `955db3a`）**：图标主题实现与图标表迁入 `keyide-product-idea::{icons,icon_table}`（使用 `keyide_ui::kit` 类型，不直接依赖 gpui-kit；图标路径相对产品包 assets）；根 `src/theme/icons.rs` 薄 re-export + 2 项图标主题测试适配；`ui_icon_registry` 消费产品包 `ICON_TABLE`；`tools/extract-light-icons.py` 路径同步。门禁全绿：根包 434 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 8、`keyide-product-minimal` 2、`keyide-ui` 77 = **938 passed**（5 ignored）；下一阶段：插件 UI 面板、通用设置/菜单/动作/布局、主题解析/loader 与根 `src/` 收口。

**2026-12-19 进度：UIF-7 阶段 3e 已落地（提交 `f4d6fa9`）**：主题 schema/令牌解析/loader 迁入 `keyide-product-idea::theme`（32 项测试随迁）；通过 `keyide_platform::{serde, serde_json}` 重导出与 `serde(crate=...)` 保持产品包只依赖 `keyide-ui` + `keyide-platform`；根 `src/theme/mod.rs` 保留当前主题状态/外观适配并引用产品包 `loader`/`resolve`。门禁全绿：根包 402 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 40、`keyide-product-minimal` 2、`keyide-ui` 77 = **938 passed**（5 ignored）；下一阶段：插件 UI 面板、通用设置/菜单/动作/布局与根 `src/` 收口。

**2026-12-19 进度：UIF-7 阶段 3f 已落地（提交 `48676cf`）**：主题当前态/切换/令牌访问器/`ui_theme`/`ui_theme_metadata`/`ui_component_style`/`ui_icon_registry` 外观适配全部迁入 `keyide-product-idea::theme`（19 项测试随迁，3 项依赖根包 `app::init` 的 `ui_adapter_tests` 留根包薄出口）。门禁全绿：根包 383 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 59、`keyide-product-minimal` 2、`keyide-ui` 77 = **938 passed**（5 ignored）；下一阶段：插件 UI 面板、通用设置/菜单/动作/布局与根 `src/` 收口。

**2026-12-19 进度：UIF-7 阶段 3g 已落地（提交 `3f813aa`）**：VCS 运行时 `VcsRuntime`（状态/差异/暂存/提交/回滚/推送）迁入 `keyide-plugin-git::vcs`（使用 `keyide_ui::kit` 与 `TaskServiceGpuiExt`，不直接依赖 gpui-kit）；根 `src/vcs.rs` 保留薄 re-export 与根包集成测试。门禁全绿：根包 383 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 59、`keyide-product-minimal` 2、`keyide-ui` 77 = **938 passed**（5 ignored）；下一阶段：Commit/Diff/Targets 面板与通用设置/动作/布局收口。

**2026-12-19 进度：UIF-7 阶段 3h–3x 已落地**：3h 通用面板框架/令牌/主题·字体·图标快照/面板服务与数据信号（`729b7a3`、`6993c7f`）；3i 终端运行时与终端面板迁入 `keyide-ui`（`5962809`）；3j/3k Diff/Commit 面板迁入 `keyide-plugin-git`，补面板宿主回调与文件图标 provider（`679a05f`、`472067e`）；3l Targets 面板迁入 `keyide-plugin-cmake`（`9eb9602`）；3m 拉取请求占位面板迁入 `keyide-plugin-vcs-github`，补插件面板工厂注册（`5442e88`）；3n 设置入口菜单组件迁入 `keyide-ui`（`9decbe4`）；3o 默认停靠布局占比/尺寸计算迁入 `keyide-ui::tool_windows::layout`（`586afa8`）；3p 构建/运行控制台面板迁入 `keyide-ui::panels::console`，补按面板名服务注册（`c9d3f3f`）；3q 通知中心面板迁入 `keyide-ui`（`8a4bced`）；3r 问题/结构面板迁入 `keyide-ui`（`4f6a28e`）；3s 调试面板迁入 `keyide-ui`（`8ed1ab1`）；3t 设置分类目录数据迁入 `keyide-product-idea::settings_catalog`（`0c881d9`）；3u 通用占位面板迁入 `keyide-ui`（`174a164`）；3v 设置 schema 实现迁入 `keyide-ui::settings::schema`（`5ae1bf0`）；3w 产品约定数据迁入 `keyide-product-idea`（`943e4b4`）；3x 新增根包收敛白名单与 minimal 独立性边界门禁（`17c84f9`）。门禁全绿：根包 378 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 59、`keyide-product-minimal` 2、`keyide-ui` 84 = **940 passed**（5 ignored，0 failed）；待续：动作/快捷键内核、设置窗口与专属页、外观切换、剩余通用面板（editor/tree）与停靠/壳层宿主迁入通用层，继续按根包白名单收敛。

**2026-12-20 进度：UIF-7 阶段 3y–3aa 已落地**：3y 外观切换运行时迁入 `keyide_ui::design::appearance`（`a3ba784`，根包保留产品提供者注入与薄适配）；3z 动作状态版本源迁入 `keyide_ui::actions::state`（`cdf990b`）；3aa 项目树面板迁入 `keyide_ui::panels::tree`，根包新增 `src/tree_panel_service.rs` 投影行/图标/回调并注册面板服务（`6683e13`）。门禁全绿：根包 378 passed、平台 407 passed + 5 ignored、真实进程集成 3、`keyide-plugin-cmake` 7、`keyide-product-idea` 59、`keyide-product-minimal` 2、`keyide-ui` 84 = **940 passed**（5 ignored，0 failed）；剩余动作内核/设置窗口/编辑器/壳层宿主等继续按根包白名单迁移。

**2026-12-20 进度：UIF-7 阶段 3ab 已落地（提交 `11471aa`）**：Local History 窗口 UI 迁入 `keyide_product_idea::local_history`（`LocalHistoryHost` 注入工程/VCS 刷新/DialogService/对话框响应回调，使用 `keyide_ui::kit` 与当前主题/图标快照）；根 `src/local_history.rs` 保留 `open` 组合根适配与原有集成测试。门禁全绿：**940 passed**（5 ignored，0 failed）；待续：动作内核/设置窗口/停靠壳层/语言运行时等继续按根包白名单迁移。

**F-0/F-1 已开工（2026-12-20）**：新增 `docs/2026-12-20-ui-foundation-audit.md`（根包模块/耦合矩阵/生态词/Host 调用点/边界基线审计）；新增 `keyide-platform::ui::host`（`HostWindowId`/`ActiveFileInfo` DTO）与 `keyide_ui::host`（`UiHost`/`WindowHost` traits、`HostServices` Global、`ProductBrand` Global、默认/多窗口隔离测试）；根包新增 `src/host.rs` 过渡实现并接入 `app::bootstrap`/`product::install`，标题栏品牌读取改走 `current_product_brand`；测试 **根包 379 + 平台 409 + 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 59 + keyide-product-minimal 2 + keyide-ui 87 = 946 passed**（5 ignored）。开源复用策略已写入地基计划 §0.2：IntelliJ Community/gpui-kit 等 Apache-2.0 代码可直接适配复用并登记 `THIRD_PARTY_NOTICES.md`。

**F-2 已完成（2026-12-20）**：工具窗注册表 `Registry`/`ToolWindowContribution`/`PanelFactoryResolver` 与通用面板工厂表迁入 `keyide-ui::tool_windows::registry` + `keyide-ui::panels::factories`；工厂解析优先级固定为插件工厂 → 产品解析器 → 通用默认工厂 → 占位工厂；commit/diff/targets/pull-requests 工厂由 Git/CMake/GitHub 插件 crate 提供并按活动产品插件表注册；根 `src/plugin/mod.rs` 变薄、`src/dock/panels.rs` 只保留编辑区过渡工厂与注册桥接；测试 **根包 374 + 平台 409（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 59 + keyide-product-minimal 2 + keyide-ui 97 = 951 passed**（5 ignored）。

**F-3 已完成（2026-12-20）**：`keyide-ui::design` 新增 `TitleBarContent`/`StatusBarContent` 内容快照与 `TitleBarGradientProvider`（含纯色 PNG 降级）及 `current_title_bar/current_chrome/...` 令牌访问器；IDEA/minimal 产品包各自提供标题栏图标 key/文案/默认工程占位/状态栏产品项与渐变提供者；根 `chrome/title_bar.rs`/`widgets.rs`/`chrome/status_bar.rs` 与 `workspace.rs`/`expanded_menu.rs` 改走通用快照/提供者，产品图标 key（`rust@20x20`）与 `Cargo Check` 等文案离开根通用代码；测试 **根包 375 + 平台 409（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 62 + keyide-product-minimal 3 + keyide-ui 100 = 959 passed**（5 ignored）。

**F-4 已完成（2026-12-20）**：新增 `keyide_ui::host::ActionHost`（根 `RootActionHost` 过渡实现，多窗口上下文/动作副作用/搜索宿主）；动作内核/载体/键位/命令面板/展开菜单/动作产出树迁入 `keyide_ui::actions::{kernel,builtin,rules,tree,search,views,keymap,carrier,palette,expanded_menu}`，`ActionCatalogProvider` 由产品包注入；IDEA 动作目录迁 `keyide_product_idea::action_catalog`，minimal 拥有独立最小目录；根 `src/action/*` 与 `*_actions.rs` 全部变薄并纳入薄出口门禁；测试 **根包 362 + 平台 409（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 62 + keyide-product-minimal 4 + keyide-ui 115 = 962 passed**（5 ignored）。

**F-5 已完成（2026-12-20）**：`keyide_ui::host::SettingsHost` 扩展语言服务器/运行/调试/测试/语言热重载/插件宿主管理/订阅（根 `RootSettingsHost` 过渡实现）；通用设置壳迁入 `keyide_ui::settings::ui`（`SettingsView` 窗口/单实例/父窗口绑定、render/sidebar/chrome/icons/content/actions/forms/drafts/tree/operations + `SettingsCatalogProvider`/`SettingsPagesProvider`/`SettingsPagesController`，缺失 provider 降级为空树/空控制器/占位页）；IDEA 设置页与文案/草稿迁入 `keyide_product_idea::settings_pages`，minimal 独立最小设置目录；根 `src/settings/*` 仅剩薄组合根/适配与测试（旧实现文件删除），`src/operations.rs` 薄 re-export，均纳入薄出口门禁；测试 **根包 363 + 平台 409（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 63 + keyide-product-minimal 5 + keyide-ui 118 = 968 passed**（5 ignored）。

**F-6 已完成（2026-12-20，`d07e65a`/`c8223ed`/`7b7e0ad`/`52e465d`）**：工具窗口布局真源迁入 `keyide_ui::tool_windows::dock`（`layout_state`/`persistence`/`dnd`/`locator`/`layout`/`panels`/`skin`），状态按显式 `HostWindowId` 隔离并删除 `WorkspaceHandle.tool_layout`；`keyide_ui::chrome` 承接标题栏/工具栏控件、边缘竖条与状态栏（`StatusBarHost` 按窗口注入左侧工程/文件/分支与活动任务区，产品项/渐变/图标经设计快照）；`keyide_ui::workbench::ide_frame` 承接 `Workspace` 与通用动作处理器（`FrameHost` 注入工程会话、窗口会话/几何、产品领域动作、对话框宿主与持久化目录，缺失宿主显式中性降级）；根 `src/dock/{layout,tool_windows,dnd,persistence,locator,skin,panels}`、`src/chrome/{title_bar,rail,status_bar}`、`src/workspace.rs` 变薄 re-export，删除 `src/workspace_action_handlers.rs`（产品动作处理器进入根 `RootActionHost`/`FrameHost` 薄适配）；IDE 默认外观/布局/多窗口/设置/动作测试保持；测试 **根包 348 + 平台 409（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 63 + keyide-product-minimal 5 + keyide-ui 141 = 976 passed**（5 ignored）。

**F-7 已完成（2026-12-20，`48c9594`/`f1d71e0`/`38b27b3`/`0e633ff`）**：语言位置换算/预算/`apply_text_edits`/`LanguageFeatureRouter`（含 LSP 优先 + PSI 回退与诊断合并）迁入 `keyide_platform::language::{text,edits,router}`；`PlatformHighlighter` 与诊断转换迁入 `keyide_ui::editor::highlighter`；`EditorSession` 迁入 `keyide_ui::editor::session`（`EditorHost` 注入初始工程/语言服务启动与 provider 安装/语言激活/通知/结构化日志；`new_with_project` 显式绑定窗口工程，删除 `WorkspaceHandle` 字段与无用语言字段；会话恢复/重命名/补全/诊断/PSI 回退行为保持）；编辑器浮层迁 `keyide_ui::editor::popups`；`EditorPanel` 与编辑区面板工厂/描述符迁 `keyide_ui::panels::editor`（`EditorPanelHost` 注入会话/断点/文件图标，上下文菜单走通用 action carrier，缺失主题/宿主显式降级）；根 `src/editor_session.rs`、`src/dock/{editor,editor_popups,panels}.rs` 变薄 re-export，测试保留根集成并新增通用单测；测试 **根包 337 + 平台 419（5 ignored）+ 进程集成 3 + keyide-plugin-cmake 7 + keyide-product-idea 63 + keyide-product-minimal 5 + keyide-ui 145 = 979 passed**（5 ignored，0 failed）。

**F-8.1 已完成（2026-12-20，`3de077d`）**：`index_runtime`（IndexService 事件流/120ms 失效合并防抖/切换工程取消旧任务）、`task_status`（TaskService 事件流快照/取消入口；改用 `host_application`）、`run`（RunRuntime 配置加载/持久化/启动/停止/控制台/外部任务接口；改用 `host_services` 告警）迁入 `keyide_ui::runtime::{index,task_status,run}`；根 `src/{index_runtime,task_status,run}.rs` 变薄 re-export，测试保留根集成并纳入薄出口/顶层白名单门禁。阶段 B 总账已落盘：`docs/2026-12-20-idea-community-ui-parity-ledger.md`。

**F-10 进行中（2026-12-20，`a3d1f24` F-10.1）**：产品占位/投影服务外置：`keyide_product_idea::placeholders` 承接数据库/Python 控制台/Rust 三个产品占位工具窗描述（文案/图标资产）与占位面板工厂，组合根在 IDEA 插件装载后注册描述符并按产品注册工厂（平台插件 `PlatformPlugin` 不再携带这些产品内容，删除插件侧重复图标资产）；项目树面板数据投影（图标键/颜色/文件图标测试辅助）迁 `keyide_product_idea::tree_panel`（根 `tree_panel_service.rs` 删除）；通用控制台/目标/Problems-Structure/Debug 面板数据服务迁 `keyide_ui::panels::{console_service,targets_service,editor_services,debug_service}`（根 `workspace_session.rs` 仅做薄装配，目标面板占位文案去 clangd 生态词）；设置入口菜单产品数据/路由迁 `keyide_product_idea::settings_entry_menu`（根 `settings_entry_menu/mod.rs` 薄 re-export + 测试，删除未编译的旧 `view.rs`）；`keyide-ui` 薄出口门禁登记 `settings_entry_menu/mod.rs`；根 `debug_panel_service.rs`/`targets_service.rs`/`console_services.rs`/`editor_panel_services.rs`/`tree_panel_service.rs` 删除。门禁全绿：根包 311 + `keyide-language-pack-core` 21 + 平台 423（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 64 + `keyide-product-minimal` 5 + `keyide-ui` 150 = **984 passed**（5 ignored，0 failed，较 F-9 +1：产品占位工具窗单测）。**F-10 剩余（未完成，下一入口）**：根 `src/` 最终收口尚未达成——仍保留产品/组合适配（`host.rs`、`appearance.rs`、`i18n.rs`、`theme/`、`workspace_policy.rs`、`settings_schema.rs`、`product_conventions.rs`、`settings_pages.rs`、`local_history.rs`、`language_pack.rs`、`language/{mod,runtime}.rs` 等）与大量薄 re-export/集成测试入口（`action/`、`dock/`、`chrome/`、`settings/`、`action/*_tests.rs` 等）；需继续把剩余产品适配迁产品包/通用层并把根 `src/` 顶层白名单最终收紧到 `main.rs`/`app.rs`/`product.rs`/`plugins/`（测试文件迁 `tests/` 或对应 crate）后再升级边界最终白名单；阶段 B 在 F-10 收口前不启动（总账保持未改动，等待阶段 A 完成）。

**F-9 已完成（2026-12-20，`4ee58a7`）**：语言基础设施分层与独立核心语言包：新增 workspace crate `crates/keyide-language-pack-core`（`keyide-language-pack-core`，仅依赖 `keyide-platform`/`keyide-ui` + 经评审的 `tree-sitter*`/`lsp-types`/`anyhow`，测试 dev-dep `gpui-kit`），承接 Rust/C/C++ Tree-sitter 语法包（`syntax/{mod,tree_sitter,tests}.rs`）、Tree-sitter PSI provider（`psi.rs` + `psi/queries/{rust,c,cpp}.locals.scm` 查询资产）、Markdown PSI 注入 provider（`markdown_psi.rs`）与 gpui-kit LSP provider seam（`providers.rs`：补全/hover/定义/文档高亮/签名/语义令牌/inlay/code action 适配，经 `keyide_ui::kit` 不直接依赖 gpui-kit）；提供 `contribution_batch(file_types, languages)`/`install_contributions(application, file_types, languages)`/`install_registries`（owner `core`、回滚/重装、内置插件目录描述符），产品文件类型/语言描述数据仍由 `keyide-product-idea::language_pack` 注入（产品包不依赖 tree-sitter）；通用语言注册表查询/初始快照/位置换算迁入 `keyide_ui::language`；根 `src/language/{psi,markdown_psi,providers,edits}.rs`、`src/language/syntax/`、`src/language/psi/queries/` 删除，`src/language/{mod,highlighter,router,runtime}.rs` 与 `src/language_pack.rs` 变薄并纳入薄出口门禁；根 `host.rs` 语言 provider 安装直接走 `keyide_language_pack_core::providers`，根 Cargo 移除 tree-sitter/lsp-types/anyhow/futures 依赖；`keyide-platform` 边界新增 `language_pack_core_crate_respects_boundary_and_generic_crates_have_no_assets`（白名单依赖/无 gpui/无产品包依赖/查询资产仅 `psi/queries/`/通用平台无 `include_str!`/`include_bytes!`/根语言包实现与旧资产路径禁止回流）。门禁全绿：根包 311 + `keyide-language-pack-core` 21 + 平台 423（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 150 = **983 passed**（5 ignored，0 failed，较 F-8.2 +2：新增核心语言包回滚/装配 1 项与语言包边界门禁 1 项；语法/PSI/Markdown/Provider 既有测试随 crate 迁移全部保留）；下一棒 F-10（Database/Python/Rust 产品占位外置与根 `src/` 最终收口），随后进入阶段 B 总账（`IDEA-THM-04` 起）。

**F-8.2 已完成（2026-12-20，`f254d3c`）**：显式窗口运行时收敛 + 剩余领域运行时迁入通用层：`keyide_ui::host` 新增 `install_application`/`current_application` 与 `log_warn/log_error`；新增 `keyide_ui::runtime::window`（`WindowHandle` 与应用/工程/逻辑窗口/布局窗口 id，类型擦除但按窗口句柄/`HostWindowId` 严格查询的显式 `WindowRuntimeRegistry`，支持主/活动运行时、待开窗口队列、窗口关闭清理、`with_active_window` 作用域，测试覆盖多窗口隔离/关闭/待开队列）；`keyide_ui::runtime::window_sessions` 承接窗口会话几何/恢复/活动工程根（根 `window_sessions.rs`/`kernel.rs` 删除，`current_runtime`/`current_handle`/`install_compat`/`with_window_compat`/`WorkspaceHandle.tool_layout` 旧兼容镜像删除并加门禁）；`keyide_ui::runtime::{build,debug,file_tree,project_import,test_runtime,extension_host,language,vcs,workspace}` 承接构建/调试/文件树/导入编排/测试/扩展宿主/语言服务运行时/VCS 运行时与每窗口工作区会话（`WorkspaceSession`/`WorkspaceRuntime`/`bind_project`），产品约定（编译数据库产物/参数、C/C++ 语言策略、调试默认适配器与 DAP 环境变量、LSP clientInfo）经 `LanguageRuntimeOptions`/`WorkspaceRuntimeOptions`/`DebugRuntime::with_default_adapter` 注入；`keyide_platform::debug_log` 承接统一日志 sink（3 项测试随迁）、`keyide_platform::diff::WorkspaceContentSource` 承接工作区 Diff 来源、`keyide_ui::search` 承接 Search Everywhere 内置类别、`keyide_ui::notifications::toast`/`dialogs::pending` 承接通知/确认回调辅助（根 `notifications.rs`/`dialogs.rs`/`debug_log.rs` 薄化或删除，`extension_host_runtime.rs`/`search_everywhere.rs` 等薄出口）；`keyide_plugin_git::vcs` 薄 re-export 通用 VCS 运行时；根 `src/{kernel,window_sessions,debug_log,dialogs}.rs` 删除、`workspace_session.rs`/`workspace_runtime.rs` 组合根薄化并保留根面板数据服务装配；`keyide-ui` 边界测试新增旧窗口兼容镜像删除门禁与薄出口登记。门禁全绿：根包 331 + 平台 422（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 63 + `keyide-product-minimal` 5 + `keyide-ui` 150 = **981 passed**（5 ignored，0 failed，较基线 +2：新增窗口注册表/对话框回调 4 项、删除门禁 1 项，debug_log 3 项随迁平台）；下一棒 F-9（语言基础设施分层与语言包独立边界），随后 F-10（产品占位/根收口）。

**F-10.2 已完成（2026-12-20，`6f7af1e`）**：根 `src/` 最终收口：顶层只剩 `main.rs`/`app.rs`/`product.rs`/`plugins/`（均为启动组合根，生产源码不再含 UI/Render 或运行时实现）与仅由 `#[cfg(test)]` 引用的 `tests/` 测试目录；全部剩余产品/组合适配迁入 `keyide-product-idea`（`appearance`/`i18n`/`language`/`runtime_options`/`settings_schema`/`workspace_policy`、`local_history::open`、`tree_panel::file_color_for_path`、`theme::health_check`），全部通用宿主实现/启动装配迁入 `keyide-ui`（`host::{ProductHooks,root,hooks}` 承接原根 `host.rs` 的 Host Services 实现，`runtime::workspace` 承接窗口运行时查询/装配/面板服务钩子，`setup::{declare_core_extensions,finish_install,ProductExtensionData,WorkbenchConfig}` 承接扩展点声明与启动终装，`design::FileIconColorProvider` 与 `editor::session` 语言 provider 钩子注入）；`keyide-language-pack-core::install_ui_provider_hooks` 注入编辑器 LSP/PSI provider 安装钩子；原根薄 re-export/集成测试入口全部归位 `src/tests/`（通过 `main.rs` 的 `#[cfg(test)] #[path = "tests/..."]` 声明，测试断言与数量保持）；边界门禁升级为最终白名单精确断言 `ROOT_FINAL_ENTRIES = ["app.rs","main.rs","plugins","product.rs","tests"]` + `MIGRATED_ROOT_PATHS` 禁回流 + `main.rs` 生产/测试模块声明扫描（含注入自测）+ 根生产源码禁止 Render/BasePanel/Panel/FrameHost/`std::fs`；平台插件边界断言同步语言包产品数据单元位置；新增 2 项通用测试（`product_hooks_install_override_and_missing_degrades`、`workbench_config_installs_and_reads_back`）。门禁全绿：根包 311 + `keyide-language-pack-core` 21 + 平台 423（5 ignored）+ 进程集成 3 + `keyide-plugin-cmake` 7 + `keyide-product-idea` 64 + `keyide-product-minimal` 5 + `keyide-ui` 152 = **986 passed**（5 ignored，0 failed）；阶段 A（F-10）收口完成，下一入口为阶段 B 总账 `docs/2026-12-20-idea-community-ui-parity-ledger.md` 的 `IDEA-THM-04` → `IDEA-SHELL-01`。

### 1.5 与旧计划（IDEA 外壳）的关系

- 2026-12-14～12-17 的 M1–M5（§2.5 之后的里程碑与 §5 进度）是**参考产品外壳的已完成底座**：停靠区/面板头/竖条/标题栏/主题令牌/动作层/命令面板/插件缝。它们不是废案，P1/P2 直接在这些资产上泛化，不重写外观。
- 旧计划中「之后不在第一版排期」的编辑器+clangd、工程模型（CMake）、插件宿主，现已升为平台主线 P2–P5。
- 旧计划里以 IDEA 像素/文案/令牌为目标的取证记录继续有效，但只服务参考产品层；平台内核的目标/验收以 §1 为准。

## 2. 参照来源与许可边界

**（2026-12-17 起适用范围收窄到参考产品层）布局的唯一出处是用户屏幕上的 IDEA（2026-12-14 定）。** 凡参考产品/IDEA 外壳与本文件冲突，以 IDEA 实际界面为准改本文件；**平台内核**（应用/工程/插件/设置/后台任务/语言等）的参照与验收以 §1 和 [功能调查报告](docs/2026-12-17-intellij-platform-functional-survey.md) 为准，不靠 IDEA 截图取数。

| 层 | 参照物 | 搬什么 | 能搬代码吗 |
| --- | --- | --- | --- |
| **界面布局** | 用户本机的 IDEA 窗口（截图 + 实测尺寸） | 区域划分与位置：标题栏内容、左/右/底边缘的工具窗口竖条、项目树表头与节点样式、编辑器标签条、底部运行控制台、状态栏左右两侧、通知气泡的落点 | ❌ 布局可照做；图标美术按用户指令（2026-12-15）**从本机 IDEA 安装包逐字节提取**（§2.3 许可边界修订版），吉祥物仍不提取 |
| 交互概念 | IntelliJ Platform 的面板叫法、keymap、配色方案 | 工具窗口语义、快捷键（Alt+1 / Alt+7 / Alt+F12）、面板命名 | ❌ Kotlin+Swing，只可参考概念 |
| 实现写法 | gpui-kit `examples/dock/src/main.rs`、`crates/story/src/stories/dock_story.rs` | 逐行参照：建区 + 皮肤、`set_center`/`set_dock`/`set_dock_size`、`panel_handle` + 名称注册、布局 JSON 持久化、浮层与通知。**建区这一条自切片 6 起改了**：例子里的 `DockSkin::dock_area` 把库自己的皮肤直接当渲染器装上，顶不掉面板头，所以本项目手工 `DockSkin::new` + `DockArea::new(..).with_renderer(..)` 包一层（§2.5 第 10 档）。gpui-kit 走本机路径依赖，读的源码和编出来的二进制是同一份 | ✅ 同语言同库，Apache-2.0 |
| 结构参考 | OpenIDEA `src/workbench/*`（本机克隆 `programs/_openidea_sdk`） | 降级为次要参考：只在 IDEA 看不到的内部结构（面板注册表、插件 ABI、工程色算法）上参考它的做法 | ❌ React+TS，落不进 Rust GPUI |

一句话：**IDEA 参考产品的布局照 IDEA，代码写 gpui-kit，OpenIDEA 只当内部结构的旁证；平台内核的目标/路线见 §1。** 没有一行从外部 IDE 源码搬过来。

### 2.1 IDEA 布局对照清单（M3 起的验收基准）

从用户 2026-12-14 的截图逐区读出来的。分区独立可测，标 ⚠ 的是截图读不确切、需要用户核对的项。

| 区域 | IDEA 实际内容 | keyide 现状 |
| --- | --- | --- |
| 标题栏左 | **三态**（2026-12-16 新真值图 `user-9c8b5e67.png` / `user-a8587ef0.png` / `user-f0ae08ac.png`，带高统一 **40** = `CustomHeader.HEADER_HEIGHT_NORMAL`）：汉堡态（`ShowMode.TOOLBAR`，默认）= 产品 logo(16×16 @ x12) → `☰`(四横线 `windowsMenu@20x20_dark`，ink x51..66) → 工程头像(20×20) + `工程名 ▾` → 分支图标 + `分支 ▾`；合并态（`TOOLBAR_WITH_MENU`）= logo → 12 个菜单标题 `文件(F) 编辑(E) 视图(V) 导航(N) 代码(C) 重构(R) 构建(B) 运行(U) 工具(T) Git(G) 窗口(W) 帮助(H)` → 工程/分支 widget；Home 态（无工程）= 产品 logo → `☰` → 房子图标 + `IntelliJ IDEA Home ▾` | ✅ 2026-12-16 三态已落地（`TitleBarMode::{Hamburger, Merged, Home}`，`project: None` 强制 Home；Workspace 默认打开工程·汉堡态；Merged 用现有 `AppMenuBar`，压缩算法未做；Home 的 AI 图标按裁定暂缓；偏差 D1–D8 见 §2.5 第 16 档）。2026-12-17 接上 ☰ 交互：点击展开顶部菜单面板（`ExpandableMenu`）并自动打开 `文件(F)`，悬停切组、点外部/Esc/选中项收起回汉堡工具栏；展开菜单标题按真值 12px 字号（基准 13 小一档），右簇按钮完整露出 |
| 标题栏右 | 打开工程：`dev ▾`(构建 profile) → 运行配置 widget（圆形 `R` 图标 + `Run keyide` + `▾`）→ 锤子(构建) → 绿色 ▶(运行) → 绿色调试 → 停止态（运行中才出现）→ `⋮` → `新建会话` 分裂按钮（图标+文字｜竖线｜`▾`）→ 搜索 → 设置 → 窗口按钮 `− □ ×`（每枚 47 宽、全栏高，最大化切 `restore_dark`）；Home：只有搜索 / 设置 / 窗口按钮（AI 图标按用户裁定暂缓，后续以插件接入） | ✅ 2026-12-16 已按三态实现：dev/配置/构建/运行/调试/⋮/新建会话分裂按钮/搜索/设置/自绘窗口按钮（47 宽、最大化切 restore）；数值/色/图标全走主题令牌（`TitleBar` 48 键）与逐字节提取资产；Home 态无 AI 图标 |
| **左边缘竖条·上组** | 实测 6 个元素：`folder`(选中态) / `commit` / `pull-requests` / 一条短分隔线 / `project-tree` / `⋯` | ✅ 按**注册表**渲染，4c 起上组 4 格：`Project` / `Commit` / `PullRequests` / `Structure`——前三枚对平台默认表（第 7 档推论 2），第 3 枚由 `vcs-github` 的 EP 直接上条（第 8 档结案）。`Structure` 之前插一道分隔线（24×1、盒高 11），补格后线从 y128 推到 **y168**，与 IDEA 实测 y166 只差 2 像素。**仍缺**：`⋯`（机制已全 spec 化，成员集合是运行态，见第 8 档） |
| **左边缘竖条·下组** | 实测 7 个：`run` / 事件日志(四横线) / `build`(锤子) / `coverage`(六边形) / `terminal` / `problems`(!) / `dependencies`，**贴状态栏上沿对齐** | ✅ 下组已并入左竖条（不是独立整行）。4b 后 3 格：`Build` / `Terminal` / `Problems`。**仍缺** 4 枚，全部卡在名字无权威出处（缺口 5） |
| **右边缘竖条** | 实测 4 个：`notifications`(铃铛+蓝点徽标) / `database` / Python / 一枚圆形 `R` 标志（未确认）。只有上组，无下组 | ✅ 4b 后 2 格：`Notifications`（平台默认表 + IDEA 自己的 XML 都有它）+ `Targets`。铃铛的**徽标点**是竖条按钮的一种状态，M4 要接 |
| 左侧工具窗 | 表头 `项目 ▾`；根节点后跟灰色完整路径；节点含 `外部库`、`临时文件和控制台` | 占位面板，无树 |
| 编辑器区 | 标签条（带 ✕）、行号、声明上方的 `N 个用法` inlay hint | 占位面板 |
| 底部工具窗 | 固定标签 `运行` + 会话标签 `Run keyide ✕`；下面一条工具条；再下面是控制台 | 占位面板，标签叫"构建/终端" |
| 状态栏左 | 导航路径 `keyide > src > main.rs` | 三个侧栏开关按钮 ← **这是我自己加的，IDEA 没有，要删** |
| 状态栏右 | `Cargo Check`、`行:列`、`LF`、`UTF-8`、`4 个空格`、目标三元组、绿色状态点 | 一个右侧开关按钮 |
| 通知 | 右下角气泡：标题 + 摘要 + 状态圆标 | 已接 `push_notification`，落点一致 |

命名跟着 IDEA 中文界面走，不自创词：项目、结构、提交、运行、终端、事件日志、问题、外部库。

不可照搬的只剩**吉祥物**。图标美术按用户指令（2026-12-15）改为**从本机 IDEA 安装包逐字节提取**——早先"从 Lucide 目录选语义等价物"的决定作废，见 §2.3 的修订；尺寸与排布照 IDEA。

### 2.2 每个区域抄谁（2026-12-14 定）

结论：**布局看 IDEA，代码一律抄 gpui-kit。** 另外两家不产代码——IDEA 是 Kotlin+Swing 且拿不到源码，
OpenIDEA 是 React+TS 落不进 Rust。gpui-kit 同语言同库、Apache-2.0，而且每个区域都有能直接跑的 story：

| IDEA 区域 | gpui-kit 部件 | 参照出处（`crates/story/src/stories/`） |
| --- | --- | --- |
| 左/右边缘竖条 | **自写 `chrome::rail`**，不用 `Sidebar`（见下方更正） | `button_story.rs` 的 ghost 按钮 + §2.5 的 37×40 |
| 项目树 | `tree::Tree` + `TreeState` | `tree_story.rs` |
| 状态栏左右 | `StatusBar::left/right` | `status_bar_story.rs` |
| 状态栏左侧导航路径 | `Breadcrumb` + `BreadcrumbItem` | `breadcrumb_story.rs` |
| 底部运行面板的工具条 | `Toolbar` + `ToolbarGroup` | `toolbar_story.rs` |
| 右键菜单 | `menu`（`PopupMenuItem` 等） | `menu_story.rs` |
| Search Everywhere / 命令面板 | `command`（`CommandPalette`） | `command_story.rs` |
| 停靠区与开合 | `DockArea`（已接） | `dock_story.rs` |
| 通知气泡 | `WindowExt::push_notification`（已接） | `notification_story.rs` |

**一处改档**：上一轮我把面包屑整条推给编辑器层，依据是 OpenIDEA 里没有壳层面包屑。这个判断只对一半——
IDEA 把它放在**状态栏左侧**（截图里 `keyide > src > main.rs`），而 gpui-kit 有现成的 `Breadcrumb` 组件。
所以槽位现在就能按 IDEA 的样子钉死，只是里面的段要有工程和文件才填得进去；先做空态，不做假路径。

**另一处改档（竖条）**：上一轮我把竖条映射到 gpui-kit 的 `Sidebar`，实测不成立，三条理由：
`crates/component/src/sidebar/mod.rs:35` 的 `COLLAPSED_WIDTH = px(48.)` 与 IDEA 的 **37** 对不上，`SidebarCollapsible::Icon`
是"整条侧栏收成图标宽"的交互，而 IDEA 的竖条**永远在**、收起的是旁边的工具窗口（那是 `DockArea` 的事）；
`Sidebar<E: SidebarItem>` 还硬绑 `SidebarMenu` 的导航语义。`crates/shell` 也翻过，只有 QuickJS 驱动的表单/表格外壳，
grep `stripe|activity.?bar|tool.?window.?button` 除 `data_table` 的误命中外**零结果**——gpui-kit 里没有现成 IDE 竖条。
所以 §2.1 早就写对的结论保留：**这块自己写**，只抄 `Button` 的 ghost/selected 画法和 §2.5 的尺寸表。

#### 2.2.1 代码落点的分层规则（2026-12-16 定，M5 前置裁定）

一句话：**不自建"裸 gpui 分支"，也不整体跨过 kit；但 kit 没有的层直接写在 gpui 原生 API 上，引用路径仍走 kit 透传。**
依据是四条实测事实：

- kit `crates/kit/src/lib.rs:104` 是 `pub use ::gpui::*`，gpui 全量透传；本项目 `src` 里 `gpui_kit::` 98 处、`gpui::` **0 处**，
  `Cargo.toml` 里 gpui 甚至不是直接依赖——所以"经 kit 引用"和"用 gpui"不是二选一，现在就是后者。路径统一写 `gpui_kit::`，**不新增 gpui 直接依赖**。
- kit 的部件内部本来就靠 gpui 动作层驱动：`component/src/{menu,command,dock}` 里 `dispatch_action` / `dyn AnyAction` 共 19 处。
  写 gpui 动作层是插进同一个缝，不是绕开它。
- kit **没有** `AnAction` 等价物（`command::Command` 只是面板条目类型，过滤是 lowercase contains）。动作/呈现/keymap 这层只能自己写，落在 gpui 上。
- 整体跨过的代价是重写部件层：`base/src/input` 53,463 行（编辑器引擎）+ `component/src/dock` 5,016 + `theme` 5,217 + `menu` 4,931 + `command` 4,005。
  另有一条隐性收益：kit 支持 `gpui-pre`（锁 `gpui =0.3.0`）与 `gpui-fast 0.1.23` 双后端，全走透传时切后端只是换 feature，裸写 `gpui::` 会提前烧掉这个选择权。

分三层落：

| 层 | 写在哪 | 规则 |
| --- | --- | --- |
| 内核（action id / presentation 模板 / keymap / KeyContext） | gpui 原生 API，路径经 `gpui_kit::` 透传 | kit 无对应物，必须自写；不碰 `Cargo.toml` |
| 外壳（菜单栏、命令面板、右键菜单 UI） | 优先 kit 部件（`AppMenuBar` / `PopupMenu` / `command::CommandState`） | 只在表达不了 IDEA 形状时局部自绘 |
| 部件替换（任何下沉到 gpui 原生 `div`/`Element` 自绘的块） | gpui 原生 | 每次替换**必须**进 §7 对拍的 D 序列 deviation 台账，写明为什么不用 kit 部件；代价是那块失去 kit 的主题联动、`Theme::update` 热加载与 `#[gpui_kit::test]` / `TestWindowExt::find` 测试后端 |

先例（都是局部下沉，不是整体跨过）：M3 竖条不用 `Sidebar`（上方改档）、切片 8c 用 `occlude()` 覆盖层 + `set_selected_range` 绕开库的焦点抢占。
待裁定项：8c 的 D9（库写死 6px `editor_paddings`）还有一条比"绕过"更便宜的正解——给 gpui-kit 提 PR 加 gutter 左内边距旋钮（Apache-2.0，本机克隆 v1.0.0）。
"依赖库一行都不许改"是为对拍可追溯自立的纪律，动它需用户先裁定。

### 2.3 配色与图标的出处（2026-12-14 实测）

比抄两家源码都细的路：**直接读本机 IDEA 安装目录里的成品资源**（`D:\Program Files\JetBrains\IDEA`，`CL-263.8311.200`）。

| 要的东⻄ | 出处 | 内容 |
| --- | --- | --- |
| 配色与尺寸 | `lib/intellij.platform.resources.jar!/themes/islands/ManyIslandsDark.theme.json`（54 KB，主题名 "Islands Dark"） | 三段：`colors` 调色板（`gray-10..160`、`blue-*`、`green-*`、`red-*`）、`ui` 的 LaF 键、`icons` 图标着色 |
| 工具窗口图标 | `lib/intellij.platform.icons.jar!/expui/toolwindows/` | 27 个，每个带 `_dark` 与 `@20x20` 变体 |
| 标题栏图标 | `intellij.platform.icons.jar`（`expui/general/{windowsMenu@20x20,vcs,chevronDown,chevronRight,moreVertical,search@20x20,settings@20x20,home}_dark.svg`、`expui/toolwindows/{build@20x20,run}_dark.svg`、`expui/run/widget/build_dark.svg`、`expui/run/debug_dark.svg`、`expui/windows/{minimize,maximize,restore,close}_dark.svg`）、air-plugin jar `icons/queue/newChat_dark.svg`、intellij-rust jar `icons/expui/rust@20x20_dark.svg`；16×16 小产品图标 `intellij.idea.main.nolang.jar!artwork/idea_16.svg` 与 IDEA `intellij.idea.ultimate.customization.jar!idea_16.svg`（真值图是黑底彩框 CL_/IJ_，不是 `bin/` 下 64×64 彩色完整版） | 逐字节提取，条目与出处登记在 `tools/extract-platform-icons.py` 的 TABLE / INSTALL_FILES / IDEA_JAR_FILES |

已抽出的样例值：`ToolWindow.Stripe.background` 与 `StatusBar.background` 都指 `main-window-bg-alt`；
`NavBar.borderWidth: 0`；`Button.minimumSize: "72,28"`（compact `"72,24"`）；`borderWidth: 6`；`toolWindowAlpha: 0.2`。

竖条图标的权威名单（就是 §2.1 里两个 ⚠ 的答案）：
`project` `structure` `commit` `changes` `repositories` `vcs` `find` `hierarchy` `coverage` `debug` `run`
`services` `messages` `problems` `todo` `notifications` `dependencies` `documentation` `web` `bookmarks`
`dataflow` `learn` `palette` `task` `ant` `build`。

**为什么不抄另外两家**：

- OpenIDEA 的 `plugins/official/harbor-night/themes/*.theme.json` 开头注释自陈"Keys are the CSS variables of
  `src/styles/tokens.css`，grouped like its Islands Light block"——它是 Islands 主题的**二手转写**，粒度必然更粗。
  它的用处剩下一条：告诉我一个 IDE 壳需要哪些语义 token（已经替我归纳过一轮）。
- IntelliJ Platform 源码已于 2026-12-14 克隆到 `D:\Users\ASUS\ZCodeProject\_ref\intellij-community`
  （`--depth 1 --filter=blob:none --sparse`，只检出 `platform/` + `images/`，落盘 500 MB，其中 `.git` 133 MB）。
  配色数值不需要它——theme JSON 在 IDEA 的 jar 里就是同一份内容。它解决的是**归属**问题，见 §2.4。

**许可边界（2026-12-15 修订）**：读**数值与名字**（十六进制色值、LaF 键名、图标名与尺寸档位）属于取事实，可以照搬。
早先"JetBrains 的 SVG 美术文件不提取、不打包、不改名后使用，竖条图标从 Lucide 挑语义等价物"这条**已被用户指令
（2026-12-15）作废**：所有图标从本机 IDEA / IntelliJ Platform 安装包逐字节提取，不自绘、不拿别的目录顶替。
落盘文件名保留 jar 内 entry 原名，Apache-2.0 版权注释头随文件原样保留；提取脚本与逐条出处登记在
`tools/extract-platform-icons.py`（jar 路径 + entry 路径 + 注册出处），竖条九枚与树区三枚都走这条链。

### 2.5 精确复制 UI 的方法（2026-12-14 定，替代"照截图估"）

四档取数，成本从低到高。**每一档都要在代码里留下来源键名注释**，取不到就登记缺口，不许猜。

| 档 | 要什么 | 从哪拿 | 状态 |
| --- | --- | --- | --- |
| 1 | 尺寸、配色、字号、图标名、间距 | 本机 IDEA 的 `lib/intellij.platform.resources.jar!/themes/islands/ManyIslandsDark.theme.json` | ✅ 已抽出，见下表 |
| 2 | 区域归属、菜单挂点与顺序 | 同一批 jar 里的 `META-INF/*.xml`：`intellij.idea.main.nolang.jar!/META-INF/IDEAPlugin.xml` 一个文件 5 条 `<toolWindow>` + **84 条 `<add-to-group>`** | ✅ 已核 |
| 3 | 默认快捷键 | **只有源码有**——jar 内 `*keymap*` 命中为空。取 `_ref/intellij-community/platform/platform-resources/src/keymaps/$default.xml` | ✅ alt 1 / alt 7 / alt F12 已核 |
| 4 | 最终像素矩形、当前上下文哪些项可见 | Windows UI Automation 量**正在运行的 IDEA**。IDEA 是 Swing，Java Access Bridge 向 UIA 暴露到什么程度**未实测**；拿不到就退回截图量像素（丢语义边界，不丢尺寸） | ✅ 走了降级路线：用 PIL 扫 `idea-2026-12-14.jpg`（1872×1080，缩放 100%）的行/列亮度带，结果见下表。UIA 语义边界仍未做 |

三条硬规矩：

- **无出处不进表**。主题文件 `ide.components` 里每个值都要在旁边的 `_note.*` 写明来源 theme 键名；没有出处的数值算自创设计，正是 §2.1 要避免的事。
- **用户可变态不抄**。IDEA 的工具窗口宽度来自 `UISettings.toolWindowLeftSideCustomWidth`（源码 `platform/editor-ui-api/src/com/intellij/ide/ui/UISettings.kt:262,268`），是用户自己拖出来的，没有"正确值"。抄结构与默认值，不抄他机器上的拖动结果。
- **第 4 档没做之前，几何一律用第 1 档的声明值**，并在本节登记缺口，别用"看着差不多"顶替。

已抽到的竖条与壳层数值（全部第 1 档，Islands Dark，已把 token 解析到十六进制）：

| 用途 | theme 键 | 值 |
| --- | --- | --- |
| 竖条按钮尺寸 | `StripeToolbar.Button.size` | **37 × 40** |
| 竖条图标内缩 | `StripeToolbar.Button.leftStripeIcon.padding` | `5,5,5,2`（compact `4,5,4,3`） |
| 竖条底色 | `ToolWindow.Stripe.background` | `#26282C` |
| 竖条分隔线 | `ToolWindow.Stripe.separatorColor` | `#FFFFFF21` |
| 竖条描边 | `ToolWindow.Stripe.borderColor` | `transparent` |
| 图标常态 | `ToolWindow.Button.foreground` | `#9FA2A8` |
| 图标选中态 | `ToolWindow.Button.selectedForeground` / `selectedBackground` | `#FFFFFF` / `#3871E1` |
| 面板底色 | `ToolWindow.background` | `#191A1C` |
| 面板头描边 | `ToolWindow.Header.borderColor` | `#26282C` |
| 状态栏 | `StatusBar.background` / `Widget.foreground` / `topBorderWidth` | `#26282C` / `#9FA2A8` / `0` |
| 标题栏 | `MainToolbar.background` / `Icon.insets` / `Dropdown.maxWidth` | `#26282C` / `6,5,4,5` / `350` |
| 工程标签 9 色 | `RecentProject.Color1..9.MainToolbarGradientStart` | `#664832 #5e4724 #45522f #335661 #394773 #613861 #503d70 #325959 #365439` |

`alt.` 前缀是同一批键在~~**窗口非激活态**~~下的另一组值（如 `alt.ToolWindow.background = tool-window-bg-alt`），M4 一并接进来，现在先只用常态。
**这句的定性是错的，2026-12-15 整表提取时查实**：`alt.` 是设置项 "Different tool window background" 的档位，与窗口焦点无关，
详见 §2.5 第 14 档与缺口 14——数值照用，触发条件要修。
最后一行顺带补上了 §3-M3 第 3 项"工程标签色"缺的调色板——槽位规则早已钉死，色值现在有了。

**第 4 档实测结果（2026-12-14，`tools/measure_stripe.py <截图>` 扫 IDEA 截图；原始探针脚本与截图在 `.scratch/`，不入库）**：

> 截图口径 2026-12-14 改过一次：Computer Use 给的是 JPEG，色度抽样会把窗口边缘几像素染上强调色残影，
> 同一根 41 宽竖条在 JPEG 上量出 39~41 的浮动。现在统一用 `tools/grab_window.py`（`PrintWindow` 无损取
> 窗口自身画面，不受遮挡影响）出 PNG，再喂 `measure_stripe.py`。IDEA 那张参照图仍是 JPEG，所以它的
> 数值按 ±1 读。

| 量什么 | 实测 | 与第 1 档声明值的关系 |
| --- | --- | --- |
| 竖条宽度 | 左 x0..40 = **41**，右 x1832..1871 = **40** | `StripeToolbar.Button.size` 的宽是 37，多出的 4 像素是竖条内缩，主题无对应键 → 取实测 41 |
| 按钮间距 | 下组 7 个字形中心 789.5 / 829.5 / 869.5 / 909.5 / 949.5 / 989.5 / 1029.5 → **间距恒为 40** | 与 `Button.size` 的高 40 互为印证 |
| 图标本体 | 字形高 16–18、横向占 20（x10..29） | 即 20×20 档；theme 未写 `iconSize`，落到 `defaultStripeToolbarButtonIconSize()` = 20 |
| 选中态底色 | 圆角块 x5..34 × y45..75 → **30 × 30**，在 41 宽里左右各空 5/6 | 第 1 档只给了 `selectedBackground = #3871E1`，**实测这块是灰的（#4E4E50 级）**；差别的根因见上面第 5 档，缺口 2 已结案 |
| 分隔线 | **2026-12-14 复盘更正**：先前这行记的"上组内 y231–232 一条 2 像素亮线（#5C5B60）"**是 `⋯` 的三个点**，不是分隔线。真分隔线在 **y166，x8..31 = 24 宽居中**，所在盒 y161..172 = 11 高 | `StripeButtonSeparator.kt` 画 `JBUI.scale(24) × JBUI.scale(1)`，水平居中于减 padding 后的宽度、垂直取盒高一半，盒子首选尺寸 `JBDimension(32, 11)`。实测 24 宽与 11 高盒两处都命中，规格按源码取 1 像素高 |
| 标题栏 / 状态栏 | 中列 x=900：y0..42 = **43**，y1048..1079 = **32**，两处底色都是 #27282C（**2026-12-16 更正：标题栏改取 40**——平台常量 `CustomHeader.HEADER_HEIGHT_NORMAL = 40`，三张新真值图高度 40；2026-12-14 那次的 43 作废，状态栏 32 不变） | 与 `MainToolbar.background` / `StatusBar.background` 一致 |
| 下组归属 | 最后一个按钮底边 1049.5，正好压在状态栏上沿 1048 | **底部按钮属于左竖条的下组**，不是独立整行 → 缺口 3 结案 |
| 上组起点 | 右竖条首枚字形中心 58.5 = 标题栏 43 + 15.5 | 上组紧贴标题栏下沿，无额外留白 |

**第 5 档：状态机与选中块形状（源码 + 主题双证，2026-12-14）**

缺口 2 的两种解释都不用猜了——答案在 `SquareStripeButtonLook.kt`，配色在同一个 jar 的主题里。

| 结论 | 值 | 出处 |
| --- | --- | --- |
| 状态映射 | `isFocused()` → SELECTED；**`toolWindow.isVisible` → PUSHED**；未 hover → NORMAL | `platform/platform-impl/src/com/intellij/openapi/wm/impl/SquareStripeButtonLook.kt:72-84` |
| 面板可见态底色 | `ActionButton.pressedBackground` → `toolbar-bg-pressed` → `core-bg-transparent-pressed` → `transparent-white-40` = **#FFFFFF29**（白 16.1%） | 主题 `ui.ActionButton` + `colors` 段逐级解析 |
| hover 态底色 | `ActionButton.hoverBackground` → `transparent-white-20` = **#FFFFFF17**（白 9.0%） | 同上 |
| `selectedBackground = #3871E1` 用在哪 | **只用在键盘焦点**：`getBackgroundColor` 仅在 `isFocused()` 时替换成这个键 | `SquareStripeButtonLook.kt:103-108` |
| 高亮块尺寸 | 按钮盒 `37 × 40` 减 `insets` 减 `leftStripeIcon.padding = 5,5,5,2` → **30 × 30** | `SquareStripeButtonLook.paintBackground` 先 `JBInsets.removeFrom` 两次再画（`:61-69`） |
| 高亮块圆角 | `Button.ToolWindow.arc` 默认 **12**（compact 8）；`paintRectangleImpl` 把它当 `RoundRectangle2D` 的 arcWidth 即**直径** → **半径 6** | `JBUI.java:1380-1382` + `DarculaNewUIUtil.kt:112-120` + `IdeaActionButtonLook.java:45` |
| 图标落点 | 20×20 居中于 30×30 图标框 → 盒内 x10..29 | `getIconPosition` 同样减两层 insets（`:110-113`），与第 4 档实测 x10..29 吻合 |
| 竖条底色（非激活） | `alt.ToolWindow.Stripe.background` = `main-window-bg-alt` → `gray-40` = **#33353B** | 主题 `ui.alt` 段 |

于是缺口 2 结案：**实测那块灰的（#4E4E50 级）就是"面板开着"的 PUSHED 态**，`white/16.1%` 叠在 `#26282C` 上算得 #494A4E，
与实测的差在 JPEG 误差内；`#3871E1` 是键盘焦点态，两回事，主题没有矛盾。

顺带**推翻本计划先前的一处推断**：第 4 档曾把"上组字形中心比 IDEA 低 4 像素"归因于
`leftStripeIcon.padding = 5,5,5,2` 的不对称内缩。读全键序后不成立——`JBInsets` 按
`top,left,bottom,right` 解析，`5,5,5,2` 是**上下对称**（top 5 / bottom 5），不对称的是左右（5 / 2），
只影响块在 37 盒里的水平落点。那 4 像素只能来自"竖条首格从哪一行开始"，属几何档，仍未定论，见缺口 6。

**运行时对拍（2026-12-14 晚，M4 切片 1 目视验收；三跑都在 `.scratch/`，不入库）**：

跑法就是 §5 那条验收的运行时版本——同一枚 debug 二进制跑三次，只换 `KEYIDE_THEMES_DIR`。

| 跑 | 条件 | 结果 |
| --- | --- | --- |
| A | 不设环境变量（`themes/` 目录不存在） | 日志零字节（无 panic、无装载失败）。竖条 `x0..40 = 41px #26282C` + `x41 = 1px #424447`；下组字形中心 53.5 / 93.5 / 1010.5 / 1050.5 → **间距恒 40**；字形本体高 18 宽 20 |
| B | `KEYIDE_THEMES_DIR` 指向同名主题（`keyide.stripe.width` 改 64）+ 一份坏 JSON | **不重编译**，竖条变成 `x0..63 = 64px`（左右两条都是），图标仍是 20 且在更宽的盒子里重新居中（中心 19.5 → 31.5）；坏文件只在 stderr 留一行 `主题装载失败，该项已退回内置主题`，健康那份照常生效 |
| C | 回到 A 的条件，改用 `tools/grab_window.py` 无损重测 | 与 A 逐像素一致，另外把遮挡带来的假亮带排掉了 |

`#424447` 这条分隔线是 `white/13` 叠在 `#26282C` 上的算值（`0.13×255 + 0.87×38 ≈ 67`），实测分毫不差——
说明 L0→L1→L2 的解引用和"半透明不许预先混色"这两条在运行时确实成立，不只是单测里成立。

**这一跑量出来的三处真实偏差**（都不在切片 1 的范围内，但都拿到了根因）：

| 偏差 | keyide 实测 | IDEA 真值 | 根因 |
| --- | --- | --- | --- |
| 标题栏矮 9 像素 | 33 + 1 描边 = **34** | **43** | gpui-kit `TITLE_BAR_HEIGHT = px(34.)` 是 crate 常量（`crates/component/src/title_bar.rs:21`，在 `:500` 处直接 `.h()`），主题表管不到 |
| 状态栏只剩 9 像素 | 1 描边 + **8** 内容 | **32** | `StatusBar` 没有固定高度，高度全靠 item 的 `.py_1()` 撑；空状态栏就塌成 4+4 |
| 选中态铺满盒子 | 高亮占 `x0..40` 整格（41×40，方角） | **30×30 圆角内缩**（左右各空 5/6） | 缺口 2 里已记的 gpui-kit `ghost + selected` 行为，**切片 3 已修**，见下面切片 3 对拍表 |

上组起点的差值是自洽的：keyide 首格从 y33 起（标题栏 34），IDEA 从 y43 起，两家的首枚字形中心都落在
"标题栏高 + 20 − 0.5"，所以竖条本身没有额外偏移要查——**只要把标题栏补到 43，竖条整组会自动下移到位**。
这一句在切片 2 之后已被实测证实，见下面。

**切片 2 运行时对拍（2026-12-14 晚，路线 A 落地后；`.scratch/run-a|run-d|run-e-client.png`，不入库）**

改法三处：`keyide.chrome.title-bar-height = 43` / `status-bar-height = 32` 进主题表（新增 `Chrome` 层），
`title_bar()` 与 `status_bar()` 在调用点 `.h()` 顶掉库常量，`app::sync_overlay_offsets` 给
`notification.margins.top` 与 `sheet.margin_top` 补 **+9 差值**（不写死数值，库改默认值时自动跟）。

| 量什么 | 改前（A 跑） | 改后（D 跑） | 判读 |
| --- | --- | --- | --- |
| 标题栏 | 33 内容 + 1 描边 = 34 | 42 内容 + 1 描边 = **43** | 与 IDEA 第 4 档实测**分毫不差** |
| 状态栏 | 1 描边 + 8 内容 = 9 | 1 描边 + 31 内容 = **32** | 同上 |
| 左竖条上组首枚字形中心 | 53.5 | **62.5** | 整组下移正好 9，印证上面那句推断 |
| 左竖条下组首枚字形上沿 | 1002 | **979** | = 1002 − 23（状态栏新增的 23 像素），说明下组是贴状态栏上沿锚定的，没有第二处偏移 |
| 竖条宽 / 分隔线 | 41 + 1px `#424447` | 41 + 1px `#424447` | 未受影响 |

`.h(43)` 给的是**含描边的盒高**（border-box）：42 行渐变 + 第 42 行 `title_bar_border`，状态栏同理
（第 0 行是顶描边）。先前挂着的"1 像素描边算不算进 43"这个疑问就此结案：**算进去，调用点给多少就是多少**，
不必为描边另开令牌键。

通知落点是单独验的：把 `KEYIDE_CONFIG_DIR` 指到一份故意写坏的存档，让程序走 `Corrupt` 降级路径自己弹
（不碰真实存档，也不用鼠标）。实测气泡上沿在 **y59 = 34 + 16 + 9**，即补的差值确实落到了运行时；
库默认值会给 50。这一跑还顺带验了自愈：坏存档被提示后由程序重写成了合法 JSON，stderr 只留一行降级日志、无 panic。

**这一跑剩下的两处偏差**：

1. 上组字形中心 62.5 vs IDEA 58.5，**差 4 像素不是盒高算错**：我们的字形在 40 高的盒子里居中
   （43 + 20 − 0.5 = 62.5），IDEA 的首枚字形比居中位置高 4 像素。先前把这条归因于
   `leftStripeIcon.padding` 的不对称内缩，**已被第 5 档推翻**（键序是 top,left,bottom,right，上下对称）。
   切片 3 先把选中块改成 30×30 内缩圆角（这 4 像素来自块内缩 5、图标在块内而非盒内居中，属同一件事的一半），
   剩余的"首格起始行为何差 4"记进缺口 6 继续查。
2. 状态栏顶描边这 1 像素：**切片 4a 已修（2026-12-14）**。令牌走平台自己的叶子键
   `StatusBar.topBorderWidth = 0`（成品主题里的原值，不加 `keyide.` 前缀），`status_bar()` 用
   `.border_t()` 顶掉库里写死的 `.border_t_1()`。运行时对拍：修复前 y1048 是一行 #262626，
   修复后该行与状态栏其余部分同为 #171717，整条 32 像素平了。剩下的"总高 32"仍由
   `keyide.chrome.status-bar-height` 管，两条键各管各的。

顺带排除一条假警报：这一跑的右竖条只探到 1 枚字形，是**注册表本身如此**（`layout.rs:14` 的
`RIGHT = [Targets]`），不是渲染缺失；IDEA 右竖条到底有几枚按钮仍归缺口 5 的 UIA 档。

**第 6 档：`⋯`、分隔线与竖条统一几何（切片 4 取数，2026-12-14）**

这一档是把三件"看着能画"的东西拆开验：哪些是真规格，哪些其实缺数据源。

| 对象 | 源码事实 | 出处 |
| --- | --- | --- |
| 竖条条数 | New UI **只有 LEFT / RIGHT 两条**竖条。底部工具窗口的按钮排在左竖条末端：`getStripeFor` 把 `BOTTOM -> if (isSplit) right else left` | `ToolWindowPaneNewButtonManager.kt:176-190` |
| 左竖条内部结构 | `topWrapper`（上组 + `moreButton` 在 CENTER）挂 NORTH，`bottomStripe` 挂 SOUTH，中间没有第三条横条 | `ToolWindowLeftToolbar.kt`、`ToolWindowToolbar.kt:60-132` |
| 分隔线出现条件 | **只在同一条 stripe 内、第一个 split 按钮之前**画一枚。`isSplit` 的**默认值不是用户可变态**，而是插件声明：`ToolWindowEP.secondary` → `sideTool = bean.secondary \|\| bean.side` → `info.isSplit = task.sideTool` → `getStripeFor(anchor, isSplit)` | `AbstractDroppableStripe.kt:99-103, 578-600`；`ToolWindowManagerImpl.kt:794,805`；`DesktopLayout.kt:46` |
| 竖条内排序 | `ToolWindowEP` **没有** `order` 属性，`RegisterToolWindowTask` 也没有（它的字段是 `anchor` 默认 BOTTOM、`sideTool` 默认 false、`canCloseContent`、`shouldBeAvailable`、`hideOnEmptyContent`、`icon`、`stripeTitle`）。排序值挂在 layout 模型 `ToolWindowInfo.order`（未设 = -1，按 10 处理），由 `StripeActionGroup.getChildren` 用它排，`moreButton` 恒排最后 | `ToolWindowEP.java:26-84`；`RegisterToolWindowTask.kt:12-25`；`StripeActionGroup.kt:96-97,101-104` |
| 分隔线规格 | 盒首选尺寸 `JBDimension(32, 11)`，画线 `JBUI.scale(24) × JBUI.scale(1)`，x 居中于减 padding 后的宽、y 取盒高一半 | `StripeButtonSeparator.kt` |
| `⋯` 按钮可见性 | 两个条件同时成立才可见：本 stripe 的归属侧 == `getMoreButtonSide()`，**且**存在"没上竖条"的工具窗口。后者的判据是可读的：遍历 `manager.getToolWindows()`，跳过 `isShowStripeButton() && isAvailable() && isStripeButtonShow()` 三真项，剩下非空即可见 | `MoreSquareStripeButton.kt:80-82,142-151`；`ToolWindowsGroup.java:47-76`（跳过条件在 :52） |
| `⋯` 弹层内容 | 列的就是那些"未上竖条"的窗口，动作项来自 `ToolWindowsGroup`（`Show/Hide`、`Move to` 一侧） | `ide/actions/ToolWindowsGroup.java:47-88`、`UIBundle.properties:63,64,357` |
| 徽标点 | 不是画出来的：图标本身是 `HoledIcon`（挖掉右下角让徽标落位），数字/圆点由通知计数驱动 | `SquareStripeButtonLook` 的 icon 分支 |

用第 4 档的实测反推，IDEA 这张图的竖条是一条**起点 y41、间距恒定 40** 的格子序列，三处
独立落点同时命中同一模型：分隔线盒 161..172（线在 166 = 41 + 3×40 + 5.5）、`⋯` 盒 212..251
（三点中心 231.5）、选中块 46..75（内缩 5）。所以分隔线与 `⋯` 的**纵向落点不用再实测就能算**，
"画在哪"这一档已经关掉了。

由此得到三条硬结论，直接改写 §5 的切片 4 范围：

1. **两者的"该不该出现"都有权威依据，但依据的性质不同**（2026-12-14 深夜复核后更正，先前写成
   "都挂在用户可变态上、只能等数据源"是错的）：
   - 分隔线看 `isSplit`，而 `isSplit` 的**初始值来自插件静态声明** `ToolWindowEP.secondary`
     （`ToolWindowManagerImpl.kt:794` → `DesktopLayout.kt:46`），是抄得到的事实，不必等运行时。
   - `⋯` 看"是否存在未上竖条的工具窗口"（`ToolWindowsGroup.java:52` 的三真项跳过条件），
     这是**当前注册表的可派生量**——规则已定死，缺的只是注册表内容本身（哪些面板存在、哪些没上竖条）。
   所以 keyide 当前六块面板里除 center 的 Editor 外全在竖条上，按 IDEA 自己的规则 `⋯` 此刻**就该是隐藏的**；
   硬画上去是造出 IDEA 没有的东西，违反"一模一样"。要做的是先把注册表补全（4b），而不是先画按钮。
2. 徽标点没有数据源（没有通知模型），`HoledIcon` 那套挖角画法要等通知计数进表才有意义。
3. 唯一完全有据、自洽可做的是状态栏顶描边归零——见上面偏差 2，已落地。

**第 7 档：平台自己的默认工具窗口表（切片 4b 取数，2026-12-14 深夜）**

找注册点这一步终于有了终点：`platform/platform-impl/src/com/intellij/toolWindow/defaultToolWindowlayoutProvider.kt:274-309`
就是 New UI（V2）的**默认竖条内容表**，按 anchor 分组逐条 `addOrUpdate(id)`，而 `:245` 那句
`toolWindowBuilder.anchor = anchor` 说明"归属哪条竖条"就是在这一步定下的。V2 的默认清单：

| 竖条 | 按声明顺序（= 该 stripe 内的 order） | 备注 |
| --- | --- | --- |
| LEFT | `Project` → `Commit` → `Structure` | `Project` 带 `isVisible = true`、`weight = 0.25`、`contentUiType = COMBO`；`Structure` 带 **`isSplit = true`** |
| RIGHT | `Notifications` → `AIAssistant` → `Database` → `Gradle` → `Maven` | `Notifications` 同样 `weight = 0.25` + COMBO |
| BOTTOM | `Version Control` → `Problems` → `Problems View` → `Terminal` → `Services` | 底部 stripe 归左竖条下组（第 6 档） |
| TOP | —— `addPlatformDefaultsV1/V2` 都对 TOP 抛 `UnsupportedOperationException` | New UI 没有顶竖条，实测也证实只有左右两条 |

三条能直接用的推论：

1. **`order` 的出处找到了**：`build()` 在 `:233-236` 按 stripe 内下标写 `window.order`，所以"格子里的先后"
   就是上面这张表的声明顺序；不在表里的窗口 `order` 留 -1，被 `StripeActionGroup.kt:104` 当 10 处理排到后面。
2. **第 4 档实测的上组 4 枚按钮对上了 3 枚**：`folder` = `Project`、`commit` = `Commit`、第 4 枚
   "树形"= `Structure`——而分隔线正落在第 3、4 枚之间（盒 161..172），与 `Structure.isSplit = true`
   精确吻合（第 6 档"在第一个 split 按钮之前画一枚"）。剩下第 3 枚（`changes` 样子）不是平台默认，
   是 IDEA 自己往 LEFT stripe 追加的，仍归缺口 5 待证。
   **→ 本条末句已由第 8 档结案**：IDEA 没有往 LEFT 追加任何东西，第 3 枚 = `Pull Requests`，
   来自 `vcs-github` 的描述符注册而非 layout 默认表。
3. **缺口 4 有解了**：`Services` 在平台默认里是 **BOTTOM** anchor，不是右侧。所以 keyide 把
   `Targets` 挂在右竖条（`layout.rs:14`）与 IDEA 的默认布局冲突；改名成 services 之前先按这条
   把 anchor 归位，否则右竖条会多出一枚 IDEA 默认没有的按钮。

`ToolWindowDescriptor` 的字段（`:314-323`）同时给出了注册表该建模哪些维度：`id` / `anchor` /
`isVisible` / **`isShowStripeButton`** / `weight` / `contentUiType` / `isSplit` / `sideWeight`。
其中 `isShowStripeButton` 就是 `⋯` 可见性判据（第 6 档）里"未上竖条"的那个开关，而 V2 默认表里
没有一条把它设成 false——这解释了为什么 `⋯` 在 IDEA 里出现但成员集合要从**插件注册点**继续找。

**第 8 档：`⋯` 的成员集合与左竖条第 3 枚（切片 4c 取数，2026-12-14 深夜）**

沿着"从插件注册点继续找"走到底，六步取证，前四步都是只读扫描：

1. **静态注册面**：`.scratch/toolwindow_registry.py` 扫本机 IDEA 安装目录全部 jar 的 `META-INF/*.xml`，
   得到 47 条 `<toolWindow>`、**44 个不同 `(id, anchor)`**，按 left 9 / right 15 / bottom 19 / 未写 1 分组
   （清单落 `.scratch/toolwindow-registry.txt`）。left 那 9 条：`air.threads`、`Backup and Sync History`、
   `Bookmarks`、`Commit`、`Commit_Guest`、`Merge Requests`、`Project`、`Pull Requests`、`Structure`。
2. **`hideStripeButton()` 零调用**：全量 2041 个 jar 的 `.class` 常量池里搜这个名字，**只有 2 个命中，
   且都是定义方本身**（`DefaultToolWindowDescriptorBuilder` 的接口默认实现 + 它的 `...Impl`）。
   ⇒ 没有任何 bundled 插件在默认布局里静态声明"这块不上竖条"，第 7 档末尾那句推断到此坐实。
3. **IDEA 自己的 provider 反编译**：注册点在 `idea-ide-customization-plugin`，类不在外层 jar 而在
   嵌套的 `lib/modules/intellij.idea.ide.customization.jar`；dump `IDEADefaultToolWindowLayoutProvider`
   常量池得到 `buildV2Layout` 只做 `getBottom().addOrUpdate("CMake")` 与 `getRight().addOrUpdate("Meson")`，
   **完全没有 LEFT**。⇒ 推翻第 7 档推论 2 末句"IDEA 往 LEFT 追加了第 3 枚"。
4. **描述符注册本身就会上条**：`ToolWindowManagerImpl.kt:789-805` 用 EP 自己的 anchor 造
   `RegisterToolWindowTaskData` 直接 `registerToolWindow`，再 `getStripeFor(anchor, sideTool).revalidate()`；
   `RegisterToolWindowTask.showStripeButton` 默认 true（`toolwindow.kt:134`）。
   ⇒ 插件启用 + `anchor="left"` + 窗口可用，就占一格，不需要 layout 默认表点名。
5. **可用性用本机事实判**：`programs` 仓库 `git remote -v` = `github.com/Key-rs/programs` ⇒ `Pull Requests`
   可用而 `Merge Requests`(gitlab) 不可用；`disabled_plugins.txt` 只禁 `com.intellij.air`、
   `com.intellij.cidr.lang`、`com.intellij.ml.llm` ⇒ `air.threads` 与 `AIAssistant` 根本不注册。
6. **实时画面复核**：用 Computer Use 被动抓取运行中的 IDEA 窗口（1386×993，只截图、不激活、不注入输入；
   `PrintWindow` 对 JetBrains 窗口返回 0，这条路才拿得到无损画面）。左竖条上组 =
   `folder`(选中块) / `commit` / **分支+箭头** / 分隔线 / `structure` / `⋯`。第 3 枚与 Lucide
   `git-pull-request` 同形，可排除 `Bookmarks`(书签绶带) 与 `Backup and Sync History`(云)。

⇒ **结案：左竖条第 3 枚 = `Pull Requests`**，已进 `panels::SPECS`（`name = "pull-requests"`）。
图标早先取 Lucide `GitPullRequest` 作语义等价物，2026-12-15 用户指令后改为提取 JetBrains 本体：
`GithubIcons.PullRequestsToolWindow` 是 `load(expuiPath, path)` 双路径加载、expui 优先 ⇒
`org/jetbrains/plugins/github/expui/pullRequests_dark.svg`。补上这格后分隔线自动落到
IDEA 的位置，4d 遗留的"差一格"不需要改代码就消掉。

`⋯` 这一侧新拿到四条规格，但都指向同一个缺口：

| 对象 | 源码事实 | 出处 |
| --- | --- | --- |
| 归属侧 | `moreButton` 默认 **LEFT**，且只在 `!= LEFT` 时才写进 XML ⇒ 默认形态下**只有左竖条**带 `⋯`，第 6 档"挂在哪条"的疑问结案 | `ToolWindowManagerState.kt:31,68,101-102` |
| 成员判据 | 跳过条件是**四真**而非三真：`shouldSkipShown && isShowStripeButton() && isAvailable() && isStripeButtonShow()`；遍历的是 `manager.getToolWindows()` 全量、**不分 anchor** ⇒ `⋯` 是整帧一份全局清单，不是每条竖条各一份 | `ToolWindowsGroup.java:47-76`（跳过在 :52） |
| 按钮可见性 | 同一份清单**非空**即 `isEnabledAndVisible = isVisible = true`，另需 `getMoreButtonSide() == side` | `MoreSquareStripeButton.kt:132-151` |
| 弹层 | `createActionGroupPopup`，`minPopupWidth = JBUI.scale(300)`，落点 `RelativePoint(toolbar, Point(toolbar.width, moreButton.y))`（左侧条往右展开）；按钮图标 `Actions.MoreHorizontal` 折算到 stripe 图标尺寸 | `ShowMoreToolWindowsAction`，`MoreSquareStripeButton.kt:104-127` |
| `isStripeButtonShow` | = `idToEntry.get(id)?.stripeButton != null`——问的是**组件在不在**，纯运行态；用户"从侧栏移除"(`:1222`) 与布局恢复兜底(`:1864`) 都会翻它 | `ToolWindowManagerImpl.kt:1094-1101` |

顺带把 `secondary` 的语义钉死，免得后面误用：`sideTool = bean.secondary || bean.side`
（`ToolWindowManagerImpl.kt:794`）只喂给 `info.isSplit`（`DesktopLayout.kt:46`），而 LEFT/RIGHT 的
`getStripeFor` 忽略 `isSplit`（只有 BOTTOM 用它选条）。所以 `secondary="true"` 的 `Bookmarks`
**不会因此掉出竖条**——它缺格另有原因（`condition` / `shouldBeAvailable` 挡在注册那一步，
`ToolWindowManagerImpl.kt:770`），不能拿"secondary 就是不上条"当依据。

**4c 的处置**：机制侧已经全 spec 化（侧、位、判据、弹层尺寸都有出处），但成员集合是运行态派生量——
静态扫描能证"注册了 44 个、上条的只有个位数"，证不到"此刻哪些注册了却没有 stripe 组件"。
keyide 的注册表里每块非 center 面板都占一格，按 IDEA 自己的规则 `⋯` **就该是隐藏的**；要让它出现，
必须往表里塞一块"注册但不上条"的面板，而那是 IDEA 画面里没有的东西，违反"一模一样"。
所以按钮体仍不画，落地条件写在这里：注册表一旦出现 `rail-less` 面板（接真实书签/通知/学习路径模型时），
`Slot::More` + `dropdown_menu` 一并做，规格照上面这张表抄。

**第 9 档：停靠区尺寸是占比不是像素（切片 5 取数，2026-12-14 深夜）**

原先 `layout.rs` 里那三个数（左 240 / 右 220 / 底 180）和 `app.rs` 的 900×560 都是"看着差不多"，
没有第 1 档来源。查下来平台的口径根本不是像素：

| 事实 | 源码 |
| --- | --- |
| LEFT/RIGHT 每条默认 `weight = 0.25f`（V2 表里 Project/Structure 与右侧五条都这么写） | `defaultToolWindowlayoutProvider.kt:277-300` |
| BOTTOM 那五条**没写 weight**，于是落到 `DEFAULT_WEIGHT = 0.33f`（描述符 builder 的初值也是它） | `WindowInfoImpl.kt:35`、`DefaultToolWindowDescriptorBuilderImpl` |
| 换算算式：`LEFT/RIGHT -> (rootPane.width * weight).toInt()`、`TOP/BOTTOM -> (rootPane.height * weight).toInt()`——**乘的是所在轴，且截断不是四舍五入** | `ToolWindowPane.kt:345-375` |
| weight 为 0 或 ≥1 时先归一到 `DEFAULT_WEIGHT` / `1 - DEFAULT_WEIGHT` | `ToolWindowPane.kt:86-92` |
| 用户拖动后 weight 被实测比例覆盖并写进 layout state——那是运行态，默认表只取初值那一档 | `ToolWindowManagerDecorators.kt:170-190` |
| rootPane 尺寸还没定（为 0 或即将最大化）时**推迟到 resize 再重试**，不拿脏值算 | `ToolWindowPane.kt:352-362`（`UIUtil.runOnceWhenResized`） |

`rootPane` 这一项要单独说清，它决定"乘的是哪个高度"：`ToolWindowPane` 里没有同名成员，
`rootPane` 解析到继承自 `JComponent` 的 `getRootPane()`（本文件 import 里没有任何同名扩展属性），
也就是 Swing 的 `JRootPane`；而状态栏是挂在 `contentPane` 的 `BorderLayout.SOUTH`
（`ProjectFrameHelper.kt:353`），`contentPane` 又正是 `rootPane.contentPane`（`:158`）。
⇒ **`rootPane.size` = 整个窗口客户区**，含标题栏与状态栏，不是"编辑区那块"。

gpui 侧同口径可核对：Windows 的 `logical_size` 来自 `WM_SIZE` 的 lparam（客户区宽高，
`gpui_platform_windows-0.3.0/src/events.rs:240-241`），`bounds()` 与 `content_size()` 都返回它
（`src/window.rs:210,255`）。所以 `window.bounds().size` 就是平台那句 `rootPane.size` 的等价物。

**落地**：`layout::dock_weight(placement)` 存比例、`dock_size_for(placement, content)` 按轴乘权重后
`.floor()`（对齐 `.toInt()` 的截断），像素常量全部删掉。`apply_default` 改成**由调用方递尺寸**而不是自己读
`window.bounds()`——因为我们同时给窗口设了默认尺寸，而那次 `Window::resize` 是异步的
（`Window::resize` → 平台只往执行器丢一个 `SetWindowPos`），建窗当期读到的仍是系统初值。
平台在同一个位置靠 `runOnceWhenResized` 重试，这里靠"把目标尺寸直接递进去"达到同样效果。

**运行时对拍**（干净 `KEYIDE_CONFIG_DIR`，无损 PNG `.scratch/dock-size-1384.png`，不入库）：
客户区 1384×992，`floor(1384×0.25)=346`、`floor(992×0.33)=327`。存档里三个 `size` 正是
346 / 346 / 327；画面上的分界线：竖线在 x387..388 与 x996..997（左栏 42→387、右栏 997→1342 各 346），
横线在 y633..634，到状态栏上沿 y960 正好 327。占比、轴、截断三件事同时对上。

**顺带结掉的一条默认值**：窗口最小尺寸 `app.rs` 用的是 360×240，出处见下面 §5 切片 5；
默认尺寸 1384×992 是 2026-12-14 只读枚举量到的用户当下那个 IDEA 窗口客户区（外框 1400×1000、
`GetDpiForWindow`=96、`IsZoomed` 假）。Windows 建窗走 `CreateWindowExW(..., CW_USEDEFAULT, ...)`
（`src/window.rs:558-566`），`WindowOptions::window_bounds` 只在外报时被读，所以默认尺寸只能在
建窗后用 `Window::resize` 落——实测 keyide 外框 1400×1000、客户区 1384×992，与 IDEA 一致。
360×240 那一档的目视结论：不崩、竖条不重叠，但左栏会占满、底栏被挤出视野、编辑区宽度归零——
这是 gpui-kit 停靠区的收缩行为，登记为缺口 7，不在本轮改。

**第 10 档：面板头那条带（切片 6 取数，2026-12-15）**

IDEA 的工具窗口头部是 `ToolWindowHeader`（Swing 侧一条 41 高的带，里面要么只画 label，要么画一整排
`HeaderTab`），库对应物是 `tab_panel.rs` 的标题行 + `Tab` 组件，两处尺寸都是写死的。取数表：

| 事实 | 出处 |
| --- | --- |
| 带高 **41**，且含底沿那条 hairline | 主题没写，落 `JBUI.CurrentTheme.ToolWindow.defaultHeaderHeight() = 41`（`JBUI.java:1200`，键名 `headerHeightKey()` 在 `:1197`）；实测独立命中 y43..83 整 41 行 |
| 标题左内缩 **12** / 右 **16** | 主题没写，落代码默认 `insets(0, 12, 0, 16)`（`JBUI.java:1205`）；左值实测命中：文字起点 x53 = 竖条 41 + 12 |
| 标签左右内缩 **12** | 主题没写，落新 UI 代码默认 `insets(0, 12)`（`JBUI.java:1153`，旧 UI 才是 8）；两值形式按 JBInsets 展开成 0,12,0,12 |
| 下划线高 **3** | **仅旧 UI 的 `JBDefaultTabPainter` 适用**：主题没写，落 `DefaultTabs.UNDERLINE_HEIGHT = 3`（`JBUI.java:612`）。`EditorTabs.underlineHeight = 4` 是编辑区标签的另一套键，别抄串；当前 IDEA 新 UI 不调用这条旧绘制器 |
| 下划线圆角 `underlineArc = 4` 是**直径** | **仅旧 UI 适用**：主题没写，落 `JBUI.java:1149`。旧 UI 链路 `JBDefaultTabPainter.kt:79` → `GraphicsEx.kt:17`（形参叫 arcRadius 是误导）→ `RectanglePainter2D.java:210` 直接塞进 `RoundRectangle2D.Double(..., arc, arc, ...)` 的 arcWidth；当前 IDEA 新 UI 不调用这条旧绘制器 |
| **四角全圆**，不是只圆上两角 | **仅旧 UI 适用**：同上，`RoundRectangle2D` 四个角用同一个 arc。当时除二发生在 `theme::underline_radius`；当前实现已删除该令牌与换算 |
| **旧 UI 只有选中那一格有线** | `JBDefaultTabPainter.kt:62-71`：只有 `paintSelectedTab` 会调 `paintUnderline`（`:73-86`）。当前 IDEA 新 UI 走 `IslandsTabPainter.paintUnderline`，而后者是空函数，因此工具窗口标签条一个像素都不画，见缺口 15 |
| 线宽 = **整格宽**，内缩只缩文字 | **仅旧 UI 适用**：`underlineRectangle`（`:92-96`）取的是 tab rect 的 x 与 width，不减 insets；新 UI 没有这条线 |
| 头部标题与标签文字 **#D1D3D9** | 查询点 `JBColor.namedColor("DefaultTabs.underlinedTabForeground", UIUtil.getLabelForeground())`（`JBUI.java:640`，`ToolWindow.HeaderTab.*` 在 `:1117` 转调它）；两份成品主题都没写，于是落通配段 `ui.*.foreground` = text-default → gray-130。实测印证：标题笔画最亮像素 (217,216,224)，JPEG 对细笔画有提亮 |
| 失焦时**只有底色与描边变**，文字色/hover 沿用常态 | `ui.alt` 段只有四条 ToolWindow 键；补值就是造东西，由 `unread_keys` 守卫兜着。新 UI 没有下划线，所以这里不再列下划线；而且 `alt` 实际由设置项控制，不跟窗口焦点，见缺口 14 |
| 基准字号 **13**（无主题键） | 扫本机 476 个 jar 的 9 份成品主题，`defaultFont` 与 `Label.font` 零命中，`LafManagerImpl.patchLafFonts` 只在用户改过字体时才写回。13 是实测标定：segoeui@13 渲染三条拉丁文本的墨迹包围盒对上截图 (13,77)/(10,49)/(10,41)，中文墨迹高 12 对上微软雅黑@13。故按 §12 加 `keyide.` 前缀 |

**为什么必须接管而不是顶掉**：库的标题行 `.h(px(30.))` 在 `tab_panel.rs:473`，是 `TabBar` 组件 `render`
内部构的 div，不经过调用点样式链，`refine_style` 顶不到；下划线在 `Tab` 组件里是 `rems(...)` 硬编码 +
bottom border 画线，同样接不住令牌；而真正画这两块的 `render_tabs` / `render_title` 是 `TabGroupSkin` 的
inherent 私有方法，向下转型也拿不到。所以走库留的公开接缝 `DockArea::with_renderer` →
`DockAreaRenderer::tab_group_renderer()` → `TabGroupRenderer::render_tab_bar()`，**整条带自绘**，
其余钩子（frame / center_frame / split_frame / render_split_handle / render_dock / build_placeholder
以及 `KeyideTabGroup` 的 frame / content_frame）全部原样转发给库的 `DockSkin` / `TabGroupSkin`——
`frame` 尤其不能省，`ToggleZoom` 与 `ClosePanel` 两条 action 就挂在库的 `tab-panel` 上（`:841`）。

**接管之后这两个开关变空转**（已从 `Workspace::new` 删掉，取证写在该处注释）：`close_button_visible`
的唯一读点是 `tab_panel.rs:651`，`toggle_button_visible` 的读点是 `dock_toggle_button`，只被
`render_title`（`:451`）与 `render_tabs`（`:562`）调——都在不再走的那条路径里。也就是说自绘的这条带
本来就不画 ×、也不画 gpui-kit 自加的"收起相邻停靠区"箭头（后者是当初显式关掉的，IDEA 没有这个东西）。

**单面板画标题、多面板画标签**：库用 `panel_style() == TabBar` 这个开关决定（`tab_panel.rs:263`），
IDEA 没有这个开关，`ToolWindowHeader` 在组里只剩一块可见面板时只画 label。本项目按实测写死这条规则，
并把面板自己的 `Panel::title_bar() == false`（自带外壳的面板）作为唯一的关闭条件。

**41 + 1 描边不会变成 42**：`h(px(41.))` 配 `border_b_1()` 总高仍是 41，且子元素落在 content box、底沿自动
让出那 1 像素——和 Swing 侧 `ToolWindowHeader` 的 insets 语义一致。**2026-12-15 探针复核**：把这条边框临时改成
`border_b_2()` 再跑 `the_header_band_takes_the_theme_height_not_the_library_thirty`，量到的盒高**还是 41**，
所以纵轴上这条边框确实画在盒内。原先这里写作"taffy 默认 `BoxSizing::BorderBox`（gpui 0.3.0 全程没设置过它）"
当机制解释——那句话在横轴上站不住：切片 6b 实测同一套 div 加一条侧边框，盒宽从 41 变成 **42**（下面"这一跑抓到的
偏差"）。两条都是量出来的现象，机制由什么决定没查，所以这里只记现象、不写因果。至于"与 IDEA 实测
y43..83 含 hairline 同口径"那半句已作废：无损图证明 y83 是编辑区标签条的下沿，见缺口 10。

**切片 6 运行时对拍（2026-12-15，`.scratch/header-check.png` = `tools/grab_window.py` 取的无损客户区图，不入库）**

起了一次干净配置的实窗（`KEYIDE_CONFIG_DIR` 指到 `.scratch/cfg-header`，无存档 → 走默认布局），逐列扫描。下表的四行蓝线数据是当时实现的取证记录，保留用于追踪实现漂移；**当前 IDEA 新 UI 已确认不画工具窗口标签下划线，见缺口 15，不能再拿它当目标契约**：

| 量什么 | 当时的实现契约 | 实测 | 当前判读 |
| --- | --- | --- | --- |
| 头部带高（含底沿 hairline） | 41 | 列 x200 游程：y43..82 = 40 行 #191A1C，y83 = #26282C | **41 行整**，六列同结论，边框画在盒内这条在真窗口里成立；**IDEA 侧的同口径说法作废旧实测**（下一档无损复核：y83 那条是编辑区标签条下沿，见缺口 10） |
| 竖条宽 | 41 | 行 y60：x36..40 = #26282C，x42 起 = #191A1C | 底色未回退。x41 另有一条 1 像素竖线，见下面"这一跑抓到的偏差" |
| 标题文字左落点 | 带左沿 + 12 | 墨迹从 **x53** 起 | 41 + 12 = 53，命中 `ToolWindow.Header.labelLeftRightInsets` 左值 |
| 下划线色 | `#4A88C7` | y80/81/82 三行采样全为 (74,136,199) | 当时实现与 `JBColor` 暗档精确相等；IDEA 无损图面板头带零命中，现已删除，见缺口 15 |
| 下划线高 / 贴底 | 3，压带底沿 | y80..82，带底沿 y83 | 当时实现符合旧 UI 公式；新 UI 无此线，当前回归测试反向断言不存在 |
| 下划线宽 = 整格 | 一格宽 | x41..90 满色，x91 = #365A80 半覆盖 | 当时实现铺满整格；x91 的抗锯齿来自已被删除的旧 UI 圆角路径，新 UI 无此线 |
| 只选中格有线 | 未选中的格不画 | 第二格（文字 x103..129）底部三行无蓝 | 当时只验证了旧 UI 的选中格分支；当前测试 `two_panels_turn_the_band_into_tabs_without_any_underline` 反向断言所有格都不画线 |
| 底 dock 同一条带 | 41 | y634..672 填充 + y673 描边，蓝段 x388..437 同色同高 | 上/下两处当时走同一段代码；41 高仍有效，蓝段属于已删除的旧 UI 下划线 |

**这一跑抓到的偏差 → 缺口 9 已结案（2026-12-15 同日，见下面的"IDEA 无损复核"）**：x41 那条贯穿整个 dock 高度（y43..959）的
**#424447 竖线**不是面板头画的，也不是库的 `frame` / `split_frame`（`dock.rs:53` 那条 `split_frame` 底色是 `tab_bar` = #171717，
量到的 #424447 对不上）。它是 `chrome::rail::column` 自己加的 `.border_r_1()`（右竖条对称地有 `.border_l_1()`），
边框色取 `rail.separator` = `ToolWindow.Stripe.separatorColor` = `white/13`——#424447 正是它叠在 #26282C 上的合成值。
这条键的**出处只覆盖格与格之间那条 24×1 的水平分隔线**（切片 4d），借来描竖条外沿没有任何依据；副作用不止多一条线：
外沿描边把竖条盒撑到 42 宽，整块停靠区右移 1 像素。已删，复验数据见下一档。

**IDEA 无损复核（2026-12-15，`.scratch/idea-lossless-2026-12-15.png` = `tools/grab_window.py 'idea64.exe'`，1384×992 客户区，不入库）**

先前 §2.5 的 IDEA 数值多取自 JPEG 派生图，这次第一次拿到 IDEA 的**无损**客户区，逐条复核：

| 量什么 | 结果 | 判读 |
| --- | --- | --- |
| 竖条宽 | 行 y400：x36..40 = #26282C，x41 = #191A1C | **41 列整**，与 `keyide.stripe.width` 一致，无损再证一次 |
| 竖条与工具窗口之间有无亮线 | x41 列在 y52..621 连续 **570 行 #191A1C**，整列比两侧亮 >40 的行只有 y975..982（状态栏一带） | **没有亮线**。缺口 9 的 border 因此删除 |
| 头部带高 | 无法从颜色边界读：IDEA 的面板底色与头部带**同为 #191A1C**，y43..87 一路连续 | 41 这个数只有源码出处（`JBUI.java:1200`），实测那格"y43..83 含 hairline"**读错了对象**——量到的是编辑区标签条的下沿（列 x700/x1000 在 y83 有 #26282C，x492..503 是 dock 与编辑器之间的窗口底色缝） |
| 头部下沿有无描边 | 列 x45 / x52 / x486（都在 dock 内、选中行块之外）y80..95 全是 #191A1C | **没有底描边**。我们画的 `border_b_1` = `ToolWindow.Header.borderColor` 落点存疑，登记为缺口 10 |
| y88 那条 #33353B | 只在 x53..478 出现，高 24 行 | 是**文件树选中行的色块**，不是分隔线，别当描边抄 |
| 面板形状 | 面板右沿 x492..503 露出窗口底色 #2E2C2D，角上是渐变过渡 | IDEA 的新 UI 把工具窗口画成**圆角浮层**，与编辑器之间留一条窗口底色缝。我们目前是直角无缝，登记为缺口 11 |

删掉 border 之后同法复验 keyide（`.scratch/rail-check.png`，同一份干净配置另起一跑）：x38..40 = #26282C、
**x41 = #191A1C**（亮线消失）、头部墨迹仍从 x53 起（41 + 12 未受影响）。当时的 keyide 仍画 y80..82 的 #4A88C7
下划线；这条旧实现后来已按缺口 15 删除，此句只保留当时的复验记录。

**第 11 档：头部带的底边线、右侧按钮与鼠标语义（切片 7 取证，2026-12-15）**

来源全部是 `_ref/intellij-community/platform/`（commit `7f5226889`），行号按该版本记。这一档同时结掉缺口 10
的"画在哪"与缺口 8 的"到底是什么东西"，但**不改代码**——两条改法各是一片。

*底边线（缺口 10 结案）*：绘制点是 `UIUtil.drawHeader`（`util/ui/src/com/intellij/util/ui/UIUtil.java:1474-1494`）——
底色 `ToolWindow.headerBackground(active)` 铺满，再按 `drawTopLine` / `drawBottomLine` 各画一条 `LinePainter2D`，
下线在 `height - 1`，线色 `ToolWindow.headerBorderBackground()`（`JBUI.java:1184-1186` = `ToolWindow.Header.borderColor`，
回退 `DefaultTabs.borderColor()`），整段先 `disableAAPainting`。所以**键没找错，是我们漏了它的条件**：
`ToolWindowHeader.paintComponent`（`toolWindow/ToolWindowHeader.kt:332-357`）在新 UI 下把 `drawBottomLine` 收成四选一——

| 条件 | 出处 | 我们这边的对应状态 |
| --- | --- | --- |
| `anchor == BOTTOM` | `:345` | 底 dock 该画；左/右侧栏不该画 |
| `windowInfo.contentUiType == TABBED && contentCount > 1` | `:346` | 就是"组里多于一块面板"，与第 10 档那条实测规则同源 |
| `toolWindow.hasTopToolbar()` | `:347`，实现 `ToolWindowImpl.kt:431` | M4 还没有"内容自带工具条"这个概念 |
| 内容滚动过（`SimpleToolWindowPanel.SCROLLED_STATE`） | `:343` | 同上，无滚动语义 |

任一为真才画，且还能被选中内容的 client property `HideHeaderBottomLine` 再否决（`:350-352`，常量在
`ToolWindowContentUi.java:105`）。IDEA 的 Project 面板 = LEFT + 单内容 + 无顶工具条 + 未滚动 ⇒ **四条全假，
不带底线**，这与无损图"带内 y80..95 全是面板底色"完全吻合，第 10 档那条实测偏差由此解释干净。顺带两条同族事实：
顶线也不是恒画（`headerNeedsTopBorder`，`InternalDecoratorImpl.kt:211`，并且它 +1 进 `getPreferredSize`，
`ToolWindowHeader.kt:376-382`）；`isNewUi` 时 header 自己的 `border` 是 `JBUI.Borders.empty()`（`:250-252`）。

*右侧那排按钮不是标签部件，是一条 ActionToolbar（缺口 8 的机制）*：`ToolWindowHeader.kt:128-214` 建
`ActionToolbarImpl(ActionPlaces.TOOLWINDOW_TITLE, …, true)`，`NOWRAP_STRATEGY` + `isReservePlaceAutoPopupIcon = false`，
新 UI 下边框取 `JBUI.Borders.empty(headerToolbarLeftRightInsets())`（`:195-197`；键
`ToolWindow.Header.toolbarLeftRightInsets`，代码默认 `insets(0, 12, 0, 8)`，`JBUI.java:1208-1209`），旧 UI 才是 `empty(2, 0)`。
成员由 `getChildren` 现算（`:137-171`）：

| 成员 | 出处 | 图标 |
| --- | --- | --- |
| `TabList` | `:162`，任何分支都在 | 未查（本轮不画它） |
| 内容自带动作 + `Separator` + `closeCurrentContentAction` | `:150-159`，仅新 UI 且 `SingleContentLayout` | `CloseCurrentContentAction`，`SingleContentLayout.kt:92` |
| `commonActionsGroup` = `DockToolWindowAction` + `ShowOptionsAction` + `HideAction` | `:127` | `HideAction` 显式 `AllIcons.General.HideToolWindow`（`:440`）、文案 `tool.window.hide.action.name`（`:441`）；`ShowOptionsAction` 用 `copyFrom(gearProducer.get())`（`:421`），所以 `⋯` 的图标就是 gear 组那条 |
| 整体裁掉：`HIDE_COMMON_TOOLWINDOW_BUTTONS` 为真只剩 `TabList` | `:141-147`、`:163-165`，常量 `InternalDecoratorImpl.kt:104` | — |
| 有项目选择器行时不挂 `commonActionsGroup` | `:166-169` | — |

（本表两行的"图标"栏已由下面**第 12 档**的完整成员表取代：`TabList` 不是"未查"，`ShowOptionsAction` 是竖三点
⋮ 而非 `⋯`，`HideAction` 的图标是横杠而非 `×`。）

关键的一条：**这排按钮默认不显示**。`InternalDecoratorImpl.updateActiveAndHoverState`（`:1067-1078`）把 header
toolbar 与 `contentUi.tabToolbar` 一起走 `AlphaAnimated.alphaContext.isVisible =
showsHeaderIconsAlways() || isWindowHovered || header.isPopupShowing || toolWindow.isActive`；而
`showsHeaderIconsAlways()`（`:1085-1093`）= `decorator 宽 < JBUI.scale(120)` 或 新 UI 关闭时……精确地说，只有
`isNewUi && !AdvancedSettings("ide.always.show.tool.window.header.icons") && 组件没有 DontHideToolbarInHeader`
（`ToolWindowContentUi.java:101`）三条同时成立才启用"hover 才显形"这套动画。这就把无损图里带右端 x92..496
**零墨迹**解释清楚了：那一刻既不悬停也不激活。弹层开关还会反向驱动它（`ToolWindowHeader.kt:93-97`、`:113-118`）。

*鼠标语义*：`UIUtil.isCloseClick`（`UIUtil.java:1855-1858`）= **`BUTTON2` 或 `BUTTON1 && shiftDown`**——中键与
Shift+左键等价，不是只有中键。挂在两处，语义不同：

| 落点 | 出处 | 行为 |
| --- | --- | --- |
| 标签条 | `ToolWindowContentUi.java:535-542` → `processHide`（`:748-760`） | `canCloseContents() && content.isCloseable()` ⇒ `removeContent`；否则内容只有一块时 ⇒ `hideWindow` |
| 头部空白 | `ToolWindowHeader.kt:224-247` | alt 按下 ⇒ `fireHidden`（只收这块）；否则 ⇒ `fireHiddenSide`（整侧收起）；非 close-click ⇒ `fireActivated` + `requestContentFocus` |
| 双击 westPanel | `ToolWindowHeader.kt:254-265` | `manager.setMaximized(取反)`，最大化/还原这块工具窗口 |
| 右键 | `:226-229` 直接放行 popup，弹层入口是 `showOptionsMenu`（`:389-403`，place `ActionPlaces.TOOLWINDOW_POPUP`） | — |

*标签上的 `×` 与主题键的否定证据*：`DefaultTabs` 在 JBUI 里**总共只有 9 条键**（background / borderColor /
hoverBackground / inactiveColoredTabBackground / inactiveUnderlineColor / underlineColor / underlineHeight /
underlinedTabBackground / underlinedTabForeground），没有任何 close 类键；全 `platform/` 扫
`hoverCloseIcon|closeButtonSize|tabsCloseButton` **零命中**；ManyIslandsDark 与 expUI_dark 的 `ui` 段里连
`DefaultTabs` 块都不存在。所以第 10 档那句"平台侧是 `DefaultTabs.hoverCloseIcon` 一类"是**无出处的猜测，作废**。
真实的关闭钮是动作按钮：图标名 `AllIcons.Actions.Close` / `AllIcons.Actions.CloseHovered`
（`JBTabsImpl.kt:1333-1339`，那条路径是隐藏标签列表用的），标签内联钮是 `InplaceButton` +
`info.tabLabelActions`（`TabLabel.kt:143`），hover 才显形的开关是 `JBTabsPresentation.setTabLabelActionsAutoHide`
（`JBTabsImpl.kt:3076-3082`，默认 false，platform 内没有任何地方给工具窗口置 true）。
按 §2.4 的图标边界，这些 `AllIcons.*` 只记名字与尺寸，不提取 SVG。

**切片 7a 落地与运行时对拍（2026-12-15，`.scratch/header-7a.png` = 干净 `KEYIDE_CONFIG_DIR` 起实例后
`tools/grab_window.py 'debug\keyide.exe'` 的无损客户区图，不入库）**

改法只动 `dock::skin.rs`：那条线从 `border_b_1` 换成**按条件挂载的一枚绝对定位子元素**
（`HEADER_LINE_ID` = `panel-header-bottom-line`，`.absolute().left_0().bottom_0().w_full().h(1)`），
带盒改用 `.pb(HAIRLINE)` 把最后一行留给它——padding box 含 padding，所以线落在与旧 border 同一行，
带高 41 与当时实现的下划线锚点 y80..82 都不动。门的形状照 `ToolWindowHeader.paintComponent:342-353`
里 M4 能建模的那两条：`anchor == BOTTOM` 恒真、中心区恒真、左/右栏看"组内可见面板数 > 1"。
归属查询是自建的两行（库里的 `placement_of_node` 私有、`DockSkin::shared()` 与 `SkinShared::area()`
都是 `pub(crate)`），用公开的 `DockArea::layout(placement)` + `PaneTree::find_node(node)` 遍历四块区域反查，
弱句柄从 `Workspace::new` 的构造闭包 `cx.weak_entity()` 带进渲染器。

| 量什么 | keyide 实测 | IDEA 无损图同口径 | 判读 |
| --- | --- | --- | --- |
| 右栏（`Targets` 单面板）带内 | y43..83 连续 **41 行 #191A1C**，y84 起内容 | 左栏 x41..390 的 y41..94 **零** `#26282C` 像素 | 单内容不画线，两边一致。带高仍是 41，证明关掉线没动布局 |
| 左栏（`Project`+`Structure` 两格）带内 | y43..82 底色、**y83 = #26282C**；当时选中标签下划线仍 y80..82 = #4A88C7 | **无无损图印证**：手头的 IDEA 抓图（无损 1384×992 与旧 JPEG 1872×1080）左栏都是单内容态 | 多于一块面板 ⇒ 画底线，出处只有 `ToolWindowHeader.kt:346` 那条 `contentCount > 1`。等 IDEA 摆两格再补像素档；旧下划线现已按缺口 15 删除，不影响底线判断 |
| 底栏（`Build`+`Terminal`）带内 | 带 y633..673 = 41 行，**y673 = #26282C** | 源码 `anchor == BOTTOM` 恒真，无损图那一刻底栏没开 | 恒画，与栏位无关 |
| 中心区（`Editor`）带内 | y43..82 底色、**y83 = #26282C** | 中心 x391..1341 在 **y83 有 843 个 #26282C**（缺口是活动标签的下划线压过去） | 线色与线位逐像素相同 |

线色 `#26282C` 就是 `ToolWindow.Header.borderColor` 解析值，与 IDEA 无损图同值，这一格不需要新令牌。
一处几何事实顺手钉死：底栏那条带的第一行 y633 被区域分隔线盖住（实测是 #262626 而非 #191A1C），
和顶栏 y42 同一现象——**分隔线画在带之上**，不是带高不同。

**待议（未做，不算本片偏差）**：平台那 1 像素线不参与布局（`drawHeader` 先铺满 `height` 再在 `height-1`
画线），我们现在是用 `.pb(HAIRLINE)` 把内容区压到 40 行。这保住了当时旧 UI 下划线锚点 y80..82，但语义上内容区
比 Swing 少 1 行。下划线已按缺口 15 删除，因此待议内容收窄为：要不要让标签内容占满 41 行；若改，需重新验证底线与内容落点，单独一片再定。

**第 12 档：头部工具条成员的图标名与尺寸（切片 7d 取证，2026-12-15）**

来源 `_ref/intellij-community/platform/`（commit `7f5226889`）、`.scratch/idea-lossless-2026-12-15.png`、
`gpui-kit/crates/assets`。纯取证，未改一行生产代码。这一档把缺口 8 剩下的"图标名与尺寸"补齐，同时
**推翻第 11 档成员表的三处**（见末列）。

先钉一条静止态实测，免得后面被当成"该画而漏画"：无损图左栏头部带（x41..492 逐行扫 y48..79 的非
`#191A1C` 像素）在带右端**零墨迹**，`updateActiveAndHoverState:1068` 的四个条件那一刻全假。所以本档的
图标与尺寸是 **hover 态 / 面板激活态**的画法，静止态什么都不画才对。

*成员表*：

| 按钮 | 可见条件（出处） | 新 UI 图标 | SVG 本体几何 | 文案键 | 对第 11 档的更正 |
| --- | --- | --- | --- | --- | --- |
| `TabList` | 任何分支都挂 `ToolWindowHeader.kt:162`，但 `update()` 按 `MorePopupAware.canShowMorePopup()` 定可见（`TabListAction.java:32-38`） | `AllIcons.Toolbar.Expand` = `expui/general/chevronDownLarge.svg`（`AllIcons.java:1446`） | 16×16；折线 `M12.5 5.75 L8 10.25 L3.5 5.75`（张口 9、深 4.5；根属性无 `stroke-width` ⇒ 1） | `action.TabList.text` = Show Hidden Tabs（`ActionsBundle.properties:1931-1932`） | "任何分支都在"要补一句：**只有装不下的隐藏标签时才现形** |
| `ShowOptionsAction` | 属 `commonActionsGroup`（`:127`、`:405-423`）；图标经 `copyFrom(gearProducer.get())`，gear 组新 UI 置 `AllIcons.Actions.More`（`ToolWindowImpl.kt:1033-1040`） | `AllIcons.Actions.More` = `expui/general/moreVertical.svg`（`AllIcons.java:120`） | 16×16；三枚 `r=1` 实心点 @cx 8、cy 3/8/13 ⇒ **竖三点 ⋮** | `show.options.menu` = Options（`IdeBundle.properties:1836`） | 第 11 档写的 `⋯` **方向错了** |
| `HideAction` | 属 `commonActionsGroup`；`update()` 恒 `isEnabledAndVisible(true)`（`:430-432`） | `AllIcons.General.HideToolWindow` = `expui/general/hide.svg`（`AllIcons.java:590`） | 16×16；一条居中横杠，x1.5..14.5 长 13、y7.5..8.5 粗 1、两端圆头（`fill`，无 stroke） | `tool.window.hide.action.name` = Hide（`UIBundle.properties:61`） | **不是 `×`**：先前按"关闭钮"的直觉记成 ×，SVG 是一条减号形横杠 |
| `DockToolWindowAction` | **`type == FLOATING \|\| WINDOWED` 才 `isEnabledAndVisible(true)`**（`DockToolWindowAction.java:46-51`），停靠态压根不画 | `AllIcons.General.OpenInToolWindow`（`AllIcons.java:644`） | 16×16；`rx=1.5` 圆角框 x2.5..13.5 + 框内左下箭头（箭尖 5.5,10.5） | `action.DockToolWindow.text` = Dock（`ActionsBundle.properties:1181`） | 新增：M4 只有停靠态 ⇒ 这一枚**恒不出现**，不必为它准备字形 |
| `closeCurrentContentAction` | `:150-159`，仅新 UI 且 `SingleContentLayout`；`Separator` 同条 | 未查（属内容层，归 7b 之后） | — | — | — |

平铺机制一并记下来，它决定"到底能同时看见几枚"：`commonActionsGroup` 是 `DefaultActionGroup`，而
`ActionGroup.isPopup()` 读 `Presentation.isPopupGroup()`，`myFlags` 默认不含 `IS_POPUP_GROUP`
（`ActionGroup.java:94-96`、`Presentation.java:80,90,727-737`）⇒ **成员平铺进工具条**，不是收成一枚齿轮；
同时 `IS_DISABLE_GROUP_IF_EMPTY` 置位 ⇒ 子项全不可见时整组消失。所以非停靠态、无隐藏标签的常规一把只可能
看见 **⋮ 与横杠两枚**。

*尺寸链（20×18 的来路）*：

| 量什么 | 数值 | 出处 |
| --- | --- | --- |
| 图标本体 | 16×16 | SVG 根属性 `width/height/viewBox`；`AllIcons.java` 注释 `/** 16x16 */` 同口径。**陷阱**：`load(expUIPath, expUICacheKey, expUIFlags, classicPath, cacheKey, flags)` 第三个整数是 flags 不是尺寸（`AllIcons.java:16-22`） |
| 钮盒 | 20×18（@scale 1.0） | 图标 + `ActionButtonBorder({2},{1})`，水平工具条 ⇒ `Insets(1,2,1,2)`（`ActionButton.java:208`）叠加，见 `getPreferredSize:429-452` |
| 钮间视觉间隙 | 4 | 相邻钮各出 2 像素内边距 |
| `minimumButtonSize` | 不参与 | 本路径 `ActionToolbarImpl(place, group, horizontal=true, decorateButtons=false, customizable=true)`（`ActionToolbarImpl.kt:168-183`）且 `ToolWindowHeader` 不调 `setMiniMode` ⇒ 字段停在 `Dimension()` 0×0；`DEFAULT_MINIMUM_BUTTON_SIZE = 22×22` 只在 `setMiniMode` 那条路装（`ActionToolbar.java:79-82`）。第 11 档把构造第三参含糊记成"true"，**它是 `horizontal`** |
| 工具条整体 | 边框 `insets(0,12,0,8)` + 外层 gap 0 垂直居中 | `ToolWindowHeader.kt:195-197`（键 `ToolWindow.Header.toolbarLeftRightInsets`，默认见 `JBUI.java:1208-1209`）与 `:200-214`（`HorizontalLayout(0, CENTER)` 放 `BorderLayout.EAST`） |

*主题覆盖*：ManyIslandsDark 的 `ui` 段没有 `ToolWindow.Header.toolbarLeftRightInsets`、没有
`Button.DefaultIconsSize`、也没有 `ToolBar` 段 ⇒ 上面数值全走代码与 SVG，**这一档不需要新令牌**。
但 hover 态要用的键**已经备好在 `ui.ActionButton`**：`hoverBackground` / `pressedBackground` /
`hoverColor` / `pressedColor` / `focusedBorderColor` / `separatorColor`+`hoverSeparatorColor`；
`ui.alt` 段没有 ActionButton 覆盖，即窗口失焦时头部钮不换一套色。这条直接是 7b 的料。

*gpui-kit 侧有没有现成字形*（本表写在旧许可边界下；2026-12-15 用户指令改为"图标从 IDEA 安装包逐字节提取"后
**本表作废**，只留作旧决定的记录。7b 的头部按钮字形同样改从安装包提取，如 `AllIcons.Toolbar.Expand` 对应的
`expui/general/chevronDownLarge` 系条目，不再以本表为出处）：

| 要画的形状 | Lucide 候选（`IconName`） | 默认 107 枚包 | 备注 |
| --- | --- | --- | --- |
| 下折线 | `ChevronDown`（`chevron-down.svg`，24 格 `m6 9 6 6 6-6`） | ✅ 第 22 行 | 张口 12/24 = 0.50 vs JetBrains 9/16 = 0.56，略窄 |
| 竖三点 | `EllipsisVertical`（`ellipsis-vertical.svg`，`r=1` @cy 5/12/19） | ✅ 第 36 行 | 点距 7/24 = 0.29 vs 5/16 = 0.31，几乎同 |
| 居中横杠 | `Minus`（`minus.svg`，`M5 12h14`） | ✅ 第 65 行 | 长 14/24 = 0.58 vs 13/16 = 0.81，**明显偏短**，7b 目视判要不要改用 `w_full` 自绘一条 |
| 框 + 左下箭头 | 无同形。最近的 `ExternalLink`（第 38 行）方向相反；`square-arrow-down-left`、`app-window` 都不在默认包 | ⚠️ | 停靠态不画 ⇒ M4 用不上，真要做再按切片 4c 的扩展机制加进 `icon_assets!` |

顺带两条：`x.svg` **不在默认包**（只收了 `circle-x.svg`），而"头部那枚是横杠"这个更正正好让它变成不需要；
Lucide 是 24 格 `stroke-width="2"`、JetBrains 是 16 格 1，等比缩到同一渲染尺寸时 Lucide 线粗约 **1.33 倍**，
这个比例差留给 7b 目视判，本片不动 `theme::button_icon_token` 那套折算。

**第 13 档：面板体底色接到 `ToolWindow.background`（切片 8a，2026-12-15）**

面积优先重排期的第一片。判据不是观感而是**像素构成**：改前 keyide 的无损图里占屏 80.69% 的颜色是
`#0A0A0A`，而 IDEA 同尺寸（1384×992 客户区）同区域占 79.81% 的是 `#191A1C`。屏幕八成的像素涂错色，
头部那条 41 高的带子画得再准也换不来相似度——这一档改的就是那八成。

*令牌早就在表里，缺的是消费者*：`ToolWindow.background` → `tool-window-bg` → `layer-0-bg` → `gray-10`
= `#191A1C`，`ui.alt` 段的同名键 → `tool-window-bg-alt` → `gray-20` = `#212326`（这两条 ManyIslandsDark
真写过，见 §2.3）。`resolve.rs` 已经把它解成 `Header::panel_background`，`theme::tests` 也锁着值——
**但渲染路径没有一处读它**，所以画面上一切照旧由库的默认色决定。

*库究竟在哪涂的*：整块停靠区只有 `tab_panel.rs:848` 铺 `tokens.background`（暗色档 =
`default-theme.json:224` 的 `neutral-950` = `#0A0A0A`）。`PlaceholderPanel::render` 自己**不铺底**，
`split_frame` 铺的是 `tokens.tab_bar`（`dock.rs:76`，只在分缝处露出来），所以顶掉 frame 这一处就够。

*为什么叠一次就顶得掉*：gpui 的 `Styled::bg` 是 `self.style().background = Some(fill)` 的直接赋值
（`styled.rs:490`），后写覆盖先写；base 在 `tab_group.rs:699-716` 只往 renderer 交回来的 frame **外面**叠结构
（flex / size_full / overflow / track_focus），不再涂色。所以 `KeyideTabGroup::frame` 转发之后加一次
`.bg(令牌)` 即可——**不改库，也不动全局 token**：`tokens.background` 同时喂着 list / sidebar / accordion，
覆盖它会把一批没有取证的其他区域一起改掉（这片只做有出处的这一块）。

**一处反直觉的更正（差点照抄错）**：IDEA 无损图 y400 那条看着横贯整宽的 `#1F2024` **不是编辑区底色**——
它横向 x498..1342 连续，纵向却只有 y392..413 共 **22 行**，正好一行文本的行高，所以它是**光标行高亮**。编辑区的
底色与工具窗口体同为 `#191A1C`，旁证是 ManyIslandsDark 第 208 行 `editor-bg → layer-0-bg → gray-10`。
结论：中心区**不需要**单独令牌；`#1F2024` 归 8c，连同行号槽与面包屑一起取证。

*切片 8a 运行时对拍*（干净 `KEYIDE_CONFIG_DIR`；`.scratch/body-8a.png` = 常态、
`.scratch/body-8a-alt.png` = 失焦态——失焦态靠起第二个实例抢走焦点得到，不碰鼠标；均不入库）

| 量点 | 契约值 | 常态实测 | 失焦实测 | 判读 |
| --- | --- | --- | --- | --- |
| 左栏面板体 (200,300) | `ToolWindow.background` / 其 alt | **#191A1C** | **#212326** | 两条都命中 |
| 中心编辑区 (800,400) | 同上 | **#191A1C** | **#212326** | 与 IDEA 同值（见上面那条更正） |
| 底栏面板体 (600,900) | 同上 | **#191A1C** | **#212326** | 命中 |
| 全画面主色占比 | — | #191A1C **86.09%** | #212326 **86.09%** | 改前是 #0A0A0A 80.69%；IDEA 参照 79.81%，差额是内容密度（文件树行、代码文本），不是底色 |
| 竖条底色 | 未回退 | #26282C（第二主色 5.34%） | #33353B（5.34%） | alt 是整窗一起走，不是只动面板 |
| 状态栏 | 无出处 | #171717（3.53%） | #171717（不变） | **仍是库默认，且没接 alt** → 新缺口 12 |

**第 14 档：把主题 JSON 一次性解成真值表（工具 `tools/theme_truth_table.py`，2026-12-15，纯取证）**

起因是用户问「你不是有 platform 源码吗，照着把 Java 译成 Rust 不就行了」。答案分两半：**渲染层译不动**
（Swing 是立即模式 `paintComponent(Graphics2D)` + LayoutManager + 边框不参与布局，gpui 是保留模式元素树 +
taffy flexbox border-box，两套坐标语义没有对应物；规模摆在那儿——文件名含 ToolWindow 的源文件 255 个 / 40,881 行，
`ToolWindowHeader.kt` 484 行 63 import，`ToolWindowManagerImpl.kt` 2,847 行，全 platform 写 `paintComponent` 的文件 217 个；
许可不是障碍，Apache 2.0），**但数值层完全可以批量译**——我此前每个色值都回源码单点翻一遍别名链，那是纯机械活。
这一档就是那台机器，不改一行生产代码。

*做法*：脚本逐条对着平台加载器实现（每条规则的源码行号写在文件 docstring 上）。读 `themeProvider` 注册表拿 id→文件
（`intellij.platform.ide.impl.xml:1016-1025`，**id 不等于 JSON 里的 `name`**），沿 `parentTheme` 递归（`UITheme.kt:201-231`），
先把 `ui` 展平成点键再自顶向下按**叶子键**合并（`UIThemeBean.kt:233`/`:499-515`），色板按 `ColorMap.kt:80-165` 两遍 +
链式 + 环检测解，`ui` 值先查色板否则按类型（`UITheme.kt:93-102`），十六进制是 **RRGGBBAA、alpha 在最后**
（`ColorHexUtil.java:28-37`，且 `isColorLike` = 长度 <=9 且以 `#` 开头，`uiThemeParser.kt:158`）。
命令 `PYTHONIOENCODING=utf-8 python tools/theme_truth_table.py`，产物落 `.scratch/theme-table/`：11 个主题各一份
`*-ui.csv`（key / defined_in / raw / kind / resolved / chain / alt_setting_value）与 `*-palette.csv`，加一份 `report.txt`。
**产物不入库**，脚本入库（与 `tools/grab_window.py` 同例）。

四条结论：

1. **Islands Dark 全链 1,296 叶子键 / 437 色板条目 / 31 条通配，0 告警**（无断链、无环、无未映射引用）。
   以后色值是「查表」而不是「推导」，这一条就是本档的目的。
2. **A 段：我们抄的每条都对**。9 条已接颜色键与平台链解析逐条相等（`ToolWindow.background #191A1C`、
   `ToolWindow.Stripe.background #26282C`、`Stripe.separatorColor #FFFFFF21`、`ActionButton.pressedBackground #FFFFFF29`、
   `ToolWindow.Button.selectedForeground #FFFFFF` …），2 条数字键同值（`StatusBar.topBorderWidth=0`、
   `ToolWindow.Header.font.size.offset=0`）。**B 段为空**：我们的 alias 没有一条与平台同名不同值。
   这把 §2.3 起手抄别名链的那套人工核对换成了机器复核。
3. **A 段那 6 条「全链无此键」不是错，是它们只活在代码默认里**，而且脚本反过来把它们钉死了：
   `ToolWindow.Header.height = 41` 的键名与值都出自 `JBUI.java:1195-1201`（`headerHeightKey()` 返回的正是这个名字，
   `defaultHeaderHeight()` 返回 41）——与第 4 档无损图量到的 41 是**两条独立路径对上了**；
   `ToolWindow.HeaderTab.underlineHeight = 3` 出自 `JBUI.java:1213` 回落到
   `DefaultTabs.UNDERLINE_HEIGHT = new JBValue.UIInteger("DefaultTabs.underlineHeight", 3)`（`:612`），
   主题表里那个 5 只属于 `JetBrainsHighContrastTheme`，与我们无关；`underlineArc = 4` / `HeaderTab.leftRightInsets = 0,12,0,12`（新 UI 分支）
   / `labelLeftRightInsets = 0,12,0,16` 分别是 `JBUI.java:1149` / `:1153` / `:1205` 的代码默认。
   ⇒ **上一切片手抄的数值全部通过，JSON 一条都不用改**。
4. 通配 `*.background = #191A1C <- tool-window-bg`：新 UI 的全局默认底色就是工具窗口底色，这是「编辑区与面板体同色」
   那个实测现象的机制解释。另外 `DefaultTabs.underlinedTabForeground`、`ToolWindow.HeaderTab.underlineColor` /
   `inactiveUnderlineColor` **只在亮色主题的 JSON 里出现**，第 10 档「暗档值只活在 JBUI 代码默认里」因此有了第二个证据。

C 段（平台已解色、我们还没消费）里挑出两条直接改变后续排期的：`StatusBar.background = #26282C <- main-window-bg`
把缺口 12 的键名定死了（当时还写着「这把键到底是不是 `StatusBar.background` 没查过」）；`ToolWindow.Header.background = #3B4754`
平台**确实定义了**这条但新 UI 下不参与绘制（`resolve.rs:123-124` 已有出处），列在 C 段是表的固有噪声，别当漏接去补。
D 段列出 Islands Dark 的 10 条 `alt.` 键，它是下面缺口 14 的起因。

**这一档踩到的坑**：C 段按「未消费颜色键数量」排序时，`ProjectGradients`（90 条）、`CodeWithMe`（40 条）、`TrialWidget`（30 条）
这些我们画面上压根没有的区域把真正的候选顶出了正文，所以脚本用 `AREAS` 白名单限到 22 类画面区域、每类只报 8 条并给出略过计数；
另外第一次跑时数字键被当成色值比出两条假「不等」（`topBorderWidth`、`font.size.offset`），非颜色类型必须按原值比。

**已登记的缺口**（1、3 已于 2026-12-14 第 4 档实测结案，2 已于同日第 5 档源码结案）：

1. ~~竖条的总高度与图标本体尺寸 theme JSON 没直接给~~ **已结案**：间距恒 40、字形本体 20×20、选中块 30×30，
   数值见上面的实测表，主题文件里的 `keyide.stripe.width=41` / `cell-height=40` / `icon-size=20` 就是照它定的
   （图标折算 `÷0.75` 由 `theme::button_icon_token` 负责，不进表）。
2. ~~`selectedBackground = #3871E1` 与实测对不上~~ **已结案，见第 5 档**：那块灰的是**面板可见（PUSHED）态**，
   取 `ActionButton.pressedBackground` = `#FFFFFF29`；`#3871E1` 只在 `isFocused()`（键盘焦点）时才用，两回事，
   主题没有自相矛盾。当时的算术侧反推（白 18% 量级、绝不可能是 accent 蓝）与源码结论对得上，保留作旁证：
   把实测 #4E4E50 放到底色 #26282C 上反推 alpha，`(0x4E-0x26)/(0xFF-0x26) ≈ 0.18`，与
   `transparent-white-40`（16% → #494B4E）同量级；而 `#3871E1` 无论取何 alpha，蓝通道都远高于红通道。
   `alt.ToolWindow.Button.selectedBackground` 这个键在主题里**不存在**（先前"非激活态用它"的猜测不成立），
   真实存在的非激活键是 `alt.ToolWindow.Stripe.background` = **#33353B**（第 5 档表末行）。
   另外两个键的处置有变：`borderColor = transparent` 与"分隔线"本是一件事，仍不单独进表；
   但 `leftStripeIcon.padding = 5,5,5,2` **要进表**——第 5 档证明高亮块与图标的落点都是"盒减 insets 减 padding"，
   它正是那个 5 像素内缩的出处，先前"由 `Button` 自管、不采用"是错的。
   **keyide 侧的偏差已于切片 3 修掉**：改之前同一测量口径下选中行有 37/41 个像素偏离底色，即 gpui-kit 的
   `ghost + selected` 把高亮**铺满整个按钮盒**；现在渲染的是 x5..34 的 **30×30 圆角内缩块**，与 IDEA 同口径。
   对拍数据见下面的"切片 3 运行时对拍"表。
3. ~~底部竖条的排布没有权威依据~~ **已结案**：底部按钮**属于左竖条的下组**，末枚按钮底边 1049.5 压在状态栏上沿 1048，
   不是独立整行。代码按此实现（`chrome::rail` 把 BOTTOM 组并进左竖条下组）。
4. `panels::PanelKind::Targets` 对应 IDEA 哪个工具窗口仍未定。新证据（第 3 档）：`$default.xml` 有
   `ActivateServicesToolWindow` = `alt 8`，而 IDEA 的 CMake 目标/配置确实挂在 Services 窗口里——倾向 `services`，
   但在 IDEA 自己的 XML 里核实之前不改名，`alt 8` 也先不绑。
   **第 7 档又加了一条不利的**：平台默认表把 `Services` 放在 **BOTTOM** stripe，而实测右竖条那 4 枚里
   没有一枚像目标管理——也就是说"Targets = Services"若成立，它就不该待在右竖条。4b 因此只做了一件保守的事：
   `Targets` 按现状留在 RIGHT，并在 `SPECS` 的行上把这条冲突写死在注释里，等证名之后再动 anchor。
5. **UIA 语义档已实测并判死路（2026-12-14 晚）**。用 Computer Use 只读取运行中 IDEA 的无障碍树，
   整棵树只有两行——窗口本身与标题栏（`Window: "keyide – main.rs"` / `0 窗口` / `1 标题栏`），
   Swing 内容一个节点都没暴露。也就是说"这块像素属于哪个控件"这条路，**在不启用 Java Access Bridge
   （`jabswitch -enable` 并重启 IDEA）的前提下拿不到**，而重启用户的 IDEA 属中断性操作，不擅自做。
   于是上组除 folder 外的图标名、右竖条第四枚圆形 `R` 标志、铃徽标的触发条件，仍然只有"看图认"这一层，
   不进主题表也不进面板表。**另一条路也已排除**：全扫本机 474 个成品 jar（含嵌套 jar）的 XML，
   `<toolWindow>` 声明只有 4 条（`Project` / `Notifications` / `Coverage` / `Backup and Sync History`，
   均在 `intellij.idea.main.nolang.jar!/META-INF/IDEAPlugin.xml`），说明平台侧那批窗口不是靠成品 jar 里的
   XML 贡献点注册的。**这条路后来走通了**：终点不是插件 XML，而是平台自己的
   `defaultToolWindowlayoutProvider.kt`（第 7 档），4b 就是照它落的表。
6. **竖条首格的起始行为什么比"盒内居中"高 4 像素**（几何档，未定论）。切片 2 对拍后 keyide 上组首枚字形中心
   62.5、IDEA 58.5，两家的标题栏都是 43、格子都是 40 高。第 5 档排除了 `leftStripeIcon.padding`
   （上下对称 5/5），剩下的可能成因有三类：竖条盒本身从标题栏下沿再往上/下偏移、上组第一格用了不同的
   垂直对齐、或 IDEA 那枚 folder 图标的字形在 20×20 画布内并不居中。**切片 3 只把块的形状与内缩对齐，
   不强行凑这 4 像素**——凑法需要知道是哪类成因，否则等于把一个无出处的数值写进主题表。等 UIA 档
   （缺口 5）或有用户配合的重截再定；若届时发现是"字形本身在画布内偏上"，那属美术资源档，不是布局档。
   切片 3 之后这条**没有变化**：块的形状与内缩已经对上，剩下的 4 像素纯粹是"格内内容垂直锚点"的问题，
   见下面切片 3 对拍表的字形行。
7. **窗口缩到最小尺寸时编辑区会被挤没**（切片 5 目视发现，未定论）。360×240 那一档实测：不崩、
   竖条不重叠、右竖条仍在，但左栏（按 1384 算出的 346）比窗口还宽，直接把中心区顶到零宽、底栏挤出视野。
   成因是 gpui-kit 停靠区只做"绝对尺寸 + 越界裁剪"，没有 IDEA 那套 splitter 最小尺寸下限
   （`ToolWindowPane` 的 `firstSize`/`lastSize` 由 splitter 自己按组件 `minimumSize` 兜底）。
   修法要么给每块面板声明最小宽/高，要么在窗口变窄时按比例回缩——两者都需要先有"面板最小尺寸"这个
   概念，而它在 M4 还没有出处。**本轮不改**：默认尺寸 1384×992 下不触发，等 M5/M6 有真实面板内容时
   连同 splitter 的最小尺寸一起定。
8. **面板头右侧的东西仍未画**（切片 6 登记，**取证已于第 11、12 档全部结案，只剩实现**）。这条带的归属现在全在我们
   手里，所以缺口从"库没做"变成"我们没做"。第 11 档把当初三处猜测逐条钉死，并**推翻了其中两处**：
   ① 头部右端不是一组主题化的标签部件，而是一条 `ActionToolbar`（place `TOOLWINDOW_TITLE`），成员现算：
   `TabList`（仅有隐藏标签时现形）+ 内容动作/`closeCurrentContentAction`（仅新 UI 且 `SingleContentLayout`）
   + `DockToolWindowAction`（仅浮动/独立窗口态）/`ShowOptionsAction`（⋮ 竖三点）/`HideAction`（**横杠，不是 ×**），
   并且被 `HIDE_COMMON_TOOLWINDOW_BUTTONS` 与项目选择器行两处裁剪；钮盒 20×18、钮间距 4、整条边框
   `insets(0,12,0,8)`，图标名与几何全在 §2.5 第 12 档；
   ② **它平时根本不显示**——`updateActiveAndHoverState` 的 alpha 显隐四条件（悬停 / 面板激活 / 弹层开着 /
   `showsHeaderIconsAlways`），这正是无损图带右端零墨迹的原因，也意味着"照 IDEA 一模一样"在静止态下**就该什么都不画**；
   ③ 中键那条不是 `DefaultTabs` 的鼠标处理（那 9 条键里没有任何 close 类键，全 platform 扫 `hoverCloseIcon`
   等三个键名零命中，先前的说法作废），而是 `UIUtil.isCloseClick` = 中键**或 Shift+左键**，且标签条与头部空白
   两个落点行为不同（关内容 vs 收整侧，见第 11 档表）。
   图标名、几何与钮盒尺寸已由第 12 档补齐（并推翻本档三处：`⋯` 应为竖三点 ⋮、`HideAction` 的图标是一条
   横杠而不是 `×`、`DockToolWindowAction` 在停靠态压根不显示），成员表以第 12 档为准。仍未证的只剩
   "内容自带 top toolbar / SCROLLED_STATE"这两条我们还没有的概念——它们不影响静止态，只影响 hover 态。
   落地顺序建议：先把 alpha 显隐这条**语义**建进 skin（静止态零按钮即为正确画面，不需要新令牌），
   再谈 hover 态画几个按钮。
9. ~~竖条外沿那条 1 像素描边没有出处~~ **已结案（2026-12-15 切片 6b）**：IDEA 无损图确认竖条与工具窗口直接相邻、
   x41 连续 570 行都是面板底色（见上面"IDEA 无损复核"），于是删掉 `chrome::rail::column` 的 `.border_r_1()` /
   `.border_l_1()` 与随之无读者的 `border_color(rail.separator)`。这条键的出处只覆盖格间 24×1 的横线，借来描外沿
   属于造东西；而且它把竖条盒撑到 42 宽，整块停靠区被右推 1 像素。回归由新测试
   `the_rail_box_is_exactly_the_stripe_width` 守（盒宽必须等于 `keyide.stripe.width`）。变异检查两轮：RED 那一跑
   两条 border 俱在，先咬左断言（42 ≠ 41）；再单独只给右竖条加回 `border_l_1`，红的是 `keyide-rail-right`——
   两条断言都活着。
10. ~~面板头那条底描边可能压根不该画~~ **结案（取证 2026-12-15 第 11 档，实现同日切片 7a）**。键没找错、落点也没找错：
    `UIUtil.drawHeader`（`UIUtil.java:1487-1489`）确实用 `ToolWindow.Header.borderColor` 在 `height - 1` 画一条线。
    **错在我们把它当无条件画**——`ToolWindowHeader.paintComponent:342-353` 在新 UI 下把 `drawBottomLine` 收成四条
    OR（`anchor == BOTTOM` / `contentUiType == TABBED && contentCount > 1` / `hasTopToolbar()` / 内容滚动过），
    还能被选中内容的 `HideHeaderBottomLine` client property 否决；IDEA 的 Project 面板四条全假，所以无损图里
    带下沿没有横线，两边数据终于对上一致。改法（下一片）：`skin.rs` 的这条 border 由布局现算——底 dock 恒真、
    组内多于一块面板为真，其余为假；`hasTopToolbar` 与 `SCROLLED_STATE` 两条 M4 还没有对应概念，先按假处理并留注释。
    几何影响面已探明：这条边框画在 `h(41)` 的盒**内**（`border_b_2()` 探针量到的盒高仍是 41），所以按条件关掉它
    只会把第 41 行从描边色换回底色，带高与下方内容都不动。落地见上面"切片 7a 落地与运行时对拍"：门是
    `dock::skin::draws_bottom_line`（真值表 7 条断言），像素档另由三条布局测试守（单内容侧栏无线 / 侧栏多标签有线 /
    底栏恒有线）。`hasTopToolbar` 与 `SCROLLED_STATE` 按假处理、`HideHeaderBottomLine` 只把真改假故不接，
    三条都在函数注释里留了名，将来补概念时是从注释接而不是从零想。
11. **IDEA 的新 UI 把工具窗口画成圆角浮层**（无损复核发现，未做）。面板右沿 x492..503 露出窗口底色 #2E2C2D，
    角上是渐变过渡，也就是说工具窗口是一块带圆角、与编辑器之间留缝的浮层；我们目前是直角无缝。
    要做需要三样出处：圆角半径、缝宽、浮层底色与窗口底色分别是哪把键（`ToolWindow.Ide.Chassis` 一类），
    现在一样都没有，故不动。这条影响的是 dock 外沿，不是面板头那条带，归后续单独一片。
12. ~~状态栏整条仍是库默认色，而且不随 `alt` 变~~ **结案（2026-12-15，缺口 14 / 切片 9 之后紧接实现）**。
    切片 8a 的无损图里 y975 一行 x0..1383 全是库默认 `#171717`，占屏 3.53%；IDEA 同一条带是 `#26282C`。
    第 14 档已把键名定死为 `StatusBar.background = main-window-bg -> layer-1-bg -> gray-30 = #26282C`。
    现在按切片 9 的语义固定读取 active 档：`Chrome` 新增 `status_bar_background`，`status_bar()` 用 `.bg()` 接线。
    内置主题只在 components 写 `StatusBar.background = main-window-bg`；ManyIslandsDark 的 `ui.alt` 段没有
    StatusBar 覆盖，所以 alt 段也不伪造这条键，由 `alt_overlay` 的逐键继承得到同值。TDD 新增 1 条键值替换测试，
    并在内置主题测试里锁住 active/alt 都解出 `#26282C`：把 FULL 夹具改成 `tool-window-bg` 时确实解出 `#191A1C`，
    证明键真的从表里读而不是代码写死。
    运行时复验 `.scratch/keyide-status-bar.png`：客户区 1384×992，底部 32 行的全部 44,288 个像素均为 `#26282C`。
    同组 14 条状态栏键仍未接，因为当前只有空栏、没有 Widget 内容，先不抄成无消费者的死键。
13. **`split_frame` 的分缝底色没有出处**（切片 8a 读库时记下，未做）。`dock.rs:76` 给分缝铺
    `tokens.tab_bar`，这是 dock 区域里除 `tab_panel.rs:848` 之外唯一还在吃库默认 token 的地方。
    只有拖出 splitter 缝时才看得见，与缺口 7（ splitter 的最小尺寸行为）是同一片的活，一起做。
14. ~~`alt` 段被我们错接成「窗口失焦档」~~ **结案（2026-12-15，切片 9，提交 `8514fe9`）**。
    平台侧 `alt.` 的**唯一**消费者是 `applyAltColors(uiDefaults)`（`LafManagerImpl.kt:1604-1615`）：门是
    `UISettings.differentToolwindowBackground`（`UISettingsState.kt:80` 默认 false），为真时把所有 `alt.X` 剥前缀
    `putAll` 覆盖 `X`，触发点是 Appearance 里那个勾选框（`AppearanceConfigurable.kt:93` → `LafManagerImpl.kt:833-837`
    重建 LAF + `ToolWindowManagerImpl.applyAltColors():330-340` 重算内容底色），文案就叫
    "Different tool window background"（`IdeBundle.properties:107-108`）。**跟操作系统窗口有没有焦点毫无关系。**
    而失焦这条路在暗色新 UI 下本身也不改色：`ToolWindowHeader.kt:355` 是 `val active = !isNewUI && isActive`（新 UI 恒假），
    `:365` 那层白膜只在 `!isDarkTheme` 时叠。
    ⇒ 我们现在 `theme::stripe(cx, window_active)` / `theme::header(cx, window_active)` 这套「失焦就换 alt 档」是自造语义，
    窗口一失焦整窗变亮，**IDEA 不会**。切片 3 与 8a 那两张「失焦态」对拍表验的是我们自己的设计意图（起第二个实例抢焦点），
    从来没有一张 IDEA 失焦图作参照——这是循环论证，实测记录本身没问题，问题在拿它证明了错误的归因。
    修法（**切片 9**，单独一片，别顺手夹在 8b 里）：alt 档从「焦点参数」改成「设置开关」，`window_active` 这个入参在
    `theme::{stripe,header}`、`chrome::{rail,title_bar,status_bar}`、`dock::skin` 五个调用点一并清理；
    数值全部照旧（`#212326` / `#33353B` 这些就是 alt 档该给的值），只改「什么时候用」。
    **切片 9 已完成**：渲染路径全部固定读取 `IdeTheme.active`；`IdeTheme.alt` 仍完整解析，
    等 `differentToolwindowBackground` 设置接入后再切换。删除了已无生产消费者的
    `IdeTheme::{stripe,chrome,header}` 转发方法，测试改用 `RenderTokens` 与字段访问。
    `fmt --check`、`clippy --all-targets -D warnings`、75 项单测全绿；提交 `8514fe9`。
15. ~~工具窗口选中标签底部的下划线~~ **已结案（2026-12-15，实现删除于提交 `6361466`）**。先前照旧 UI 的
    `JBDefaultTabPainter` 画了 3 高 `#4A88C7` 圆角线，但当前 IDEA 新 UI 走 `IslandsTabPainter`；
    `IslandsTabPainter.paintUnderline` 是空函数，而 IDEA 无损图的工具窗口头部带逐行扫描也是 `#4A88C7` 零命中。
    因此 `ToolWindow.HeaderTab.underlineHeight` / `underlineArc` / `underlineColor` /
    `inactiveUnderlineColor` 四键在本主题没有任何绘制消费者，已从主题表、`Header` 字段与渲染路径删除；
    `DefaultTabs.underlinedTabForeground` 仍是文字色键，继续保留。回归由
    `two_panels_turn_the_band_into_tabs_without_any_underline` 与主题键守卫共同守住。

**切片 3 运行时对拍（2026-12-14 晚，`.scratch/run-f-client.png` = 首版、`run-g-client.png` = 修好后；不入库）**

改法两处：`Stripe` 加 5 个字段（`highlight_size/inset/radius` + `highlight/highlight_hover`），JSON 侧
把 §2.5 第 5 档抽到的真值分层填进 palette → alias → components；渲染侧把「一个 `ghost` 按钮铺满整格」
换成「cell 两层」——块由外层 div 画，`Button` 用 `custom` 变体只承担点击/焦点/tooltip。

| 量什么 | 契约值 | 实测 | 判读 |
| --- | --- | --- | --- |
| 选中块盒 | 30×30，格内偏移 (5,5) | 逐行扫 x=0..40：满宽 30 的行是 y51..74，最外圈 y48/y77 收窄到 24、y49-50/y75-76 收窄到 28，整体 **y48..77 × x5..34 = 30×30** | 命中。首格上沿 y43 = 标题栏 43，加内缩 5 就是 48 |
| 圆角 | 半径 6 | 角上有 3 行递进收窄（24 → 28 → 30） | 圆弧定性对上。16% 白叠深的色差只有 ±35，抗锯齿的半覆盖像素量不出精确半径，别把这条当数值证据 |
| 叠出的填充色 | #FFFFFF29 叠 #26282C | **#494B4E** | 与 `white/16.1%` 的算值精确相等，半透明没被预先混平 |
| 竖条宽 / 底色 | 41 / #26282C | 41 / #26282C | 未回退 |
| 字形水平落点 | 中心 x19.5 | bbox x11..28，中心 **19.5** | 与改前完全一致，padding 折算没把图标挤偏 |
| 字形垂直落点 | — | bbox y54..71，中心 62.5 | 比 IDEA 的 58.5 低 4，就是缺口 6，本片不动它 |

`alt` 段是这一片另开一跑验的（起第二个实例抢走焦点，第一个实例即处于非激活态，不用动鼠标）：

| 列 x=20 的 y90..900 | 有焦点的窗口 | 失焦的窗口 | 出处 |
| --- | --- | --- | --- |
| 竖条底色 | #26282C（804 像素） | **#33353B**（804 像素） | `alt.ToolWindow.Stripe.background → main-window-bg-alt → gray-40` |
| 选中块填充 | #494B4E | #54555B | 同一份 `#FFFFFF29` 叠到新底色上，算值吻合 |

非选中格在这一跑里仍然只有底色与字形两色（没有多余高亮残留），说明 `custom` 变体的三档底色确实全是透明。

**这一片踩到的坑（写下来免得重犯）**：把 `Button` 的显式 `.w()/.h()` 换成 `.absolute().inset_0()`，
字形立刻左移 6 像素。根因在库的图标-only 分支（`button.rs:743-750`）：给定 `Size::Size(px)` 时库自己
`.size(px)`，调用点不写宽高就会被折算出的 26.67 顶掉，盒子塌小，`.pl()/.pr()` 就作用在小盒而不是整格上。
显式给 `w = rail.width`、`h = rail.cell_height` 才压得住。

hover 档 #FFFFFF17 与首格那 4 像素这两条仍未在运行时验过：前者要把光标真停在格上才拍得到（属对用户
光标的干预，本轮没做），后者归缺口 6。数值本身由 `theme::tests::the_shipped_theme_lands_on_the_measured_highlight_block`
与 `the_shipped_alt_section_recolors_the_rail_background` 锁住，改动必须同时动实测记录。

**第 15 档：文件树的真实行（切片 8b 取证，2026-12-15）**

出处：无损图 `.scratch/idea-lossless-2026-12-15.png` 的树区（y84..292 × x41..400，行带逐条量过）+
`ManyIslandsDark.theme.json` 的 `Tree` 段（:1227-1239）+ 基线 LAF `intellijlaf.theme.json` 的 `Tree` 段（:1010-1030）+
`ClassicPainter.java` / `DefaultTreeUI.java` / `TreeUtil.java` / `JBUI.java` / `IntUiBridgeLazyTree.kt`。
内容左缘 C = 面板 x41 + `Tree.border` 左 12 = 53，与头部标题墨迹起点 x53 同一个锚。

几何（d = 显示深度，行内落点全相对 C）：

| 量 | 值 | 出处 |
| --- | --- | --- |
| 行高 | 24 | `Tree.rowHeight`（ManyIslandsDark:1233；基线 LAF 给 20，:1019） |
| 行内缩 | 4,12,4,12 | `Tree.border`（ManyIslandsDark:1235，JBInsets 序 top,left,bottom,right） |
| 缩进步进 | 19 | 基线 LAF `Tree.leftChildIndent` 7（:1016）生效 8 = max(7, 箭头盒 16/2) + `Tree.rightChildIndent` 11（:1018）；`ClassicPainter.getControlOffset` / `getRendererOffset` 两公式；与 d0→d1→d2 三档实测图标/文字落点逐档差 19 互证 |
| 绘制深度 | 显示深度 + 1 | `TreeUtil.getDepthOffset`（rootVisible 且 showsRootHandles → 1，TreeUtil.java:1365-1370）；`DefaultTreeUI.java:765` 传的就是 depth+offset |
| 箭头盒 | 16×16，左 = C+19d | chevronRight/Down.svg viewBox 16；`DefaultControl.getWidth` = 四枚箭头图标最大宽；实测落点 |
| 图标盒 | 16×16，左 = C+21+19d | folder_dark / rustFile_dark viewBox 16；实测 d0/d1/d2 图标左缘 74/93/112；+21 的残差（painter GAP 一类）机制没查透 |
| 文字墨迹 | 左 = C+40+19d | 实测三档字形起点 93/112/131 |
| 选中块 | 内容盒（左 C、高 24、右到内缩 12），圆角半径 4 | `Tree.Selection.arc` 默认 8（JBUI.java:2531）÷2（IntUiBridgeLazyTree.kt:49 的 Jewel 桥）；实测角部缺行 4,2,1,1,0 与半径 4 定性相符；盒实测 x53..面板右内缩、y88..111 整 24 行 |
| 缩进导引线 | 不画 | 基线 LAF `Tree.paintLines = false`（:1017），与无损图零墨迹一致 |

颜色：

| 量 | 值 | 出处链 | 实测 |
| --- | --- | --- | --- |
| 未选中文字 | #D1D3D9 | `Tree.foreground`（查询点 JBUI.java:2530，回落 `Label.foreground`；暗档由通配 `ui.*.foreground` → text-default → gray-130 供值） | src/chrome/main.rs 三行核心墨迹 (209,211,217) |
| 选中行文字 | #D1D3D9 | `Tree.selectionForeground` → text-default（同一条通配） | 选中行核心墨迹 (209,211,217) |
| 选中底色（默认画这档） | #33353B | `Tree.selectionInactiveBackground` → selection-bg-inactive → gray-40 | 选中块文字右侧底 (51,53,59) 765 像素 |
| 选中底色（聚焦档，暂不画） | #2A4371 | 通配 `ui.*.selectionBackground` → selection-bg-active → blue-50 | **未实测**：参照图树失焦，见下面否定证据 |
| hover 底 | #FFFFFF10 | `Tree.hoverBackground` → selection-bg-hovered → transparent-white-10（ManyIslandsDark:1238 / :272 / :140） | 未实测，归 7b |
| 选中行灰路径 | #73767C | 实测值恰等于 gray-80，别名链 text-secondary → gray-80（:154）；**查询点未证** | (115,118,124) 101 像素 |
| 箭头（常态） | #84868C | **无出处键**：ManyIslandsDark 与基线 LAF 零命中，SVG 自带描边 #818594 / _dark 变体 #B4B8BF 也对不上；按实测令牌进表（`keyide.tree.chevron`） | (132,134,140) |
| 箭头（选中行） | #A1A5AC | 同上无出处键（`keyide.tree.chevron-selected`） | (161,165,172) |

图标三枚的策略与出处（2026-12-15 用户指令后改为**逐字节提取**，`tools/extract-platform-icons.py` 落盘到
`src/assets/icons/`，`tree.rs` 用 `include_bytes!` 接线；GPUI 掩模丢原色的处理见下）：

- **箭头**：逐字节取 `lib/intellij.platform.icons.jar` 的 `expui/general/chevronRight_dark.svg` /
  `chevronDown_dark.svg`（原图描边 #B4B8BF）。GPUI 把整幅 SVG 栅格化后只取 alpha 掩模、再以单一
  `text_color` 染成 `MonochromeSprite`（`gpui/src/elements/svg.rs` 的 `paint_animated_svg` →
  `svg_renderer.rs` 的 `render_alpha_mask`），原色丢失，所以用 `keyide.tree.chevron` / `chevron-selected`
  令牌重新染成实测色 #84868C / #A1A5AC。
- **文件夹**：逐字节取 `expui/nodes/folder_dark.svg`（fill #43454A、stroke #CED0D6，**双色**）。掩模只留
  alpha，双色会丢，所以把同一条 path 拆成填充实底与描边两个单色层、各染各的色（#43454A / #CED0D6）叠出
  原效果；两层 path 与提取文件逐字一致，由 `the_folder_layers_match_the_extracted_platform_svg` 锁住。
- **文件**：逐字节取 `plugins/intellij-rust/lib/intellij.rustrover.light.base.jar` 的
  `icons/expui/rustFile_dark.svg`（单色 fill #C77D55，掩模染色即可），随插件分发原样再分发。

否定证据与范围锁：

1. **参照图那棵树的选中块是 (51,53,59)，即失焦灰**——截图那一刻树没有焦点。此前"聚焦 #2A4371 也实测过"的说法作废：
   #2A4371 只是 blue-50 的解析值，像素上从没量到过。所以 8b 默认画失焦档；聚焦蓝**不进主题表**
   （进了就是 `unread_keys` 守卫要报的死键），键名与链记在本档，等焦点交互落地再接。
2. 忽略态（.scratch 橙 #D69A6B）、排除态（target 棕）、source-root 的蓝文件夹图标、项目根徽标：都不进 8b，
   记为发现。demo 树结构照参照图（去掉 target），这几行的图标/文字色与参照图会有已知差异。
3. 灰路径色的查询点未证（值链是实的：text-secondary → gray-80）；箭头两枚色无出处键；+21/+40 两处残差只记实测落点。
   三条都写进 JSON 的 `_note.`，换主题时它们跟着主题走还是留在 keyide 层，由前缀规则表态。

**第 16 档：标题栏三态与 Islands 渐变（2026-12-16，三张真值图）**

真值图：`user-9c8b5e67.png`（1869×40，打开工程·汉堡态）、`user-a8587ef0.png`（1869×39，合并态，文件菜单 hover）、
`user-f0ae08ac.png`（1873×40，Home 态，IntelliJ IDEA Home）。来源：本机 IDEA / IDEA 安装包与平台源码
（`_ref/intellij-community` 的 `headertoolbar/`、`customFrameDecorations/header/`），逐项如下。

| 项 | 真值 / 出处 |
| --- | --- |
| 三态 | `ShowMode.TOOLBAR`=汉堡（IDEA 默认）、`TOOLBAR_WITH_MENU`=合并（12 个菜单标题占左簇，工程/分支 widget 不画）、无工程=Home（`IntelliJ IDEA Home`）。`TitleBarMode::{Hamburger, Merged, Home}`，`project: None` 强制 Home |
| 栏高 **40** | `CustomHeader.HEADER_HEIGHT_NORMAL = 40`；三张新图高度均为 40。2026-12-14 旧实测 43 作废（当时截图口径不同），`keyide.chrome.title-bar-height` 43→40，`Chrome` 两处单测同步改 |
| 左簇落点 | logo 16×16 @ x12..27（`CustomHeader.H=12` + `loadSmallApplicationIcon(size=16)`；100% 缩放取 `svg-small` 版：`intellij.idea.main.nolang.jar!artwork/idea_16.svg` / IDEA `intellij.idea.ultimate.customization.jar!idea_16.svg`）；logo 右缘 28 + `headerContent emptyLeft(16)` = 44 起 ☰（30×30 盒，20 图标，ink x51..66）；占位区 4 + `MainToolbar.layoutGap` 10 = 14 → 工程 widget 盒 88、combo 内缩 5 → 头像 x93..112；工程→分支 combo 间距 = 14（真值盒位反推 17，扣掉 gpui 文本 advance 偏宽 3px 校准）；分支 icon 盒 201..217（ink 203..213）→ 文本 → chevron |
| 头像 | 20×20、圆角 4（`AvatarUtils` arcRatio 0.4 × 20 / 2）；`RecentProject.Color1.Avatar.Start/End = #E08855/#E9806F`，从左下 End 到右上 Start 的对角渐变；字号 `13*size/20 = 13`、白字（`icon-over-accent`）；`keyide`→`K`，多词首+末字母 |
| 右簇顺序 | `dev ▾`（profile）→ 圆形 R 配置 `Run keyide ▾` → 构建（锤子）→ 绿 ▶ → 绿调试 → `⋮` → 新建会话分裂按钮（图标+文字｜1×20 竖线｜▾）→ 搜索 → 设置 → 窗口按钮 `− □ ×`；Home 只有搜索/设置/窗口按钮（AI 图标按用户 2026-12-16 裁定暂缓） |
| 右簇几何 | 窗口按钮 **47** 宽 × 全栏高 40（三枚墨迹中心 1753.5/1800.5/1847.5 间距 47，出真相对于客户区右缘 `1872` 的反推）；控件↔设置 8、设置↔搜索 10（`MainToolbar.layoutGap`）、搜索↔分裂按钮 3；分裂按钮内文字→竖线 6、竖线→chevron 6，竖线 1×20（实测 x1621 y11..30）；⋮↔新建会话 55（平台分组机制未证，按实测）；dev↔配置 20；build/run/debug/more 盒间距 4（墨迹中心距恒 34 − 30） |
| 图标盒尺寸 | 资产按 viewBox 原尺寸画：`windowsMenu/search/settings` 20×20；`vcs/chevron/more/run/debug/newChat/home/window controls` 16×16；`rust@20x20_dark` 以 16×16 画（圆形 R ink 14×14 对上）；`build_dark` 取 `expui/run/widget/build_dark.svg`（16×16 锤子 ink 14×14） |
| 垂直 1px | `MainToolbar.Icon.insets = 6,5,4,5` 上下差 2 → 主工具栏内容盒比栏中心低 1px：真值头像 y11..30、keyide 文本 y15..27、分支 y14..27、search y13..29、build y14..27 全部命中；logo/汉堡/窗口按钮仍居中。用 `toolbar-top-pad=2`（h_full 容器 pt 2）复现 |
| 颜色 | 背景主色 `MainToolbar.background = main-window-bg #26282C`；文本 `ui.*.foreground = text-default → gray-130 #D1D3D9`（实测墨迹最亮像素）；图标 `icons.ColorPalette #CED0D6 → icon-default-stroke → gray-120 #C3C5CB`（实测最亮像素）；运行/调试绿 = `RunWidget.runIconColor → icon-green-stroke → green-90 #4E9D6C`（实测两者最亮绿）；hover = `TitlePane.Button.hoverBackground → toolbar-bg-hovered #FFFFFF17`（合并态文件菜单 hover 盒实测=9% 白叠底色）；pressed = `toolbar-bg-pressed #FFFFFF29`；竖线 `MainToolbar.separatorColor → toolbar-border #FFFFFF21`（压在 #26282C 上实测 #424447） |
| 多色 vs 单色路径 | 产品 16×16 小图标多色 → `img(Arc::new(Image::from_bytes(ImageFormat::Svg, …)))`（resvg 保留多色）；其余全单色 → `Icon::data(svg)` + 令牌 `text_color` 染主题色（运行 `run_dark` 取 `expui/toolwindows/run_dark.svg` stroke-only，染色后内部透明，与真值三角形一致；带 fill 的 `expui/run/run_dark.svg` 对不上像素） |
| Islands 渐变 | `IslandsGradientPainter.doGradientPaint` + `ColorUtil.blendColorsInRgb`：v=0.85，逐通道 `round(sqrt(main²(1−v)+center²v))`（#26282C + #664832 → #5F4431）；水平左半 main→blended（leftWidth）、右半 blended→main（长 `RecentProject.MainToolbarGradient.width=600`），纵向 `(y+0.5)/height(300)` 淡回 main，Floyd–Steinberg 抖动。打开工程 center = `Color1.MainToolbarGradientStart #664832`、leftWidth 拟合 **97**；Home center = `Color9 #365439`（用户确认）、leftWidth **96**。三张图逐像素拟合误差最优即 97/96（`gradient-fit.py`） |
| 渐变落地 | GPUI 的 `linear_gradient` 只有两 stop、无垂直淡出/抖动，改为生成 697×40（Home 696×40）RGB 位图，用标准库实现最小 PNG 编码器（zlib stored block + CRC32/Adler32）交 `img(Image::from_bytes(ImageFormat::Png, …))` 异步解码；同字节同 `Image::id` 走 GPUI 资产缓存；**未加 `image` 依赖**。`gradient.rs` 两条真值像素单测按 grad-rows.txt 抽样（单通道容差 ±1） |
| 窗口按钮 | 自绘：`TitleBar::new().window_controls(false)` + 47 宽全高按钮；Windows 挂 `window_control_area(Min/Max/Close)` 走系统命中测试，其他平台 `on_click` 调 `minimize_window/zoom_window/remove_window`；最大化切 `restore_dark.svg`；标题栏 `position: relative` 且内容层 `absolute` 吃满栏宽（`min_w_0` + `overflow_hidden`），否则合并态菜单会按 min-content 把 `#bar` 撑到 1449px 把窗口按钮顶出窗口（头部渲染测试锁住三种模式） |
| 交互：☰ 展开菜单 | 平台 `MainMenuButton.ShowMenuAction` → `ExpandableMenu.switchState(itemInd = getItemToSelect())`（`ToolbarFrameHeader` 的 `getItemToSelect()` 非合并态返回 0）→ `selectMenu` 自动打开第一组 `文件(F)` 的 popup；再点 ☰/Esc/点外部/选中项后 `MenuSelectionManager.selectedPath` 清空 → invokeLater `hideExpandedMenuBar()`。展开条 = `HeaderColorfulPanel`（背景 headerContent.background + 项目渐变按窗口坐标平移，`preferredSize = 菜单条 + 12`，右侧 1px border = header 底色）＋ `ShadowComponent`（header 底色叠 60%，点击关闭）。落地：`action/expanded_menu.rs` 的 `ExpandedMenu` + `chrome::title_bar::ToggleMainMenu`；面板从 x44 盖到窗口右缘、透明底透出标题栏同一张渐变图；`menu_item_padding_x=6` / `menu_font_size=12` / `menu_panel_extra=0` 令牌（字号与面板附加见 D8）；菜单项 30 高、圆角 8、hover/选中 `#FFFFFF17`；有菜单开着时悬停别的标题切换（旧 popup Dismiss 用 `defer_in` 延后判定，避免切换被误收）；kit `PopupMenu` 承载下拉、选中项派发动作并关闭、Esc/点外部走其 dismiss 链；`Workspace` 观察 `ExpandedMenu` 重画回汉堡工具栏。注意：GPUI `anchored()` 的 InPlace 定位在本组合里报 `(0,0)`，弹层改用 `.position(point(x, y))`——x 取各菜单项由 `canvas` prepaint 量到的左缘（首帧自动打开 File 时用面板左缘 44 兜底），y = (40 + 30)/2 = 35（菜单项盒下缘） |
| 交互占位 | 左簇工程/分支/右簇各按钮的 hover/pressed 底色、`on_mouse_down` 吃事件（不触发窗口拖动）已接；这些按钮的点击业务动作仍未接（无对应动作/数据源）。Home/合并态目前只能由 `title_bar` 入参切换，`Workspace` 固定打开工程·汉堡态；设置项「主菜单」后续再接 |

偏差登记（对真值图）：

- **D1 字体 advance 偏宽**：gpui 的 `.SystemUIFont`（Segoe UI）13px 文本比 IDEA `JBFont.label()` 宽约 3–6px
  （`keyide` 墨迹 40 vs 37、`Run keyide` 69 vs 63、`新建会话` 53 vs 48）；字形高度 13 行一致且垂直落点已对齐。
  左簇 `combo-gap` 已按分支图标实测落点 x203 校准；右簇各控件相对右缘 1–2px 内、但组合文本左缘最多偏 6px。
- **D2 新建会话图标**：真值图是「带圆角外框 + 内部渐变芯」的 12×14 图标；本机 IDEA/IDEA 的 air-plugin 只有
  `icons/queue/newChat_dark.svg`（两个对话气泡，已逐字节提取使用），没找到同形资产 → 图标形状偏差，登记缺口 16，
  不自行绘制；等插件升级或找到出处后换表重跑。
- **D3 合并态菜单栏**：`TitleBarMode::Merged` 仍用现有 `AppMenuBar`（kit `Button::small().compact().ghost()` 12 项），
  不是 IDEA 的 30 高 / hover 框 x44..94 圆角 8；宽度不足时（如 1384）只裁掉多余标题，没实现 IDEA 的「从右往左
  收进 ☰」压缩算法（§5.5）；1869 宽可放下 12 项（内容 ~752px < 可用 1121px）。汉堡展开态（`ExpandedMenu`）已改
  自绘菜单条（30 高、圆角 8、内缩 6、相邻项紧贴、标题 12px：真值图 12 项墨迹 x50..663，原生 50..664，各标题
  x50/101/152/205/259/312/364/416/469/520/566/623，相邻项误差 ≤1px；File hover 盒 51 宽），与真值逐项吻合；
  合并态后续可复用同一菜单条替换 kit `AppMenuBar`。
- **D4 Home 态 AI 图标**：按用户裁定暂缓（AI 以插件接入），真值图 x1619..1636 的灰螺旋+黄电源合并图标不画。
- **D5 渐变抖动舍入**：模型与真值逐点 ±1 LSB（half-up vs half-even 误差扩散），肉眼不可辨。
- **D6 窗口按钮 hover**：未实测 hover 色，统一用 `TitlePane.Button.hoverBackground`（#FFFFFF17）；关闭钮未做
  红色 hover（主题无键、也不自创）。
- **D7 展开菜单下拉弹层皮肤**：下拉由 gpui-kit `PopupMenu` 承载，背景/圆角/行高/字号走 kit 默认深色主题
  （实测弹层底 #0A0A0A，宽 167px），不是 IDEA 的深灰弹层与 300 宽/中文快捷键排版；菜单内容（File 组）与
  行为（选中项派发、禁用项置灰、子菜单、Esc/点外关闭）一致。弹层 x/y 对齐已按平台规则（x = 菜单项左缘、
  y = 菜单项下缘 35）落位。
- **D8 展开菜单字号与面板附加**：平台 `ActionMenu.updateUI` 取 `UIManager.getFont("Menu.font")`，真值图实测
  菜单标题墨高 12px、「文件(F)」墨宽 37px（标题栏 `keyide` 仍 13px/墨高 13），GPUI 用基准 13px 时墨高 13/宽 41、
  12 项墨迹到 x703 且右侧按钮被挤掉；新增 `keyide.title-bar.menu-font-size=12` 后 12 项位置/高度与真值一致
  （墨迹 x50..663、墨高 12、第 2 项起移 2-3px 逐项对齐）。平台 `HeaderColorfulPanel` 另加 12px 留白，本仓右簇多了
  新建会话分裂按钮（原生 1384 真值图无此按钮），菜单条按平台宽到 x684 会盖住 `dev` 首字母（墨迹 x675 起）；
  按用户 2026-12-17 要求「展开菜单别压掉其他按钮」，`menu-panel-extra` 取 0，面板右缘 x672、`dev` 完整露出，
  菜单项本身仍按平台 `insets(2)+defaultTextIconGap(4)=6` 不改。

**第 17 档：真实文件树与编辑器多标签（P2，2026-12-17）**

| 项 | 真值 / 出处 |
| --- | --- |
| 文件树行 | 沿用第 15 档全部令牌与几何（行高 24、`Tree.border` 4,12,4,12、缩进 19、箭头 16、图标 16、文字 C+40+19d、选中块圆角 4、失焦选中色 `#33353B`）；真实排序 = 目录在前、同类按名称忽略大小写升序（`LocalFileSystem::read_dir`）；根行标签=文件夹名、右侧灰路径=规范化完整路径；子目录展开/折叠懒加载 |
| 文件类型图标 | 从本机 IDEA `lib/intellij.platform.icons.jar` 逐字节提取 `expui/fileTypes/{text,c,cpp,h,json,markdown,toml,yaml,xml,shell,unknown}_dark.svg`（`tools/extract-platform-icons.py` 入表，新增 11 枚）。rust 沿用 `rustFile_dark.svg` 单色掩模 + `#C77D55`；其余为多色 SVG 走 `img(ImageFormat::Svg)` 原色绘制；文件夹沿用 `folder_dark.svg` 双层掩模 |
| 标签条几何 | 沿用 8c 档：带高 41（40 行底 + 1 hairline `EditorTabs.underTabsBorderColor`）、chip 高 28、上下留 6、首 chip 左 5、圆角 3、1px 边框、图标 16、文字 13、chip 左内边距 = 图标落点 9（计入 1px 边框）；多标签相邻 chip 间距 8 = `IslandsTabPainter.paintTab` 的 `hOffset=4` 两侧内缩（`keyide.editor.tab-gap=8`）；chip 宽度动态计算：`pl(8)+border(1)+icon(16)+gap(4)+text+gap(4)+action(16)+pr(4)+border(1)`（`chip-width=94` 仅留作 8c 标定/兼容，不参与布局） |
| 选中态 | 激活窗口取 `EditorTabs.underlinedTabBackground`/`EditorTabs.underlinedBorderColor`（`#233558`/`#2E4D89`）；非激活取 `EditorTabs.inactiveUnderlinedTabBackground`/`inactiveUnderlinedTabBorderColor`（`#26282C`/`#40434A`）；文字均用 `keyide.editor.chip-foreground`（`text-default` = `#D1D3D9`） |
| 未选中态 | 透明底、无可见边框（IslandsTabPainter `regularColors` 语义）；文字 = `ColorUtil.blendColorsInRgb(strip_bg, chip_foreground, 0.7)`（`ColorUtil.java:443-462` 逐通道 `round(sqrt(bg²(1−v)+fg²v))`，`EditorTabs.unselectedBlend=0.7`，ManyIslandsDark:698）；图标 alpha = `EditorTabs.unselectedAlpha=0.75`（:697，`EditorTabbedContainer.kt:1001-1013`）；hover 底用已有 `EditorTabs.hoverBackground` |
| 关闭按钮 | `expui/general/closeSmall_dark.svg`（`AllIcons.Actions.Close` 新 UI 变体，逐字节提取；16×16，墨迹约 7.4px 对上 8c 真值 close ink 8px）。动作位 16×16（`keyide.editor.tab-action-size=16`）、文字到动作位间隙 4（`tab-action-gap=4`）、右留白 4（`tab-action-trailing=4`） |
| 脏标记 | `CloseTab.kt:187-228` 的 `DotIcon`：13×13 盒内缩 3.5、直径 6（`keyide.editor.dirty-dot-size=6`，居中于 16 动作位）；颜色 `JBUI.CurrentTheme.IconBadge.INFORMATION` → `IconBadge.infoBackground` 暗档默认 `#548AF7`（`JBUI.java:948`；palette `badge-info`）。脏时动作位替换为蓝点；点击脏标签关闭弹 `AlertDialog`（取消 / 不保存并关闭），干净标签直接关闭 |
| 动作接线 | `OpenFile`（打开(O)…）→ `OpenFolderAction`（原生文件夹选择器 `App::prompt_for_paths`，目录单选；有脏文档时先通知阻止；选中后建新 `Project`、dispose 旧工程、清空标签、重置 `FileTreeState`、写 `workspace.last-folder`）；`SaveAll`（全部保存(S)）→ `SaveAllAction`，键位 `ctrl-s`（`$default.xml:855-857`） |
| 启动文件夹 | 优先级 CLI 首个参数 > `KEYIDE_PROJECT_DIR` > 设置 `workspace.last-folder` > 当前目录；逐个尝试 `Application::open_folder`，取第一个成功者并写回 `workspace.last-folder`；全失败退回 rootless `keyide`。根目录扫描走 `TaskService::spawn_with_completion`（后台 `LocalFileSystem::read_dir`，前台回调更新树并释放 `ReadinessGuard`：扫描期 `Importing` → 完成 `Ready`） |

偏差登记（对第 17 档）：

- **D1 动态标签宽度偏宽**：沿用 8c D1，gpui 文本 advance 比 IDEA 宽约 3~6px，chip 随内容变宽；
- **D2 未做项**：未实现未选中 hover 换 `closeSmallHovered` 图标、标签溢出压缩/滚动/拖拽重排、外部文件 watcher（P2 范围外，手动 `FileTreeState::refresh_dir` 已备接口）；根目录扫描同步/子目录懒加载展开在本地盘同步读。

### 2.4 哪些细节静态可读、哪些必须实测（2026-12-14 用克隆源码核实）

结论：**分组归属、图标、快捷键是静态可读的，不用运行 IDEA**；只有"最终像素位置"和"当前上下文里哪些项可见"必须实测。

**取数优先级（2026-12-14 复核后定）：先读 IDEA 自带 jar，读不到再查克隆源码。** 归属信息在 jar 里就是终点，
而且比平台源码更对路——`intellij.idea.main.nolang.jar!/META-INF/IDEAPlugin.xml` 一个文件里就有 IDEA 自己的
5 条 `<toolWindow>`（`Project` left / `Notifications` right / `Coverage` right，带 `factoryClass` 与 `secondary`）
和 **84 条 `<add-to-group group-id=...>`**（`RunMenu`、`ProjectViewToolbar`、`EditorPopupMenu`、`XDebugger.Actions`…）。
这些内容平台源码里要么没有，要么散在几十个模块。jar 里唯一没有的是 keymap（`*keymap*` 命中为空），键位才需要源码。

静态可读的两类来源，数量差异要先知道：

| 内容 | 出处 | 实测数量 |
| --- | --- | --- |
| 工具窗口注册（id / anchor / order / secondary / icon） | `platform/**/resources/*.xml` 的 `<toolWindow>` | 仅 **14** 条 |
| 工具窗口注册（同上，但在代码里 `registerToolWindow`） | `platform/**/*.kt`、`*.java` 里的 `ToolWindowAnchor.*` | **414** 处（LEFT 161 / BOTTOM 103 / RIGHT 101 / TOP 49） |
| 动作挂到哪个菜单、排在哪一项前后 | `add-to-group` 声明，`platform/` 下 **47** 个文件命中 | 静态 |
| 默认快捷键 | `platform/platform-resources/src/keymaps/$default.xml` | 静态 |

已核实的键位归属（`$default.xml`，动作 ID 就叫 `Activate<名字>ToolWindow`）：`alt 1` → Project（同动作还挂 `alt 6`）、`alt 7` → Structure、`alt F12` → Terminal。这与 §M3 已绑的键一致。

已核实的 anchor：`Project`/`Structure`/`Commit`/`Bookmarks`/`Settings` = left，`Notifications`/`UI Theme Color Picker` = right，`Problems View`/`TODO`/`Version Control`/`Statistics Event Log` = bottom。**Run 与 Terminal 不在这 14 条 XML 里**——它们是代码侧注册的（`RunnerContentUi` 等），要读 Kotlin 才拿得到，不能指望 grep XML。

必须实测的三样：

1. **像素几何**。Swing 的 LayoutManager 在运行时算位置；theme JSON 给的是输入（`Button.minimumSize`、`borderWidth`、`componentSpacing`），不是结果——
   `platform/jewel/ide-laf-bridge/src/main/kotlin/org/jetbrains/jewel/bridge/theme/IntUiBridgeMenu.kt:102` 就是在按 dp 读这些 LaF 键。
   另一半输入是**用户可变态**：`platform/editor-ui-api/src/com/intellij/ide/ui/UISettings.kt:262,268` 的
   `toolWindowLeftSideCustomWidth` / `RightSideCustomWidth` 说明工具窗口宽度本机说了算，源码里没有唯一答案。
   量真实几何用 Windows UI Automation 抓正在运行的 IDEA 元素矩形，比盯截图准。
   注意 IDEA 是 Swing，Java Access Bridge 是否向 UIA 暴露完整元素树**尚未实测**；拿不到就退回截图量像素，只丢语义边界不丢尺寸。
2. **动态菜单内容**：某个 action 在当前上下文是否出现，由 `AnAction.update()` 在运行时决定，源码里只有默认值。
3. **中文文案不在本仓库**。`find *_zh_CN.properties` 全仓只有 **1** 个（`AgreementsBundle_zh_CN.properties`）。截图里"项目/结构/提交/运行/事件日志"这套叫法来自单独的语言包插件，不在 intellij-community。所以 §2.1 的命名以**用户屏幕上的截图为准**这条不变。

每个里程碑必须自带"不做什么"，防止范围自己长。

> **2026-12-17 平台化改版**：以下 M1–M5 是 IDEA 参考产品外壳的已完成/历史里程碑，保留为资产依据；新的平台路线 P0–P5 见 §1.4，冲突时以 §1 为准。

### M1 骨架 — ✅ 完成（2026-12-14）

- 范围：`main.rs` + `app.rs`，TitleBar 窗口选项，gpui-kit 走本机路径依赖。
- 不做：任何面板、任何 IO。
- 验收：`cargo check` 294 crate 首次 1m58s 通过，零告警；IDEA 侧诊断 `errors: []`。
- 关键处置：工具链钉 `1.100.0`（`gpui-macros` 用 `str::trim_prefix`，1.99.1 直接 E0658 编不过）。

### M2 停靠 — ✅ 完成（2026-12-14）

- 范围：`DockArea` 接入，center + 左/右/底，六块占位面板，布局持久化与版本判定。
- 不做：真实面板内容、面包屑、工程标签色、Overlay。
- 产出：`src/dock/{panels,layout,persistence}.rs`、`src/chrome/{title_bar,status_bar}.rs`、`src/workspace.rs`，共 814 行。
- 验收：`cargo fmt --check` / `cargo clippy --all-targets -- -D warnings` 干净，`cargo test` 14 项全绿；
  实机运行后 `%APPDATA%\keyide\dock-layout.json` 落盘 1971 字节。
- 已踩过的坑（写在这里防复发）：
  - `DockLayout::panel()` 走裸实体适配，皮肤层向下转型取不到标题与工具栏 → 一律用 `panels::handle()` + `.panel_view()`。
  - `window.prompt` 只在 `&mut Window` 上有，异步块里拿到的是后台窗口句柄 → 对话框必须在挂起任务之前弹。

### M3 壳语义 — 进行中

原本列了四件事。做完第一件后，另外两件被证据改了位置，记录如下。

1. **工具窗口开合** — ✅ 完成，其中两个产物已在切片三换掉。
   - 当时加的是 `dock::ToggleToolWindow(DockPlacement)` + `alt-1`（左栏）/ `alt-f12`（底部）绑定。
     键位取自 `platform/platform-resources/src/keymaps/$default.xml`（§2.5 第 3 档）：
     `ActivateProjectToolWindow` = alt 1、`ActivateStructureToolWindow` = alt 7、`ActivateTerminalToolWindow` = alt F12。
     动作与负载类型已被切片三的 `FocusToolWindow(PanelKind)` 取代，见下面第 5 项。
   - 状态栏按钮读 `DockArea::is_dock_open` 实时态画选中样式（`Selectable::selected`；`toggled` 只管无障碍元数据），
     `LayoutChanged` 时 `cx.notify()` 重绘。这三个按钮同样在切片三删掉了（IDEA 没有），选中样式搬去竖条。
   - 当时欠的"**按名字选具体面板**"已还：`DockArea::select_panel(PanelId, ...)`（`crates/base/src/dock/dock_area.rs:635`）
     配 `PaneTree::panels()` + `PanelView::panel_name`（`crates/base/src/dock/panel.rs:99,100`）反查身份，
     **不需要自建注册表**——实现落在 `dock/locator.rs`。
2. **面包屑三态** — ❌ 移出 M3，归入"之后"的编辑器层。
   - 证据：OpenIDEA 里根本没有叫 breadcrumb 的壳层组件，`breadcrumb` 只作为 keywords 出现在
     `src/editor/core/actions.ts` 的 `navigate.navigationBar`（"Jump to Navigation Bar"，`when: "projectOpen"`），
     即它是**编辑器层的弹层（Navigation Bar），且以"工程已打开"为前置条件**。放在壳语义里程碑会做成一块死 UI。
3. **工程标签色** — ⏸ 推迟到工程模型落地时一起做，规则先钉在这里。
   - 已查实的语义（OpenIDEA `src/workbench/projectColor.ts` + `tabColors.ts`）：9 个颜色槽（对应 IDEA 的
     `RecentProject.ColorN`）；槽位 = 工程名 hash（`h = h*31 + code`，取绝对值后 `% 9 + 1`）；
     标题栏方块显示 initials（驼峰取两个大写字母，否则首末词首字母，否则单字母，都无则 `?`）；
     可按工程根路径覆盖为槽位号或 `#rrggbb`，覆盖值持久化。
   - 没有工程就没有可着色的标签，所以这块必须跟工程模型同批。纯函数部分（hash、initials）届时直接照上面规则实现并单测。
4. **Overlay 层** — 🔧 范围已被证据改写：不用造宿主，接现成的。
   - 证据：`gpui_kit::open_window` 在 build 闭包返回后自己做 `base::Root::new(view, ...)`
     （`crates/kit/src/lib.rs:210`），而 `Root` 装的 `WindowState` 插件已经带
     `notification_layer` / `sheet_layer` / `dialog_layer`（`crates/component/src/root.rs:280,327,355`）。
     对外的就是 `WindowExt`：`open_alert_dialog` / `open_sheet` / `push_notification` / `close_dialog`。
     也就是说 M2 跑起来那一刻宿主就在了，之前用 `window.prompt` 是绕过了它走平台原生模态。
   - 已落地：Stale 存档的重置确认改用 `open_alert_dialog`（危险动作挂 `ButtonVariant::Danger`）；
     存档损坏、`load` 失败退回默认、落盘写入失败三处降级改为通知层可见，`eprintln!` 仍留一份给日志。
   - **硬约束**：构造期不能开浮层。`Root` 是在视图构造完之后才装的，`WindowState::update` 里是
     `expect(ROOT_MISSING)`，所以 `Workspace::new` 路径上的一切浮层必须 `window.defer(cx, ...)` 排到首帧之后。
   - 待做：右键菜单（`menu`）、命令面板（M5）都挂在这层上；退出前落盘失败仍然只能进 stderr——那时候窗口已经没了。
5. **边缘竖条 + 按面板激活** — ✅ 完成（2026-12-14 目视对拍已做，三门槛全绿 + 像素实测）。
   - 落地内容：`src/theme.rs`（竖条令牌，全部带 §2.5 来源键名）、`src/chrome/rail.rs`（三块竖条，只画不发判定）、
     `src/dock/locator.rs`（实时反查身份 + `reveal` 复原被关掉的面板）、`dock::FocusToolWindow(PanelKind)` 取代
     `ToggleToolWindow(DockPlacement)`，`alt-1` / `alt-7` / `alt-f12` 改绑面板。状态栏那三个我自加的侧栏开关已删。
   - 语义照 IDEA，不是照我上轮的开关：**点一个竖条按钮 = 打开该侧工具窗口并激活这一块面板**；
     点的正是当前激活面板且窗口已开 → 收起。判定做成 `dock::click_semantics(dock_open, panel_active)` 纯函数并单测。
   - 顺带关掉 `DockSkin::set_toggle_button_visible`（标签条上那个"收起相邻停靠区"的箭头）：IDEA 没有这个入口。
   - 对拍结果（截图在 `.scratch/v2-*.jpg`，测量走 `tools/measure_stripe.py`）：竖条底色 #27282C 宽 41、分隔线 #434345、
     停靠区 #0A0A0A；选中字形 #F8F8F8 ≈ `ICON_SELECTED`，未选 #A2A3A7 ≈ `ICON`；左竖条 5 枚图标全部落画。
     点 (20,53) 与按 `Alt+1` 效果一致：左侧停靠区收起（帧差 3640 / 3418 个采样点，全落在 x0..599），
     再点一次复原，往返后与初始帧只剩 223 点差异且全在 x0..99（竖条 hover 残影）。
   - **目视对拍抓出三个真缺陷**，都已定位根因修掉，写在这里防复发：
     1. **整窗白底**。`gpui_component::init` 里硬写 `Theme::change(ThemeMode::Light, ...)`
        （`crates/component/src/theme/mod.rs:36-42`），不翻这一层，`theme::rail` 的深色令牌就是画面里唯一的深色块。
        修：`app::init` 在 `gpui_kit::init` 之后主动 `Theme::change(ThemeMode::Dark, None, cx)`。
     2. **竖条图标画不出来**。`gpui_kit::assets::IconName` 是全量 1830 个名字，但 rust-embed 只按
        `crates/assets/default-icons.txt` 那 107 条生成 `#[include]`；`folder-tree` / `list-tree` / `boxes` / `hammer`
        不在名单里，`Assets::load` 直接 `Err(could not find asset at path ...)`，而 `svg().path()` 画不出来**不报错**，
        画面表现只剩一个空位。修：`src/assets.rs` 用 `icon_assets!` 单独内嵌这 5 枚，自建 `AppAssets` 合并回退到
        `Assets`，`application().with_assets(AppAssets)` 挂上。先写失败测试看到 Err 再实现（RED→GREEN）。
     3. **竖条点击与快捷键全被吞**。`Window::dispatch_action`（`gpui/src/window.rs:3244`）从**当前焦点节点**往上冒泡，
        无焦点时回落到 dispatch tree 的根节点，而 `dispatch_path(root)` 只含根与其祖先、**不含后代**——
        挂在 Workspace 根 div 上的 `.on_action` 于是收不到动作。证据：先点编辑区再点竖条能切标签，直接点零像素变化。
        修：`Workspace` 持 `focus_handle`，render 里 `.track_focus(...)`，`new` 里窗口空着时补一次 `window.focus(...)`。
        （`App::on_action` 是全局 bubble 监听，但回调只有 `&mut App`，拿不到 `&mut Window`，`toggle_dock`/`reveal` 用不了。）
   - 剩余缺口见 §2.5 的 4、5、6 条，另有竖条内 `⋯` 按钮与其上方 24 宽分隔线未画；选中块当时仍是铺满整格，
     已由 M4 切片 3 改成 30×30 圆角内缩块（契约与对拍见 §5 M4 与 §2.5 切片 3 表）、
     `Targets` 未改名、OS 层窗口 title 是空串（自定义标题栏的副作用，影响任务栏与 Alt-Tab，待列里程碑）。

- 不做：菜单栏与命令面板（M5）；窗口非激活态的 `alt.*` 配色（M4）；竖条按钮的拖拽重排（属编辑器/工程层之后的事）。
- 验收：手工清单逐条写进提交信息；有分支的纯函数（颜色槽 hash、initials）必须有单测。
  键位绑定不做单测——`KeyBinding::new` 是声明不是逻辑，为它写断言等于复述字面量。

### M4 视觉 — 进行中

- 范围：设计令牌整表落地 + **令牌层改成 JSON 驱动的四层解引用**（规范见 `CONVENTIONS.md` §12），形成
  "加主题、改配色、调尺寸都不动 `src/`"的地基。间距、字号、标签高度、配色方案（含 `alt.*` 非激活态）全部进表。
- 依据：**已定，见 §2.5 第 1 档**。上一轮写的"目前无依据、两条路待定"作废——数值不用扒 OpenIDEA 的 CSS，
  本机 IDEA 的 `ManyIslandsDark.theme.json` 就是成品真值；竖条那批键自切片一起住在
  `src/theme/idea-islands-dark.json`，`src/theme.rs` 的 `const` 表已删除。
- 结构选型（2026-12-14 定）：不自建主题引擎，也不 fork gpui-kit。gpui-kit 的 `ThemeRegistry` 已经有目录加载、
  `watch_dir` 热加载、自定义主题与逐键回退；缺的是 IDE 专有键——`ThemeConfigColors` 是 `#[non_exhaustive]`
  固定字段，塞不进去。所以 keyide 在同一份主题 JSON 里加 `ide` 段，两段各读各的（serde 忽略未知键）。
- 切片：
  1. **令牌层骨架** ✅（2026-12-14 完成，35 条测试全绿）：`theme/` 拆成 `mod`/`schema`/`resolve`/`loader` 四件，
     内置 `idea-islands-dark` 主题文件接管 §2.5 已抽到的竖条真值；`chrome/rail.rs` 改读
     `theme::stripe(cx, window_active)`，`src/theme.rs` 的 `const` 清零并删文件。落地时的三处偏差已记进
     `CONVENTIONS.md` 决策记录：取值入口叫 `theme::theme` / `theme::stripe`（不叫 `ide_theme`）、
     `window_active` 来自 `Window::is_window_active()`、`Cargo.toml` 新增 `serde` 用于 `derive(Deserialize)`。
     **启动目视对拍已跑（2026-12-14 晚）**：竖条 41/40/20 与分隔线 `1px #424447` 在运行时逐像素命中，
     换 JSON 不重编译也生效，数值与根因见 §2.5 的"运行时对拍"表。
  2. **壳层其余区域** ✅（2026-12-14 完成，见进度记录里"路线 A"那条）。标题栏 43 / 状态栏 32 进 `Chrome` 令牌层，
     在调用点 `.h()` 顶掉库常量。当年列的三条覆盖方式里选的不是 ②：**原话"壳层尺寸被库常量钉死、改不动"是错的**，
     `refine_style` 在常量之后调用，调用点顶得住，所以既不动库也不自拼壳。面板头描边 / 标签条 / 字号与间距
     仍未进表，挂在下面的切片 4b/4c 与 5 收尾（状态栏顶描边那条已由 4a 结案）。
  3. **选中态形状 + `alt.*`** ✅（2026-12-14 完成）。竖条高亮从"铺满按钮盒"改成 30×30 圆角内缩块；非激活态整组接 `alt` 段。
     **实现契约（第 5 档定死，不再靠看图猜）**：块 `30 × 30`、盒内左上偏移 `(5, 5)`、圆角半径 `6`
     （`stripeButtonArc = 12` 当直径用）；面板可见态底 `ActionButton.pressedBackground` = **#FFFFFF29**、
     hover 态 `ActionButton.hoverBackground` = **#FFFFFF17**、非激活竖条底 `alt.ToolWindow.Stripe.background` = **#33353B**。
     半透明值**不预先混色**（§12 那条铁律），叠色交给渲染层。渲染结构定为「cell div(41×40, relative, group)
     → 绝对定位高亮块(30×30 @5,5, rounded 6) → 绝对定位 Button(41×40，状态底色置透明，padding 让 content box
     恰为 30×30 @5,5)」：图标中心因此落在 (20, 20)，与 IDEA 的 20×20 字形落点 x10..29 对齐；点击仍只发一个
     `FocusToolWindow`，避免块与按钮双派发。
     **落地时对契约的两处补细**：① 按钮变体用 `custom` 而不是 `ghost`——`ghost` 的 hover 底色写在
     **状态样式**里，而调用方的 `.bg()` 只进 base 层，base 顶得住 selected（selected 末尾 replay 调用方样式）
     顶不住 hover，形状就会被库抢回去；`custom` 的 normal/hover/pressed 三档底色默认全透明。
     副作用是焦点环从 ghost 的 `Edge` 变成 custom 的 `Inside`，属库行为，先接受。
     ② 按钮盒必须显式给 `w`/`h`，`inset_0` 不行——库的图标-only 分支按 `Size` 反推 `.size(px)`，
     盒子会塌成 26.67 见方，把整格的内缩算错。运行时逐像素对拍与 `alt` 段验证见 §2.5 的切片 3 表。
  4. **竖条补齐**——**按 §2.5 第 6 档的源码证据重排过**，原来那一句"补 `⋯` + 分隔线 + 徽标"里只有
     状态栏描边这条是有据可做的，其余两项的存在性都挂在还没有的数据模型上，硬补是造东西：
     - **4a 状态栏顶描边归零** ✅（2026-12-14 完成）。走平台自己的叶子键 `StatusBar.topBorderWidth = 0`，
       新令牌 `Chrome::status_bar_top_border_width`，`status_bar()` 用 `.border_t()` 顶掉库里写死的
       `.border_t_1()`。配套的 `StatusBar.borderColor = transparent` **不进表**：宽度为 0 之后那条线根本
       不画，加进去就是 `unread_keys` 守卫要报的死键。运行时对拍见上面偏差 2。
     - **4b 面板注册表补全** ✅（2026-12-14 深夜完成结构 + 有出处的三块面板）。落点是 `panels::SPECS`
       一张表（字段形状对着平台 `RegisterToolWindowTaskData` + `ToolWindowDescriptor`）：每行给
       `name` / `title` / `hint` / `anchor` / `icon` / `closable`，`PanelKind::ALL` 由表推出，
       `layout::placement_of` 改成转发注册表，`chrome::rail` 改读 `panels::rail(anchor)` 而不是
       `layout::panels_of`——**竖条格子从此来自注册表，不再等于"默认打开了哪几块"**。
       新增三块都有双出处：`Commit`（第 7 档 LEFT 表 + 实测第 2 格）、`Problems`（第 7 档 BOTTOM + 实测的 `!`）、
       `Notifications`（第 7 档 RIGHT + IDEA 自己的 `IDEAPlugin.xml`）。图标要另补进 `assets.rs`
       的 `icon_assets!` 名单——`GitCommitHorizontal` / `CircleAlert` / `Bell` 不在组件默认那 107 枚里，
       门槛测试正是这么报出来的。`order` **不进表**：声明顺序就是格子序（平台 `build()` 也按 stripe 下标赋 order），
       再多一个字段就是两处脱节。运行时对拍 `.scratch/reg-330936.png`（不入库）：上组字形中心
       62.5 / 102.5 / 142.5，下组 947.5 / 987.5 / 1027.5（末格仍贴状态栏上沿 1048），右竖条 60 / 102.5，
       间距恒 40；改前是 2 / 2 / 1 格。
     - **4c `⋯` 按钮 —— 机制结案、按钮体仍不画（2026-12-14 深夜，第 8 档）**：判据核实到位了，
       但比原先写的更硬：归属侧默认 **LEFT** 且只有左条带它（`ToolWindowManagerState.kt:68`）、
       跳过条件是**四真**、清单是**整帧全局**不分 anchor（`ToolWindowsGroup.java:52`）、按钮可见性 =
       清单非空（`MoreSquareStripeButton.kt:132-151`）、弹层 `minPopupWidth = scale(300)` 从
       `(toolbar.width, moreButton.y)` 往右展开。同时全扫 2041 个 jar 证明 `hideStripeButton()`
       **零生产调用**，`isStripeButtonShow` 又只是"stripe 按钮组件在不在"（运行态）——所以成员集合
       静态证不出来。keyide 注册表里每块非 center 面板都占一格，按 IDEA 自己的规则 `⋯` 此刻就该隐藏；
       **不能为了让它出现而编一块面板**（违反"一模一样"）。落地条件：注册表出现 rail-less 面板时，
       `Slot::More` + `dropdown_menu` 一并做，规格照第 8 档那张表抄。
       本轮真正交付的是挡住 4d 落点的那枚 **左竖条第 3 格 = `Pull Requests`**（第 8 档结案）。
     - **4d 分隔线 ✅（2026-12-14 完成）与徽标点（仍挂起）**：`Spec` 补 `split` 字段（对应
       `ToolWindowDescriptor.isSplit`，V2 默认表里只有 `Structure` 为 true，出处 `:284-287`），
       画法按第 6 档 `StripeButtonSeparator.kt`：它**不是叠在按钮上画一线**，而是占一格高度的插入式组件
       （首选尺寸 32×11），所以 `chrome/rail.rs` 把竖条建成 `Slot` 序列（`Panel` / `Separator`），
       格子整体因此下移 11。线段 24×1 在盒内居中——与源码 `padding.left + (paintAreaWidth - 24)/2`
       等价（左右 padding 相等）。盒高进表为新令牌 `keyide.stripe.separator-box-height = 11`。
       运行时对拍 `.scratch/rail-sep.png`（不入库，无损 PNG）：线落在 **y128 × x8..31**，正好 24 像素宽、
       1 像素高，色 #424447 = 半透明令牌 #FFFFFF21 压在竖条底色 #26282C 上的合成值（没有预先混色，§12 成立）；
       `Structure` 格中心因此从 142.5 移到 **153.5**，位移 = 11，与盒高吻合。
       **与 IDEA 实测仍差一格**：那边的线在 y161..172，多出来的是缺口 5 那枚未证名的 LEFT 追加面板——
       我们只有 Project / Commit / Structure 三格，线只能在第 3 格前。这条**按现状画**（规则对、数据缺），
       等证名之后补一格就自动对齐，不需要改代码。
       徽标点仍无数据源（没有通知模型），继续登记为待通知计数进表。
  5. **无出处字面量清零** ✅（2026-12-14 深夜完成，取证见 §2.5 第 9 档）。原来的口径"要么找到出处、
     要么实测"在这里两头都落到了：
     - `layout.rs` 的 240/220/180 **整个换掉**——平台侧从来没有这种像素常量，存的是占比
       （LEFT/RIGHT `0.25`、BOTTOM 落 `DEFAULT_WEIGHT = 0.33`），运行时才乘 `rootPane` 的对应轴并
       `.toInt()` 截断。所以新增 `dock_weight` / `dock_size_for(placement, content)`，删掉三个像素数，
       轴选错或改成四舍五入都会被 `side_docks_take_a_fraction_of_the_matching_window_axis` 抓住
       （905 × 0.33 = 298.65，截断是 298 不是 299）。
     - `apply_default` 改为由调用方递内容尺寸：`Window::resize` 在 Windows 上是异步的
       （平台只往执行器丢一个 `SetWindowPos`），建窗当期 `window.bounds()` 还是系统初值。
       平台在同一个位置靠 `runOnceWhenResized` 推迟重试，我们靠递目标尺寸达到同样效果——
       不是绕开，是照抄它"不用脏尺寸"这条约束。
     - `app.rs` 的 900×560 换成 **1384×992**，出处是 2026-12-14 只读枚举量到的用户当下那个 IDEA
       窗口的**客户区**（外框 1400×1000、DPI 96、非最大化）。取客户区而非外框：gpui 的
       `Window::resize` 设的就是内容尺寸，`logical_size` 来自 `WM_SIZE` 的客户区宽高，与平台
       `rootPane.size`（含标题栏与状态栏，见第 9 档）同口径。窗口最小尺寸另有出处：IDEA 侧
       整层 `openapi/wm` 找不到任何帧级 `setMinimumSize`/`MINIMUM_*`，下限是组件最小尺寸算出来的
       自然结果，所以取宿主框架自家同类 gpui 窗口的 360×240（Zed 主项目窗口 `zed.rs:412-415`）。
     - 运行时对拍（干净 `KEYIDE_CONFIG_DIR`，无损 PNG）：客户区 1384×992、存档 size 346/346/327、
       画面分界线 x387 与 x996（各 346 宽）、y633 到状态栏上沿 y960（327 高）——三处全中。
     - 360×240 目视：不崩、竖条不重叠，但左栏占满、底栏被挤出、编辑区零宽 → 登记为缺口 7，本轮不改。
  6. **面板头那条带整条自绘** ✅（2026-12-15 完成，取数与接管理由见 §2.5 第 10 档）。
     - 令牌层先补齐 13 条：`ToolWindow.Header.height` / `labelLeftRightInsets` / `HeaderTab.leftRightInsets`
       / `underlineHeight` / `underlineArc` / `inactiveBackground` / `borderColor` / `background` /
       `HeaderTab.underlineColor` / `.inactiveUnderlineColor` / `HeaderTab.hoverInactiveBackground` /
       `keyide.ui.font-size` / `DefaultTabs.underlinedTabForeground`，`Header` 结构体按 §12 只在
       `resolve.rs` 一处解引用，`alt` 段四条全部接上。
     - 渲染层新增 `dock::skin`：`KeyideDock` 包 `DockSkin` 转发六条，只把 `tab_group_renderer()` 换成
       `KeyideTabGroup`；后者再包库的 `TabGroupSkin`，只换 `render_tab_bar`。单面板画标题带、多面板画标签条；
       **当时实现**选中格底部画 3 高圆角下划线（半径 = `underlineArc / 2`，四角全圆），该行为后来被缺口 15
       判定为误接旧 UI 并删除。点击选中、拖拽排序与投放照库的 `drag_panel` / `drop_panel` / `drop_item` 接回。
     - `Workspace::new` 因此不再用 `DockSkin::dock_area` 便捷入口（它把库自己的皮肤直接当渲染器装上，
       没留包一层的位置），改成手工 `DockSkin::new` + `DockArea::new(..).with_renderer(Rc::new(KeyideDock::new(skin)))`；
       随之删掉两条变空转的开关（取证写在代码注释）。
     - **与库的三处有意偏差**：① 拖拽预览自拼 `TabDragPreview`——库的 `DragPanelPreview` 字段私有、
       没有公开构造器，而且那块 96×30 的牌子本身是 gpui-kit 的发明，IDEA 没有对应物；② 不接库的
       drag-over 蓝色描边（`cx.theme().drag_border` 在 IDEA 画面里没有出处）；③ 不给 `set_preview_size`
       报尺寸——本项目的预览宽由文字自适应，起手时量不出来，留默认零值。另外头部右侧的 `×` / 中键关闭 /
       `⋯` / chevron 一律没画，理由与判据登记为缺口 8。
     - TDD 与变异检查：RED 是一条 `missing ElementId Name("panel-header") in scope []`（渲染契约先于实现）。
       四条渲染测试写完后逐条反向改坏验证它们真会咬：`label_insets.left → .right` 只有
       `the_title_starts_at_the_header_label_inset` 红（16 ≠ 12）；`underline_height → underline_arc`
       只有 `two_panels_turn_the_band_into_tabs_with_an_underlined_selection` 红（4 ≠ 3）；给下划线加
       `.top_0()` 同一条测试的底沿断言红（3 ≠ 40）；把带高写死 `px(41.)` 时**只有**
       `a_dropped_in_theme_moves_the_band_without_recompiling` 红（41 ≠ 64），正好说明"丢 JSON 不重编译"
       这条是它在守，而不是那条 41 的几何测试；把选中判断换成恒真，新加的"未选中格没有下划线"断言红。
       三门槛：`fmt --check` 干净、`clippy --all-targets -D warnings` 零告警、`cargo test` **72 项全绿（+4）**。
       运行时目视对拍**已做完并通过**（`.scratch/header-check.png`，逐像素表见 §2.5 第 10 档末）：带高 41
       （我们这一侧含自己画的 hairline；IDEA 那一侧的"41 含 hairline"后来被无损图判为量错对象，见 6b 与缺口 10）、
       文字落点 x53、底 dock 同一条带同结论。当时记下的下划线 #4A88C7 三行是旧 UI 误接的取证，后来已由缺口 15 删除。
       这一跑另外抓到竖条外沿那条没出处的 1 像素描边 → 缺口 9。
  6b. **竖条外沿描边删除（缺口 9 结案）** ✅（2026-12-15 同日）。生产代码只动 `chrome::rail::column`：两条
       `border_*_1` 与随之无读者的 `border_color(rail.separator)` 删掉，竖条盒回到令牌宽度 41；`dock/skin.rs`
       与这条测试的注释按下面那组探针结果改写，逻辑没动。
       取证走 IDEA 的**无损**客户区图（`.scratch/idea-lossless-2026-12-15.png`，第一次拿到，见 §2.5"IDEA 无损复核"）：
       x41 列 y52..621 连续 570 行都是面板底色，没有亮线。**这一跑同时推翻一条旧实测**：先前记的
       "IDEA 头部 y43..83 含 hairline"量的其实是编辑区标签条的下沿——IDEA 的工具窗口面板底色与头部带
       同为 #191A1C，带下沿根本没有横线。于是我们的 `border_b_1` 落点存疑，另登缺口 10（键是真的，画在哪没证），
       连带把"新 UI 把工具窗口画成圆角浮层、与编辑器之间留窗口底色缝"登为缺口 11。
       TDD：先写 `the_rail_box_is_exactly_the_stripe_width`，RED 是 `42 ≠ 41`（正是 border 撑出来的那一像素），
       删完转绿；变异检查两轮——RED 那一跑两条 border 俱在，先咬左断言（42 ≠ 41），再单独只给右竖条加回
       `border_l_1` 跑一轮，红的是 `keyide-rail-right`，说明两条断言都活着而不是只有一条在守。
       为此给竖条盒加了元素 id `keyide-rail-left` / `keyide-rail-right` 与 `.test_support()`（渲染路径不读，纯落点）。
       运行时复验 `.scratch/rail-check.png`：x38..40 = #26282C、**x41 = #191A1C**、头部墨迹仍 x53 起；当时仍有
       y80..82 的 #4A88C7 下划线，这是旧 UI 误接的实现记录，后来已由缺口 15 删除。
       顺手做掉一处**机制表述纠错**：切片 6 原先把"41 + 1 描边仍是 41"归因于"taffy 默认 border-box"，而 6b 里
       竖条加一条侧边框却从 41 撑到 42，两句话互相打脸。探针：把面板头那条临时改成 `border_b_2()` 跑
       `the_header_band_takes_the_theme_height_not_the_library_thirty`，盒高**仍是 41**——所以纵轴画在盒内、
       横轴画在盒外都是实测现象，机制没查，两处注释与 §2.5 都改成只记现象（缺口 10 因此还多了一条几何事实：
       删掉那条底边框只会把第 41 行换回底色，带高不动）。73 项单测（+1）+ `fmt --check` + `clippy -D warnings` 全绿。
  7. **头部带的条件画线与按钮语义取证（缺口 8、10 结案）** 📋（2026-12-15，**纯取证，不改代码**；缺口 10 的实现
       由 7a 同日完成，缺口 8 只剩实现）。全部结论写进
       §2.5 第 11 档，三条最有价值的：
     - **底线是条件画**：`UIUtil.drawHeader:1487-1489` 用 `ToolWindow.Header.borderColor` 在 `height-1` 画线，
       但 `ToolWindowHeader.paintComponent:342-353` 在新 UI 下把它收成四条 OR（BOTTOM / TABBED 且内容数 >1 /
       `hasTopToolbar()` / 内容滚动过），并可被 `HideHeaderBottomLine` 否决。IDEA 的 Project 面板四条全假 ⇒
       静止态**没有底线**，与无损图零墨迹一致。所以缺口 10 不是"键错"也不是"落点错"，是**我们少写了一个条件**。
     - **右端那排是 ActionToolbar，而且默认不可见**：成员由 `getChildren` 现算（`ToolWindowHeader.kt:137-171`），
       显隐走 `InternalDecoratorImpl.updateActiveAndHoverState:1067-1078` 的 alpha 四条件。这条直接改变验收口径：
       "和 IDEA 一模一样"在静止态就是**一个按钮都不画**，我们目前恰好不画，缺的是 hover 态而不是常态。
     - **`DefaultTabs` 没有 close 类键**：JBUI 里那 9 条键是全集，`hoverCloseIcon`/`closeButtonSize`/`tabsCloseButton`
       全 platform 零命中，两份成品主题连 `DefaultTabs` 段都没有——第 10 档那句猜测作废。中键的真实定义是
       `UIUtil.isCloseClick:1855-1858`（`BUTTON2` 或 `BUTTON1 && shift`），且标签条与头部空白行为不同。
     - 后续拆片（各自要 TDD + 对拍，不并成一坨）：**7a 已完成 ✅**（2026-12-15，把 `drawBottomLine` 的四条件落进
       `dock::skin`：单面板无底线、多面板有、底 dock 恒有；`hasTopToolbar`/滚动两条按 false 并留注释。对拍与
       取舍见 §2.5"切片 7a 落地与运行时对拍"），**7d 已完成 ✅**（2026-12-15，先跳到它：按钮成员的图标名与
       尺寸取证，纯读源码，见 §2.5 第 12 档），**7b** hover 态的
       alpha 显隐语义（含 `showsHeaderIconsAlways` 的 `scale(120)` 窄条例外；`ui.ActionButton` 那六条键已核到
       齐备、`ui.alt` 无覆盖，所以这一片不需要新令牌；另外 Lucide `Minus` 比平台那根横杠明显偏短，画不画
       自绘横线要在这一片目视判），**7c** 鼠标语义（中键/Shift+左键
       关内容 vs 收整侧、双击最大化、alt 收这块）。缺口 8 的取证**已由 7d 全部结案**
       （2026-12-15，图标名 / SVG 几何 / 钮盒 20×18 / 文案键 / 主题覆盖 / gpui-kit 近义字形，见 §2.5 第 12 档），
       剩下的只有实现。
     - 7a 另留一条**待议**（不是偏差）：平台那 1 像素线不参与布局（`drawHeader` 先铺满 `height` 再在 `height-1`
       画线），我们用 `.pb(HAIRLINE)` 把内容区压到 40 行。下划线已按缺口 15 删除，所以待议只剩内容区是否占满 41 行；
       若改，重新验证底线与内容落点，单独一片再定。
  8. **面积优先重排期 · 底色接线**（2026-12-15 起，**8a 已完成 ✅**）。复盘：前七片把力气花在 41 高的面板头上，
     而它占屏不到 5%；真正占八成的面板体一直吃库默认 `#0A0A0A`，这就是"UI 相似度不到 20%"的算术根因。
     8a 把 `KeyideTabGroup::frame` 的底色接到 `ToolWindow.background`（令牌链路、为什么叠一次就顶得掉、
     以及两张运行时对拍表都在 §2.5 第 13 档；顺带在 8a 里查证出 IDEA 的 `#1F2024` 是**光标行高亮**
     而不是编辑区底色，中心区因此不需要单独令牌）。后续两片按面积排序：
     **8b** 文件树的真实行（图标 / 文件名 / 展开箭头 / 选中行块，替掉 `panels.rs` 的占位文字——
     那块文字现在正是那八成分数里的内容）**✅ 已完成**（2026-12-15，新增 `dock::tree` + `Tree` 令牌接线 +
     图标逐字节提取，见 §2.5 第 15 档与 §5 进度日志），**8c** 编辑区表面（行号槽、面包屑、代码文本、光标行 `#1F2024`）。
     再往后才是头部细节的 7b/7c——它们单位面积的视觉权重远低于这三片。
     **顺序插一片**（2026-12-15 第 14 档追加）：**切片 9 = 修缺口 14** ✅，把 `alt` 从「窗口失焦档」改成「设置开关档」，
     动 `theme::{stripe,header}` 与 `chrome::{rail,title_bar,status_bar}`、`dock::skin` 五个调用点的 `window_active` 入参。
     排在 8b 之前是因为它**已经画进画面**：窗口一失焦整窗变亮，而 IDEA 不会——面积与 8b 同级，且每往下一片多接一次
     就把错口径埋得更深。提交 `8514fe9`。随后紧接缺口 12 的常态底色接线。
  9. **删除工具窗口标签下划线（缺口 15 结案）** ✅（2026-12-15，提交 `6361466`）。源码取证确认当前 IDEA 新 UI 的
     `IslandsTabPainter.paintUnderline` 是空函数，IDEA 无损图的工具窗口头部带也无 `#4A88C7` 像素；删除
     `dock::skin` 的下划线元素、`Header` 的 4 个字段/键和主题里的 4 个组件键及 2 个孤立调色板键。
     TDD：先以临时下划线元素触发 `two_panels_turn_the_band_into_tabs_without_any_underline` 变红，再删除生产元素转绿；
     主题键守卫同步清掉无消费者的键。三门槛全绿：`cargo fmt --all -- --check`、
     `cargo clippy --all-targets -- -D warnings`、`cargo test --bin keyide`（75 项）。
  10. **缺口 12：状态栏底色接主题** ✅（2026-12-15）。按切片 9 已修正的语义固定读取 active 档，
     `Chrome.status_bar_background` 从 `StatusBar.background = main-window-bg` 解出 `#26282C`，
     `chrome::status_bar::status_bar()` 用 `.bg()` 接上。内置主题只在 components 保留该键；
     ManyIslandsDark 的 `ui.alt` 没有 StatusBar 覆盖，所以 alt 段不伪造键，由逐键继承得到同值。
     新增 1 条键值替换测试，并加 1 条内置 alt 继承断言；运行时 `.scratch/keyide-status-bar.png`
     的底部 32 行全部 44,288 个像素均为 `#26282C`。
     `fmt --check`、`clippy --all-targets -D warnings`、76 项单测全绿。
- 验收：往主题目录丢一份改过色值的 JSON、不重编译，界面跟着变——这条已由
  `theme::tests::dropping_in_a_json_replaces_the_shipped_stripe_width` 自动化（写 41→64 的临时主题目录，
  断言解出来的 `stripe.width` 变成 64）；§2.5 实测数的对拍测试是 `the_shipped_theme_lands_on_the_measured_stripe_geometry`。
  切片 6 把这条验收从"解出来"推到"画出来"：`dock::skin::tests::a_dropped_in_theme_moves_the_band_without_recompiling`
  写一份只改 `ToolWindow.Header.height` 的 partial JSON，装载后**渲染一帧**量那条带的实际高度（41→64），
  所以"改 JSON 不动 `src/`"这条从此在渲染层也有守卫，而不只在解析层。带子本身的对拍测试是
  `the_header_band_takes_the_theme_height_not_the_library_thirty`（断言读的是令牌而不是库那个 30）。
  剩下的运行时目视对拍**已做完并通过**（2026-12-14 晚，见 §2.5 的"运行时对拍"表）：A 跑基线、B 跑
  `KEYIDE_THEMES_DIR` 指向 `stripe.width=64` 的同名主题、C 跑无损重测复核，另附一份坏 JSON 验证降级可见。
- 剩余缺口：见 §2.5 末尾那份编号清单的 **4、5、6、7、11、13** 条（`Targets` 的 IDEA 叫法、UIA 语义档、首格起始行的 4 像素、
  最小尺寸下编辑区被挤没、新 UI 把工具窗口画成圆角浮层后与编辑器之间那条缝、分缝吃库默认 token）。
  第 12、14、15 条已分别随状态栏底色、`alt` 设置语义和下划线删除结案。
  第 9 条（竖条外沿借来的 1 像素描边）
  已随 6b 结案；第 8 条与第 10 条在切片 7 取证结案——机制全有出处，剩下的是实现（见切片 7）。第 12、13 条是
  切片 8a 对拍时顺手照出来的，不在原计划里。第 14 条来自第 14 档的整表提取，**它推翻的是第 3 档与第 13 档共同的
  触发条件口径**，所以排在 8b 之前单独一片修，别把错口径再往下接。
  原清单的图标本体尺寸与底部竖条排布已随切片三实测结案；分隔线宽度已改由第 2 档源码定死。
  切片 3 新增两条**只在运行时没验到**、数值已经进表并被单测锁住的：hover 档 #FFFFFF17（要移动用户光标）
  与非选中格的焦点环样式（`custom` 变体给的是 `Inside`，ghost 当年是 `Edge`）。
- 不做：自创图标体系；在 Rust 里为具体主题写分支。

### M5 入口层 — 进行中（内核 + 常驻条载体已落地，见文末「切片 11」）

- 范围：菜单栏、命令面板（Search Everywhere 的等价物）、快捷键表落地。第一期交付到"注册表 → 载体无关产出面 → 一个真消费者"，面板与第二载体在切片 12。
- 代码落点已定：内核写 gpui 原生动作层（引用路径走 kit 透传），外壳优先复用 kit 部件，见 §2.2.1。
- 不做：插件市场、热加载、OpenIDEA/Wasm 宿主（另起里程碑）；工具窗口贡献点已由切片 10 落地。
- **载体裁定（2026-12-16，考古后改）→ 同日撤回 → 已裁 B 并落地（11·6 结案）**：原裁"挂**汉堡按钮**、不做常驻菜单条"，依据是用户截图实测——`y<43` 只有一条工具条带、汉堡在 x≈45..65，New UI 下**没有常驻菜单条**（平台侧对应 `MainMenuDisplayMode` 的 "Hide under Hamburger Button"）。**同日用户回传展开态取证后该前提作废**：`主菜单` 是设置项，两态为 `显示合并到主工具栏` / `隐藏至汉堡按钮`，IDEA 出厂与用户本机当前都是**合并态**——12 个中文标题（`文件(F) 编辑(E) 视图(V) 导航(N) 代码(C) 重构(R) 构建(B) 运行(U) 工具(T) Git(G) 窗口(W) 帮助(H)`，实测团块 x 段见 `docs/2026-12-16-m5-action-layer-design.md` §4.1）就常驻在那条 43px 带里。⇒ 用户选 **B：常驻菜单栏优先，汉堡退后续切片**，结构性结论不变：两态是同一内核的两个消费者。
- **B 的落地形状与本案草图的一处差异**：kernel 侧产出面是载体无关的 `tree(Place, &App) -> Vec<Node>`（`src/action/tree.rs`），kit 侧唯一消费者是 `src/action/carrier.rs`（`to_menus` → `App::set_menus` + `GlobalState::set_app_menus` + `AppMenuBar::reload`）。草图写的"点开现算"在 kit 上**做不到**：`AppMenuBar` 是静态快照（`reload` 整棵 clone `app_menus()`），故补了一层"状态变更即重算"的 `refresh`——这正是 §2.1 那条"多写一层薄封装"的代价，实测落成两个函数。汉堡载体届时接同一个 `tree()`，内核零改动。
- **M5 剩余**：~~命令面板（§7 整节，切片 12）、`unverified:` 抄表补齐~~ **均已由切片 12 完成，M5 已收官（12·1–12·5）**——面板、抄表补齐、文档同步全部落地，遗留缺口清单见 spec §13（图标位、命令表、SE 全量、可编辑键位等）。原列的"组级置灰的库侧差形"已由用户终审裁定 C 结案（接受组不灰，11·7），状态版本源同时落地（`action::state` + `carrier::watch`，见文末「切片 11」）。
- **刷新档位裁定（2026-12-16）**：呈现是状态的**纯函数**，状态变更即重算；不译平台的 `UpdateSession` / fast track 预算 / `cancelAllUpdates`（gpui 单线程，无 EDT 阻塞问题）。代价：`update` 必须是 O(1)，慢数据一律走"预先算好再登记"，不许在呈现里查。
- **键位裁定（2026-12-16）**：集中一份 `src/action/keymap.rs` 表（从 `$default.xml` 421 项里只挑已实现的），派发仍走 `cx.bind_keys`，显示按动作 id 反查。可编辑键位方案（平台是 `<config>/keymaps/<名>.xml` 差量）不在第一期。

### 之后 — 已升为平台主线（2026-12-17 改版）

原「不在第一版排期」的编辑器 + clangd、工程模型（CMake 解析与目标列表）、插件宿主，现已升为平台主线：

- 编辑器/语言：LSP + Tree-sitter + 平台模型（§1.2 D-P2，P3）；
- 工程模型/CMake 导入：P4；
- 插件宿主：P1 编译期内核 + 通用 EP/服务；外部插件未来走进程外 Extension Host（§1.2 D-P1，P5 后按需）；
- 全部范围与验收见 §1.4 P 系列。

## 4. 已知缺口与风险

| 项 | 现状 | 处置 |
| --- | --- | --- |
| 视觉规格 | 尺寸与配色有第 1 档真值 + 第 4 档实测；**选中态底色两处来源互相矛盾**（见 §2.5 缺口 2） | M4 用 UIA 档或重截澄清，不靠猜定色 |
| gpui-kit 图标目录 | `IconName` 全量 1830 个名字，二进制只嵌 `default-icons.txt` 的 107 条；缺的不报错，画出来是空位 | 每加一枚新图标都要过 `assets.rs` 的 `every_rail_icon_ships_in_the_binary`，别靠目视发现 |
| 壳层尺寸不读主题表 | gpui-kit 的 `TITLE_BAR_HEIGHT = px(34.)` 是 crate 常量，`StatusBar` 干脆没有固定高度（靠 item 的 `.py_1()` 撑，空栏塌成 9）。**但"改不动"是错的**：`TitleBar::render`（`title_bar.rs:500` 定高）与 `StatusBar::render`（`status_bar.rs:105`）末尾都调 `refine_style`，而 `refine` 是"后给的 `Some` 覆盖先前值"（`gpui-pre-derive-refineable/src/derive_refineable.rs`），所以调用点 `.h()` 顶得住，不必改库 | 切片 2 已按此做完（见 §2.5 的切片 2 实测）。**残留**：库里另有两处按 34 算落点——`dialog.rs:802` 的 `dismiss_below_y` 与 `inspector.rs:504` 的条高，都在库内部拿不到，差 9 像素的实际影响是"点标题栏下沿会不会关掉模态框"；`notification.margins.top` 与 `sheet.margin_top` 是 `Theme` 公开字段，已在 `app::sync_overlay_offsets` 补差值对齐 |
| OpenIDEA 克隆是稀疏 + partial 检出 | 文件在 git 对象里，磁盘上没铺出来，只能 `git show HEAD:<path>` 读；`git grep HEAD` 会为补对象联网，github 443 超时直接失败 | 检索改用 `git ls-tree` 列名 + 按需 `git show`，或先 `git sparse-checkout` 铺开 |
| 磁盘代价 | 单个 Rust 工程 `target/` 涨得极快，keyide 一次 `cargo check` 就 9.41 GB | 工程一律建在 D 盘；同时并存多个 Rust 工程前先算账 |
| 工具链漂移 | 钉死 1.100.0；上游 Zed/gpui 升版本时可能再撞编译期失败 | 出错先比对上游 `rust-toolchain.toml`，不要盲升 stable |
| M5 入口层取证 | 载体已裁 **B（常驻菜单栏）并落地**（见 §M5 与 `docs/2026-12-16-m5-action-layer-design.md` §3/§9）；File 菜单几何已结案，**二级弹层相对位移与命令面板仍无参考图**；用户 2026-12-16 回传的那批图经平坦区色彩计数判定为**有损**（40000 px 内 211 色 vs 无损基线 90000 px 内 2 色），色值档不可信，且 43px 带左半被暖色污染 | 色值与像素档一律用 `tools/grab_window.py` 现抓（§2.5 第 1 档）；弹层是独立窗口，抓法待验。几何结论可先用（±1..2px） |
| M5 库侧差形：组级置灰不显 | kit 只接叶子 `MenuItem::Action` 的 `disabled`（`popup_menu.rs:895-908`，那一格 `:907`）；`submenu()` 写死 `disabled: false`（`:122-129`）且 `:914-917` 丢弃 `submenu.disabled`；顶层 `app_menu_bar.rs` 全文 0 次 `disabled` ⇒ spec §1/§5 的"空组置灰"在 11·6 收官时只兑现"不消失"。**已由 11·5 复审官真窗口取色实证**（RGB 和恒 489 vs 637/750），不是推断。内核 `Node::Submenu.enabled`/`rules::group_enabled` 照留，载体不投影组级灰——**11·7 用户裁定 C 接受组不灰，已结案**（spec §9 待决项 2 与 §12） | 验收口径改为"空组保留但不置灰"：`carrier` 把顶层 `Menu.disabled` 与嵌套 `MenuItem::Submenu.disabled` 写死 `false`，删掉两格死写入（改库违反只读、自绘要整条替换 `AppMenuBar`，两条都不走）。今天 12 组全有内容，画面看不出差异 ⇒ 不是现行 bug |
| 新建会话图标（缺口 16） | 真值图 x1543..1554 是 12×14 圆角外框 + 内部渐变芯的图标；本机 IDEA/IDEA 的 air-plugin 只有 `icons/queue/newChat_dark.svg`（两个对话气泡） | 已按字节提取该最近资产先用，不自行绘制；等插件升级或找到 jar 出处后改 `extract-platform-icons.py` 表重跑（§2.5 第 16 档 D2） |
| M5 抄表可信度 | `catalog.rs` 里 **14 处** `unverified:` 前缀（12·4 重数，11·6 原记 28）：四处已在 12·4 逐条对着描述符/jar 复核并钉到真 id（`NewElementMenu`/`CMake.CreateLists`/`LocalHistory`/`SaveFileAsTemplate`），剩余带前缀的动作 id 只剩 10 个占位组共用的合成行 `unverified:整组待抄`（平台无此 action，无 id 可钉），其余为注释里的机制说明。12 组中只有 File（实测清单）与 Window（注册表现算）有真内容，其余 **10 组**是 `placeholder` 空壳。`Presentation.java` **已于 11·6 在 clone HEAD `7f5226889` 取到并逐行验真**（先前记的"partial clone HEAD 取不到"是取证路径写错——克隆在 keyide 仓库之外的 `_ref/`，不是上游缺文件）⇒ 该文件的两处行号不再是待复核项；`searchable` 子项仍是推测，但理由与它无关（见 spec §11 第二条） | 这批行一律建成 `Stub`（恒灰、不派发），错一个 id 的代价是"将来实现对不上"而非"现在崩"。补抄与复核排后续切片，逐组进行时顺手摘 `unverified:` 前缀 |
| 平台范围/工期 | IntelliJ Platform `platform/` 有 192 个模块、约 3.5 万个 Kotlin/Java 文件；全量对齐是多年工程 | 按 §1.4 P0–P5 只建最小平台内核 + LSP/Tree-sitter 路线，不搬 Swing/PSI；P1/P2 先做，P3+ 开工前按实际调整并先改 §1；假插件/示例插件只用于验证扩展点，不当作产品交付 |
| 插件契约与隔离 | P1 编译期插件无运行时隔离，插件崩溃可拖垮 IDE；公开 API 一旦被外部依赖就需要稳定承诺 | 扩展点用窄接口 + 数据对象，不暴露 `App`/`Window`/GPUI `Entity`；内置插件与 IDEA 参考产品都走同一入口；第三方隔离留给未来进程外 Extension Host；不做 dylib 通用 ABI |
| 后台任务取消与测试 | GPUI `Task` 是协作式取消（drop 仅在 await 点生效），长同步循环不检查取消就停不下来 | 统一走 `TaskService`：CancelToken + generation + 分片检查点；进度节流（50–100ms/批量）；用 GPUI test scheduler 虚拟 timer 验证取消/过期/竞态，不用 sleep/墙钟断言；禁自建 `std::thread` 池/tokio/rayon |
| 外部依赖与语言服务器 | P3 需引入 Tree-sitter/LSP 客户端相关 crate；语言服务器（clangd/rust-analyzer 等）来自用户环境，平台不内置二进制 | 引入新依赖前证明必要性并核对许可/体积/维护状态；无服务器时必须能靠 Tree-sitter/纯文本降级；服务器进程管理/重启/日志纳入 TaskService 与 Readiness |
| 外观冻结与回归 | 平台改造容易顺手动到标题栏/主题/图标/IDEA 常量，违背「现阶段不改外观」 | 现有 `chrome/`、`theme/`、`idea-islands-dark.json`、IDEA 图标与 `TITLE_PROJECT` 保持原样；每片跑现有测试 + 外观基线核对；去 IDEA 化/品牌替换只在发布前单独切片 |
| 插件 id 是编译期 `&'static str` | P1 `PluginId(&'static str)` 只够编译期插件；未来进程外/WASM 插件 id 来自运行时清单 | 引入运行时插件时把 `PluginId` 换成 intern/String 或句柄，并同步描述符/失败清单/EP 条目元数据；P1 API 不接收运行时字符串 |
| TaskService 进度无定时节流 | `ProgressReporter` 只保存最新快照（天然合并），不按 50–100ms 发事件；不会逐项刷 UI，但也还没有主动通知/订阅 | 接状态栏/进度 UI 时按帧或 50–100ms 读 `revision`/快照做刷新节流；不改后台写最新快照的契约 |

## 5. 进度记录

| 日期 | 事件 |
| --- | --- |
| 2026-12-14 | M1 通过：钉 `1.100.0` 后 `cargo check` 零告警，IDEA 假报错消失 |
| 2026-12-14 | M2 通过：停靠区 + 布局持久化，14 项单测全绿，实机落盘成功 |
| 2026-12-14 | 立 `CONVENTIONS.md`；本计划文档落进仓库根目录 |
| 2026-12-14 | M3 切片一：工具窗口开合（动作 + Alt+1/Alt+F12 + 状态栏选中态），14 项单测仍全绿 |
| 2026-12-14 | M3 切片二查实浮层宿主已由 `open_window` 装好，降级提示改走通知层与 AlertDialog |
| 2026-12-14 | 克隆 intellij-community（稀疏，仅 `platform/`+`images/`，500 MB 落 D 盘），据此钉死 §2.4 的静态/实测分界 |
| 2026-12-14 | M3 切片三：三块边缘竖条 + `FocusToolWindow(PanelKind)` 按面板激活，删状态栏自加开关，新增 `theme.rs`/`dock/locator.rs`；21 项单测 + `clippy -D warnings` + `fmt --check` 全绿，**目视对拍仍待用户放行** |
| 2026-12-14 | 第 4 档实测改走截图量像素（UIA 未做）：竖条 41 宽 / 间距 40 / 字形 20 / 选中块 30×30 / 分隔线 24 宽 / 标题栏 43 / 状态栏 32，底部按钮归左竖条下组——§2.5 缺口 1、3 结案 |
| 2026-12-14 | M3 切片三目视对拍通过，顺带修掉三个真缺陷：整窗白底（`gpui_kit::init` 固定 Light）、竖条图标不画（Lucide 未内嵌，自建 `AppAssets`）、动作被吞（无焦点时只走 dispatch tree 根，加 `track_focus` 锚点）；23 项单测全绿 |
| 2026-12-14 | 抓屏口径改为无损：Computer Use 的 JPEG 色度抽样把竖条量成 39~41 浮动，整屏 `ImageGrab` 又被上层窗口遮挡。新增 `tools/grab_window.py`（`PrintWindow(PW_RENDERFULLCONTENT)` + `GetDIBits` 裁客户区，只读画面不发输入） |
| 2026-12-14 | **M4 切片 1 运行时目视对拍通过**：竖条 41 / 间距 40 / 字形 20 / 分隔线 `1px #424447` 逐像素命中，且 `#424447` 正好等于 `white/13` 叠 `#26282C` 的算值——证明半透明没被预先混平。跑 B 只换 `KEYIDE_THEMES_DIR` 里一份同名 JSON（41→64），不重编译即生效，图标在新盒子里重新居中；同目录塞坏 JSON 只在 stderr 留一行降级提示。三处真偏差已定位到根因（标题栏 34/43、状态栏 9/32、选中态铺满而非 30×30 圆角内缩），见 §2.5 与 §4 |
| 2026-12-14 | **M4 切片 2（壳层尺寸）完成**：先按证据重排三条选型——原话"壳层尺寸被库常量钉死、改不动"是**错的**，`refine_style` 在常量之后调用，调用点顶得住，于是选路线 A（不改库、不自拼壳）。新增 `Chrome` 令牌层（`keyide.chrome.*`，含 `alt` 覆盖）+ 两份 JSON 各两条带出处的实测键，`title_bar`/`status_bar` 改为读令牌，`app::sync_overlay_offsets` 给通知与抽屉补 +9 差值。运行时实测：标题栏 43、状态栏 32 精确命中，竖条整组下移 9，通知气泡上沿 y59 = 34+16+9；39 项单测 + `clippy -D warnings` + `fmt --check` 全绿。遗留：库里 `dismiss_below_y` 与 inspector 条高仍按 34 算（拿不到）、上组字形比 IDEA 低 4 像素（当时归因 `leftStripeIcon` 不对称内缩，**随后被第 5 档推翻，现记缺口 6**）、状态栏 1 像素顶描边（IDEA 为 0） |
| 2026-12-14 | **M4 切片 3（选中块形状 + `alt` 段）完成**：`Stripe` 加 5 个字段（3 尺寸 + 2 半透明色），JSON 侧按 palette→alias→components 四层补齐 `ActionButton.pressedBackground`/`hoverBackground` 与 `keyide.stripe.highlight-*`，`alt` 段首次填值 `ToolWindow.Stripe.background = main-window-bg-alt`。渲染改成「cell 两层」：外层 div 画 30×30 @ (5,5) 圆角 6 的块，`Button` 换 `custom` 变体只管点击/焦点/tooltip（`ghost` 的 hover 底色在状态样式里，base 层顶不住）。运行时逐像素命中：块 y48..77 × x5..34、填充 #494B4E = 白 16.1% 叠 #26282C；再起第二个实例抢焦点验 `alt`——失焦窗口竖条底 **#33353B**、块 #54555B，都是叠色自己算对的，没有为 alt 单开颜色键。踩到 `inset_0` 让库把按钮盒塌成 26.67 的坑（字形左移 6 像素），显式宽高才压得住。43 项单测 + `fmt --check` + `clippy --all-targets -D warnings` 全绿 |
| 2026-12-14 | **M4 切片 4 取数 + 4a 完成**：先按第 6 档把切片 4 拆成 4a/4b/4c——`⋯` 的可见性挂在"存在未上竖条的工具窗口"（注册表补全前恒假）、分隔线挂在 `isSplit` 用户可变态、徽标挂在通知计数，三项都没有数据源，硬做就是造 IDEA 没有的东西；同时更正第 4 档一条误记（y231 那条亮线是 `⋯` 的三个点，真分隔线在 y166 × x8..31）。4a 走平台叶子键 `StatusBar.topBorderWidth = 0`：`Chrome` 加 1 字段（不带 `keyide.` 前缀，换主题跟着走），`status_bar()` 用 `.border_t()` 顶掉库的 `.border_t_1()`。运行时对拍：修复前 y1048 是 #262626 描边行，修复后与状态栏同为 #171717。TDD 走满 RED→GREEN，其中一次 RED 是夹具里插重复键、serde 取后者导致断到 0，改覆盖原值才对。45 项单测（+2）+ `fmt --check` + `clippy --all-targets -D warnings` 全绿 |
| 2026-12-14 | **M4 切片 4b（面板注册表）完成，并推翻第 6 档两处判断**：取数终点是 `defaultToolWindowlayoutProvider.kt:274-309`——平台自带的 New UI 默认竖条表，V2 给出 LEFT = `Project`/`Commit`/`Structure`(带 `isSplit`)、RIGHT = `Notifications`/`AIAssistant`/`Database`/`Gradle`/`Maven`、BOTTOM = `Version Control`/`Problems`/`Problems View`/`Terminal`/`Services`，`order` 由 `:233-236` 按 stripe 下标赋（新记第 7 档）。据此更正两处旧结论：① 分隔线不是"用户可变态"，`isSplit` 的默认值来自静态声明；② `ToolWindowEP` 既没有 `order` 也没有 `secondRow`，那个属性叫 `secondary`。代码侧 `panels::SPECS` 一张表接管 name/title/hint/anchor/icon/closable（`ALL` 由表推出），`placement_of` 变转发，`chrome::rail` 改读 `panels::rail`——竖条格子不再等于"默认打开了哪几块"。新增 `Commit`/`Problems`/`Notifications` 三块（每块都有表 + 实测双出处），图标补进 `icon_assets!`（`GitCommitHorizontal`/`CircleAlert`/`Bell` 不在默认 107 枚里，是门槛测试报出来的）。运行时：上组 3 格 62.5/102.5/142.5、下组 3 格 947.5/987.5/1027.5、右 2 格 60/102.5，间距仍恒 40。48 项单测（+3）+ `fmt --check` + `clippy --all-targets -D warnings` 全绿。遗留：IDEA 往 LEFT 追加的第 3 枚仍未证名（挡住 4d 的分隔线落点）、`Targets` 的 anchor 与 `Services=BOTTOM` 冲突待决、`⋯` 的"未上竖条"集合要从插件注册点继续找 |
| 2026-12-14 | **M4 切片 4d（竖条分隔线）完成**：把"分隔线占一格"这件事建模进代码——`chrome/rail.rs` 不再 `fold` 按钮，而是先生成 `Slot` 序列（`Panel` / `Separator`）再渲染，`panels::Spec` 补 `split` 字段（唯一 true 的是 `Structure`，出处 `defaultToolWindowlayoutProvider.kt:284-287`）。新令牌 `keyide.stripe.separator-box-height = 11` 出自 `StripeButtonSeparator.getPreferredSize` 的硬编码 `JBDimension(32, 11)`，带 `_note.separator-box` 进表；线色复用已有的 `ToolWindow.Stripe.separatorColor`，不新造键。一处设计返工被 clippy 抓回来：先写了 `PanelKind::split()` 转发访问器，报 dead code——渲染路径手里已经攥着 `Spec`，转发方法纯属多余，删掉后把断言打在整张 `SPECS` 上（`split` 集合 == `[Structure]`），比逐行排除更硬。运行时对拍 `.scratch/rail-sep.png`：线在 y128 × x8..31（24×1，居中偏移 8.5 与源码算式一致），色 #424447 正是 #FFFFFF21 压在 #26282C 上的合成值，证明没有预先混色；`Structure` 格中心 142.5 → 153.5，位移 11 = 盒高。与 IDEA 的 y161..172 仍差一格，差额就是那枚未证名的 LEFT 面板——补上格子即自动对齐，不改代码。52 项单测（+4）+ `fmt --check` + `clippy --all-targets -D warnings` 全绿。**4b/4d 两轮的改动都还没提交**（HEAD 仍是 4a 的 `1cfc3a6`） |
| 2026-12-14 | **M4 切片 4c（`⋯`）取证结案 + 补上左竖条第 3 格**：`⋯` 的机制全部拿到出处（归属侧默认 LEFT 且只有左条带它、跳过条件四真、清单整帧全局不分 anchor、可见性 = 清单非空、弹层 `minPopupWidth = scale(300)` 从 `(toolbar.width, moreButton.y)` 往右展开），但成员集合证不出来——全扫 2041 个 jar 得 `hideStripeButton()` **零生产调用**（唯二命中都是定义方自身），而 `isStripeButtonShow` 只是"stripe 按钮组件在不在"的运行态问题。顺带推翻两处旧记录：① IDEA 的 `IDEADefaultToolWindowLayoutProvider.buildV2Layout`（在嵌套 jar `lib/modules/intellij.idea.ide.customization.jar` 里）只动 BOTTOM/RIGHT，**没有 LEFT**；② `secondary="true"` 不会把面板挤出竖条，`sideTool` 只喂 `isSplit`。于是第 3 枚定名 **`Pull Requests`**：`vcs-github` 的 `<toolWindow anchor="left">` 按 `ToolWindowManagerImpl.kt:789-805` 直接上条 + 本机 remote 是 GitHub + 实时画面第 3 枚是分支+箭头形。取证手段也有进展：`PrintWindow` 对 JetBrains 窗口返回 0，改用 Computer Use **被动截图**（不激活、不注入输入）拿到 1386×993 无损画面。代码侧 `PanelKind::PullRequests` + 一行 `SPECS`（`name = "pull-requests"`）+ `GitPullRequest` 进 `icon_assets!`（默认 107 枚没有它，靠 `every_rail_icon_ships_in_the_binary` 报出来）。TDD 的 RED 是改两条既有断言（`rail.rs` 的 `Slot` 序列、`panels.rs` 的左组格序），3 个 E0599；测试项数不变仍 52，另加 `fmt --check` + `clippy --all-targets -D warnings` 全绿。运行时对拍 `.scratch/rail-pr.png`：上组 4 格 62.5 / 102.5 / 142.5 / **193.5**，间距 40 / 40 / 51（51 = 40 + 盒高 11，证明分隔线仍只占 11），分隔线由 y128 推到 **y168 × x8..31**，对 IDEA 实测 y166 差 2 像素——4d 那句"仍差一格"结案。`⋯` 按钮体按规则继续不画，落地条件写在 §5 切片 4c。**4b/4c/4d 三轮改动都还没提交**（HEAD 仍是 4a 的 `1cfc3a6`） |
| 2026-12-14 | **M4 切片 5（无出处字面量清零）完成**：查下来的结论是**原问题的口径就是错的**——平台侧从来没有"左栏 240 像素"这类常量，存的是占比（LEFT/RIGHT `0.25f`、BOTTOM 落 `DEFAULT_WEIGHT = 0.33f`），运行时才乘 `rootPane` 的对应轴并 `.toInt()` 截断（`ToolWindowPane.kt:345-375`）。于是 `layout.rs` 删掉三个像素数，换成 `dock_weight` + `dock_size_for(placement, content)`；`apply_default` 改成由调用方递内容尺寸，因为 `Window::resize` 在 Windows 上是异步的（平台只往执行器丢一个 `SetWindowPos`），建窗当期读到的还是系统初值——平台在同一个位置靠 `runOnceWhenResized` 推迟重试，我们靠递目标尺寸达到同样约束。`rootPane` 到底含不含标题栏与状态栏单独查证过：`ToolWindowPane` 没有同名成员，解析到 `JComponent.getRootPane()`，而状态栏挂在 `contentPane` 的 SOUTH（`ProjectFrameHelper.kt:353`）且 `contentPane` 就是 `rootPane.contentPane`（`:158`）⇒ **`rootPane.size` = 整个客户区**；gpui 侧 `logical_size` 来自 `WM_SIZE` 的客户区宽高、`bounds()` 与 `content_size()` 同值，两边同口径。窗口默认尺寸按用户要求改成当下那个 IDEA 窗口的客户区 1384×992（只读枚举量得，外框 1400×1000、DPI 96、非最大化），最小尺寸 360×240 取 Zed 主项目窗口的出处（IDEA 整层 `openapi/wm` 无任何帧级 `setMinimumSize`）。TDD：RED 是两条 E0425（`default_size` 未定义），GREEN 后 **56 项单测（+2）** + `fmt --check` + `clippy --all-targets -D warnings` 全绿。运行时对拍（干净 `KEYIDE_CONFIG_DIR`）：客户区 1384×992、存档 size 346/346/327、画面分界线 x387 与 x996（各 346 宽）、y633→状态栏上沿 y960（327 高），占比/轴/截断三件事同时对上。新登记缺口 7：360×240 那一档左栏会占满、底栏被挤出、编辑区零宽（gpui-kit 只做绝对尺寸+裁剪，没有 splitter 最小尺寸下限），本轮不改 |

| 2026-12-15 | **M4 切片 6（面板头那条带）完成**：分两层落地。令牌层把 `Header` 的 13 条键补齐（`ToolWindow.Header.height=41`、`labelLeftRightInsets=0,12,0,16`、`HeaderTab.leftRightInsets=0,12,0,12`、`underlineHeight=3`、`underlineArc=4`、`underlineColor/inactiveUnderlineColor`、`hoverInactiveBackground`、`DefaultTabs.underlinedTabForeground`、`keyide.ui.font-size=13` + `alt` 段四条），`arc` 存直径原值、除二只发生在绘制处（`theme::underline_radius`）。渲染层新增 `dock/skin.rs`：`KeyideDock` 包 `DockSkin` 只换 `tab_group_renderer()`，`KeyideTabGroup` 再包库的 `TabGroupSkin` 只换 `render_tab_bar`，其余钩子全转发——因为库的 `.h(px(30.))` 在 `tab_panel.rs:473` 的组件内部、下划线在 `Tab` 里是 `rems()` 硬编码，`refine_style` 顶不到，而 `render_tabs`/`render_title` 是私有 inherent 方法转不下来。`Workspace::new` 因此弃用 `DockSkin::dock_area` 改手工装配，并删掉两条随之空转的开关（`close_button_visible` 唯一读点 `:651`、`toggle_button_visible` 读点 `dock_toggle_button`，都在被绕开的那条路径里）。取证有两处新结论：**下划线四角全圆**（`RectanglePainter2D.java:210` 用 `RoundRectangle2D.Double(..., arc, arc, ...)`，先前"只圆上两角"的假设是错的）、**只有选中格有线且线宽 = 整格宽**（`JBDefaultTabPainter.kt:62-71` 只在 `paintSelectedTab` 里调 `paintUnderline`，`underlineRectangle` 取 tab rect 的 x/width，insets 只缩文字）。41 高含那条 hairline：taffy 默认 border-box，`h(41)+border_b_1` 不会变 42（**这句的机制归因已随 6b 作废**——横轴上同一套 div 加一条侧边框实测会撑到 42，纵轴这条画在盒内只是实测现象，见 §2.5）。有意的偏差与不做项：拖拽预览自拼（库的类型字段私有、无公开构造器，那块 96×30 牌子本身是 gpui-kit 的发明）、drag-over 蓝框无出处不接、`set_preview_size` 不报、头部 `×`/中键/`⋯`/chevron 全部不画并登记为缺口 8。TDD：RED 是 `missing ElementId Name("panel-header") in scope []`；四条渲染测试写完做了五轮变异检查，每轮只咬该咬的那条（inset 左右互换、下划线高换成 arc、加 `.top_0()`、带高写死 41 时**只有**"丢 JSON"那条红、选中判断换恒真），新加的"未选中格没有下划线"断言因此改成带格序的 id `(panel-header-underline, ix)`。**72 项单测（+4）** + `fmt --check` + `clippy --all-targets -D warnings` 全绿。运行时逐像素目视对拍**已做完并通过**（`.scratch/header-check.png`）：带高 41（y43..82 填充 + y83 描边，六列同结论）、文字落点 x53 = 41+12、下划线 #4A88C7 三行贴底铺满整格且只有选中格有、底 dock 同一条带同结论；这一跑另外抓到竖条外沿那条借来的 1 像素描边（#424447 = `white/13` 叠 #26282C，`rail.rs:53` 的 `border_r_1`），IDEA 侧量不到、还把停靠区右推 1 像素，登记为缺口 9 归竖条层单独一片 |
| 2026-12-15 | **M4 切片 6b（竖条外沿描边删除，缺口 9 结案）完成**：第一次拿到 IDEA 的**无损**客户区图（`tools/grab_window.py 'idea64.exe'` → `.scratch/idea-lossless-2026-12-15.png`，1384×992），x41 列在 y52..621 连续 **570 行**都是面板底色 #191A1C——竖条与工具窗口直接相邻，没有那条亮线，于是删掉 `chrome::rail::column` 的两条 `border_*_1` 与随之无读者的 `border_color(rail.separator)`（那把键的出处只覆盖格间 24×1 的横线，借来描外沿属于造东西）。同一张图推翻两条旧实测并新登两条缺口：① "IDEA 头部 y43..83 含 hairline"量的是**编辑区标签条下沿**（IDEA 面板底色与头部带同为 #191A1C，带下沿读不出边界）⇒ 缺口 10（`ToolWindow.Header.borderColor` 到底画在哪，未证前我们的 `border_b_1` 维持现状）；② IDEA 新 UI 把工具窗口画成**圆角浮层**，x492..503 露窗口底色 #2E2C2D，我们是直角无缝 ⇒ 缺口 11；另记 y88 那条 #33353B 是文件树选中行块、不是分隔线。TDD：新测试 `the_rail_box_is_exactly_the_stripe_width` 先 RED `42 ≠ 41`，删完转绿；变异两轮——RED 那跑两条 border 俱在先咬左断言，再单独只给右竖条加回 `border_l_1`，红的是 `keyide-rail-right`，两条断言都活着。为此给竖条盒加元素 id `keyide-rail-left`/`keyide-rail-right` 并补 `.test_support()`（光 `.id()` 只成路径中间节点，`find` 报 `missing ElementId`）。机制纠错：`border_b_2()` 探针量到面板头盒高**仍是 41**，证明"边框画在盒内"只在纵轴成立、横轴会撑到 42，两处注释与 §2.5 改成只记现象不写因果（顺带给出缺口 10 的删除影响面：只会换掉第 41 行的颜色）。运行时复验 `.scratch/rail-check.png`：x41 = #191A1C 亮线消失、头部墨迹仍 x53 起、下划线仍 y80..82 从 x41 铺满整格。**73 项单测（+1）** + `fmt --check` + `clippy --all-targets -D warnings` 全绿 |
| 2026-12-15 | **M4 切片 7（头部带的条件画线与按钮语义取证，缺口 8、10 结案）完成，纯取证不改代码**：把第 10 档留下的两处猜测一次挖到底，出处全在 `_ref/intellij-community/platform/`（commit `7f5226889`）+ 那张 IDEA 无损图。① **底边线是条件画**——`UIUtil.drawHeader`（`UIUtil.java:1474-1494`）确实用 `ToolWindow.Header.borderColor` 在 `height-1` 画线，但 `ToolWindowHeader.paintComponent:342-353` 在新 UI 下把它收成四条 OR（`anchor==BOTTOM` / `contentUiType==TABBED` 且内容数 >1 / `hasTopToolbar()` / 内容已滚动），`HideHeaderBottomLine` client property 还能一票否决；IDEA 的 Project 面板四条全假，与无损图"带下沿零墨迹"完全一致 ⇒ **缺口 10 既不是键错也不是落点错，是我们少写了一个条件**，`dock::skin` 那条 `border_b_1` 属真偏差。② **头部右端那排不是标签部件而是一条 ActionToolbar**（place `TOOLWINDOW_TITLE`，成员由 `ToolWindowHeader.getChildren:137-171` 现算：TabList + 内容动作 / `closeCurrentContentAction`（仅新 UI 且 `SingleContentLayout`）+ `DockToolWindowAction` / `ShowOptionsAction` / `HideAction`，再受 `HIDE_COMMON_TOOLWINDOW_BUTTONS` 与项目选择器行裁剪），**而且默认不显示**：`InternalDecoratorImpl.updateActiveAndHoverState:1067-1078` 的 alpha 显隐四条件（悬停 / 面板激活 / 弹层开 / `showsHeaderIconsAlways`，后者含 decorator 宽 < `JBUI.scale(120)` 与 AdvancedSettings `ide.always.show.tool.window.header.icons`）⇒ 验收口径从"少画了三样"改成"**静止态一个按钮都不画才对**"。③ **`DefaultTabs` 根本没有 close 类键**——JBUI 里只有 9 条（已列进第 11 档），`hoverCloseIcon` / `closeButtonSize` / `tabsCloseButton` 全 platform 零命中，ManyIslandsDark 与 expUI_dark 连 `DefaultTabs` 段都没有 ⇒ 第 10 档那句"平台侧是 `DefaultTabs.hoverCloseIcon` 一类"作废；中键的真实定义是 `UIUtil.isCloseClick:1855-1858` = `BUTTON2` 或 `BUTTON1 && shiftDown`，且两个落点行为不同：标签条走 `ToolWindowContentUi:537` → `processHide:748-760` 关内容（单内容时退化成 hideWindow），头部空白走 `ToolWindowHeader:231-238`（alt 收这块、否则收整侧）；双击 westPanel 是 `setMaximized` 取反（:254-265）。④ 顺带补上头部工具条边框键 `ToolWindow.Header.toolbarLeftRightInsets` 默认 `insets(0,12,0,8)`（`JBUI.java:1208-1209`，旧 UI 才是 `empty(2,0)`）。结论进 §2.5 **第 11 档**（drawBottomLine 四条件表 / ActionToolbar 成员表 / 鼠标语义表 / "无 close 键"的否定证据）；实现拆成 7a（四条件进 skin）/7b（hover alpha 显隐）/7c（鼠标语义）三片各自 TDD。**未改一行生产代码，73 项单测仍全绿**；剩余缺口 4、5、6、7、11 |
| 2026-12-15 | **M4 切片 7a（面板头底线改按条件画，缺口 10 实现结案）完成**：那条线从 `border_b_1` 换成**按条件挂载的绝对定位子元素**（`HEADER_LINE_ID` = `panel-header-bottom-line`），盒改用 `.pb(HAIRLINE)` 把最后一行留给它——padding box 含 padding，线仍落在旧 border 那一行，于是带高 41 与已逐像素验过的下划线 y80..82 一并保住。归属查询自建两行：库的 `placement_of_node` 私有、`DockSkin::shared()` 与 `SkinShared::area()` 是 `pub(crate)`，于是用公开的 `DockArea::layout(placement)` + `PaneTree::find_node(node)` 遍历四块区域反查，弱句柄从 `Workspace::new` 的构造闭包 `cx.weak_entity()` 注进渲染器。门 `draws_bottom_line` 只收 M4 能建模的两条（底栏恒真、左/右栏看可见面板数 > 1，中心区另按无损图恒真），`hasTopToolbar`/`SCROLLED_STATE` 按假处理、`HideHeaderBottomLine` 只把真改假故不接，三条都留名在注释。TDD 走满 RED→GREEN：RED 先是两条 E0425（`HEADER_LINE_ID`、模块级 `px`），补上后是断言级失败；三轮变异各只咬该咬的测试（M1/M2 各 2 红、M3 恰 1 红）。运行时对拍 `.scratch/header-7a.png`（干净 `KEYIDE_CONFIG_DIR` 起实例 + `tools/grab_window.py 'debug\keyide.exe'`）：右栏 `Targets` 单面板 y43..83 连续 **41 行 #191A1C 无线**（IDEA 无损图左栏 x41..390 在 y41..94 **零** #26282C，同结论）、左栏两格 y83 有线、底栏 y673 有线、中心区 y83 有线，四处线色全等于 IDEA 中心区 y83 的 **#26282C**（那边 950 列里 843 个）。顺手钉死一条几何事实：底栏带的第一行 y633 被区域分隔线盖住，与顶栏 y42 同现象——分隔线画在带之上，不是带高不同。**一处取舍记下来**：曾考虑让标签内容区占满 41 行以更贴 Swing 的"线不参与布局"，但那会把下划线推到 y81..83，等于把第二处未验证改动混进本片，故只留作待议项。**77 项单测（+4）+ `fmt --check` + `clippy --all-targets -D warnings` 全绿**；剩余缺口 4、5、6、7、8、11（8 的机制已结案，只剩实现） |
| 2026-12-15 | **M4 切片 7d（头部工具条成员的图标名与尺寸取证）完成，纯取证不改代码**：把缺口 8 剩下的最后一层挖到底，每枚待画按钮凑齐（图标名 / SVG 几何 / 钮盒 / 源码行号）四元组，结论进 §2.5 **第 12 档**。四条更正最有价值：① `ShowOptionsAction` 的图标是 **竖三点 ⋮**（`AllIcons.Actions.More` = `expui/general/moreVertical.svg`，三枚 `r=1` 点 @cy 3/8/13），第 11 档记的 `⋯` 方向错了；② `HideAction` 的 `AllIcons.General.HideToolWindow` = `expui/general/hide.svg` 是**一条居中横杠**（x1.5..14.5、粗 1、两端圆头），不是先前按"关闭钮"直觉记的 `×`——这条顺带让 `x.svg` 变成不需要（它也不在 gpui-kit 默认 107 枚包里）；③ `DockToolWindowAction`（`OpenInToolWindow`，框 + 左下箭头）**只在 `FLOATING \|\| WINDOWED` 才 enabledAndVisible**（`DockToolWindowAction.java:46-51`），停靠态压根不画，M4 不必为它备字形；④ `TabList` 虽然任何分支都挂进成员，但 `update()` 按 `MorePopupAware.canShowMorePopup()` 关可见性——静止无隐藏标签时同样不现形。机制侧补两条：`commonActionsGroup` 是 `DefaultActionGroup` 且 `isPopup()` 默认假 ⇒ 成员**平铺**而非收成齿轮，`IS_DISABLE_GROUP_IF_EMPTY` 让子项全隐时整组消失，所以常规一握只可能看见 ⋮ 与横杠两枚；钮盒 20×18 = 16×16 图标 + `ActionButtonBorder({2},{1})`，`minimumButtonSize` 因本路径不调 `setMiniMode` 而停在 0×0（22×22 那条默认不参与），钮间距 4、整条边框 `insets(0,12,0,8)`。陷阱记档：`AllIcons.load()` 第三个整数是 **flags 不是尺寸**（曾误读）。主题侧确认 ManyIslandsDark 无 `toolbarLeftRightInsets`/`Button.DefaultIconsSize`/`ToolBar` 段 ⇒ 数值全走代码与 SVG，本片**不需要新令牌**；hover 态要用的 `ui.ActionButton` 六条键已在、`ui.alt` 无 ActionButton 覆盖，7b 的料齐了。Lucide 近义核对（§2.4 边界：不提取 JetBrains 的 SVG）：`ChevronDown`（默认包第 22 行）与 `EllipsisVertical`（第 36 行）几何接近可直接用，`Minus`（第 65 行）比平台横杠明显偏短、留 7b 目视判是否自绘，`OpenInToolWindow` 无同形且 M4 用不上。另用无损图复核静止态口径：左栏头部带 x41..492 在 y48..79 **零墨迹**，`updateActiveAndHoverState:1068` 四条件那一刻全假 ⇒ 本档数值是 hover/激活态的画法。顺手修掉第 11 档构造参数含糊：`ActionToolbarImpl` 第三个 `true` 是 `horizontal`。**未改一行生产代码，77 项单测 + `fmt --check` + `clippy --all-targets -D warnings` 全绿**；剩余缺口 4、5、6、7、8（只剩实现）、11 |
| 2026-12-15 | **M4 切片 8a（面板体底色接到 `ToolWindow.background`，面积优先重排期第一片）完成**：起因是用户判"UI 相似度基本不到 20%"，于是用**像素构成**而不是观感重排——改前 keyide 占屏 80.69% 的颜色是库默认 `#0A0A0A`，IDEA 同尺寸同区域占 79.81% 的是 `#191A1C`，前七片精修的头部带只占不到 5%。代码只有一处：`KeyideTabGroup::frame` 由纯转发改成转发后叠 `.bg(theme::header(cx, window.is_window_active()).panel_background)`。能不能顶掉查的是样式叠加语义而不是运气：`Styled::bg` 是 `self.style().background = Some(..)` 的直接赋值（gpui `styled.rs:490`）⇒ 后写赢，而 base 在 `tab_group.rs:699-716` 只往 frame 外面叠结构不再涂色，全库铺 `tokens.background` 的地方只有 `tab_panel.rs:848` 一处（`PlaceholderPanel::render` 不铺底、`split_frame` 铺 `tokens.tab_bar`）。**没去改全局 token**——它同时喂 list / sidebar / accordion，覆盖它会把一批没取证区域一起改掉。取证顺手挖出一条会照抄错的事实：IDEA 横贯整宽的 `#1F2024` 是**光标行高亮**（纵向只有 22 行 × 整宽），不是编辑区底色；编辑区与工具窗口体同为 `#191A1C`，旁证 ManyIslandsDark:208 `editor-bg → layer-0-bg → gray-10`，所以中心区**不需要**单独令牌。另外 `Header::panel_background` 早已在 `resolve.rs` 解好并有测试锁值，**但渲染路径零消费者**——这片缺的是接线而不是新令牌，故不动 `theme/`。运行时对拍两张无损图（干净 `KEYIDE_CONFIG_DIR`，`.scratch/body-8a.png` / `body-8a-alt.png`；失焦态起第二个实例抢焦点得到、不碰鼠标）：常态左栏体/中心区/底栏三点全 #191A1C，失焦三点全 #212326，主色占比 86.09%（vs IDEA 79.81%，差额是内容密度不是底色），竖条 #26282C→#33353B 未回退。新登两条缺口：状态栏整条仍是库默认 #171717 且失焦不变（12）、`split_frame` 的分缝吃 `tokens.tab_bar` 无出处（13）。渲染结果按 §8 不做颜色单测——已查证测试面读不到样式（`ElementSnapshot` 无颜色字段，`DivInspectorState.base_style` 要 inspector picking 态），判读只能走抓图。**77 项单测**（无增减）+ `fmt --check` + `clippy --all-targets -D warnings` 全绿；剩余缺口 4、5、6、7、11、12、13 |
| 2026-12-15 | **M4 切片 8a′（主题整表提取，第 14 档）完成，纯取证 + 一个入库工具，未改一行生产代码**：起因是用户问「照着 platform 源码把 Java 译成 Rust 行不行」。答：渲染层译不动（Swing 立即模式 vs gpui 保留模式 + taffy border-box；规模证据 ToolWindow 相关源文件 255 个 / 40,881 行，`ToolWindowManagerImpl.kt` 2,847 行，全 platform 写 `paintComponent` 的文件 217 个），但**数值层可以批量译**，于是新增 `tools/theme_truth_table.py`（纯标准库，约 390 行，逐条对着加载器实现并把行号写进 docstring）：读 `themeProvider` 注册表（`intellij.platform.ide.impl.xml:1016-1025`，id ≠ JSON 的 `name`）、沿 `parentTheme` 递归、先 flatten 再按叶子键自顶向下合并（`UIThemeBean.kt:233`/`:499-515`）、色板两遍 + 链式 + 环检测（`ColorMap.kt:80-165`）、`ui` 值先查色板否则按类型（`UITheme.kt:93-102`）、十六进制 **RRGGBBAA alpha 在最后**（`ColorHexUtil.java:28-37` + `uiThemeParser.kt:158`）。一次跑出 11 个主题的真值表，产物落 `.scratch/theme-table/`（20 份 CSV + `report.txt` 216 行，不入库）。四条结论见第 14 档，**最有价值的是 A 段：我们抄的 9 条颜色键与平台解析逐条相等、B 段（alias 同名不同值）为空**；A 段 6 条「全链无此键」全部回落到 `JBUI.java` 代码默认并被钉死出处（`Header.height=41` 出自 `:1195-1201`、`HeaderTab.underlineHeight=3` 出自 `:1213`→`:612` 的 `DefaultTabs.UNDERLINE_HEIGHT`、`underlineArc=4`/`leftRightInsets=0,12,0,12`/`labelLeftRightInsets=0,12,0,16` 出自 `:1149`/`:1153`/`:1205`），⇒ **JSON 一条都不用改**。通配 `*.background = #191A1C <- tool-window-bg` 顺带解释了「编辑区与面板体同色」。**但 D 段照出一条必须报告的错**：`alt.` 段的唯一消费者是 `applyAltColors`（`LafManagerImpl.kt:1604-1615`），门是设置项 `differentToolwindowBackground`（`UISettingsState.kt:80` 默认 false，勾选框在 `AppearanceConfigurable.kt:93`），**与窗口焦点无关**；而暗色新 UI 失焦本就不改工具窗口色（`ToolWindowHeader.kt:355` 的 `active = !isNewUI && isActive` 恒假、`:365` 白膜只叠亮色）。我们第 3 档与 8a 把 alt 当失焦档用是自造语义，切片 3/8a 那两张「失焦态」对拍图验的是我们自己的设计意图、从来没有 IDEA 失焦图作参照（循环论证）⇒ 登记为**缺口 14**，并就地更正 §2.3 第 3 档那句「`alt.` 是窗口非激活态下的另一组值」。缺口 12 的键名同时定死（`StatusBar.background = #26282C <- main-window-bg`，同组 14 条可选）。陷阱记档：C 段按未消费键数排序会被 `ProjectGradients`/`CodeWithMe`/`TrialWidget` 顶爆，加 `AREAS` 白名单限到 22 类画面区域；数字键不能拿色板链比（两条假「不等」）。**77 项单测（无增减）+ `fmt --check` + `clippy --all-targets -D warnings` 全绿**；剩余缺口 4、5、6、7、11、12、13、**14** |
| 2026-12-15 | **删除工具窗口标签下划线（缺口 15 结案）完成**：当前 IDEA 新 UI 的 `IslandsTabPainter.paintUnderline` 是空函数，且无损图的头部带无 `#4A88C7` 像素；此前从旧 UI `JBDefaultTabPainter` 移植的 3 高圆角线属于误接。删除 `dock::skin` 的线元素、`Header` 四个字段/键、主题四个组件键与两个孤立调色板键；保留仍消费的文字色 `DefaultTabs.underlinedTabForeground`。TDD 的 RED 是反向断言在临时下划线存在时失败，删除生产元素后转绿；`fmt --check`、`clippy --all-targets -D warnings`、75 项单测全绿。提交 `6361466`；本条记录与历史实测标注随后单独补齐 |
| 2026-12-15 | **M4 切片 9（缺口 14：`alt` 改成设置开关语义）完成**：移除主题访问链里的 `window_active`，渲染固定读取 `IdeTheme.active`，`IdeTheme.alt` 仅保留解析数据等待 `differentToolwindowBackground` 设置；删除已无生产消费者的 `IdeTheme::{stripe,chrome,header}` 转发方法。`fmt --check`、`clippy --all-targets -D warnings`、75 项单测全绿，提交 `8514fe9` |
| 2026-12-15 | **缺口 12（状态栏底色接主题）完成**：新增 `Chrome.status_bar_background`，从 `StatusBar.background = main-window-bg -> layer-1-bg -> gray-30` 解出 `#26282C`，并在 `status_bar()` 接线；内置主题只在 components 保留该键，ManyIslandsDark 的 `ui.alt` 没有 StatusBar 覆盖，所以 alt 段不伪造键、由逐键继承得到同值。新增 1 条键值替换测试，并加 1 条内置 alt 继承断言；运行时 `.scratch/keyide-status-bar.png` 底部 32 行全部 44,288 个像素均为 `#26282C`。`fmt --check`、`clippy --all-targets -D warnings`、77 项单测全绿 |
| 2026-12-15 | **M4 切片 8b（文件树的真实行）完成 + 图标许可边界修订**：① 树区落地——新增 `dock::tree`（`ProjectTreePanel` 替掉 `PlaceholderPanel`），行几何/颜色全读 `Tree` 令牌（第 15 档两张表）：行高 24、内缩 4/12、缩进步进 19、箭头盒 16、图标盒 C+21+19d、文字 C+40+19d、选中块圆角 4 吃满行高；未选中文字 #D1D3D9、选中底色 #33353B（失焦灰，参照图那刻树无焦点）、灰路径 #73767C、箭头 #84868C/#A1A5AC。聚焦蓝 #2A4371 **不进主题表**（进了就是 `unread_keys` 死键）。② **图标许可边界修订**——用户指令（2026-12-15）"所有图标从 IDEA 安装包逐字节提取，不自绘"，作废早先"Lucide 语义等价物"决定（§2.3 已改）。`tools/extract-platform-icons.py` 从 IDEA jar 逐字节抽 13 枚 SVG（竖条 9 + 树区 4）落盘 `src/assets/icons/`，`panels::SPECS` 与 `tree.rs` 改 `include_bytes!` 接线；删掉过时的 `src/assets.rs`（自建 `AppAssets`），`main.rs` 直接用 `gpui_kit::assets::Assets`。③ **GPUI 掩模发现**——`paint_animated_svg` → `render_alpha_mask` 把 SVG 栅格化后只取 alpha、包成 `MonochromeSprite` 单一色染，原色全丢：单色图标（箭头/rust）直接令牌染；双色文件夹拆 fill/stroke 两层各染色，path 与提取文件逐字一致由新测试锁住。④ 运行时 `.scratch/keyide-icons.png` 无损对拍：选中块 y88..111、文件夹体 #43454A + 描边 #CED0D6、rust #C77D55 全命中；两处已知亚像素差异记档（箭头 1px 对角线 AA 平台 989CA3 vs 参照 A1A5AC、标签墨迹纵向 1px 偏移 94..106 vs 95..107），均为 gpui 与 IDEA 文本/光栅化器差异、非缺陷。`fmt --check`、`clippy --all-targets -D warnings`、**87 项单测全绿**（新增 `the_folder_layers_match_the_extracted_platform_svg`） |
| 2026-12-15 | **切片 10（插件注册缝）完成**：面板身份从封闭枚举 `PanelKind` 换成开放的 `PanelName`；新增 `src/plugin/`（`ToolWindowContribution` / `Plugin` / `Host` / `Registry`，两条不变量：名字全局唯一、同一 anchor 内 order 唯一）与 `src/plugins/` 四个按 jar 出处划分的单元（platform / vcs-github / terminal / cmake）+ 核心的 editor 贡献；`SPECS` 删除，`register` / `handle` / 竖条 / 默认布局 / 定位器 / 动作负载全部改读注册表。十个 `panel_name`、图标字节、`split` / `closable` 取值逐字不变，运行时与切片 8b 无损图逐像素一致。缝由假插件测试证明：核心不改一行，竖条多一格、reveal 可打开。OpenIDEA/Wasm 宿主另起里程碑 |

| 2026-12-16 | **M4 切片 13（标题栏三态 + Islands 渐变 + 自绘窗口按钮）完成**：见 §2.5 第 16 档。落地：`theme::TitleBar`（45 键，`RecentProject.*` / `MainToolbar.*` / `TitlePane.*` / `keyide.title-bar.*`）、`keyide.chrome.title-bar-height` 43→40（平台常量 + 三张新图；旧实测作废）、`src/chrome/title_bar.rs` 重写为三态（`Hamburger` / `Merged` 挂现有 `AppMenuBar` / `Home` 无工程）+ `title_bar/gradient.rs`（移植 `IslandsGradientPainter` + Floyd–Steinberg，标准库最小 PNG 编码器，未加 `image` 依赖）+ `title_bar/widgets.rs`（按钮/组合/头像渐变/分裂按钮/窗口按钮）；`workspace.rs` 传截图占位常量 `keyide/main/dev/Run keyide`。图标：`tools/extract-platform-icons.py` 扩 16 个 jar 条目 + `expui/run/widget/build_dark.svg` + IDEA/IDEA 16×16 小产品图标（`svg-small`，不是 bin 下 64×64 彩色版），删除未用的 `productLogo.svg`；单色图标走 `Icon::data` 掩模染令牌色、多色 logo 走 `img(ImageFormat::Svg)`。验证：`fmt --check` / `clippy --all-targets -D warnings` / **188 项单测全绿（+8）**；headless 渲染测试锁住三态栏宽 1384、高 40、窗口关闭钮 47 宽贴右缘（曾抓到合并态 min-content 把 `#bar` 撑到 1449 的回归，改为 `TitleBar::relative` + 内容层 `absolute` 吃满栏宽 + `overflow_hidden` 修复）；实机 grab（`.scratch/titlebar-final-open.png`、`titlebar-home.png`、`titlebar-merged6.png`）：打开态渐变 row0 抽样与真值差 ≤1 LSB，左簇 logo x12..27 / ☰ x51..66 / 头像 x93..112 y11..30 / keyide y15..27 / 分支 ink x203..213 y14..27 命中，右簇相对右缘 1–2px；Home 蓝框 IJ 小标 + 绿渐变 + 房子/文字命中（AI 留空）；Merged 在 1384 宽裁剪多余菜单但右簇与窗口按钮不被顶出。偏差 D1 字体 advance 宽 3–6px、D2 新建会话图标（air-plugin newChat_dark 是气泡，真值是圆角窗口；登记缺口 16）、D3 合并态用 kit AppMenuBar（无压缩、无 IDEA 30 高 hover 盒）、D4 Home AI 暂缓、D5 抖动 ±1 LSB、D6 窗口按钮 hover 未实测统一用 TitlePane hover 色，全部记在 §2.5 第 16 档 |
| 2026-12-17 | **M4 切片 13b（☰ 汉堡展开菜单交互）完成**：按用户截图 + 平台 `ExpandableMenu.kt` / `MainMenuButton.kt` / `MainMenuWithButton.kt` 语义补齐：`ToggleMainMenu` 动作由 ☰ 触发（`titlebar-menu` 的 `on_mouse_down` 派发），`Workspace` 消费并切换 `action::expanded_menu::ExpandedMenu`；展开态覆盖层从 x44（logo 右 + 16）盖到窗口右缘——自绘菜单条（透明底透出标题栏同一张渐变图，12 项 30 高/圆角 8/内缩 6，面板宽 633、右 1px 边 + 12px 附加，与平台 `HeaderColorfulPanel` 同构）＋ 60% header 底色遮罩（`ExpandableMenu.ALPHA`）压暗右簇；点击 ☰ 自动打开第一组 `文件(F)`（`getItemToSelect()=0`），`PopupMenu` 落在菜单项左缘/下缘 y35；悬停别组切菜单、点外部/Esc/选中项经 `PopupMenu` dismiss 链收起回汉堡态（用 `defer_in` 防切换误收，对齐平台 invokeLater）；关闭时把焦点还给原 focus handle。配套：渐变模块从 `chrome/title_bar/gradient.rs` 挪到 `theme/gradient.rs` 供覆盖层面板复用；新增令牌 `menu-item-padding-x=6` / `menu-panel-extra=12`（`TitleBar` 47 键）；GPUI `anchored()` InPlace 在本组合里给 `(0,0)`（弹层被 `.snap_to_window_with_margin(8)` 吸到左上角），所以弹层改用 `.position(popup_origin)`：x 由每个菜单项里的 `canvas` prepaint 记下左缘（首帧自动开 File 用面板左缘 44 兜底），y=(40+30)/2=35；kit `PopupMenu` 用 `GlobalState::app_menus()` 快照递归构造子菜单。验证：headless 用例 `clicking_the_hamburger_expands_the_menu_and_opens_file` 覆盖模拟点 ☰ → 展开且 selected=0/popup=(44,35) → 悬停切到第 2 组 popup x≈95.5 → 点遮罩关闭；实机抓图 `.scratch/exp-4.png`（点 ☰ 后：菜单条 + File 弹层 + 右簇 60% 压暗，形状与用户截图一致）、`.scratch/exp-5.png`（点外部后恢复汉堡工具栏）。偏差记入 §2.5 第 16 档 D3/D7（合并态仍用 AppMenuBar；下拉弹层皮肤走 kit 深色主题）。**189 项单测**；`fmt --check` / `clippy --all-targets -D warnings` 全绿 |
| 2026-12-17 | **汉堡展开菜单缩到原生尺寸（用户截图对拍）完成**：用户 1384 真值图 `user-exp-native.png` 对比我方 `user-exp-ours.png`：原生菜单标题墨高 12px、墨宽 37px，12 项墨迹 x50..664，我方用基准 13px 时墨高 13/宽 41、墨迹到 x703，多占 ~40px 且把 `dev` 整个盖掉。修：`TitleBar` 新增 `keyide.title-bar.menu-font-size=12`（`ExpandedMenu` 菜单项改读该令牌，48 键）；`keyide.title-bar.menu-panel-extra` 12→0（偏差 D8：平台 `HeaderColorfulPanel` 加 12，但本仓右簇含新建会话按钮，+12 时面板右缘 x684 盖住 x675 起的 `dev`，取 0 右缘 x672 完整露出）。实机抓图 `.scratch/font12-extra0-open.png`：12 项亮墨迹 x50..663（原生 50..664）、墨高 12 行（原生 12）、hover 盒约 51 宽；`dev`/`Run keyide`/锤子/▶/调试/⋮/新建会话/搜索/设置/窗口按钮全部可见；File 弹层仍 x≈44、y35，悬停切组/遮罩关闭逻辑不变。headless 用例 `clicking_the_hamburger_expands_the_menu_and_opens_file` 同步更新第 2 组弹层 x≈92（12px 下）。**189 项单测** + `fmt --check` + `clippy --all-targets -D warnings` 全绿 |
| 2026-12-17 | **平台化改版（P0）完成**：用户确认设计目标改为 IntelliJ Platform 式通用 IDE 基础设施——IDEA 降为第一个参考产品/产品包，**现阶段冻结外观**，最终要真实文件夹 + 真实生产力，验证可用示例/假插件。调查落 [docs/2026-12-17-intellij-platform-functional-survey.md](docs/2026-12-17-intellij-platform-functional-survey.md)（IntelliJ 13 域 vs keyide：4 个有雏形/部分、9 个未起步、0 个平台级完备）。三项技术路线经用户确认写入 §1.2：D-P1 插件先做编译期 Rust 内核 + 通用扩展点/服务/描述符（未来第三方走进程外 Extension Host；不做 dylib 通用 ABI）；D-P2 语言智能 C 方案（LSP 为主 + Tree-sitter 本地语法层 + 平台自有 VFS/工程/文档/文件索引；构建走 External System/CMake，调试走 DAP）；D-P3 GPUI 后台任务用平台 TaskService（前台持有 Entity、后台 `background_spawn` 纯数据快照、CancelToken+generation、节流 ProgressSink、工程级 Readiness，替代 IntelliJ 全局 dumb mode；不照搬 EDT/读写锁）。§1 重写为目标/边界/技术裁定/资产归属/P0–P5 切片；§2 视觉取证规则收窄到参考产品层；旧 M1–M5 标为参考产品外壳历史底座。P1 先做平台内核 + 假插件验证（工具窗口/动作/设置页/后台任务），P2 做真实文件夹最小闭环（VFS/工程模型/真实树/Document 编辑器打开编辑保存/多标签）。**未改生产代码与外观** |

| 2026-12-17 | **P1 平台内核 + 假插件验证完成**：新增 Cargo workspace + 库 crate `crates/keyide-platform`（`keyide_platform`，81 项单测）：`application`（Application/Project 作用域/子 Disposer/Project 级 services/bus/settings/readiness）、`disposer`、`services`、`extensions`（`ExtensionPoint<T>`/`ExtensionRegistry` 声明→贡献/排序/area/错误）、`plugin`（`PluginDescriptor`/`PluginHost`/`load_plugins` 依赖拓扑+重复/禁用/循环/缺失诊断）、`bus`、`paths`、`settings`（`SettingsStore` 原子写/JSON 错误不吞/key 校验）、`readiness`、`tasks`（`CancelToken`/`GenerationCounter`/`ProgressReporter`/`TaskService`/`TaskHandle`，GPUI `background_spawn` + foreground 完成回调）。产品接线：`kernel.rs`（`KernelState` Global）；`app::init_with_plugins` 装载 `BUILTIN_PLUGINS`+额外插件、声明 `TOOL_WINDOW_EP`/`ACTION_EP`/`SETTINGS_PAGE_EP`、核心 editor 以 `PluginId("core")` 注册、`Registry` 由扩展点投影；`plugin`/`plugins` 改用平台 `Plugin` trait + 工具窗口 EP；`action` 新增 `ActionContribution`/`InvokePluginAction` + handler 表，`tree(ActionSearch)` 追加未挂组可搜索动作；`Workspace` 消费插件动作；新增 `settings_pages.rs`；`dock/persistence.rs` 改走 `SettingsStore`（key `dock-layout`，落点/版本/降级不变）；路径解析统一 `paths`。假插件无头用例验证不改核心注册工具窗口/动作（可派发+进命令面板）/设置页/服务/后台任务（完成 Done 77、进度 2/2）。启动实机抓图与基线逐像素一致（0 changed）；`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿：**根包 189 + 平台 81 = 270 passed**。实现取舍：`PluginId` 仍是 `&'static str`（编译期插件），运行时插件未来再 intern；进度采用最新快照合并而非定时节流（UI 接状态栏时按帧读快照） |
| 2026-12-17 | **P2 真实文件最小闭环完成**：平台 `keyide-platform` 新增 `vfs.rs`（`FileKind`/`FileType`、`LocalFileSystem` 排序/文本校验、`VfsEvent`+`VFS_EVENTS` 主题、`VfsService` `read_dir`/`refresh_dir`/`write_text` 事件）、`document.rs`（`Document` 脏标记/保存/重载），`application::open_folder`（canonicalize + 去 Windows `\\?\`，`Project::{root,vfs,is_folder}`、`ProjectError`），`TaskService::spawn_with_completion`（前台完成回调，含结果/终态）。产品层新增 `workspace_session.rs`（`WorkspaceSession` Global 持编辑会话与树）、`editor_session.rs`（`EditorSession` 多标签；每标签 `Document` + `EditorState` + `InputEvent::Change` 订阅同步文本/脏；去重打开/file 编辑/全部保存/关闭/清空）、`file_tree.rs`（`FileTreeState` 根扫描 `TaskService` + `ReadinessGuard`、懒加载展开、选择/刷新、`visible_rows`）；`dock/tree.rs` 改为真实 VFS 行（沿用第 15 档几何；11 枚 `fileTypes` 多色 SVG 逐字节提取 + 文件夹/rust 掩模）；`dock/editor.rs` 改为真实多标签（第 17 档：动态 chip、进度间距 8、激活/非激活选中色、未选中 sqrt 混合 + alpha 0.75、`closeSmall_dark.svg`、脏蓝点 `#548AF7`、AlertDialog 关闭确认、去掉 occlude/焦点守卫，可编辑）；`workspace_actions.rs`（`OpenFolderAction`/`SaveAllAction`）+ `catalog` 升 Live + `keymap` `ctrl-s`；`app::{launch,init_with_folder_in,launch_in}` 启动文件夹链（CLI > env > last-folder > cwd）与 `workspace.last-folder` 持久化、`kernel::replace_project` dispose 旧工程、`Workspace::on_open_folder`（原生选择器 + 脏文档阻止）与 `on_save_all`；主题新增 `keyide.editor.{tab-gap,tab-action-size,tab-action-gap,tab-action-trailing,dirty-dot-size}`、`EditorTabs.unselectedBlend/Alpha`、`IconBadge.infoBackground`（`_note` 逐条写源）+ `theme::blend_colors_in_rgb`。验收：平台 101 项（+20）、根包 200 项（+11）共 **301 passed**；假插件新增 `Fake.CountLines` 后台统计真实工程文件行数；端到端无头用例覆盖真实文件夹 → Importing→Ready → 树双击展开/打开 → 编辑脏标记 → Ctrl+S 等价 `SaveAllAction` 落盘 → 脏文档时 OpenFolder 被阻 → 原生选择器模拟选新文件夹切换工程/清空标签/持久化 last-folder → 假插件统计 1 文件 2 行 → `launch_in` 重启恢复 last-folder；实机抓图 `.scratch/p2-*.png` 验证树/图标/多标签/未选中变淡/脏蓝点/关闭确认/保存落盘/重启恢复；`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿。已知取舍见 docs/2026-12-17-p2-real-files-plan.md §6 |

| 2026-12-17 | **P3 语法层 + 语言服务接口 + LSP 完成**：平台 `keyide-platform` 新增 `language/`——`descriptor.rs`（`LanguageDescriptor`/`LanguageServerConfig`：语言 id、FileType、语法 id、服务器命令）、`types.rs`（中性 `LanguageService` trait、`LanguageFuture`、UTF-16 `LineColumn`/`TextRange`、Diagnostic/Completion/Hover/Location/TextEdit/CodeAction、capability、`LanguageState`/`LanguageEvent`/`LanguageEventStream`，零 LSP 协议类型）、`registry.rs`（`LanguageRegistry::builtin`：rust/c/cpp/json/toml/markdown/text/shell；`LANGUAGE_EP`；默认 rust→rust-analyzer、c/cpp→clangd）、`syntax.rs` + `syntax/{queries,outline}.rs`（Tree-sitter Rust/C/C++：非重叠高亮 span、折叠行区间、`TAGS_QUERY` 嵌套大纲、`has_error`，C++ 叠 C 高亮并补 namespace tag）、`lsp/{protocol,convert,capabilities,client,documents,incoming,service,server}.rs`（自实现 JSON-RPC Content-Length framing；`LspClient` 纯状态机 + fake transport 可测；initialize/capability 协商/initialized 后补发缓存的 didOpen/full didChange/didClose/publishDiagnostics/服务器请求最小回复；请求 Future drop 发 `$/cancelRequest`；stderr 200 行环形日志；崩溃/退出失败挂起请求并置 Failed；`shutdown`/Drop 终止进程；stdin/stdout/stderr 阻塞 IO 全走 GPUI dedicated 任务（registry gpui 0.3.0 用 `scheduler_executor().spawn_dedicated` 封装，不建线程池/不引 tokio/rayon）；`LspLanguageService` 实现中性接口）。产品层新增 `src/language/{mod,highlighter,providers,runtime}.rs`：`PlatformHighlighter` 消费平台快照（不启用 gpui-kit 内置 tree-sitter）；`providers.rs` 在 gpui-kit provider seam 适配 completion/hover/definition/showDocument，并换算中性诊断到 `DiagnosticSet`（UTF-16→Unicode 标量列）；`LanguageRuntime`（GPUI Entity）按语言懒启动服务器、消费事件写回编辑器、失败首次通知后续静默降级、启动/初始化期持 `ReadinessKind::Indexing` guard；`KEYIDE_LANGUAGE_SERVER_<ID>` 可覆盖命令；`workspace_session.rs` 扩为 editor/tree/language 三实体；`app.rs` 声明 `LANGUAGE_EP`、插件装载后 `apply_language_contributions` 灌入 `LanguageRegistry` 服务、`lsp_enabled` 仅生产 `launch` 路径开启（测试/无根目录不启真实服务器）；`editor_session.rs` 每标签记录语言/全文版本/服务，打开文件装 highlighter+providers、订阅 Change 同步 didChange、关闭发 didClose，新增 `apply_diagnostics` 与跨文件 `jump_to_location`；`dock/structure.rs` 为真实 Structure 面板（活动标签大纲行、点击定位符号起点），`panels.rs`/`plugins/platform.rs` 换真实工厂；`workspace.rs::switch_folder` 切换工程时更新 runtime root（旧服务器随槽位 drop 关停）；`action/{catalog,keymap}.rs` 增 `GoToDefinition`（`F12`）。验证：平台 130 项（+29，语言层 29）+ 根包 216 项（+16）共 **346 passed**；无头用例覆盖高亮器探针/大纲面板/诊断写回/事件写诊断/缺失服务器降级与 Readiness 释放/跨文件跳转；实机抓图 `.scratch/p3-*.png` 验证真实 Rust/C++ 文件无服务器高亮+折叠+Structure 大纲、rust-analyzer 与 clangd（`KEYIDE_LANGUAGE_SERVER_CPP` 指向本机 IDEA 自带）诊断/补全/F12 跳转、缺失服务器通知一次且编辑器/高亮照常；`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿。已知取舍见 docs/2026-12-17-p3-syntax-language-plan.md §5（P3 不做项外：clangd 无 compile_commands 按单文件回退、语法解析在前台同步执行、hover/references/formatting/code action 已进 service/capability 但 UI 只接 completion/hover/definition/诊断） |

| 2026-12-17 | **P4 工程模型扩展 + 构建导入（CMake 优先）完成**：平台 `keyide-platform` 新增 `project_model/`——`types.rs`（`Module`/`ModuleKind`/`ContentRoot`/`SourceRoot`（Main/Test）/`OrderEntry`/`DependencyScope`/`Library`/`Sdk`/`ProjectModelSnapshot`）、`index.rs`（`ProjectFileIndex` 按最长内容根前缀反查 Module/源码根/排除状态）、`mod.rs`（`ProjectModel` 作为 Project 级服务，`replace`/`clear` 递增 revision 并发布 `PROJECT_MODEL_CHANGED`，`Application::open_project_inner` 注册）；新增 `external_system/`——`ExternalProjectSystem: Send + Sync` trait、中性 `ImportOptions`/`ImportRequest`/`ImportResult`/`ImportError`、`EXTERNAL_SYSTEM_EP`（Application 级）与 `contribute`/`systems`/`detect`（平台核心不点名 CMake）；`LocalFileSystem::is_file` 补 VFS 查询。产品 `plugins/cmake` 改造成 External System 实现：`cmake.rs` 贡献 `CMakeSystem`（检测 `CMakeLists.txt`、后台调用 `cmake -S <root> -B <build_dir> -DCMAKE_EXPORT_COMPILE_COMMANDS=ON`，命令可由 `KEYIDE_CMAKE` 覆盖，缺工具时保留解析模型+警告、配置失败返回 `Failed`、从 `CMakeCache.txt` 读工具链填 `Sdk`）、`parser.rs`+`parser/lexer.rs` 轻量声明解析（引号/注释/多行、`project`/`set`/`add_subdirectory`/`add_executable`/`add_library`/`target_sources`/`target_include_directories`/`target_link_libraries`、变量展开、目标→Module 与依赖）；`app.rs` 声明 `EXTERNAL_SYSTEM_EP`。产品新增 `src/project_import.rs`（`ProjectImportState` Entity：检测系统、读工程级 `ImportOptions`（key `external.import.options`）、`TaskService::spawn_with_completion` 后台导入并持 Readiness `Importing` guard，完成回调写 `ProjectModel` 服务、刷新树、通知 `LanguageRuntime`，失败/取消降级文件夹树；`update_options` 保存并重导）；`workspace_session.rs` 扩为 editor/tree/language/import 四实体；`file_tree.rs`+`dock/tree.rs` 在有模型时按 Module→内容根分组（模块行可折叠、内容根懒加载、空模型保持 P2 文件夹树）；新增 `dock/targets.rs` 真实 Targets 面板（导入状态/警告、构建系统、`compile_commands.json` 相对路径、Module 目标与依赖，`panels::targets_factory` 替换 CMake 占位工厂）；`language/runtime.rs` 增加 `compile_commands_dir` 与 `set_compile_commands_dir`（清/重启 c/cpp 槽位），`ensure_server` 对 `c`/`cpp` 追加 `--compile-commands-dir=<dir>`（已有不重复）；`workspace.rs::switch_folder` 驱动新工程导入。验证：平台 135 项（+5：project_model 3 + external_system 2）+ 根包 226 项（+10：cmake 插件 5 + project_import 3 + runtime 1 + file_tree 模型分组 1）共 **361 passed**；`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿；实机抓图 `.scratch/p4-startup2.png`（CMake demo 的 Project 树按模块分组、Targets 面板显示 `构建系统 CMake` / `编译数据库 build/compile_commands.json` / `geometry 库` / `demo_app 可执行 → geometry`）、`.scratch/p4-cpp-open.png`（展开 `src/app` 打开 `main.cpp`，clangd 进程命令行实测带 `--compile-commands-dir=C:\Users\ASUS\AppData\Local\Temp\keyide-p4\cmake-demo\build`）；临时 CMake 工程用本机 PATH 的 cmake + Ninja + `arm-none-eabi-g++`（CC/CXX/CMAKE_GENERATOR 环境变量）验证，产品代码不硬编码本机路径，clangd 经 `KEYIDE_LANGUAGE_SERVER_CPP` 指向本机 IDEA 自带。已知边界见 docs/2026-12-17-p4-project-model-cmake-plan.md §5 |
| 2026-12-17 | **P5 运行/调试/测试 + VCS + 第二产品验证完成**：平台新增 `execution/`（`RunConfiguration`/`RunConfigurationList` serde 往返、`ConsoleBuffer`/`OutputStream` 有界控制台、`ProcessHandle::spawn` 真实子进程：stdin null/stdout/stderr piped、Windows `CREATE_NO_WINDOW`、stdout/stderr/wait 三路 dedicated 任务、`ProcessEvent` 流、kill/Drop 清理；wait 短轮询以便 stop 拿锁）、`test_runner.rs`（`TestCase`/`TestSuite`/`TestResult`/`TestEvent`/`TestRunSummary`/`TestRunner` trait + `TEST_RUNNER_EP`，fake runner 验证发现/事件/失败计数/取消）、`json_transport.rs`（共享 Content-Length framing，LSP `protocol` 仅 re-export 保持公开 API）、`debugger/`（`DapClient` 纯状态机拆 `client/requests.rs`、`DapServer` 适配器子进程 dedicated writer/reader/stderr、中性 `DebugEvent`/类型/错误，初始化-launch-断点-单步-栈帧/作用域/变量-反向请求拒绝-关闭与缺失降级）、`diff.rs`（`UnifiedDiff`/`FileDiff`/`Hunk`/`DiffLine` 解析 + `MergeConflict` 冲突标记解析）、`vcs.rs`（`VcsProvider` trait/`VCS_EP`/`FileStatus`/`VcsChange`/`VcsChangeList`、contribute/providers/detect）。产品新增 `src/run.rs`+`dock/run.rs`（`RunRuntime` 读项目 `run.configurations`、真实进程输出进控制台/退出码、`RunActiveConfigAction`/`StopActiveRunAction`，Run 面板按需 reveal）、`src/debug/`+`dock/debug.rs`+`debug_actions.rs`（`DebugRuntime` 读 `debug.adapter`/`KEYIDE_DAP_SERVER` 与 `debug.breakpoints`、启动/断点/停止栈帧变量/单步/结束清理，Debug 面板）、`src/plugins/git.rs`+`src/vcs.rs`+`dock/{commit,diff}.rs`（`GitVcs` 走 `git status --porcelain=v1 -b`/`git diff --no-color -- <file>`，`KEYIDE_GIT` 覆盖，Commit 面板显示分支与变更列表、点选生成 unified diff 并 reveal Diff 面板）、`src/product.rs`+`plugins/minimal.rs`（`ProductProfile`/`ProductState` Global，`KEYIDE_PRODUCT=minimal` 选第二产品，独立插件表仅真实项目树+通知面板+核心 editor，自带内联非 JetBrains logo/Home 标题，标题栏 logo/Home 标题/原生窗口标题均读产品全局；默认 IDEA logo/标题/插件表不变，无默认面板的侧栏停靠区跳过）。新动作/键位/标题栏按钮：Run `Shift+F10`/Stop `Ctrl+F2`/Debug `Shift+F9`/断点 `Ctrl+F8`/继续 `F5`/单步跳过 `F8`/进入 `F7`/跳出 `Shift+F8`；静态动作 34、装配 46、键位 16、窗口组 12。验证：**平台 151 + 根包 239 = 390 passed**，`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全绿；实机：`py-demo` Run 按钮真实进程显示 stdout `total=5`/退出码 0，以及 stderr 黄字/退出码 3（`.scratch/p5-run-output.png`、`p5-run-stderr.png`），Python DAP 适配器会话断点命中 `main.py:8`、栈帧/Locals `x=2 y=3`、F8 步进到 `main.py:9` `result=5`、F5 继续结束（`.scratch/p5-debug-*.png`）；P6.0 回写：用 IDEA 自带 MinGW GCC 15.2 编译 DWARF `demo.exe` + IDEA GDB 17.2 默认 `gdb --interpreter=dap` 实机验证 `demo.c:12` 断点（Locals `x=2 y=3 result=5`）、F8 到 `demo.c:13`、F5 结束（`.scratch/p6-gdb-*.png`），Git 仓库 Commit 面板显示 `Git · master · 2 项变更`（`M README.md`/`? notes.txt`）点选显示 `@@ -1,2 +1,3 @@` 与绿色 added 行（`.scratch/p5-git-*.png`），minimal 产品实机原生标题 `Keyide Minimal`、自绘蓝白 logo、仅项目/通知竖条、真实树打开 `hello.py`/`README.md` 两个标签并可编辑（`.scratch/p5-minimal-*.png`）。已知边界：Test Runner 仅平台框架+单测（未接产品测试 UI）、Git 仅 status/diff/分支展示不做 commit/stage/历史/merge 编辑器、真实调试适配器依赖 DAP 兼容且带符号的原生可执行文件；详见 `docs/2026-12-17-p5-run-debug-vcs-product-plan.md` §5 |
| 2026-12-17 | **P6 产品化 MVP 启动：P6.0 计划 + 真实 GDB DAP 回写 + P6.1 Test Runner 产品化完成**：P6.0 制定 `docs/2026-12-17-p6-productization-mvp-plan.md`、PLAN §1.4 增 P6 行并回写真实 GDB 验证（IDEA 自带 MinGW GCC 15.2 编译 DWARF `demo.exe` + IDEA GDB 17.2 默认 `gdb --interpreter=dap`，`demo.c:12` 断点 Locals `x=2 y=3 result=5`、F8 到 `demo.c:13`、F5 结束，`.scratch/p6-gdb-*.png`）。P6.1 新增产品 `src/test_runtime/`（`TestRuntime`：项目设置 `test.command` 构造 `CommandTestRunner` + 合并 `TEST_RUNNER_EP` runner，`TaskService` 后台发现/运行全部套件并收集结果/汇总写 Run 控制台，`cancel`；`command.rs` 真实命令 runner 退出码映射 Passed/Failed 并合并 stdout/stderr；`report.rs` 状态/报告行渲染；单测 fake+命令 runner）与 `src/test_actions.rs`（`RunTestsAction`/`Ctrl+Shift+F10`）；`RunRuntime` 增加外部任务控制台接口（`begin_external_task`/`append_console`/`finish_external_task`/`fail_external_task`，`pid=0` 在 Run 面板不显示 PID），原 `run.rs` 单测拆入 `run/tests.rs`、`app.rs` 单测拆入 `app/tests.rs`；`WorkspaceSession` 增加 `tests`，`app::declare_core_extensions` 声明 `TEST_RUNNER_EP`；静态动作 35、装配 47、键位 17（候选仍 32）。验证：**平台 151 + 根包 242 = 393 passed**，fmt/clippy/test 全绿；实机 `tests-demo` 配置 `python -m unittest -v`，`Ctrl+Shift+F10` 后 Run 面板显示 `测试 Python unittest 已结束 · 退出码 1`、红色失败行、unittest 输出与 `测试结束：通过 0 · 失败 1 · 跳过 0 · 取消 0`（`.scratch/p6-tests-output3.png`）。下一步 P6.2 设置 UI |
| 2026-12-17 | **P6.2 设置 UI 完成**：新增 `src/settings/`（mod.rs `SettingsView`/`open` 入口、drafts.rs `TextField`+运行/调试/测试草稿与校验/解析、pages.rs 三个内置编辑页+插件页正文、render.rs 侧栏搜索/页列表/页脚/Render 根布局、tests.rs）与 `settings_actions.rs`（`ShowSettingsAction`）；标题栏齿轮改派发该动作，catalog `ShowSettings` 从 Stub 升 Live，键位新增 `ctrl-alt-s`（18 条）；用 gpui-kit `Dialog` 承载 IDEA Islands 风格设置视图：1040×700、260 左侧栏（标题+搜索+分组页列表+蓝色选中行）、右侧分组卡片表单、底部消息+取消/应用/确定；`idea-islands-dark.json` 新增 `keyide.settings.*` 20 个令牌（来自 ManyIslandsDark dialog/control/blue/red 叶子，`theme::resolve::Settings` + `theme::settings`），默认首屏/主题/布局不变。保存：运行配置经 `RunRuntime::save_configurations`、`debug.adapter` + `DebugRuntime::reload_settings`、`test.command` + `TestRuntime::reload_project`；Apply 应用到全部脏页，校验失败切到出错页保留对话框，取消丢弃草稿；消费 `SETTINGS_PAGE_EP` 插件页（元数据只读）与搜索过滤。验证：**平台 151 + 根包 246 = 397 passed**，fmt/clippy/test 全绿；无头覆盖几何/标题栏入口/切页/持久化+reload/校验/搜索/ShowSettings Live+快捷键；实机 `settings-demo` 从齿轮打开并查看三页，截图 `.scratch/p6-settings-final.png`、`p6-settings-debug.png`、`p6-settings-test.png` |
| 2026-12-17 | **P6.3 工作流联动完成**：`Workspace::on_save_all` 保存任意文档成功后调 `VcsRuntime::refresh`，`refresh` 重读状态并在选中文件仍变更时重新 `select_file` 刷新 diff；`DebugRuntime::remove_breakpoint` + `DebugPanel` 断点行红色圆点/点击跳转源码定位行/行尾 × 移除并持久化；评估 gpui-kit gutter API 后以 `GutterDecorationCollection`（6px 红色 gutter 标记、行内字节范围、空时 `dispose`）实现编辑器断点标记，`EditorPanel` 观察 `DebugRuntime` 与活动标签变化经 `EditorSession::apply_breakpoint_marks` 同步；gutter 左键回调未公开，保留 `Ctrl+F8` 主路径并登记缺口。验证：**平台 151 + 根包 249 = 400 passed**，fmt/clippy/test 全绿；无头用例覆盖真实 git 保存刷新+选中 diff 重读、Debug 面板断点行点击跳转与 × 移除持久化、gutter 标记跨标签/移除同步；实机 `gdb-demo` 打开 `demo.c` 第 12 行出现红色 gutter 标记，调试停止时 Debug 面板红色断点行带移除按钮（`.scratch/p6-gutter-before.png`、`p6-gutter-debug.png`） |
| 2026-12-17 | **P6.4 终端真进程完成**：新增产品 `src/terminal_runtime/`（`TerminalRuntime` 存入 `WorkspaceSession`，行模式命令会话，不引 PTY/VT）：`open_project` 重置 cwd/控制台；`submit` 处理内建 `cd`（`LocalFileSystem.is_dir` 校验、引号/`.`/`..` 规范化、无参回根）/`clear`/`cls`，其余经系统 shell（Windows `COMSPEC`/`cmd.exe /C`，其他 `SHELL`/`sh -c`）调用平台 `execution::spawn_process` 真实启动并消费 `ProcessEvent` 写 stdout/stderr/退出码到 `ConsoleBuffer`；状态 Idle/Running(command,pid)/Exited/Stopped/Failed，单命令串行、忙态拒绝、`stop` kill 并等 Exited；嵌套 `src/dock/terminal.rs`（`terminal-status`/`terminal-stop`/输出行/`terminal-input-row` gpui-kit `InputState` 回车提交，失败保留输入）；`PanelFactory` 签名加 `&mut Window` 并同步 panels/layout/locator/夹具；`Terminal` 插件改用 `terminal_factory` 并更新提示。验证：**平台 151 + 根包 255 = 406 passed**，fmt/clippy/test 全绿；新增 6 条终端单测（shell 封装/cwd、内建 cd/clear、忙态与缺失 cwd、进程事件与停止状态、面板渲染+停止按钮、回车驱动 cd 并清空输入）；实机 `terminal-demo`：`Alt+F12` 打开终端，`echo hello-terminal` 输出并以退出码 0 结束，`exit /b 3` 显示退出码 3，`echo oops 1>&2` stderr 警告色，`cd sub` 更新 cwd，长命令显示 PID/“停止”按钮且可停止，截图 `.scratch/p6-terminal-output.png`、`p6-terminal-exit3.png`、`p6-terminal-running.png`、`p6-terminal-stopped.png`；边界：行模式无 ANSI/VT、无交互 stdin/历史/补全、stop 只杀直接子 shell |
| 2026-12-17 | **P6.5 验收与文档完成**：P6.0–P6.4 全部完成并收口。最终门禁：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo check`、`cargo test` 全部通过（**平台 151 + 根包 255 = 406 passed**）。静态 catalog 35、装配 47、键位 18、命令面板候选 32、窗口组 12、默认 13 面板/minimal 3 面板、默认 IDEA 外观/主题/布局均未漂移。P6 交付：P6.1 Test Runner 产品化（`test.command` 命令 runner + `TEST_RUNNER_EP` 合并、后台发现/运行、结果与汇总进 Run 控制台、`RunTestsAction`/`Ctrl+Shift+F10`）；P6.2 IDEA 风格设置对话框（1040×700、`theme::settings` 20 个新令牌、运行/调试/测试三内置页 + `SETTINGS_PAGE_EP` 插件页 + 搜索/校验/应用并 reload 运行时、`ShowSettingsAction`/`Ctrl+Alt+S`）；P6.3 保存成功刷新 VCS 并重读选中 diff、Debug 断点行点击跳转与移除持久化、编辑器 6px 红色 gutter 断点标记；P6.4 行模式真实终端（系统 shell 启动真实进程、stdout/stderr/退出码回显、内建 `cd`/`clear`、停止、PID/状态）。P6 实机截图：`.scratch/p6-gdb-stopped2.png`、`p6-tests-output3.png`、`p6-settings-final.png`、`p6-gutter-before.png`、`p6-gutter-debug.png`、`p6-terminal-output.png`、`p6-terminal-exit3.png`、`p6-terminal-running.png`、`p6-terminal-stopped.png`。已知边界：测试命令 runner 以整条命令为一个用例（不解析框架明细）；设置 UI 仅文本字段 + 只读插件页；编辑器 gutter 左键切换断点未由 gpui-kit 暴露（保留 `Ctrl+F8` 主路径）；终端为行模式非 PTY/VT（无 ANSI/交互 stdin/历史/补全，`stop` 仅杀直接子 shell）。发布前阶段（去 IDEA 化/品牌资产/安装包分发）另排期；P6 状态更新为已完成（`PLAN.md` §1.4/§5、`CONVENTIONS.md`、`docs/2026-12-17-p6-productization-mvp-plan.md` 同步）。 |
| 2026-12-17 | **P7 设置系统完成**：P7.0 计划（`docs/2026-12-17-p7-settings-system-plan.md`、PLAN §1.4 增 P7 行）；P7.1/P7.2 代码提交 `908a338`——`src/settings/` 重构为独立模态设置窗口：自绘 36px 深色标题栏（gpui-kit `TitleBar`，系统窗口名与标题文本均为 `设置 - keyide`，`titlebar-bg=gray-30`）、1040×700/最小 900×700、`SettingsWindowSlot` 单实例激活；左侧 260 宽搜索框 + 213 静态节点分类树（`catalog*.rs`：34 分组 + 176 占位页 + 3 内置页；10 个根分类按截图口径，`MCP 服务器` 组含 Air/MCP 服务器/技能，插件页存在时追加“其他设置”组）与 `tree.rs`/`sidebar.rs`；右侧 52 高顶栏（图标+`settings-title`+`settings-back`/`forward`/`pin`/`sidebar-toggle`）、`content.rs` 总览页（说明 + 蓝色子页链接）与占位页（“此页面尚未实现”卡片）、`forms.rs` 保留运行配置/调试适配器/测试命令三可编辑页 + 插件页、`chrome.rs` 页脚（`settings-help` + 消息 + `确定/取消/应用(A)`）；交互：行选中/chevron 展开折叠/总览链接/历史往返/侧栏隐藏/ pin 占位/帮助占位/树蓝点修改标记与错误红点/Esc 先清搜索再关窗/单实例/Apply 禁用态/校验失败切错误页留窗；`theme::Settings` 增加 `titlebar-bg`/`link`/`link-hover` 三令牌（`idea-islands-dark.json` palette 补 `blue-50`/`blue-100`，`row-selected-bg` 由 blue-40 改 blue-50 对齐 `SettingsTreeView` 聚焦宽选中条）；新增 5 个 IDEA 图标（back/forward/help/pin/pinSelected `_dark.svg`）。验证：**平台 151 + 根包 256 = 407 passed**（设置 5 条：独立窗口/标题/根列表/总览链接/历史/侧栏/pin/帮助/单实例/取消、搜索与空态、Apply 持久化+reload、校验切页/错误标记、真实输入 Esc）；`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo check`、`cargo test` 全绿；静态 catalog 35/装配 47/键位 18/候选 32/窗口组 12 与面板计数不变。实机（临时工程+临时 `KEYIDE_CONFIG_DIR`）：标题栏齿轮打开 `设置 - keyide`（深色自绘标题栏），版本控制总览 12 链接，Git 占位页，Ctrl+V `调试` 过滤并显示已加载调试表单，Esc 清搜索留窗、侧栏隐藏、帮助提示、取消关窗后主窗可再次打开、标题栏关闭按钮可关窗；截图 `.scratch/p7-settings-{window,vcs,placeholder,search,esc-cleared,sidebar-hidden,help}.png`。边界：非内置/插件页仅占位；pin 无 Float/Window 双模式；帮助不打开在线文档；标题固定 `设置 - keyide` 不随产品名；搜索未接 Spotlight 内容高亮；每页即时渲染无延迟加载/后台 reset |
| 2026-12-17 | **P7.4 设置入口菜单完成**：代码提交 `229b404`——新增 `src/settings_entry_menu/`（mod.rs 状态/键盘/关闭，view.rs 菜单面板与项渲染，tests.rs 2 条无头用例）、`ToggleSettingsEntryMenuAction`、`Workspace` 菜单实体与 `deferred(anchored)` 覆盖层；齿轮按钮改派发 Toggle 动作（`ShowSettings`/`Ctrl+Alt+S`/命令面板仍直接开设置），点击齿轮先弹出 IDEA `SettingsEntryPointGroup` 菜单（8 项 + 4 分隔线：运行任何内容…/Ctrl Ctrl、设置…/Ctrl+Alt+S、插件…、Backup and Sync…/关闭、主题…、按键映射…、视图模式…、自定义主工具栏 >；首项预选蓝底、IDEA 提取 `runAnything_dark.svg`/`gearPlain_dark.svg`/`statusDisabled_dark.svg` 图标、`menu-bg`/`menu-border` 令牌 gray-30/gray-40），点击「设置…」才打开独立设置窗口，其余 7 项关闭菜单并弹占位通知；支持悬停/↑↓/Enter/Esc/外部点击/齿轮切换关闭与焦点恢复。验证：**平台 151 + 根包 258 = 409 passed**，fmt/clippy/check/test 全绿；新增菜单项顺序/标签/分隔线/快捷键/状态/箭头/键盘/外部点击/占位通知测试并更新设置集成测试为两步入口；实机临时工程点齿轮见 `.scratch/p7-settings-menu.png`（局部 `p7-settings-menu-crop.png`）、点设置…打开 `设置 - keyide`、再点齿轮收起（`p7-settings-menu-closed.png`）；静态 catalog 35/装配 47/键位 18/候选 32 不变。边界：菜单中除设置…外仅占位通知，自定义主工具栏不展开二级菜单；菜单宽度固定 200px 吸附窗口边缘 8px |
| 2026-12-17 | **P7.4 像素校正完成**：提交 `32f6c50`——按用户反馈（字体偏大、设置齿轮图标不对）对照 IntelliJ `PopupListElementRenderer`/`PopupUtil`/`JBUI` 与 IDEA 2026.3.1 实测重做菜单像素：中文环境字体改 `Microsoft YaHei UI` 12px（本机 IDEA `other.xml fontSize=12.0`、`win.messagebox.font` 探针实测），面板 200×246（1px 边框 + 上下 8 + 8×24 行 + 4×9 分隔线），行高 28→24，列表上下内边距 4→8，内容左右 16、图标 16+间距 4；选中条左右 8/圆角 4/高 24；快捷键未选态与内联状态新增 `keyide.settings.menu-secondary = gray-80`（`*.acceleratorForeground=text-secondary`），正文/选中态 `gray-130`；`Backup and Sync… 关闭` 改为文本内联；设置图标改用 `expui/general/settings_dark.svg`（删除旧 `gearPlain_dark.svg`），子菜单箭头换 IDEA `chevronRight_dark.svg` 16px 贴选中条右缘；无头断言面板 200×246 与行高 24，实机重拍 `.scratch/p7-settings-menu.png`/`p7-settings-menu-crop.png`（面板 y=42..287 高 246、蓝条 y=51..74 高 24）。最终门禁全绿：**平台 151 + 根包 258 = 409 passed** |

下一阶段未排期：发布前阶段（去 IDEA 化/品牌替换/打包分发与配置迁移）与后续产品增强（插件市场/远程开发/完整 Git 历史等）仍需单独计划与排期。

### 切片 8c 编辑区表面（2026-12-15）

- 落地：`Editor` 令牌组 24 键（6 条 `EditorTabs.*` 平台键 + 18 条 `keyide.editor.*` 测量-only 键，逐键 `_note.` 出处）；`EditorPanel`（自绘失焦 chip 标签条 + gpui-kit `Editor` 内容 + gutter 分隔竖线）；高亮注入四色（光标行 `#1F2024`、编辑区底、行号区底、代码前景）走 `Theme::update` + `Arc::make_mut`。
- 验收：fmt / clippy / 单测 107 项全绿；运行时 clean 配置（`.scratch/cfg-8c`，默认布局 346/346/327）无损失焦抓图按编辑区视口相对几何对拍（`_scratch/compare-8c.py`，锚点 editor_left = gutter 分隔线列 − 63）：A 下沿线 y83（editor_left+50..+550 全 `#26282C`）、B chip 环 bbox 相对 editor_left 5..98（参考 6..99，±3 内）/ y49..76（宽 94）且内芯 `#26282C`、C 分隔线 `#323438` 在 editor_left+63（run 511）、D 光标带高 22（我方 y268..289，带区宽 610 横贯 rel 0..599；参考 y392..413，rel 1..845）、E 底色 `#191A1C`、F 行距 22（行号起点 16 个间距：15×22 + 第 14 行在 610 宽视口折行 1×44=2×22，22px 网格对齐）全命中（容差沿用简报：颜色 ±2/±3/±6/±4，位置 ±2px）。
- 偏差登记（对参考图）：D1 代码文本单色 vs 语法多色；D2 运行线 ▷ 图标不画；D3 面包屑不画；D4 chip 固定失焦集、无焦点两态；D5 code-vision 提示行不画；D6 `underlineHeight`/`underlineArc`/`tabInsets`/`unselectedAlpha` 不实现（缺口 15 precedent）；D7 mono 字族不逐字形进门槛；D8 光标行行号色 `#9A9FA7` 低置信，下次抓图复核；D9 行号列右移 8px（keyide 行号右缘 x525 vs 参考 x517）：gpui-kit `Input` 对代码编辑器固定 6px 左内边距、`GutterStyle` gap 只挪正文起点；接受该偏差（正文起点实测 -1/-2px 在容差内）。
- 欠债登记：`chip_bg_active`/`chip_border_active`/`chip_hover` 已进表无消费者（随焦点两态切片接线）；`gutter-gap` 34 未改（库 gap 只挪正文不挪行号列，Task 3 标定前提不成立；正文起点实测 -1/-2px 在容差内）；`hint`/`closable` 的 `#[allow(dead_code)]` 不动；右缘竖条 x1344..1383 归属待复核，8c 未碰；`line_number_fg_current` 低置信待复核（见 D8）；`theme::editor` 的 `#[allow(dead_code)]` 已随切片 8c·2 删除（T2 已完成项核对）；编辑区交互锁（聚焦无关钉行 + `CONTENT_ID` 内 `occlude()` 覆盖层 + `on_focus_in` 弹回）是 8c·5 为守 spec §5 加的，接真实缓冲区与焦点两态切片时须重做——注意 gpui 的 `show_cursor` 依赖 `window.is_window_active()`，失焦无损抓图看不到光标/焦点态，只有仓内 headless 测试 `the_caret_row_survives_clicks_and_keys` 能验；`occlude()` 同时吞掉内容区滚轮，真编辑器需要滚动时得换方案。

### 切片 11 M5 动作层（2026-12-16）

- 落地：新增 `src/action/` 七个文件——`mod.rs`（`ActionId`/`Place`/`Kind`/`Entry`/`Group`/`Member`/`Presentation`/`present()`/`ActionRegistry`/`install`）、`rules.rs`（三条译形规则 `tidy`/`has_content`/`group_enabled`）、`catalog.rs`（12 组核心静态表，File 组按 §8.1 实测清单抄，其余 10 组 `placeholder`）、`keymap.rs`（5 条绑定 + 撞键留痕）、`views.rs`（视图组：`Activate<Id去空格>ToolWindow` 规则 + 平台比较器排序，唯一筛选口 `tool_windows`）、`tree.rs`（`tree(Place, &App) -> Vec<Node>`，载体无关产出面）、`carrier.rs`（常驻菜单栏这一个真消费者）。依赖方向写进 `CONVENTIONS.md` §2：`action/` 只读 `plugin::Registry` 与 `dock::FocusToolWindow`，菜单部件只许出现在 `carrier.rs`。
- 分层是单向的：`catalog` + `plugin::Registry` → `ActionRegistry` → `tree()` → `carrier`。内核不 import 任何 kit 菜单类型（`tree.rs` 里 0 处），换载体不改内核一行；`Place` 四个位今天有两位（两个弹层）无条目声明，只断言算得出空树，变体靠放行留着并署名切片 12。
- 验收：`fmt --check` / `clippy --all-targets -D warnings` / **156 项单测全绿**（切片 11 开工前 107 项）。`src/action/` 的 `#[allow]` 从 11·4 基线 9 处降到 **3 处**，每处署名接手对象。真窗口图由 11·5 复审官抓取并独立取色（常驻条 12 组齐、叶子行灰、组不灰）。
- 用例可信度按变异验过：`tree.rs` 产出端第二次整理三条腿（去首 / 并相邻 / 去尾）各有归属组，三刀分别红在 **并相邻 `:448` / 去尾 `:460` / 去首 `:477`**（11·6 最终复审后控制者重跑三刀用 cargo 确认：`a36f032` 给 `tree.rs:345` 加过一行 ⇒ 三条各比早先记录的 `:447`/`:459`/`:476` 大 1。**顺带更正一处配对错误**：早先那句把这三个数按"去首 / 并相邻 / 去尾"的顺序配给刀名，而用例里三条腿的**书写顺序**是 整理(并相邻) → 收尾(去尾) → 出头(去首)，编号与刀名一直配错了位）。**行号一律按 committed 树**：去尾那把刀自己删了 3 行，探针在位时当场打印的是 `:457`，加回 3 才是 committed 的 `:460`，别把差值当成换了一条断言。小范围再复审（复审官会话 id `a6ee0089db6ba393d`——**这不是 git 对象**，本仓库无远程、笔号一律写成 `git rev-parse --short` 的 7 位）又**独立重跑三刀**，各红一处（每刀 `155 passed; 1 failed`），并 md5 比对 `tree.rs` 前 125 行确认本轮改动纯测试、生产段逐字节未动。这一条是补出来的——11·5 收官时的形状在删去尾支与改去首支时**零红**，且实现者第一轮重写又把并相邻腿弄丢过一次。
- 差形与欠债登记：组级 `disabled` 被库丢掉（三条出路已由 11·7 裁定 C 结案——接受组不灰，见 spec §9 待决项 2 与 §12；其中"载体自绘不需要改库"已由敌意复审收窄为**要整条替换 `AppMenuBar`**——该控件无任何注入缝：行实体 `AppMenu` 与 `with_menu_items` 皆 `pub(super)`、render 硬编码，且 `ExtendBeyondWindow` 是 `pub(crate)`，自绘弹层画不出窗口边界）；`Presentation.java:90` 另外证明置灰在 IntelliJ 侧本是逐组布尔位（`disableGroupIfEmpty` 默认 `true`、`hideGroupIfEmpty` 默认 `false`），而**我们内核这一位已经有了**（`tree.rs:27` `Node::Submenu` 变体、`:31` `enabled` 字段——12·5 更正：原写的 `:30` 那格是 `icon`），缺的纯粹是下游通路——gpui `OwnedMenuItem::Submenu`（`platform/app_menu.rs:255`）无 `disabled` 字段、kit 的转换又在 `popup_menu.rs:914-917` 把它丢掉。⇒ 三条出路都不必回头改内核数据结构；"先补内核数据位"是我早前一写过错的说法（当时误判 `Node::Submenu` 无该字段），已在 spec §9 更正；`unverified:` 抄表 28 处（12·4 重数为 14，见 spec §11）；`searchable` 子项仍是推测。~~`Presentation.java` 取不到~~ 系路径写错，文件在 `platform/editor-ui-api/...`（克隆位于仓库外的 `D:/Users/ASUS/ZCodeProject/_ref/intellij-community`），所引四处钉点已逐行验真；~~第 10 槽 `Vcs.Import` 是推导值~~ 已实测更正为 **`VcsGroups`**（`VcsActions.xml:90` 声明、`:122` 挂进 MainMenu），`tools`/`Vcs` 两槽的 `popup` 亦结案为 **`true`**（Tools 本体 `IDEAPlugin.xml:6892`，另带未译的 `compact="true"`）。

### 切片 11·7 收官：三裁定落地（2026-12-16）

- 用户终审原话：「**一选 c，二选 a，三选 c，基础设施要建好**」。三条对应：① 组不灰（裁定 C）——`carrier::to_menus` 的顶层 `Menu.disabled`（`src/action/carrier.rs:37`）与 `carrier::to_item` 的 `MenuItem::Submenu.disabled`（`:53`）写死 `false`、叶子照旧 `disabled: !enabled`（`:62`），内核 `Node::Submenu.enabled` / `rules::group_enabled` 照留；② 2A 照描述符结案——File「导出」是可展开二级菜单（`PlatformActions.xml:423-429` 的 `PrintExportGroup` 里 `<separator/>` + `FileExportGroup`（`popup="true"`，唯一子项 `ExportToHTML`）+ `Print`），spec §8.1 括注已删、`catalog.rs:21` 注记、切片 12 把「导出」升成 `Member::Group`，~~今天代码零改动~~（11·7 时点为零改动；12·3 已落地，见 `catalog.rs:201-208`）；③ 3C 统一状态版本源——新增 `src/action/state.rs`（`ActionState { revision }` `Global` `:12`、`install` `:19`、`bump` `:24`），`app::init` 加 `action::state::install(cx)`（`src/app.rs:91`；`action::install` 仍 `:90`、`keymap::install` 仍 `:96`），`carrier::watch`（`carrier.rs:90`）以 `cx.observe_global::<ActionState>` 回调 `refresh`（`:99`），`Workspace::new` 在 `install_bar`（`src/workspace.rs:114`，12·5 重核）后 `.detach()` 订阅（`:116`），首个生产 bump 点是 dock `DockEvent::LayoutChanged` 分支（`src/workspace.rs:79`）。
- 新用例：`state.rs` 3 条（版本从 0 起、bump 递增、同轮两次 bump 合并成一次观察者回调）；`carrier.rs` 的 `an_empty_top_group_projects_kept_and_never_greyed`（空顶层组照画不置灰）与 `watch_recomputes_the_snapshot_after_a_state_bump`（`set_global` 不 bump 快照不动，bump 后重算）；`a_nested_submenu_projects_to_a_submenu_item` 翻转为组不灰 + 叶子第四层仍灰。`src/action/` 文件数 7 → 8（加 `state.rs`）。
- 验收：三门禁全绿，**163 项单测**（11·6 收官 158 → +5）。
- 不做 Workspace 级 bump 测试（Ruling）：`Workspace::new` 要真实窗口且经 `persistence::load/save` 读写真实配置目录（`KEYIDE_CONFIG_DIR` 是进程级 env，隔离有竞态风险）；接线两行靠 review + 上述单测兜底，理由记在台账 §39。

### 切片 12 收官：命令面板与抄表补齐（2026-12-16）

- 落地（每棒一提交，复审修复随棒跟进）：12·0 计划 `0e76585`；12·1 打分内核 `259c98d` + 复审修复 `37f1c3e`（`search.rs`：spec §7 规则表逐条译纯函数——rank+非组 `+1`、剥尾 `...` 三档、`compareWeights` 七腿、上限 30）；12·2 宿主 `7539fc8` + 复审修复 `bfc0797`（`palette.rs`：预排序喂 `CommandState`、关库内 `filterable`、`GotoAction` 绑 `Ctrl+Shift+A`（`keymap.rs:48-51`）、确认先关浮层再派发——裁定 R1 已进 `CONVENTIONS.md` 决策记录）；12·3 导出升二级菜单 `fa3e885` + 复审修复 `a07f6dd`（2A 结案：`FileExportGroup` 升 `Member::Group` + `ExportToHTML` 入表，`catalog.rs:201-208`）；12·4 抄表钉真 id `5d0d05c` + 复审一词修复 `dd10b6e`（四处 `unverified:` 钉真 id、`SaveFileAsTemplate` 位集重判 `MENU_SEARCH`）；12·5 文档同步（本节 + spec §6/§7/§8.1/§9/§10/§11/§13、`CONVENTIONS.md`）。
- `src/action/` 文件数 8 → **10**（加 `search.rs` 打分内核、`palette.rs` 宿主）。分层照旧单向：`catalog` + `plugin::Registry` → `ActionRegistry` → `tree()` → 消费者（`carrier` 常驻条 + `palette` 面板）。内核（`present`/`tree`）零改动；菜单部件仍只许 `carrier.rs`，命令面板组件只许 `palette.rs`（`CONVENTIONS.md` §2 口径已扩到九文件）。
- 验收：三门禁全绿，**180 项单测**（11·7 收官 163 → +17）；`Ctrl+Shift+A` 弹面板、"终端"命中 1 行带组名与 `Alt+F12` 尾串、`/` 前缀空态、灰行仍在列表且确认无效、File「导出」成可展开二级菜单——逐条见 spec §13 与台账。
- 差形与裁定（R1–R10）成文于 spec §7 落地注记与 §13 缺口清单；`unverified:` 前缀计数 28 → **14**（12·4 重数，spec §11）。
- **M5 已收官**。缺口清单见 spec §13：图标位（R2）、TopHitProvider 命令表（R3）、SE 全量（多 contributor/防抖 R5/双击 Shift）、可编辑键位、组名同义词、10 个占位组抄表、二级弹层位移。
| 2026-12-17 | **P8.1 主窗口 Islands 壳层校正完成**：对照用户提供的 IDEA 2026.3 三张截图（1384×991）与本机 ManyIslandsDark 主题、逐像素测量差异并提交 `3bfdebd`——① 新增 `keyide.islands.gap=4` / `radius=10` 与 `keyide.header.tab-*`（高 28 / 圆角 6 / 间距 4 / 内边距 6 / 左 8 / 选中 gray-30 + gray-50）令牌，`theme/resolve.rs` 夹具同步；② `dock/skin` 拆为 `mod.rs` + `chrome.rs` + `chrome/header.rs` + `chrome/tests.rs`（均 <400 行）：dock 周围 4px 缝隙、dock/center/split 背景 `#26282C`、20 高标签组圆角（10px 半径）+ 四角反圆角 SVG 遮罩补 GPUI 矩形裁剪；面板头多标签变 28 高 chip，右侧 24×24 `moreVertical_dark.svg`/`minimize_dark.svg`（`−` 调 `TabGroupContext::close` 关闭面板，`⋮` 占位）；③ `chrome/status_bar.rs` 填左（活动文件面包屑 / VCS 分支 / 工程名）+ 右（齿轮 16 + 12px gray-120 `Cargo Check`，预留 IDEA 最右 16px 状态槽）并让 `Workspace` 观察 editor/vcs；④ `dock/terminal.rs` 改 JetBrains Mono 13px、31 高状态行 + 1px 分隔、20 高输出行、无边框透明输入行 + `cwd>` 提示、整行点击聚焦。实机截图 `.scratch/p81c-main.png` / `p81d-terminal.png`；无头新增 Islands 令牌/面板头几何/状态栏槽位测试。门禁全绿：**平台 151 + 根包 260 = 411 passed**。差异续项登记 `docs/2026-12-17-p8-ui-pixel-parity-plan.md` §4（底栏跨左列、顶部渐变底、右竖条 4 图标/状态栏最右图标、标题栏 40 vs 42、左竖条独立工具窗、编辑区占位） |
| 2026-12-17 | **P8.2 纯视觉壳层补齐**：① 顶部渐变改由 `Workspace` 根背景承载 300 高整窗渐变（`theme::gradient::image`），标题栏/竖条/dock 壳层透明、状态栏保持不透明；② 删除四角实色反圆角遮罩，面板头带与编辑区背景透明、由 `KeyideTabGroup::frame` 的 `rounded(10)` 承担真圆角；③ `title_bar` 接入 `RunRuntime` 运行态：空闲空心绿 ▶，运行中绿色实心重跑 + 绿调试 + 红色实心停止，新增 `running-background=green-80` / `stop-background=red-80` / `running-foreground=white` 令牌与 `rerun_dark.svg`/`stop_dark.svg`；④ 状态栏最右 16px 槽换为 `success_dark.svg` 多色图标；实机截图 `.scratch/p82-main.png`，门禁全绿：**平台 151 + 根包 263 = 414 passed** |
| 2026-12-17 | **P8.3 底栏跨列布局完成**：gpui-kit PR longbridge/gpui-kit#4852（分支 `feat/dock-bottom-spans-sides`，提交 `8c959574`，从 `origin/main` `b5f92946` 起）+ keyide 提交 `24f489a`——`gpui-base::DockArea` 新增默认关闭的运行时开关 `bottom_dock_spans_sides()` / `set_bottom_dock_spans_sides(bool, cx)`：开启后布局从 `row[Left, column[Center, Bottom], Right]` 改为 `column[row[Left, Center, Right], Bottom]`，底栏（含折叠条）横跨全宽；布局树/`DockAreaState` 持久化、RTL、zoom、拖拽与缩放行为不变；base 新增两条无头测试（默认/开启几何/还原/dump 不变；底栏 resize/关闭/重开），Dock story 加 "Bottom dock spans sides" 选项，EN/zh-CN 文档同步；上游验证 188 base dock + 59 component dock tests、fmt/clippy lib/check story 通过。keyide `Workspace::new` 打开该开关，新增 `workspace/tests.rs` 断言；实机截图 `.scratch/p83-main.png` 验证底栏横跨左中右工具窗下方（x41..1344）且 4px 缝隙/圆角保留；门禁全绿：**平台 151 + 根包 261 = 412 passed** |
| 2026-12-17 | **修复工具窗隐藏后不重绘与空白占位**：gpui-kit 新增 `DockArea::refresh_panels`（提交 `4c00c1dc`）；`locator::reveal/hide` 调用其刷新分组，`hide` 在该边 `is_empty` 时关闭 dock 释放空间；`Workspace::new` 关闭底栏折叠条；新增隐藏/恢复/关 dock 无头回归；门禁全绿 **平台 151 + 根包 275 = 426 passed** |
| 2026-12-17 | **根治图标快速连点失效与底栏/结构点不开 + 诊断日志系统**：根因是 `reveal` 聚焦面板后隐藏面板，焦点句柄脱离渲染帧，竖条 `Window::dispatch_action` 找不到派发节点而静默丢弃后续动作；`locator::hide` 在隐藏焦点面板时把焦点恢复到可见 fallback 或 `DockArea` handle；新增 `src/debug_log.rs`（`KEYIDE_DEBUG=1` → stderr + `<config>/debug.log`，`KEYIDE_DEBUG_LOG` 可覆盖），记录竖条点击/焦点是否已渲染、`FocusToolWindow`、`reveal/hide` 与布局变化；新增快速连点 8 轮焦点不悬空回归与中心区吃满隐藏面板空出宽高断言；实机快速连点/header `−` 验证通过；门禁全绿 **平台 151 + 根包 277 = 428 passed** |
| 2026-12-18 | **修复底部竖条图标位置**：按 `ToolWindowPaneNewButtonManager.getStripeFor(BOTTOM -> isSplit ? right : left)` 拆分 Bottom 分组——左竖条底部只放主组（build/terminal/problems），右竖条底部放 split 组（database 等，紧贴右下角）；`rail.rs` 新增 `slots_in_group`/固定 split 落点分区与独立 drop 指示，`dnd::update_rail_section_feedback` 支持 fixed group 落点；实机拖数据库到底部右半验证图标落在右下角（`.scratch/bottom-stripe-fixed.png`），新增竖条分区单测；门禁全绿 **平台 151 + 根包 282 = 433 passed** |
| 2026-12-17 | **工具窗自由拖拽修复**：根因是 GPUI `on_drag_move` 对整帧所有监听器广播，右侧竖条 section 在树序末尾用自身 anchor 覆盖了任意目标的 `dnd::feedback`，导致所有拖拽都落成右侧；`dnd.rs` 新增 `update_rail_feedback`/`update_pane_feedback` 校验 pointer ∈ bounds，`clear_stale_feedback` + Workspace 根 `on_drag_move`/`on_drop` 清理残留；`layout::sync_dock_open` 在 rebuild/apply_default 后同步空侧栏关闭与拖入收起侧栏自动展开；标签更新为左上方/左下方/右上方/右下方/底部左侧/底部右侧；实机多向连续拖放验证通过，新增反馈边界回归与拖入收起侧栏重开断言；门禁全绿 **平台 151 + 根包 281 = 432 passed** |
| 2026-12-17 | **空编辑区快捷键提示完成**：按 IDEA `EditorEmptyTextPainter`/`DefaultEditorEmptyTextProvider` 与参考图 `pasted-image-7.png` 在 `editor-content` 无活动标签时居中显示六行提示（随处搜索 Shift Shift / 项目视图 Alt+1 / 转到文件 Ctrl+Shift+N / 最近的文件 Ctrl+E / 导航栏 Alt+Home / 将文件拖放到此处以打开）；新增 `keyide.editor.empty-hint-*` 令牌（字号 16、行距 39、间距 8、基线折返 24、标签 gray-80 #73767C、快捷键 gray-100 #9FA2A8）并同步 `Editor` 结构/KEYS/夹具；首行基线 0.375×内容高，实机六行墨顶 y276/316/354/393/433/471 与参考图行距/比例一致；新增无头测试覆盖六行几何与打开文件后隐藏；门禁全绿 **平台 151 + 根包 280 = 431 passed** |
| 2026-12-17 | **修复拖动/换位几次后再次失效与拖空侧栏留白**：`layout::rebuild` 每次拖放都 `panels::handle` 重建面板实体，销毁聚焦面板导致焦点悬空、竖条动作再次被静默丢弃；改为 `collect_views`/`view_for` 按名字复用已有面板句柄（`apply_default` 同改），`locator::focused_tool_window`/`refocus_if_hidden` 在焦点面板被换位隐藏时交回 `DockArea` handle，`rebuild` 关闭 `is_empty` 侧栏；新增两条拖拽焦点/复用/空 dock 回归并补充诊断日志；实机多轮拖放+底栏开关验证通过；门禁全绿 **平台 151 + 根包 279 = 430 passed** |
| 2026-12-17 | **修复树行距随面板高度压缩**：项目树/结构/提交/运行/调试/差异/目标面板的固定 `.h(tree.row_height)` 行在 flex 列里缺 `.flex_none()`，结构窗展开致项目面板变矮时行被 flex-shrink 压扁、收起又回弹；全部补 `.flex_none()`，新增无头回归断言两态行高/间距恒 24；门禁全绿 **151+274=425 passed** |
| 2026-12-17 | **修复拖动窗口卡顿**：定位为 P8.2 后 `Workspace::render` 每帧重新生成 697×300 Floyd–Steinberg 渐变 PNG；新增 `CachedGradient` 按主题令牌缓存 `Arc<Image>`，窗口拖动重绘不再重算；`tool_windows::anchor_of/is_split` 直查全局布局状态；无头根包测试耗时 3.5s→1.16s，实机 120 次移动 debug CPU 约 11.3ms/次；门禁全绿 **151+273=424 passed** |
| 2026-12-17 | **P8.4c 焦点态/恢复默认布局/拖拽收尾完成**：主题新增 `keyide.header.tab-selected-*-focused`（blue-40/blue-60）与 `keyide.stripe.focused-bg`（blue-80 #3871E1）；header tab 与 rail 按 `focus_handle.contains_focused` 区分聚焦蓝底/未聚焦灰底；`locator::reveal` 聚焦面板；新增 `ResetToolWindowLayoutAction`（命令面板/窗口菜单「恢复默认布局」），重置默认布局并落盘；rail section 撑满整条竖条、drop 指示按目标组/顺序精确 Y 偏移；实机验证点击项目树后竖条项目图标蓝块（`.scratch/p84c-main.png`）；门禁全绿：**平台 151 + 根包 273 = 424 passed** |
| 2026-12-17 | **P8.4b 工具窗拖拽与跨区放置完成**：`tool_windows` 升级为全局可变 `ToolWindowLayout`（name/anchor/order/is_split/visible，`apply_move`/`move_tool_window`/`rail_slots`/`restore_layout`/`layout_from_area`），`tool-window-layout` 存档取代 hidden 集合；新增 `dock/dnd.rs`（`ToolWindowDrag`、竖条 Y 两半/面板两半 drop 目标、`DragFeedback` 全局、`tool-window-drop-tooltip` 与蓝色 drop 指示、`commit_move` + `layout::rebuild`）；竖条 cell 与单工具窗 header 接入 `.on_drag`；实机拖拽结构图标到右竖条下半区成功落盘为 `anchor=right, is_split=true, visible=true`；门禁全绿：**平台 151 + 根包 273 = 424 passed** |
| 2026-12-17 | **P8.4a 工具窗双组模型完成**：新增 `dock/tool_windows.rs`（`ToolWindowState`/`default_states`/`group_contributions`/`install_default_hidden`/`show_in_group`/`hidden_from_area`，全局 `HiddenToolWindows` 由各面板 `BasePanel::visible` 读取）；`dock/layout.rs` 改为每边主组 + split 组构建：左侧 `project` 主组 + `structure` split 组上下同时显示，底部主组装 `build/terminal/problems/run/debug/diff`（默认 build），右侧主组装 `notifications/database/python-console/rust/targets`（默认 targets）；`plugins/platform.rs` 新增数据库/Python 控制台/Rust 占位工具窗与 IDEA 提取图标（`database_dark.svg`、`pythonConsoleToolWindow@20x20_dark.svg`、复用 `rust@20x20_dark.svg`），CMake `targets` 保留并调 order 4；`locator` 重写 reveal/hide，竖条点击改 `click_semantics(shown)->Hide/Show`，面板头 `−` 派发 `HideToolWindow`；`LAYOUT_VERSION` 抬到 2，新增 `tool-window-hidden` 存档，`Workspace` 按 `Application::config_dir()` 读写并由 `init_with_plugins` 使用独立测试配置目录。实机截图 `.scratch/p84a-main.png`；门禁全绿：**平台 151 + 根包 267 = 418 passed** |
| 2026-12-18 | **P8.5 拖拽预览逐像素对齐 IDEA**：新增 `keyide.drag.*` 令牌（区域高亮 `ToolWindow.DragAndDrop.areaBackground=#366ACF4D`、竖条分隔 `ToolWindow.Stripe.DragAndDrop.separatorColor=blue-80`、占位块 `buttonDropBackground=#3671E580` + 边框 `buttonDropBorderColor=blue-80` 1px 虚线 4/4、缩略图 `buttonFloatingBackground=gray-50 #40434A` + 图标前景 `#C3C5CB` + `THUMB_OPACITY=0.85`、HelpTooltip `ToolTip.background=gray-40 #33353B`/`foreground=text-default #D1D3D9`/12px/104×34/圆角 4）；`KeyideTabGroup::frame` 用 `ElementExt::on_prepaint` 记录各标签组真实 bounds 并按 `PaneRef::Split` 判主/split 组，`Workspace` 根铺无 hitbox 蓝色区域填充，移除旧 1px 边框高亮；`dnd` 拆 `geometry.rs`/`preview.rs`、`rail` 拆 `drop.rs`/`tests.rs`、`chrome.rs` 与 `header.rs` 调整后均 <400 行；竖条预览改插入式 `DropPlaceholder`（30×30 圆角填充 + 逐像素手绘 5/3 虚线框，因 GPUI `border_dashed` 不落像素）+ 24×1 蓝线；拖拽缩略图改 30×30 圆角图标预览（记录 `cursor_offset`），HelpTooltip 按缩略图 bounds 定位（+10/-10、垂直居中），文案改 `移至 左侧 顶部/底部…`；双组存在时面板落点取指针所在组；实机验证 tooltip 104×34、文字 bbox 79×11（参考 80×11）、占位块/虚线/分隔线/高亮像素位一致（`.scratch/verify-*.png`）；门禁全绿 **平台 151 + 根包 285 = 436 passed** |
| 2026-12-18 | **修复标题栏最小化/最大化(还原)/关闭三键渲染与功能**：① 渲染——`title_bar.rs` 右簇窗口按钮外层补 `.h_full().flex()`，修复按钮盒被内容撑成 16 高、hover/pressed 底色只包住图标（应 47×40 全栏高）；新增 `keyide.title-bar.window-foreground=icon-over-accent` 令牌，窗口图标改纯白 #FFFFFF（参考图 min/max 峰值 255、close 243 为 45° 线抗锯齿；工具栏图标仍 #C3C5CB）；② 功能——Windows 端按钮加 `.occlude()` 防止父级 `#bar` Drag hitbox 抢先命中 WM_NCHITTEST（此前总返回 HTCAPTION），并去掉 Windows 上 `on_mouse_down` 的 `prevent_default/stop_propagation`（此前把 WM_NCLBUTTONDOWN 吞成 handled，不写 `nc_button_pressed` 也不派发系统最小化/最大化/关闭）；非 Windows 保留 `on_click` 调窗口方法；③ 测试——标题栏无头测试锁三键 47×40、相邻贴边与整高；实机点验最大化/还原/最小化/关闭全部生效（最大化窗口矩形 (-8,-8,1880,1088)、还原回 (184,-4,1584,996)、最小化 IsIconic、关闭窗口销毁进程退出），最大化后图标自动切 `restore_dark` 且三键墨迹 x 1749..1758/1796..1805/1843..1852；门禁全绿 **平台 151 + 根包 285 = 436 passed** |
| 2026-12-18 | **撤掉 gpui-kit `DockArea::refresh_panels` 依赖**：复核 PR #4856 评论时把 keyide 的 `locator::reveal/hide` 改回纯 `cx.notify()`，新增无头回归 `revealing_a_hidden_tool_window_repaints_in_the_same_frame` 锁住隐藏/恢复拆分面板首帧重绘；全量门禁通过且首帧无空白，说明 gpui-kit render 路径的延迟约束同步在 keyide 中不可见、无真实使用场景；按评审意见撤回不必要的 1.0 公开 API，关闭 PR #4856，`gpui-kit` 恢复 `feat/dock-bottom-spans-sides` 到 PR #4852 头 `8c959574`；门禁全绿 **平台 151 + 根包 286 = 437 passed** |
| 2026-12-18 | **同步 gpui-kit 上游 main（PR #4852 已合并）**：PR #4852 获 huacnlee/madcodelife APPROVED 且全 CI 通过，由 madcodelife 合入 `main`（squash 提交 `6ae4b255`）；本地 gpui-kit `main` fast-forward 至 `f75c04d7`（含该合并提交及后续 #4854-#4864），keyide 继续走同仓 path 依赖；keyide 全量门禁复跑全绿 **平台 151 + 根包 286 = 437 passed**；PR #4856 已关闭且维护者确认不新增 `refresh_panels`，keyide 已改用 `cx.notify()` |


## 2026-12-21 像素级 UI 返工（R0–R5，进行中）

- 旧总账 `docs/2026-12-20-idea-community-ui-parity-ledger.md` 的「完成」结论已于 R0 全部打回（无实拍/占位页/占位文字/假按钮）。
- 返工唯一入口：`docs/2026-12-21-ui-pixel-parity-rework.md`（顶部含连续执行规则与检查点）；
  测量表：`docs/2026-12-21-ui-pixel-parity-measurements.md`。
- 已完成：`d93ac6f` 12 组 IDEA Community 真实主菜单目录（512 唯一动作叶子/531 静态条目，删除 `unverified:整组待抄`
  占位行）+ 自绘像素弹出菜单（257 宽/588 高/行高 26/分隔 3/两行项/图标/快捷键/二级子菜单）+ 展开态隐藏新建会话
  修复右簇截断；`7fffd44` Home 标题栏渐变中心色按 2026.3 实机实拍改为 `#48314A`。测试基线 1014 passed / 5 ignored / 0 failed
  （+1 弹出菜单几何/交互用例）。
- 随后 `e91e302` 完成 R2-05/R2-06：清除非设置类可见占位文案与占位通知（扫描 24→9，剩 5 处在设置 UI 归 R3）、
  新建会话真实禁用态、设置入口菜单全真实路由、视图模式切换（汉堡态↔合并态）与 `view-mode` 持久化、合并态自绘 12 组菜单条；
  测试基线 1015 passed / 5 ignored / 0 failed（+1 合并视图模式用例）。下一入口：R3-01 设置窗口全面返工 → R4 → R5。

### G 系列 UI 框架补齐（2026-12-21，已完成）

按 `docs/2026-12-21-ui-framework-hardening-plan.md` 完成 G-1..G-6：组件/UI DSL/Table-List-Tree 虚拟化模型与 gallery/像素差异基建（`99faf7f`）、Settings 选项级模型与 ConfigurableProvider 生命周期/组合页（`b106269`）、Action/Menu hidden/override/动态组/工具栏溢出/快捷键冲突/搜索索引共用与负向菜单 fixture（`f3ca072`）、主题颜色合成/对比度/DarculaUIUtil/DPI/SystemAppearanceProvider/元数据校验（`9ef7fe5`）、ModalityState/TransactionGuard/模态栈/对话框/弹层/通知气泡堆叠（`0b13f8e`）、工具窗窗口状态/WindowFrameState 多显示器恢复/编辑器可见契约/NlsString/ClientProperties/无障碍树（`76be6ca`）。R3-02/03/05：补齐 Community 语言/构建/Editor 子页与范围徽标、清理 `spec.rs` 88 个残留页臂、新增 33 页真实选项规格，目录 144 节点/124 叶/20 组、通用页 116/选项 355（`e4fd18e`）。全量门禁绿：1091 passed / 5 ignored / 0 failed（根包 349、language-pack 21、平台 429+5、真实进程 3、cmake 7、product-idea 66、product-minimal 5、keyide-ui 211）；可见占位扫描 5 处全为内部日志/测试断言（可见=0）。后续仍待桌面实拍复验（R3 余项/R2-04/R4/R5）。
