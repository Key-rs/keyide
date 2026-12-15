# 切片 11（M5）入口层设计规格：动作内核 / 汉堡菜单 / 命令面板 / 键位表

日期 2026-12-16 · 状态：待用户审 · 关联：`PLAN.md` §2.2.1（分层落点裁定）、§2.5（取数四档）、§2.1（标题栏左，本档有更正）、M5 里程碑

考古报告三份，本档所有 path:line 均引自它们，未再复查上游：
`.scratch/m5-research/platform-action-model.md`（1336 行）、`platform-registration-keymap.md`（552 行）、`platform-menu-and-search-everywhere.md`（408 行）。

## 1. 目标与验收

给 keyide 装一个**动作系统内核**（id 主键 + 呈现纯函数 + 集中键位表），并在它上面挂两个入口：**汉堡菜单**与**命令面板**。参照物是 CLion 263 New UI。

验收四门：

1. `rustup run 1.100.0 cargo fmt --all -- --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test` 全绿（现有 107 项 + 本切片新增）
4. 运行时无损对拍：汉堡展开态与命令面板各补一张 CLion 参考图后逐区命中（见 §8 缺口 2）。**门 4 只压 11·4 / 11·5**：11·1..11·3 是内核与表，靠单元测试验收，不等截图。

**"全列 + 未实现置灰"是本切片的核心形态**：CLion 出厂主菜单顶层组 12 个、`$default.xml` 421 个动作、CLion 主描述符 1217 个 `<action>`（全安装 4681 个），而 keyide 今天只有 **1 个**自定义动作（`src/dock/mod.rs:24` `FocusToolWindow`）。差出来的那些项**照样画出来、恒灰**，不 fake、不隐藏——这正是平台自己的语义（空组 disable 而非消失，`Presentation.java:90,755-779`）。

## 2. 证据与更正

| # | 更正 | 依据 |
|---|---|---|
| 1 | **不用 kit 的 `AppMenuBar`**。它是横向菜单条 + 静态快照：`GlobalState::set_app_menus(Vec<OwnedMenu>)`（`gpui-kit/crates/base/src/global_state.rs:139`），`AppMenuBar::reload` 在变更时 clone 整棵树，**点开不重算**；`TitleBar` 也没有菜单插槽（story 自己持 `Entity<AppMenuBar>`，`crates/story/src/app_menus.rs:9`、`crates/story/src/lib.rs:90`）。选汉堡载体后外壳改用 kit `PopupMenu` 现算，**反而免费拿到平台的"点开才 fillMenu"语义**（`ActionMenu.kt:384-410`）。 | 实测读库 |
| 2 | **`OwnedMenu` 里没有快捷键文本字段**：`OwnedMenuItem::Action` 只有 `name/action/os_action/checked/disabled`（gpui 0.3.0 `src/platform/app_menu.rs:261-277`）。但 `PopupMenu` 会沿触发路径的 key context 从 gpui keymap **自行反查并渲染**快捷键串（`crates/component/src/menu/popup_menu.rs:353,490`，测试 `an_element_item_shows_its_action_shortcut`）⇒ 用户裁定"文本全显示"不需要自绘。 | 实测读库 |
| 3 | **Search Everywhere 没有 `#` / `:` / `` ` `` 前缀切 tab**，唯一真实前缀是 `/`（命令，`SearchTopHitProvider.kt:18`）；切 tab 靠 Tab/Ctrl+Tab/点击。之前按坊间印象写的"符号 `#`、文件 `:`"作废，不做。 | 考古报告 §234 |
| 4 | **Actions 行的快捷键是"行内尾部小号粗体"，不是右对齐列**（`GotoActionModel.java:796-799`）；菜单侧才是每行贴右（`BegMenuItemUI.java:393`，且平台不做"最长快捷键列"对齐）。两处形态不同，别抄串。 | 考古报告 §5、§12 |
| 5 | **`PLAN.md` §2.1「标题栏左」漏记汉堡**。今日 5× 裁图实测：CLion 图标 x≈12..40，**汉堡 x≈48..66、y≈9..27、图标 18×18、四横线**（不是三横线），其后才是工程图标与 `keyide ▾`。`title_bar_height` 已实测 43（`src/theme/resolve.rs:954`），就是那条带 ⇒ **不新增行**，在现有标题栏里插一格。 | 本档实测 |
| 6 | **现有 `shift-escape → ToggleZoom` 与平台撞键**：`$default.xml` 里 `HideActiveWindow` = shift ESCAPE。11·2 建键位表时逐条核，冲突就改绑或登记偏差，不许留悬空。 | 考古报告 §305 摘录 |

## 3. 分层落点（三条已裁事项）

- **代码落点**：内核写 gpui 原生动作层，**引用路径一律走 `gpui_kit::` 透传**（`kit/src/lib.rs:104` `pub use ::gpui::*`），不新增 gpui 直接依赖；外壳优先复用 kit 部件；任何下沉到 gpui 原生自绘的块进 §8 台账。见 `PLAN.md` §2.2.1。
- **刷新档位**：呈现是状态的**纯函数**，状态变更即重算。**不译**平台的 `UpdateSession` / fast track 预算（1000ms、50ms）/ `cancelAllUpdates`——gpui 单线程无 EDT 阻塞问题。约束反比平台更严：`present()` 必须 O(1)，慢数据一律"预先算好再登记"。
- **键位形态**：集中一份 `src/action/keymap.rs`，派发仍走 `cx.bind_keys`（沿用 `src/app.rs:87` 那条缝），显示按 id 反查。可编辑键位方案（平台是 `<config>/keymaps/<名>.xml` 差量、空 `<action id="X"/>` 表示清除继承键）**不在第一期**。

## 4. 对象模型

```rust
// src/action/mod.rs
pub struct ActionId(pub &'static str);   // 裸字符串主键，抄 $default.xml 的 id；不用枚举（切片 10 已把面板身份去枚举化）

pub enum Member { Action(ActionId), Group(Group), Separator }

pub struct Group {
    pub id: &'static str,
    pub title: &'static str,
    pub popup: bool,                     // true 懒展开（点开才填子项）/ false 内联摊平
    pub children: Vec<Member>,
}

pub enum Entry {                         // "id 已知、实例还没有"——平台用 ActionStub 表达同一件事
    Live { text: &'static str, icon: Option<IconKey>, make: fn() -> Box<dyn Action> },
    Stub { text: &'static str },         // CLion 有、keyide 未实现：画出来，恒 disabled
}

pub struct Presentation { pub text: SharedString, pub enabled: bool, pub visible: bool }
pub enum Place { MainMenu, ActionSearch, EditorPopup, ToolwindowPopup }

pub fn present(id: ActionId, place: Place, cx: &App) -> Presentation;   // 纯函数，O(1)
```

要点：

- `Place` 第一期只开四个。`ActionPlaces.java:252-262` 用反射收集 public static String 字段来枚举 place，说明它是**开放字符串集合**、不受枚举约束；弹出型还会加 `popup@` 前缀（`:283-318`）。等真需要别的 place 再加变体。
- 组树两个来源：**核心静态表**（抄 CLion 顶层 12 组与子项顺序）+ **视图组现算**——照平台规则 `"Activate" + toolWindowId去空格 + "ToolWindow"`（`ActivateToolWindowAction.kt:80`），动作对象不在 XML 注册、由工具窗口出现时动态注册（同文件 52-64），排序 mnemonic 优先、其余按 id 大小写不敏感字母序（`ToolWindowsGroup.java:47-88`）。这正好对上切片 10 的注册表（`src/plugin/mod.rs:92 Registry`、`:103 tool_windows()`、`:119 rail(anchor)`）：**视图菜单项由 `plugin::Registry` 生成，不写死**。
- **不译** XML registrar 与 FIRST/LAST/BEFORE/AFTER 四锚点 pending 机制（`DefaultActionGroup.java:235-314`、`ActionPluginRegistrar.kt:824-829`）：第一期没有第三方 `add-to-group`。留的缝是注册入口写成"核心表 + 插件贡献"两个来源，与 `plugin::install` / `plugin::contribute`（`src/plugin/mod.rs:171,181`）同形。

### 4.1 顶层 12 组（11·2 的抄表清单，顺序已按锚点规则算出）

平台 `MainMenu` 直接子项 7 个（`platform/platform-impl/resources/idea/PlatformActions.xml:369,439,503,579,614,616,725`）+ 5 处 `add-to-group group-id="MainMenu"`（`idea/LangActions.xml:334,394`、`idea/ExecutionActions.xml:106,114`、`platform-vcs-plugin.jar!META-INF/plugin.xml:538`；全量扫 703 个 jar 确认只有这 5 处）。按 BEFORE/AFTER 锚点展开后：

| 序 | 组 id | 来源 | `popup` | 中文标题 |
|---|---|---|---|---|
| 1 | `FileMenu` | 平台直接子项 | true | 待核（缺口 3） |
| 2 | `EditMenu` | 同上 | true | 待核 |
| 3 | `ViewMenu` | 同上 | true | 待核 |
| 4 | `GoToMenu` | 同上 | true | 待核 |
| 5 | `CodeMenu` | after GoToMenu | 是 | 待核 |
| 6 | `RefactoringMenu` | after CodeMenu | 是 | 待核 |
| 7 | `BuildMenu` | before RunMenu | 是 | 待核 |
| 8 | `RunMenu` | after RefactoringMenu | 是 | 待核 |
| 9 | `ToolsMenu` | 平台直接子项（`<reference>`） | 未证 | 待核 |
| 10 | `Vcs.Import` | after ToolsMenu | 未证 | 待核 |
| 11 | `WindowMenu` | 平台直接子项 | true | 待核 |
| 12 | `HelpMenu` | 平台直接子项 | true | 待核 |

推导：`File Edit View GoTo Tools Window Help` → +Code(after GoTo) → +Refactor(after Code) → +Run(after Refactor) → +Build(before Run) → +VCS(after Tools) = 上表。**标题一律标"待核"**：§2.1 规定命名跟着 CLion 中文界面走、不许自创词，得从本机 jar 的中文 bundle 取，见 §8 缺口 3。

## 5. 数据流

1. `app::init` → `action::install(cx)`：建注册表（`Global`），把 `keymap.rs` 的表交给 `cx.bind_keys`。
2. 点汉堡 → 从注册表**现算**一棵 `PopupMenu`（此刻才 `present`，等价 `fillMenu`）。子组按 `Group::popup` 决定懒展开还是摊平；空组置灰不消失；分隔线去首/尾/连续（`ActionUpdater.kt:853-863`、`Utils.kt:803-836`）。
3. 选中条目 → `window.dispatch_action`，目标 = 打开菜单前存下的焦点位。kit 已有这套机制：`app_menu_bar.rs:105,108` 保存/还原 `action_context`、`popup_menu.rs:347-352` 的 `action_context` / `previous_focus_handle` / `trigger_focus_handle`。动作沿焦点链冒泡回 `Workspace`（`src/workspace.rs:29` 的根焦点位、`:254` 的 `track_focus`）与面板。
4. 状态变更（面板开合、焦点切换、工程加载）→ 只需重算命令面板条目源与竖条按钮态；菜单每次点开都是新的，不用管。

## 6. 键位表初版（11·2 的抄表范围）

只收**已实现**动作；串一律取 `$default.xml` 原值，出处标行号。

| 动作 id | 键 | 状态 | 出处 |
|---|---|---|---|
| `ActivateProjectToolWindow` | alt 1 | 已绑（`app.rs:94`） | `$default.xml` |
| `ActivateStructureToolWindow` | alt 7 | 已绑（`app.rs:95`） | `$default.xml` |
| `ActivateTerminalToolWindow` | alt F12 | 已绑（`app.rs:96-100`） | `$default.xml` |
| `GotoAction` | control shift A | 11·5 新增 | `$default.xml:270-272` |
| `MainMenuButton.ShowMenu` | alt BACK_SLASH | 11·4 新增（汉堡自己的动作） | `$default.xml:1285-1287` |
| `HideActiveWindow` | shift ESCAPE | 与现有 `ToggleZoom` 撞键，11·2 裁定 | `$default.xml:867-869` |
| （kit 内部动作 `ClosePanel` / `ToggleZoom`） | ctrl-w / shift-escape | 非平台 id，进表但要标注"库动作，无平台出处" | `app.rs:88-89` |

`SearchEverywhere` 在 `$default.xml` 里**没有** keyboard-shortcut，只有双击 Shift 手势（`shift SHIFT dblClick`）——所以第一期不给 SE 全量版绑键，`GotoAction` 就是唯一入口。

## 7. 命令面板（第一期只做 Actions）

外壳用 kit 的 `CommandState` / `Command` / `CommandItem` / `CommandGroup`（`crates/component/src/command`，4005 行）。唯一不达标处：**kit 的过滤是 lowercase contains，没有打分与权重**（`command.rs:131` 只有 `filterable`）。处理：打分与排序放我们内核，**预排序后**喂给外壳，外壳只管画——不改库，语义又对得上平台。

| 平台规则 | 出处 | 第一期 |
|---|---|---|
| 搜索域优先级：名字 → 同义词 → 描述 → 组名 | `GotoActionModel.java:521-561` | 抄；`synonyms` 先留空表（CLion 描述符有 51 条 `<synonym>`，之后补） |
| 打分：全等（忽略尾部 `...`）=3 / 前缀=2 / 包含=1；非组动作 +1 | `:315-329` | 抄，纯函数好测 |
| 权重：可用动作 0 / BooleanOption 1 / 不可用动作 2 / 其它 3 | `:355-367` | 只做 0 与 2 |
| 行 = 图标 + 命中高亮名 + 行内尾部小号粗体快捷键 + 右侧组名 | `:761-799` | 照抄，**不是**右对齐列 |
| 前缀 `/` = 命令 | `SearchTopHitProvider.kt:18` | 只做这一个 |
| 独立 `Ctrl+Shift+A` 与 SE 的 Actions tab 共用同一 model/renderer | `:340` | 只做 `Ctrl+Shift+A` |
| 列表上限 30（单 contributor）/ 15（多 contributor）、重建防抖 100ms | `SearchEverywhereUI.java:216-217,909` | 第一期单 contributor，取 30 |

## 8. 缺口登记（进 `PLAN.md` §4）

1. **汉堡图标的 jar entry 名未查**——按 §2.3 从本机 CLion 安装包逐字节提取，四横线，不许自绘、不许拿 Lucide 顶。
2. **菜单行高 / 内边距 / 圆角无实测**：现有截图 1384×992 里**没有任何展开的菜单**（考古报告 §368 明说），故 `BegMenuItemUI` 那套数值（图标槽 18、分隔线高 9、圆角 8、汉堡弹窗最小宽 `scale(180)`、SE 列表 670×`scale(600)`）**不可对拍**。需用户补两张无损图：点开汉堡、点开 File 菜单。在此之前一律登记缺口，不猜（§9 路径升级规则）。
3. **顶层 12 组的中文标题**要从本机资源核——§2.1 规定命名跟着 CLion 中文界面走，不许自创词。
4. **43px 带里的精确间距**：本档只量到汉堡 48..66；图标/汉堡/工程名三者间距待测。

## 9. 切片序

| 片 | 内容 | 验收物 |
|---|---|---|
| 11·1 | `src/action/` 骨架：`ActionId` / `Group` / `Entry::{Live,Stub}` / `present()` 纯函数 + 三条可见语义（空组置灰、无可见子项 disable、分隔线去重） | 纯单元测试，不碰 UI |
| 11·2 | **前置取证**：从本机 CLion jar 的中文 bundle 取 12 组标题（§2.5 第 3 档，缺口 3 结案）；核心动作表 + `keymap.rs`（Stub 为主）+ 撞键裁定 | 表驱动测试：id 唯一、键串合法、Stub 无键；标题全部有出处、零自创词 |
| 11·3 | 视图组接 `plugin::Registry`（`Activate<Id>ToolWindow` 规则 + 排序） | 复用切片 10 的假插件测试，证明是注册表驱动 |
| 11·4 | 汉堡 + `PopupMenu`：标题栏插一格、点开现算、`action_context` 保存/还原、图标提取 | headless 断言条目集合与 disabled 状态 |
| 11·5 | 命令面板：打分 + 预排序喂 `CommandState`、`Ctrl+Shift+A`、行内快捷键尾串与右侧组名 | headless 断言排序与行内容 |

每片跑三门禁 + 提交规范 `<type>(keyide): <中文摘要>（切片 11·N）`；只 `git add` 本片触碰文件。

## 10. 不做清单

- 常驻菜单栏 / native 菜单 / `set_app_menus` 消费者 → M5b（载体已裁汉堡；产出 `Vec<OwnedMenu>` 的函数仍写，很薄，M5b 直接接）。
- SE 全量（多 contributor、tab 体系、双击 Shift 手势）→ 之后。SE contributor 出厂 26 条注册 / 15 个去重，**CLion 自有 0 个**，第一期没有对拍对象。
- 可编辑键位方案与差量持久化、`use-shortcut-of` 孪生消歧、`<abbreviation>`、鼠标/手势快捷键。
- 工具栏（`ActionToolbar` 的 500ms tick + `ActivityTracker` 刷新）→ 属于 M4 视觉与运行配置那条线。
- 平台 `UpdateSession` / fast track 预算 / 激进取消（理由见 §3）。
- 图标美术之外的任何"运行时未验证尺寸"（见 §8 缺口 2）。
