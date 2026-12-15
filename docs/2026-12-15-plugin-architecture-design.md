# keyide 插件架构设计（第一层：原生贡献点）

日期：2026-12-15。状态：规格已定，待实现。本文件是设计规格，不是进度记录；进度仍记在 `PLAN.md` §5。

## 1. 为什么要做

用户指令（2026-12-15 原文）：

> 继续做 8C 吧，可以加一个插件机制，哪些是通过插件来引入的，我们后面就通过插件机制来把它加进来，然后我们现在做的其实是一个框架，设计目标是在这个框架上先完成 CLion 的功能，我们现在做的这个框架是要通用一点。

现状的三处硬耦合，全部在 keyide 应用层：

- `PanelKind` 是封闭枚举（`src/dock/panels.rs:26-38`）。新增一块面板 = 改枚举 + 改 `SPECS` + 改 `match` + 重编译。
- 默认布局是四个定长 const 数组（`src/dock/layout.rs:12-15`），写死了"哪几块面板落在哪块区域"。
- 动作负载直接携带枚举（`src/dock/mod.rs:21-23`），竖条格子、定位器、快捷键全部按枚举参数化（`src/chrome/rail.rs:74-94`、`src/dock/locator.rs:14-66`、`src/app.rs:82-97`）。

而 gpui-kit 底层**已经**支持按名注册：`register_panel(cx, panel_name: &str, builder)`（`gpui-kit/crates/base/src/dock/registry.rs:111-119`），未注册的名字由 `DockArea` 用占位面板承接并原样透传 `PanelState`（同文件 54-58 的设计说明）。也就是说：**插件面板在库层无需任何改动即可存活，阻塞全在 keyide 自己。**

目标：核心只认扩展点；CLion 的功能作为内置插件注册；OpenIDEA / Wasm 生态作为后续适配层接同一套扩展点。

第一层**不做**：动态库加载、Wasm 宿主、插件市场、热加载、能力授权系统、插件间依赖图、事件总线、命令/菜单/键位贡献点。这些各自是独立里程碑，见 §8。

## 2. 参照与取舍

| 机制 | IntelliJ Platform | OpenIDEA | keyide 第一层 |
| --- | --- | --- | --- |
| 声明方式 | `plugin.xml` 的 `<extensions>` + 扩展点接口 | `plugin.toml` 的 `[[contributes.*]]` | Rust `Plugin` trait + 贡献结构体 |
| 隔离手段 | 每插件一个 ClassLoader | Wasm 沙箱 + 能力授权 | 编译期模块边界（不造运行时隔离） |
| 面板契约 | `ToolWindowFactory` 扩展点 | `views` + `view-provider` | `ToolWindowContribution` + 工厂闭包 |
| 竖条顺序 | `ToolWindowDescriptor.order` | `location` / `secondary` | 显式 `order` 字段 |
| 图标来源 | `AllIcons.*` | 插件自带 | 从 CLion 安装包逐字节提取的 `&'static [u8]` |

证据：IntelliJ 侧见 `_ref/intellij-community` 的 `platform/platform-api/src/com/intellij/openapi/wm/ToolWindowFactory.kt:17`（扩展点接口，注释写明 registered in plugin.xml）、`platform/extensions/src/com/intellij/openapi/extensions/PluginDescriptor.java:16-21`、`platform/core-impl/src/com/intellij/ide/plugins/cl/PluginClassLoader.kt:76-86`、`platform/extensions/src/com/intellij/util/messages/Topic.java:16-43`；keyide 侧对 `order` 的既有判断见 `src/dock/panels.rs:42-45`。

**不照搬**：ClassLoader 隔离（Rust 单一编译产物 + 模块可见性已在编译期解决依赖边界）、`plugin.xml` 运行时解析、IntelliJ 的全局服务容器（与 gpui 的 `cx` / `Global` 体系冲突）、Swing 绘制器（PLAN §2.3 已判死路）。

**借鉴**：注册表 + 接口/实现分离、显式顺序、发布者不认识订阅者。

## 3. 分层

```
核心（框架）      theme 令牌 · dock 停靠 · 竖条 · 布局持久化 · 编辑区表面骨架 · 插件注册表
内置插件（CLion）  platform / vcs-github / terminal / cmake 四个来源单元
外部插件宿主       OpenIDEA 清单 + Wasm + Web 视图（后续里程碑，不在本层）
```

核心不认识 `Terminal`、`Targets`、`PullRequests` 这类具体功能；它只认识"一块工具窗口贡献"。

### 3.1 内置插件单元按出处划分

`SPECS` 每一行的注释里已经记着图标来自哪个 jar，这正好是"哪个插件引入的"的现成证据。第一层按这个出处分四个单元：

| 单元 | 贡献的面板 | 出处证据 |
| --- | --- | --- |
| `platform` | Project、Commit、Structure、Build、Problems、Notifications | `lib/intellij.platform.icons.jar`（`src/dock/panels.rs:77-171`） |
| `vcs-github` | PullRequests | `plugins/vcs-github/lib/intellij.vcs.github.jar`（`src/dock/panels.rs:99-105`） |
| `terminal` | Terminal | `plugins/terminal/lib/terminal.jar`（`src/dock/panels.rs:143-145`） |
| `cmake` | Targets | `plugins/cmake/lib/modules/intellij.cmake.core.jar`（`src/dock/panels.rs:183-188`） |
| `core`（框架自己） | Editor | 中心表面，框架自有能力 |

**编辑区不属于任何插件**：它是框架自己的中心表面，插件将来往里贡献内容提供者（§7）。但它照样进注册表、照样走 `register_panel`——注册路径只有一条，不给"核心面板"开特例分支。它不经 `Plugin` trait，由 `app::init` 直接往注册表写一条（`plugin: "core"`）。十个磁盘名字因此是九条插件贡献加一条核心贡献。

### 3.2 为什么必须显式 `order`

现有决定是"声明顺序就是格子序"（`src/dock/panels.rs:42-45`）。按出处分组之后这个前提失效：`platform` 贡献 Project / Commit / Structure，`vcs-github` 贡献 PullRequests，而 CLion 实测左竖条是 Project、Commit、PullRequests、Structure——PullRequests 插在中间（`src/dock/panels.rs:354-377` 的测试锁着这条序列）。跨单元的注册顺序不可控，所以顺序必须显式。

`order` 不是新概念：平台侧 `ToolWindowDescriptor` 本来就有 `order`，keyide 早先只是因为单表所以省略。第一层把它补回来，取值是 CLion 实测竖条格序，测试继续对拍同一条序列。

## 4. 扩展点定义

### 4.1 面板身份

```rust
/// 面板身份：磁盘契约名。开放集合，不再是封闭枚举。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelName(pub &'static str);
```

必须 `&'static str`：gpui-base 的 `Panel::panel_name(&self) -> &'static str`（`gpui-kit/crates/base/src/dock/panel.rs:23`）与 `PanelView::panel_name(&self, cx: &App) -> &'static str`（同文件 99）是硬约束，而 gpui-base 未经用户明确要求不得修改。编译期插件用字面量天然满足；将来运行时来源（OpenIDEA 清单）的名字必须在装载时 intern 一次（`Box::leak`），这一点记在 §8。

### 4.2 工具窗口贡献

```rust
pub struct ToolWindowContribution {
    pub name: PanelName,
    pub title: &'static str,
    pub hint: &'static str,
    pub anchor: DockPlacement,
    pub icon: Option<&'static [u8]>,
    pub closable: bool,
    pub split: bool,
    pub order: u32,
    pub plugin: &'static str,
    pub factory: PanelFactory,
}

pub type PanelFactory = Arc<dyn Fn(&mut App) -> Arc<dyn BasePanelView>>;
```

字段语义与今天的 `Spec` 一一对应，只多 `order` 与 `plugin`。`plugin` 只用于冲突诊断与"谁贡献的"可追溯，不参与布局。

工厂不需要 `Send + Sync`：`register_panel` 存的是 `Arc<dyn Fn(PanelBuildContext, &mut Window, &mut App) -> Arc<dyn PanelView>>`（`gpui-kit/crates/base/src/dock/registry.rs:59-64`），没有 `Send`/`Sync` 约束。

### 4.3 插件 trait

```rust
pub trait Plugin {
    fn id(&self) -> &'static str;
    fn contribute(&self, host: &mut Host);
}
```

第一层只有一种扩展点，所以 `Host` 只有一个方法 `tool_window(ToolWindowContribution)`。将来加命令、键位、编辑器内容提供者时，在 `Host` 上加方法，不改已有签名。

### 4.4 注册表

注册表是 gpui `Global`（CONVENTIONS §6：全局可变态优先用 `Global`，不用 `thread_local!`/`lazy_static`）：

```rust
pub struct Registry { tool_windows: Vec<ToolWindowContribution> }
```

三条不变量：

1. **名字唯一**。重复名字拒绝注册并进失败清单，启动时打印（CONVENTIONS §4：降级要可见）。
2. **顺序 = (anchor, order)**。竖条格序、默认布局遍历都按它排，不再依赖任何一处声明顺序。同一 `anchor` 内 `order` 必须唯一，重复按注册错误处理（同上，进失败清单），否则两块面板的相对位置不确定。
3. **名字是磁盘契约**。改名等同破坏已有用户布局（CONVENTIONS §5）；十个既有名字一个都不许动。

## 5. 注册时序

```
main.rs
  └─ app::init(cx)
       ├─ gpui_kit::init / Theme::change / theme::install      （不变）
       ├─ plugin::install(BUILTIN_PLUGINS, cx) → Vec<String>   （新增，失败清单打印）
       ├─ plugin::contribute(核心的 editor 贡献)                 （新增，不经 Plugin trait）
       └─ dock::panels::register(cx)                            （改为：遍历注册表调 register_panel）
```

`register_panel` 必须在开窗口之前跑完：布局存档按 `panel_name` 找回面板类型，`PanelRegistry::build_panel` 找不到就返回 `None`（`registry.rs:88-99`），由 `DockArea` 换占位面板。

## 6. 现有模块的改动面

| 文件 | 改什么 | 不变量 |
| --- | --- | --- |
| `src/plugin/mod.rs`（新增） | `PanelName`、`Plugin`、`Host`、`Registry`、`install` | 只依赖 gpui-kit 与 `dock` 的类型，不认识任何具体面板 |
| `src/plugins/`（新增） | 四个内置单元 + `BUILTIN_PLUGINS` 常量表 | 贡献数据逐字照搬今天的 `SPECS`，只补 `order` 与 `plugin` |
| `src/dock/panels.rs` | 删 `PanelKind` 枚举与 `SPECS`；保留 `PlaceholderPanel`；`register`/`handle` 改读注册表 | 十个 `panel_name`、图标字节、`split`/`closable` 取值全部不变 |
| `src/dock/mod.rs` | `FocusToolWindow(PanelName)` | `click_semantics` 逻辑不动 |
| `src/dock/layout.rs` | 四个 const 数组改存 `PanelName`；`group` 按注册表取工厂；找不到的名字跳过并回报 | 默认打开集合与占比不变 |
| `src/dock/locator.rs` | 五个函数去枚举化，参数改 `PanelName` | 仍按实时布局反查，不建映射副本 |
| `src/chrome/rail.rs` | `Slot::Panel(PanelName)`，`slots()` 读注册表并按 `order` 排 | 实测格序与分隔线位置不变 |
| `src/app.rs` | 快捷键绑定改传 `PanelName` | 三条键位不变 |
| `src/workspace.rs` | `on_focus_tool_window` 读 `action.0` 的类型跟着变 | 处理逻辑不动 |

`src/dock/tree.rs` 改存 `PanelFacts`（`BasePanel::panel_name` 与 `Panel::title` 都没有 `cx`，面板拿不到注册表）；`src/dock/skin.rs` 只改测试夹具（`PanelKind` → `PanelName`，`handle` 现在返回 `Option`）；`src/main.rs` 加两个模块声明并更新顶部注释。`src/dock/persistence.rs`、`src/theme/` **不改**。

核心那条 `editor` 贡献由 `app::init` 直接写注册表（不经 `Plugin` trait）。切片 10 里它的工厂仍返回 `PlaceholderPanel`；8c 落地后换成 `dock::editor` 的真实面板，注册路径与磁盘名字都不变。

改动量估计：9 个文件（含 2 个新增目录），200–400 行含测试。风险集中在 `panels.rs` 那一组精确断言测试要跟着迁移，以及 `FocusToolWindow` 的负载类型变更。

## 7. 8c（编辑区表面）怎么落在这个接口上

8c 属核心，不属任何插件：`src/dock/editor.rs` 实现 gpui-base 的 `Panel` + gpui-component 的 `Panel`，替换 `panels::handle` 里 `editor` 这一支的占位，契约与 8b 的 `ProjectTreePanel` 同形。

范围（PLAN §2.5 第 8 档的 8c 定义）：行号槽、编辑器标签条、代码文本区、光标行高亮、空文档态。

已有的取证结论直接沿用：

- 编辑区底色**不需要单独令牌**，与工具窗口体同为 `ToolWindow.background`（PLAN §2.5 第 13 档）。
- `#1F2024` 是**光标行高亮**而不是编辑区底色：无损图里它横向 x498..1342 连续、纵向只有 y392..413 共 22 行，正是一行文本的行高（PLAN §2.5 第 13 档）。
- 面包屑在 CLion 里位于**状态栏左侧**（`keyide > src > main.rs`），不是编辑器层；gpui-kit 有现成 `Breadcrumb` 组件，先做空态，不做假路径（PLAN §2.5 第 2 档）。

其余几何（行号槽宽度、槽与文本的间隙、标签条高度）**在实现前必须按 PLAN §2.5 的取数流程实测**，本规格不写未取证的数值。

插件将来往编辑区里贡献的是内容提供者（文档、语义 token、诊断、补全），不是编辑区骨架本身。所以第一层的扩展点清单里**没有**编辑器扩展点——8c 先把骨架和令牌做出来，编辑器扩展点在有第二个消费者时再定义（CONVENTIONS §10：为"将来可能需要"加抽象是禁止项）。

## 8. OpenIDEA 兼容路线（后续里程碑，不在本层）

已核对的上游事实（`programs/openidea-sdk`、`programs/openidea-cmake-tools` 当前代码）：

- 声明全在 `plugin.toml`：`id/version/engines/wasm/activation`、`[capabilities] required`、`[[contributes.views]]`、`[[contributes.commands]]`、`[[contributes.menus]]`、`[contributes.settings]`。代码侧只实现导出（`Plugin` 的 `activate/run_command/handle_events`、`Views` 的 `render/handle`）。
- 插件是 `wasm32-wasip2` component，沙箱内无 fs/网络/进程，能力由宿主逐项授权；`process:<program>` 会 pin 可执行文件并复检内容 hash。
- Web 面板不是插件自己嵌 WebView：宿主渲染声明式控件，`html` body 跑在 opaque origin 的沙箱 frame 里，只能 `postMessage` 与插件对话。

映射到 keyide 的接法：

| OpenIDEA | keyide |
| --- | --- |
| `[[contributes.views]]` | `ToolWindowContribution`，名字 `openidea.<plugin-id>.<view-id>`，intern 成 `&'static str` |
| `location` | `anchor` |
| `web = "web/index.html"` | 工厂返回 Web 视图面板（gpui-kit `crates/webview`），仍是 `Arc<dyn BasePanelView>` |
| `[[contributes.commands]]` / `menus` | 未来的命令/菜单扩展点（第一层没有） |
| Wasm 实例 | 独立的宿主进程或宿主模块，按 WIT 导入接口实现 |

第一层为它留的只有两件事：贡献结构能装下运行时来源的数据（`'static` 化），注册表是 `Global` 而不是编译期常量表。**不实现**清单解析、Wasm 装载、能力授权、Web 沙箱——那是独立切片，排在 8c 之后。

## 9. 约束与风险

- **gpui-base 不可改**（gpui-kit AGENTS：未经用户明确要求不得改 Base 层）。所有形状约束按现状适配，不去改库的 trait。
- **名字必须 `'static`**：运行时来源的名字要 intern，一次装载只做一次，泄漏量与插件数同阶。
- **磁盘契约**：十个既有 `panel_name` 一个都不许改；未知名字由 gpui-kit 占位面板承接，keyide 不做兼容分支（CONVENTIONS §5）。
- **不许投机抽象**（CONVENTIONS §10）：本层的扩展点只有"工具窗口"一种，且当片就有十个真实消费者；命令、键位、编辑器扩展点一律等第二个消费者出现再定义。
- **像素零漂移**：第一层是纯结构重构，运行时必须与 8b 的参照图逐像素对拍，差异只允许是已登记的两处亚像素（箭头抗锯齿平台、标签墨迹 1 像素）。
- **磁盘与工具链**：工具链钉死 `1.100.0`；单个 Rust 工程 `target/` 涨得极快（PLAN §4），不新增并行工程。

## 10. 测试策略

纯逻辑单测（CONVENTIONS §8）：

- 注册表按 `(anchor, order)` 给出竖条格序，对拍 CLion 实测序列（左：Project、Commit、PullRequests、Structure；下：Build、Terminal、Problems；右：Notifications、Targets）。
- 重复名字被拒绝并进失败清单；同一 `anchor` 内 `order` 重复同样被拒绝。
- 十条贡献（九条插件 + 一条核心）的名字与今天的磁盘契约逐字相同（防止重构顺手改名）。
- 只有 `Structure` 带 `split`；编辑区不上竖条且不可关闭；其余面板都有图标。
- 竖条图标仍是逐字节提取的 SVG，颜色规格不变（现有断言迁移到注册表）。
- 默认布局打开的面板集合与占比不变。
- 持久化往返等价（存 → 读 → 等价），版本不匹配的降级路径不变。
- **缝是真的**：一个测试用的假插件贡献一块面板，核心不改一行即可出现在竖条里，并能被 `locator::reveal` 打开。默认布局是框架自己的定表（平台的 `defaultToolWindowlayoutProvider`），插件面板不会被自动打开。

渲染结果不做单测，靠运行时无损截图对拍（CONVENTIONS §8）。

## 11. 分片与提交

| 切片 | 内容 | 验收 |
| --- | --- | --- |
| 10 | 插件注册缝：`plugin` 核心 + 注册表 + `PanelName` + 四个内置单元 + §6 那七个文件去枚举化 | 87 项测试迁移后全绿；运行时与 8b 参照图逐像素一致 |
| 8c | 编辑区表面：行号槽、标签条、代码文本区、光标行、空文档态 + `editor` 令牌组 | 新增令牌有出处；运行时对拍 CLion |

实现计划只覆盖切片 10。8c 的几何尚未取证（§7），等切片 10 落地后再按 PLAN §2.5 取数，单独出一份计划。

每个切片各自 TDD 红绿、跑 `fmt` / `clippy -D warnings` / `test`，单独提交，不推送。

文档同步：切片 10 落地时更新 `CONVENTIONS.md` §2 的模块树与 §5 的 `panel_name` 条目；`PLAN.md` 的"M5 不做插件贡献点"与"之后：插件宿主"两条要改成"第一层已完成、宿主待做"。
