# keyide 代码规范

本文件是 keyide 的编写契约。新增模块前先读它；每次改动前，先按设计补一节规范，再写代码。
判断标准只有一条：**任何一个文件，能不能在不读相邻文件的前提下被理解、被替换、被测试。**

## 1. 工具链与依赖

- 工具链由 `rust-toolchain.toml` 钉死为 `1.100.0`，与上游 Zed / gpui 一致。不得改回 `stable`：
  `gpui-macros` 用到 `str::trim_prefix`，该特性在 1.100.0 才可用，1.99.1 会在依赖编译早期失败。
- UI 能力一律来自 `gpui-kit`，不自己造控件、不 fork GPUI。
- 新依赖需先证明现有依赖做不到；能用标准库完成的（含 JSON 读写、路径解析）不引新 crate。
- 不得硬编码 `C:\Users\ASUS\...` 一类的绝对路径；宿主路径来自环境变量并带显式降级。

## 2. 分层与依赖方向

依赖是单向的，任何环形引用直接判定为设计错误：

```
main.rs          仅 bootstrap：构造 application、挂 assets::AppAssets、调 app::init、开窗口。不写业务。
  ├─ assets.rs   图标资源表：本程序用到的 Lucide 名字 + 与组件自带包的合并。只读，不依赖任何模块。
  └─ app.rs      全局装配：主题、keymap、action 注册、生命周期钩子。
      ├─ theme.rs       设计令牌表：尺寸与颜色的唯一数值来源。只读，不依赖任何模块，任何层都可以引用它。
      └─ workspace.rs   根 view：把下面几块拼成一个窗口，订阅 dock 事件，处理本层的 Action。
          ├─ chrome/    窗口装饰：标题栏、状态栏、边缘竖条。读停靠区实时状态画样式，开合走 dock 的动作，不自己拼布局。
          │   └─ rail.rs    工具窗口竖条：只画按钮、只发 FocusToolWindow，判定与改布局都不在这里。
          └─ dock/      停靠布局：
              ├─ mod.rs          子模块聚合 + 本层对外的 Action 定义（FocusToolWindow）与点击语义判定。
              ├─ layout.rs       纯构建默认布局树，无 IO、无文件路径知识。
              ├─ panels.rs       面板实现与注册，唯一的 panel_name 契约来源。
              ├─ locator.rs      按实时布局反查 panel_name → PanelId，以及把某块面板重新显示出来。
              └─ persistence.rs  唯一的 IO 边界，除它之外任何文件不得出现 std::fs。
```

约束：

- `dock/` 不得依赖 `workspace.rs` 或 `chrome/`；它只认 gpui-kit 的类型和自己的面板。
- `persistence.rs` 不依赖任何 view 类型，输入输出只有 `DockAreaState` 与路径。
- Action 定义在**触发它的领域层**，不放进 `app.rs`：`app.rs` 只做绑定，`workspace.rs` 与 `chrome/` 只消费。
  同一个 Action 允许多个入口（快捷键与竖条按钮），但处理逻辑只写一处。
- 每个模块一个变更理由。一个文件被两类不相关的原因修改，就该拆。
- 单文件目标 250 行以内；超过 400 行必须先拆再提交。示例代码、测试数据不计入。

## 3. 命名

- 类型 `PascalCase`，函数与变量 `snake_case`，常量 `SCREAMING_SNAKE_CASE`。
- 不用缩写；`placement`、`pane`、`dock` 这类领域既有词保留 gpui-kit 的原名，不自创同义词。
- 动作类型与 gpui 惯例一致：无字段动作用 `actions!`，带字段用 `#[derive(Action)]` 单字段元组结构体。
- 模块名描述职责而非实现手段：`persistence` 而不是 `json_io`。

## 4. 错误处理

- 跨过函数边界的失败用 `Result` 表达，错误类型手写 `enum` + `Display`，不引 `anyhow`/`thiserror`。
- 只在系统边界（文件系统、环境变量、反序列化）判断错误；内部代码信任调用方，不重复校验。
- UI 回调与渲染路径里禁止 `unwrap`/`expect`。允许 `expect` 的位置必须满足两点：真的不可能失败，且写明为什么。
- 降级要可见：持久化读失败退回默认布局、写失败只记日志不打断用户，两种情况都不许静默 panic，也不许把错误吞成 `let _ =`。

## 5. 持久化契约

- 写入必须是原子替换：先写同目录 `.tmp`，再 `rename` 覆盖目标。
- 布局带版本号。版本不匹配时提示重置，用户拒绝则沿用旧数据，不得直接丢弃。
- `panel_name` 是磁盘上的契约，不是类型名：一经确定不得改名，改名等同于破坏已有用户布局。集中定义在 `panels.rs`。
- 未知面板类型由 gpui-kit 的占位面板承接，不在本项目里做兼容分支。

## 6. GPUI 使用约定

- `&mut Window` 与 `&mut Context<T>` 永远放在参数列表末尾，顺序与 gpui-kit 保持一致。
- `cx.spawn` / `cx.spawn_in` 返回的 `Task` 一旦 drop 就取消：长生命周期任务必须存进实体字段，字段名以 `_` 前缀表明"只为保活而存在"。
- 订阅显式 `.detach()`，短生命周期订阅存入字段，两者不混用。
- 先改状态，再 `cx.notify()`；渲染函数内不得改状态、不得发 IO。
- 后台数据入前台只走两条已验证路径：批次流式（generation 序号 + 取消位）或不可变快照 `Arc<T>`。不自创第三种。
- 全局可变态优先用 gpui 的 `Global` 机制，不用 `thread_local!` 或 `lazy_static` 绕开生命周期。
- **根视图自带焦点锚点**：`workspace.rs` 持一个 `FocusHandle`，render 的根 div 上 `track_focus`，建窗时窗口没有焦点就
  `window.focus(&handle, cx)` 补一次。gpui 在无焦点时只从 dispatch tree 的**根节点**往上冒泡，后代节点上的
  `on_action` 一律收不到，动作会被静默丢弃——不写这一条，快捷键和竖条按钮看着接好了，实际点不动。
- 主题的明暗在 `app::init` 里显式钉死，不依赖 `gpui_kit::init` 的默认值（它固定落在 Light）。

## 7. 注释与文档

- 默认不写注释。名字能说清的，注释是噪音。
- 该写的只有三类：隐藏约束、不成立的直觉（"这里看着能优化但不能，因为 X"）、跨层不变量。
- `///` 用于对外函数与类型，写契约（前置条件、返回含义、稳定性承诺），不复述实现。
- 禁止保留注释掉的代码、禁止写"用于 X 流程""见 issue #123"这类会过期的出处说明——那些内容属于提交信息。

## 8. 测试

- 纯逻辑必须有单测：布局构建的结构、持久化往返（存→读→等价）、版本不匹配的降级路径、路径解析的环境变量缺失分支。
- 渲染结果不做单元测试；靠手工验证清单，逐条写在提交信息或里程碑记录里。
- 测试命名说明行为而非方法名：`a_denied_layout_falls_back_to_default`，不用 `test_save`。
- 不为凑覆盖率写断言空的测试。

## 9. 提交前门槛

顺序固定，任一失败不得提交：

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo check
```

- 提交信息 `<type>(<scope>): <summary>`，scope 用模块名，例如 `feat(dock): 接入停靠区与布局持久化`。
- 一个提交只做一件事；功能改动不与格式化、重构混在一起。

## 10. 明令禁止

- `dbg!`、`todo!`、`unimplemented!`。
- 为"将来可能需要"添加抽象、配置项、feature flag。三处重复才考虑提取。
- 顺手重构与当前任务无关的代码。看到脏代码，记进里程碑，另开提交。
- 把示例代码整段复制进来。参照结构，按本规范重写。
- 一次提交里既改行为又改工具链设置。

## 11. 视觉取数契约

界面上的每个数值都要能回答"从哪抄的"。取数顺序与已抽到的真值记在 PLAN.md §2.5，这里只定写法：

- 尺寸、颜色、字号一律经 `theme.rs`，**不在控件处写字面量**。`px(37.)` 出现在 `rail.rs` 里算违规，出现在 `theme.rs` 里才是定义。
- `theme.rs` 每个常量必须带一行来源注释：主题文件名 + 键名，例如 `// ManyIslandsDark: StripeToolbar.Button.size`。
  没有出处的数值属于自创设计，不许进表；确实取不到就先按 §2.5 第 4 档实测，实测没做就把缺口写进 PLAN，不用"看着差不多"顶替。
- 参照对象的可变状态不是规格：CLion 的工具窗口宽度是用户拖出来的（`UISettings.toolWindowLeftSideCustomWidth`），
  抄结构与默认值，不抄他机器上的拖动结果。
- 图标只用 gpui-kit 自带的 Lucide 目录，按语义挑等价物并注明对应的是哪个 JetBrains 图标名；不提取、不打包、不改名使用 JetBrains 的 SVG。
- **挑到名字不等于有图标**。`assets::IconName` 是全量 1830 个名字，二进制只嵌 `default-icons.txt` 列出的那 107 条；
  没嵌到的路径 `svg().path()` 画不出东西也**不报错**，画面表现就是一个空位。新用的名字一律加进 `assets.rs` 的
  `icon_assets!` 清单，并由 `every_rail_icon_ships_in_the_binary` 兜底——不许靠目视发现缺图。

## 决策记录

| 日期 | 决定 | 理由 |
| --- | --- | --- |
| 2026-12-14 | 工具链钉 `1.100.0`，不升级默认 stable | 本机已装且组件齐全；抬 stable 只增加下载与缓存成本，无收益 |
| 2026-12-14 | `IO 集中在 persistence.rs` | 布局读写是唯一的外部副作用，隔离后其余模块可纯逻辑测试 |
| 2026-12-14 | 面板用单一泛化类型 + 名称注册，不为一块面板写一个 struct | 六个占位面板若各写一套 trait 实现，M3 接真实内容时要重写六遍 |
| 2026-12-14 | Action 定义在领域层（`dock/mod.rs`），`app.rs` 只做绑定 | 键位是装配，开合是语义；都堆进 `app.rs` 会让它随功能线性膨胀 |
| 2026-12-14 | ~~工具窗口动作负载用停靠方位，不用面板名~~ **已被下面两条推翻** | 原理由是"按名选面板要把 `panel_name` 反查成 `PanelId`，做出来是半套"；实测 `DockArea::select_panel` 与 `PaneTree::panels()` 都是公开 API，反查不需要自建注册表 |
| 2026-12-14 | 工具窗口动作用 `FocusToolWindow(PanelKind)`，`ToggleToolWindow(DockPlacement)` 删除 | CLion 的竖条按钮是**按面板**的：同一区域里"项目"和"结构"要各自激活，负载放方位表达不了这件事 |
| 2026-12-14 | 面板身份不建注册表，`dock/locator.rs` 按实时布局反查 | 另存一份 name → id 只会在面板被关掉、标签被点走后留下脏映射；布局本身就是唯一真相 |
| 2026-12-14 | 竖条自写 `chrome/rail.rs`，不用 gpui-kit 的 `Sidebar` | `Sidebar` 的 `COLLAPSED_WIDTH` 是 48，CLion 是 37；而且它是"整条侧栏收成图标宽"的应用导航，不是永远在的工具窗口条（PLAN §2.2） |
| 2026-12-14 | 关掉 `DockSkin` 的 toggle 按钮（标签条上那个收起箭头） | CLion 没有这个入口，开合全走竖条；留着就是自加控件，已记进 PLAN §2.1 偏差表 |
| 2026-12-14 | `theme.rs` 只放**当前画面上用到**的令牌，抽到但还没用的值留在 PLAN §2.5 的真值表 | 空放的常量会被 `dead_code` 拦下，正好当提醒；也免得把没验证过的视觉假设写进代码 |
| 2026-12-14 | 取数顺序钉死：CLion 自带 jar → 克隆的 IntelliJ platform 源码 → 运行时 UIA 实测 | 前两步静态、可复现、不打扰用户；实测要激活 CLion 窗口抢焦点，只在前面都取不到时才做（PLAN §2.5） |
| 2026-12-14 | 快捷键对齐 JetBrains 的 Windows 默认 keymap，不抄 OpenIDEA 的键位表 | OpenIDEA 的 keymap 是 React 侧自定义的；用户手上的肌肉记忆来自 CLion |
| 2026-12-14 | 面包屑移出壳语义，工程标签色并入工程模型 | 已核实 breadcrumb 在 OpenIDEA 里只是编辑器层 `navigate.navigationBar`（`when: "projectOpen"`）；颜色槽的着色对象是工程实体 |
| 2026-12-14 | `app::init` 在 `gpui_kit::init` 之后显式 `Theme::change(Dark)` | 组件库的 `init` 硬写 Light（`crates/component/src/theme/mod.rs:36-42`）；不翻这一层整窗白底，`theme::rail` 的深色令牌成了画面里唯一的深色块 |
| 2026-12-14 | 新建 `assets.rs`：`icon_assets!` 内嵌自用图标，`AppAssets` 合并后回退组件包 | 默认 `Assets` 只嵌 `default-icons.txt` 的 107 条，缺图**不报错只留空位**；`with_assets` 是唯一的注入口，README 也确认全量 `AllAssets` 要多付 1 MiB |
| 2026-12-14 | 根视图带 `FocusHandle` 并在建窗时补一次 `window.focus` | 无焦点时 `dispatch_action` 只走 dispatch tree 的根，后代 div 的 `on_action` 收不到；`App::on_action` 的回调拿不到 `&mut Window`，而 `toggle_dock`/`reveal` 必须要 window |
| 2026-12-14 | 第 4 档实测先用截图量像素，UIA 语义档挂起 | 量尺寸不需要语义边界，且不抢用户焦点；代价是"这块像素属于哪个控件"只能看图认，已作为缺口 5 登记进 PLAN §2.5 |
