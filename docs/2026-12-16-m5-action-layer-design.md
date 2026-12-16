# 切片 11（M5）入口层设计规格：动作内核 / 汉堡菜单 / 命令面板 / 键位表

日期 2026-12-16 · 状态：用户已终审三决并落地（切片 11·7，见 §12）· 关联：`PLAN.md` §2.2.1（分层落点裁定）、§2.5（取数四档）、§2.1（标题栏左，本档有更正）、M5 里程碑

考古报告三份，本档所有 path:line 均引自它们，未再复查上游：
`.scratch/m5-research/platform-action-model.md`（1336 行）、`platform-registration-keymap.md`（552 行）、`platform-menu-and-search-everywhere.md`（408 行）。

## 1. 目标与验收

给 keyide 装一个**动作系统内核**（id 主键 + 呈现纯函数 + 集中键位表），并在它上面挂入口：**常驻菜单栏**（§3 裁定 B；汉堡态推到后续切片）与**命令面板**（整节推切片 12，见 §7 注记）。参照物是 CLion 263 New UI。

验收四门：

1. `rustup run 1.100.0 cargo fmt --all -- --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test` 全绿（切片 11 开工前 107 项 → 11·5 收官 **156 项**）。
4. 运行时无损对拍：**File 菜单展开态已于 2026-12-16 到手**（几何结案见 §2 第 10 条，色值因该图有损另记缺口 5）；**keyide 侧常驻条首灌后的真窗口图也已抓过**（11·5 复审官独立取色：15 行可见条目 RGB 和恒 489 vs 可交互文字 637/750 ⇒ **叶子行确实灰、组那一格没灰**——差形由此实证、不是推断；用户裁定 C 接受组不灰，验收口径据此改为"空组保留但不置灰"（11·7，§12））。**仍缺**二级弹层的相对位移与命令面板参考图（见 §8 缺口 2）。**门 4 只压载体片（11·5）与后续面板片**：11·1..11·4 是内核与表，靠单元测试验收，不等截图。

**"全列 + 未实现置灰"是本切片的核心形态**：CLion 出厂主菜单顶层组 12 个、`$default.xml` 421 个动作、CLion 主描述符 1217 个 `<action>`（全安装 4681 个），而 keyide 在本片之前只有 **1 个**自定义动作（`src/dock/mod.rs:24` `FocusToolWindow`；本片另建的 `Unimplemented` 是"永不被派发"的占位动作，不进动作表）。差出来的那些项**照样画出来、恒灰**，不 fake、不隐藏——这正是平台自己的语义（空组 disable 而非消失，`Presentation.java:90,755-779`——**该文件已于 11·6 在 partial clone HEAD `7f5226889` 上取到并逐行复核**：`platform/editor-ui-api/src/com/intellij/openapi/actionSystem/Presentation.java` 共 1095 行，两处行号属实，见 §11 末条；早先"取不到"的结论是当时的取证路径写错（克隆在 keyide 仓库之外），不是上游缺文件，已撤回）；**本项目按用户裁定 C 只译"不消失"这一半——空组保留但不置灰（11·7，§12）**；平台侧行为的替代证据是同片取证的 `ToolWindowsGroup` / `Utils.kt` 与本机 CLion 画面）。

## 2. 证据与更正

| # | 更正 | 依据 |
|---|---|---|
| 1 | **不用 kit 的 `AppMenuBar`**。它是横向菜单条 + 静态快照：`GlobalState::set_app_menus(Vec<OwnedMenu>)`（`gpui-kit/crates/base/src/global_state.rs:139`），`AppMenuBar::reload` 在变更时 clone 整棵树，**点开不重算**；`TitleBar` 也没有菜单插槽（story 自己持 `Entity<AppMenuBar>`，`crates/story/src/app_menus.rs:9` 建、`crates/story/src/title_bar.rs:24` 持有）。选汉堡载体后外壳改用 kit `PopupMenu` 现算，**反而免费拿到平台的"点开才 fillMenu"语义**（`ActionMenu.kt:384-410`）。 | 实测读库 |
| 2 | **`OwnedMenu` 里没有快捷键文本字段**：`OwnedMenuItem::Action` 只有 `name/action/os_action/checked/disabled`（gpui 0.3.0 `src/platform/app_menu.rs:261-277`）。但 `PopupMenu` 会沿触发路径的 key context 从 gpui keymap **自行反查并渲染**快捷键串（`crates/component/src/menu/popup_menu.rs:353,490`，测试 `an_element_item_shows_its_action_shortcut`）⇒ 用户裁定"文本全显示"不需要自绘。 | 实测读库 |
| 3 | **Search Everywhere 没有 `#` / `:` / `` ` `` 前缀切 tab**，唯一真实前缀是 `/`（命令，`SearchTopHitProvider.kt:18`）；切 tab 靠 Tab/Ctrl+Tab/点击。之前按坊间印象写的"符号 `#`、文件 `:`"作废，不做。 | 考古报告 §234 |
| 4 | **Actions 行的快捷键是"行内尾部小号粗体"，不是右对齐列**（`GotoActionModel.java:796-799`）；菜单侧才是每行贴右（`BegMenuItemUI.java:393`，且平台不做"最长快捷键列"对齐）。两处形态不同，别抄串。 | 考古报告 §5、§12 |
| 5 | **`PLAN.md` §2.1「标题栏左」漏记汉堡**。今日 5× 裁图实测：CLion 图标 x≈12..40，**汉堡 x≈48..66、y≈9..27、图标 18×18、四横线**（不是三横线），其后才是工程图标与 `keyide ▾`。`title_bar_height` 已实测 43（`src/theme/resolve.rs:954`），就是那条带 ⇒ **不新增行**，在现有标题栏里插一格。 | 本档实测 |
| 6 | **现有 `shift-escape → ToggleZoom` 与平台撞键**：`$default.xml` 里 `HideActiveWindow` = shift ESCAPE。11·2 建键位表时逐条核，冲突就改绑或登记偏差，不许留悬空。 | 考古报告 §305 摘录 |
| 7 | **载体裁定的前提被推翻**：CLion New UI 的"主菜单"是**设置项**（用户 2026-12-16 截图给出对话框原文）——`显示合并到主工具栏` / `隐藏至汉堡按钮` 两态。用户本机是**合并态**：12 个中文标题就常驻在那条 43px 带里（团块 x 段见 §8 缺口 4 结案数据）。当初"截图里没有菜单条 ⇒ 载体选汉堡"的推理，输入只是用户当时恰好切在汉堡态。**载体需重新裁定，见 §3。** | 实测读图 |
| 8 | **汉堡展开态仍无参考图**：用户回传的 `clion-hamburger-popup-1440.png` 经像素定位，弹层左缘在 x≈82，而汉堡字形在 x≈51..66、工程部件 `K keyide ▾` 在 x≈93..151 ⇒ 那张是**工程部件的下拉**（新建项目…/打开…/克隆仓库…/最近的项目），不是主菜单。`MainMenuButton.ShowMenu` 展开态依旧没图。 | 实测读图 |
| 9 | **这批截图是有损的**：平坦区 `clion-menubar-file-open-1920.png` 40000 px 内出现 211 种颜色，而 2026-12-15 的无损基线 90000 px 内只有 2 种；且 43px 带左半被暖色污染（x=200 y=20 实测 `(85,63,48)`，x≥800 才回到 `#26282C`）。⇒ **只用几何结论**（±1..2px 可信）与三个和无损基线一致的主色（`#26282C` 面板底 / `#33353B` 边框与分隔线 / `#D1D3D9` 正文）；快捷键灰 `(115,118,124)` 待无损复核。 | 实测读图 |
| 10 | **File 菜单几何已实测**（合并态，像素空间与无损基线同一档——两图带高都是 43）：弹窗 257×588，边框 1px `#33353B`，圆角 ≈8（顶行 257 px 里有 16 px 不是边框色），面板底 `#26282C`；**行高 26**、**分隔线块 3**（1px 线 + 上下各 1px）、上下留白 ≈5；左内缩 12、**图标槽 18**（x 12..29，字形实测 14..16 宽）、**文本列 x≈32**（无图标行同样缩到 32，图标列是预留的）；右侧子菜单箭头与快捷键文本右界 x≈237..239、内右缘 255 ⇒ 右内缩 ≈16。拟合依据：相邻分隔线间距 29/55/29/29/29/107/81/55/29 对应 1/2/1/1/1/4/3/2/1 项，解得 `h=26, s=3` 整组零残差。 | 实测读图 |

## 3. 分层落点（三条已裁事项）

> **载体裁定已结（B，2026-12-16）**：第一期做**常驻菜单栏**，汉堡退到后续切片。依据不是"截图里没有常驻条"（§2 第 7 条已证明那只是设置态），而是"对齐 CLion 出厂默认 + 已量到 43px 带几何"。
>
> 落地形态与本案草图有一处关键差异：**载体不是点开现算，而是状态变更即重算**。kit 的
> `AppMenuBar` 是静态快照（`reload` 从 `GlobalState::app_menus()` 整棵 clone，
> `crates/component/src/menu/app_menu_bar.rs:51-60`），"点开不重算"这条缺陷库侧不可动（库只读），
> 故 `src/action/carrier.rs::refresh` 补掉了它：谁的状态变了谁调 `refresh`，重算整棵 `Vec<OwnedMenu>`
> 再推快照。B/C 都躲不开的那层"薄封装"就是这一份，实际写出来是 `to_menus` + `refresh` 两个函数。
>
> 三条落点本身不受裁定影响——`present()` 内核、键位表、组树与载体无关（`tree(Place, &App) → Vec<Node>`
> 是载体无关的产出面，`Node` 里没有 kit 菜单类型），12 组标题和 File 菜单几何对两种载体都成立。

- **代码落点**：内核写 gpui 原生动作层，**引用路径一律走 `gpui_kit::` 透传**（`kit/src/lib.rs:104` `pub use ::gpui::*`），不新增 gpui 直接依赖；外壳优先复用 kit 部件；任何下沉到 gpui 原生自绘的块进 §8 台账。见 `PLAN.md` §2.2.1。
- **刷新档位**：呈现是状态的**纯函数**，状态变更即重算。**不译**平台的 `UpdateSession` / fast track 预算（1000ms、50ms）/ `cancelAllUpdates`——gpui 单线程无 EDT 阻塞问题。约束反比平台更严：`present()` 必须 O(1)，慢数据一律"预先算好再登记"。
- **键位形态**：集中一份 `src/action/keymap.rs`，派发仍走 `cx.bind_keys`（那条缝自 11·2 起住在 `src/action/keymap.rs:88`，原先在 `src/app.rs:92-106`），显示按 id 反查。可编辑键位方案（平台是 `<config>/keymaps/<名>.xml` 差量、空 `<action id="X"/>` 表示清除继承键）**不在第一期**。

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

落地后与上面草图有 4 处类型差异（11·6 记录，逐条都在 `src/action/` 里带注释）：

1. `ActionId` 是 `SharedString` 而非 `&'static str`——`Activate<Id去空格>ToolWindow` 要运行时按面板名拼，裸静态串闭不了长度。
2. `Entry` 不是 `enum` 而是 `struct { text, icon, places, kind }`，`Live`/`Stub` 落在 `Kind` 上；另有第三档构造函数 `Entry::shortcut_only`（位集写空 `&[]`，专给 `kit:` 那两条纯键位库动作）。
3. `make` 是 `Rc<dyn Fn() -> Box<dyn Action>>` 而非裸 `fn` 指针（裸指针闭不了数据：视图组每条要装 `PanelName`），`enabled` 是 `Rc<dyn Fn(&App) -> bool>`。副作用契约写在 `Kind::Live` 文档上：`make()` 必须纯构造，因为 `carrier::refresh` 为两条通路各投影一次。
4. 多了一层载体无关的产出面：`tree(Place, &App) -> Vec<Node>`（`src/action/tree.rs`）与三条译形规则 `rules::{tidy, has_content, group_enabled}`。`Group` 没有 `enabled` 字段——组的启用性是**算**出来的（`group_enabled` 递归看子项），不是抄来的常量，这正是"空组保留不消失"的实现点（置灰那一半按裁定 C 不投影，见 §12）。

要点：

- `Place` 第一期只开四个。`ActionPlaces.java:252-262` 用反射收集 public static String 字段来枚举 place，说明它是**开放字符串集合**、不受枚举约束；弹出型还会加 `popup@` 前缀（`:283-318`）。等真需要别的 place 再加变体。
- 组树两个来源：**核心静态表**（抄 CLion 顶层 12 组与子项顺序）+ **视图组现算**——照平台规则 `"Activate" + toolWindowId去空格 + "ToolWindow"`（`platform/platform-impl/src/com/intellij/ide/actions/ActivateToolWindowAction.kt:80`），动作对象不在 XML 注册、由工具窗口出现时动态注册（同文件 `:52-64`），排序 mnemonic 优先、其余按 id 大小写不敏感字母序（`platform/platform-impl/src/com/intellij/ide/actions/ToolWindowsGroup.java:51` 取窗口、`:75` `sort`、`:79-80` comparator、`:83-86` 把 `-1` 折成 `Integer.MAX_VALUE`）。**这两个文件在 clone HEAD `7f5226889` 已从旧布局 `openapi/wm/ex/impl/…` 迁到 `platform/platform-impl/…`**（11·4 复审按旧路径核不到，故此处写全路径）。这正好对上切片 10 的注册表（`src/plugin/mod.rs:92 Registry`、`:103 tool_windows()`、`:119 rail(anchor)`）：**视图菜单项由 `plugin::Registry` 生成，不写死**。
- **不译** XML registrar 与 FIRST/LAST/BEFORE/AFTER 四锚点 pending 机制（`DefaultActionGroup.java:235-314`、`ActionPluginRegistrar.kt:824-829`）：第一期没有第三方 `add-to-group`。留的缝是注册入口写成"核心表 + 插件贡献"两个来源，与 `plugin::install` / `plugin::contribute`（`src/plugin/mod.rs:171,181`）同形。

### 4.1 顶层 12 组（11·2 的抄表清单，顺序已按锚点规则算出）

平台 `MainMenu` 直接子项 7 个（`platform/platform-impl/resources/idea/PlatformActions.xml:369,439,503,579,614,616,725`）+ 5 处 `add-to-group group-id="MainMenu"`（`idea/LangActions.xml:334,394`、`idea/ExecutionActions.xml:106,114`、`platform-vcs-plugin.jar!META-INF/plugin.xml:538`；全量扫 703 个 jar 确认只有这 5 处）。按 BEFORE/AFTER 锚点展开后：

| 序 | 组 id | 来源 | `popup` | 中文标题（本机实测，缺口 3 结案） |
|---|---|---|---|---|
| 1 | `FileMenu` | 平台直接子项 | true | 文件(F) |
| 2 | `EditMenu` | 同上 | true | 编辑(E) |
| 3 | `ViewMenu` | 同上 | true | 视图(V) |
| 4 | `GoToMenu` | 同上 | true | 导航(N) |
| 5 | `CodeMenu` | after GoToMenu | 是 | 代码(C) |
| 6 | `RefactoringMenu` | after CodeMenu | 是 | 重构(R) |
| 7 | `BuildMenu` | before RunMenu | 是 | 构建(B) |
| 8 | `RunMenu` | after RefactoringMenu | 是 | 运行(U) |
| 9 | `ToolsMenu` | 平台直接子项（`<reference ref="ToolsMenu"/>`，克隆 `:614`/jar `:634`） | **true**（本体 `intellij.clion.main.nolang.jar::META-INF/CLionPlugin.xml:6892`，另带 `compact="true"`） | 工具(T) |
| 10 | **`VcsGroups`**（11·6 实测更正；先前推导的 `Vcs.Import` 是其内部深组） | after ToolsMenu（`intellij.platform.vcs.impl.jar::META-INF/VcsActions.xml:122`） | **true**（声明在 `:90`） | Git(G)（**声明不带 `text=`**，名来自代码） |
| 11 | `WindowMenu` | 平台直接子项 | true | 窗口(W) |
| 12 | `HelpMenu` | 平台直接子项 | true | 帮助(H) |

推导：`File Edit View GoTo Tools Window Help` → +Code(after GoTo) → +Refactor(after Code) → +Run(after Refactor) → +Build(before Run) → +VCS(after Tools) = 上表。

**2026-12-16 结案**：本机合并态截图 43px 带里 12 个标题团块的 x 段依次是 `(50,87) (102,139) (152,191) (205,245) (261,298) (314,351) (367,404) (420,458) (473,509) (524,554) (569,610) (626,664)`，读作 `文件(F) 编辑(E) 视图(V) 导航(N) 代码(C) 重构(R) 构建(B) 运行(U) 工具(T) Git(G) 窗口(W) 帮助(H)`——**与锚点推导的顺序逐位吻合**，推导成立。标题与 mnemonic 全部来自本机界面，零自创词。两处遗留：① 第 10 槽界面文案是 `Git`，而推导给出的组 id 是 `Vcs.Import`（那是"启用版本控制集成"，不是这个菜单），真实 id 待从 git4idea 描述符钉；② `ToolsMenu` / `Vcs` 两槽的 `popup` 属性仍未证（合并态看不出懒展开）。

## 5. 数据流

1. `app::init` → `action::install(cx)`：建注册表（`Global`），把 `keymap.rs` 的表交给 `cx.bind_keys`。
2. 常驻条要显示时——从注册表**现算**一棵 `Vec<Node>`（`tree(Place::MainMenu, cx)`，此刻才 `present`，等价 `fillMenu`），再由 `carrier::to_menus` 投影成 kit 的 `Vec<Menu>`/`Vec<OwnedMenu>`。子组按 `Group::popup` 决定懒展开还是摊平（第一期表里 `popup:false` 的两个子组摊平成平铺行）；空组保留不消失（不置灰——裁定 C，见 §12）；分隔线去首/尾/连续（`ActionUpdater.kt:853-863`、`Utils.kt:803-836`）——**两次整理**：输入层一次（`rules::tidy`），裁完可见性在产出端再一次（`tree.rs::build_members` 末尾），因为裁掉的子项会让原本合规的序列新冒出首/尾/相邻线。
3. 选中条目 → `window.dispatch_action`，目标 = 打开菜单前存下的焦点位。kit 已有这套机制：`app_menu_bar.rs:105,108` 保存/还原 `action_context`、`popup_menu.rs:347-357` 的 `action_context` / `previous_focus_handle` / `trigger_focus_handle`。动作沿焦点链冒泡回 `Workspace`（`src/workspace.rs:34` 的根焦点位、`:291` 的 `track_focus`）与面板。
4. 状态变更（面板开合、焦点切换、工程加载、主题切换）→ 谁的状态变了谁调 `action::state::bump(cx)`（`src/action/state.rs:24`；`ActionState` 是带递增 `revision` 的 gpui `Global`，`:12`）。`carrier::watch`（`src/action/carrier.rs:90`）以 `cx.observe_global::<ActionState>` 订阅它，变化即调 `carrier::refresh` 重算并推快照。**不存在"菜单每次点开都是新的"这回事**：kit 的 `AppMenuBar::reload` 从 `GlobalState::app_menus()` 整棵 clone，不重算就是旧内容。生产里今天两处：`Workspace::new` 的 `install_bar` 首灌 + `carrier::watch` 保活订阅（`src/workspace.rs:116`）；首个 bump 点是 dock `DockEvent::LayoutChanged` 分支的 `crate::action::state::bump(cx)`（`src/workspace.rs:79`——工具窗口开合会改面板集合，菜单快照得跟上）。同轮多次 bump 被 gpui 合并成一次全局通知（`gpui-0.3.0` `src/app.rs:2379` + `:1039`）。命令面板条目源与竖条按钮态同理，都走同一条版本号。

## 6. 键位表初版（11·2 的抄表范围）

只收**已实现**动作；串一律取 `$default.xml` 原值，出处标行号。

| 动作 id | 键 | 状态 | 出处 |
|---|---|---|---|
| `ActivateProjectToolWindow` | alt 1 | 已绑（`keymap.rs:22-25`） | `$default.xml` |
| `ActivateStructureToolWindow` | alt 7 | 已绑（`keymap.rs:26-29`） | `$default.xml` |
| `ActivateTerminalToolWindow` | alt F12 | 已绑（`keymap.rs:30-33`） | `$default.xml` |
| `GotoAction` | control shift A | **已绑（切片 12·2，`keymap.rs:48-51`）**；键位表已绑数 5 → 6 | `$default.xml:270-272` |
| `MainMenuButton.ShowMenu` | alt BACK_SLASH | **第一期不做**（11·6 更正：载体裁 B 之后常驻条直显，汉堡自己的动作不再是第一期依赖；表里无此 id） | `$default.xml:1285-1287` |
| `HideActiveWindow` | shift ESCAPE | **已裁定让位**：这格给 `kit:ToggleZoom`，见下 | `$default.xml:867-869` |
| （kit 内部动作 `ClosePanel` / `ToggleZoom`） | ctrl-w / shift-escape | 非平台 id，进表但要标注"库动作，无平台出处" | `keymap.rs:38-47` |

**两处撞键裁定（11·2 定，11·6 写回；证据在 `src/action/keymap.rs:35-46` 的留痕注释与 `:187` 的用例）**：

- `shift ESCAPE`：平台给 `HideActiveWindow`（keyide 未实现），本项目让给已按它验收过切片 8 的 `kit:ToggleZoom`。裁定代价：将来实现 `HideActiveWindow` 时要另找一格，不能抢回来——那会让切片 8 的验收行为变更。
- `ctrl W`：平台把它给了 `EditorSelectWord`（`$default.xml:831-832`）与 `UsageFiltering.WriteAccess`（`:1268-1269`），本项目这格仍留给 `kit:ClosePanel`（改造前即如此，非切片 11 的改动）。同一条代价。
- 两条都是"Stub 让位给已实现动作"：让位的一侧今天恒灰、不派发，所以冲突只发生在键位表上，不发生在派发路径上。

`SearchEverywhere` 在 `$default.xml` 里**没有** keyboard-shortcut，只有双击 Shift 手势（`shift SHIFT dblClick`）——所以第一期不给 SE 全量版绑键，`GotoAction` 就是唯一入口。

## 7. 命令面板（第一期只做 Actions）

> **切片 11 不做，整节推到切片 12**（11·6 裁定）。本节那张规则表仍是切片 12 的施工依据，保留原样。
> 为什么推：切片 11 的验收口径是"注册表 → 载体无关产出面 → 一个真消费者"这条缝是真的，而命令面板
> 需要的内核输入（`present()` + 组树 + 打分）**已经**被这条缝喂饱——`Place::ActionSearch` 今天就能算得出
> 非空树，且有用例守着（`tree.rs` 的合成用例直接在 ActionSearch 上断产出形状）。也就是说：**内核不为
> 面板改一行**，切片 12 只做"打分 + 喂 `CommandState` + 绑 `Ctrl+Shift+A`"三件事，正好是这一节的表格内容。
> 反过来说，如果第一期就铺面板，11·4 的载体与 11·5 的面板会同时改动 `tree` 的产出形状，复审面重叠。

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

> **12·1/12·2 落地注记（12·5 补）**：上表规则已由 `src/action/search.rs`（打分/权重/比较器纯函数内核）与
> `src/action/palette.rs`（宿主）抄进实现，逐条对号——**已抄**：打分三档 + 非组动作 +1（`calcMatchingDegree`
> `:315-321`）、权重 0/2 两档、剥尾 `...` 全等 3/前缀 2/包含 1（`getRank :324-329`）、行内尾部快捷键 +
> 右侧组名、`Ctrl+Shift+A` 单入口、上限 30。**差形与裁定**：R1 确认后**先关浮层再派发**（浮层与
> Workspace 视图子树是兄弟，冒泡收不到视图根的 `on_action`）；R2 图标位不渲染（`OwnedMenuItem::Action`
> 无 icon 字段，平台行的图标不译）；R3 `/` 前缀=命令域——平台 `SearchTopHitProvider.kt:18` 只有一张命令
> 表，keyide 没做命令域，查询带 `/` 一律交空集（钉测试守着）；R4 组动作 `+1` 用的平台差形（平台对
> `!isGroupAction()` 才加分，Entry 无组位）——**同源延伸：组行不进面板候选**（平台候选池含组行，本树
> `candidates()` 对 `Node::Submenu` 只递归不产行，12·3 裁定登记）；R5 不做 100ms 防抖（单 contributor
> 数据量小，防抖属 SE 全量）；R6 上限 30；R7 打分全平时末档按 id 破平；R8 命中高亮整行全次（kit 的
> contains 高亮，不做平台的首段最短高亮）。打分出处行号以本表为准（12·1 已对原文逐行核到）。
> 另："内核不为面板改一行"的裁定成立——内核（`present`/`tree`）确实零改动，`search.rs` 是**新增**的
> 只读消费口；`catalog.rs` 在 12·3/12·4 的两笔改动属于抄表数据面（2A 结案与钉真 id），不是为面板改内核。

## 8. 缺口登记（进 `PLAN.md` §4）

1. **汉堡图标的 jar entry 名未查**——按 §2.3 从本机 CLion 安装包逐字节提取，不许自绘、不许拿 Lucide 顶。**几何已实测可当校验**：字形是 **4 条横线**（不是三横线），bbox x 51..66 / y 12..27（16×16，图标框 ≈18×18），线粗 2px、间距 ≈4.6px，色 ≈`#C3C5CB`。
2. **~~菜单行高 / 内边距 / 圆角无实测~~ 部分结案**：File 菜单一套数值到手（见 §2 第 10 条与 §8.1）。**仍缺**：汉堡展开态（§2 第 8 条：那张图是工程部件下拉）、子菜单二级弹层的相对位移、SE 面板、以及**无损**色值档（§2 第 9 条）。
3. **~~顶层 12 组的中文标题~~ 结案**：见 §4.1，全部有本机截图出处。**~~遗留两项（第 10 槽真实组 id、`ToolsMenu`/`Vcs` 的 `popup`）~~ 也已于 11·6 结案**：第 10 槽 = `VcsGroups`（`popup="true"`）、`ToolsMenu` `popup="true"`，取证见 §11 末三条与 §4.1 表第 9/10 行。
4. **43px 带里的精确间距——结案**：合并态 12 标题团块 x 段见 §4.1（相邻团块起点的间距 ≈52..53，文字团块宽 ≈38 ⇒ 标题间净空 ≈14）；CL 图标 x 15..23（无损基线）；汉堡态实测 CL 图标 x 15..23、汉堡字形 x 51..66、工程部件 x 93..151、分支部件 x 224..249。两态带高均为 **43**。
5. **新增：这批取证图有损**（§2 第 9 条）。色值档要精确到像素，得用 `tools/grab_window.py` 抓真无损图——菜单展开态的弹层是独立窗口，抓法待验（缺口 5）。

### 8.1 File 菜单实测内容清单（11·2 抄表的第一个样板组）

21 项 / 10 条分隔线 / 11 个组，顺序与分组按分隔线位置反推（间距 29/55/29/29/29/107/81/55/29 ⇒ 各项数）。**这里的 21 是像素行数，不是动作数**：11·6 用 PIL 重测 `.scratch/clion-file-menu-crop.png`（257×588）数到 21 条亮字文本带、带间距 25..30px 均匀，其中 `InvalidateCaches`（画面文案"修复 IDE 使缓存失效…"）因文案过长**换行占了两个带** ⇒ **逻辑动作 20 个**，与下面转录串逐行数得 20、`catalog.rs` 的"11 段共 20 行"注记、以及 `the_projection_keeps_every_stub_disabled` 断的 `rows == 20 / greyed == 20` 三处一致。转录：

`[新建(N)› 打开(O)… 最近的项目(R)› 关闭项目(U)] | [连接到远程…] | [设置(I)… Ctrl+Alt+S 插件…] | [创建 CMakeLists.txt] | [文件属性›] | [本地历史记录(U)›] | [全部保存(S) Ctrl+S 从磁盘全部重新加载 Ctrl+Alt+Y 修复 IDE 使缓存失效…] | [管理 IDE 设置› 新建项目设置› 将文件另存为模板(L)…›] | [导出› 打印(P)…] | [省电模式] | [退出(X)]`

> **2A 结案（11·7 用户裁定）**：`导出` 不是普通行，而是可展开的二级菜单——`PlatformActions.xml:423-429` 的 `PrintExportGroup`（非 popup 容器）里是 `<separator/>` + `FileExportGroup`（`popup="true"`，唯一子项 `ExportToHTML`）+ `Print` ⇒「导出」「打印」同组相邻两行；上一行转录串里的括注"（图标实测在下一组，待复核）"据此删除。**切片 12·3 已落地**：`FileExportGroup` 升成 `Member::Group`（子项 `ExportToHTML`，popup），与 `Print` 平级（`catalog.rs:201-208`，行内注释带平台出处）；"今天代码零改动"的口径只到 11·7 为止（`catalog.rs:21` 的模块文档注记同批更新）。

带图标的 **6** 行（11·6 更正：原写 5，但同一句自己列了 6 个；PIL 重测图标列 x6..26 的亮像素，只有这 6 行非零：49/86/43/70/60/67，其余 15 行为 0）：打开(文件夹)、设置(齿轮)、创建 CMakeLists.txt(图表)、全部保存(软盘)、从磁盘全部重新加载(蓝橙循环箭头)、打印(打印机)。快捷键串实测为**行内尾部灰字**（`#73767C` 档，待无损复核），与 §2 第 4 条一致。

## 9. 切片序

| 片 | 内容 | 验收物 |
|---|---|---|
| 11·1 | `src/action/` 骨架：`ActionId` / `Group` / `Entry::{stub,live,shortcut_only}` / `present()` 纯函数 + 三条译形规则（`rules::{tidy,has_content,group_enabled}`） | 纯单元测试，不碰 UI |
| 11·2 | 核心动作表 + `keymap.rs`（Stub 为主）+ 撞键裁定（12 组中文标题取证**已随 §4.1 结案**；剩余待钉项只有第 10 槽真实组 id） | 表驱动测试：id 唯一、键串合法、Stub 无键；标题全部有出处、零自创词 |
| 11·3 | 视图组接 `plugin::Registry`（`Activate<Id>ToolWindow` 规则 + 排序） | 复用切片 10 的假插件测试，证明是注册表驱动 |
| 11·4 | 注册表装表与三个消费者位的**产出面**：`ActionRegistry` 装表 + `tree(Place, &App) -> Vec<Node>` | headless 断言树形状、`enabled`/`visible` 分工、Stub 全灰 |
| 11·5 | **载体层**（常驻菜单栏，§3 裁定 B）：`carrier::to_menus` → `App::set_menus` + `GlobalState::set_app_menus` + `AppMenuBar::reload`，`refresh` 补掉静态快照缺陷 | headless 断言两条通路喂同一份内容、Stub 行全灰、换注册表后重算 |
| 11·6 | 文档与留缝收尾：`CONVENTIONS.md` 模块树与依赖方向、spec 与 `PLAN.md` 同步、行号漂移更正 | 门禁三连 + 文档引用可核 |

每片跑三门禁 + 提交规范 `<type>(keyide): <中文摘要>（切片 11·N）`；只 `git add` 本片触碰文件。

**切片 12 的待决项（11·6 登记，两条并列；第 2 条已由 11·7 裁定 C 结案，见 §12）**：

1. **~~命令面板（§7 整节）~~ 已结案（切片 12·1/12·2）**：打分内核 `src/action/search.rs`（纯函数，spec §7 表格逐条对号，见 §7 落地注记）、宿主 `src/action/palette.rs`（预排序喂 `CommandState`，关掉库内 `filterable`）、`Ctrl+Shift+A` 已绑（`keymap.rs:48-51`）。内核确实未为它改一行；差形与裁定 R1–R8 清单收在 §7 注记与 §13。
2. **~~组级置灰的库侧差形~~ 已结案（11·7 用户裁定 C：接受组不灰）**：spec §1/§5 的"空组置灰"在 11·6 收官时只兑现"不消失"——kit 仅接住叶子 `MenuItem::Action` 的 `disabled`（`crates/component/src/menu/popup_menu.rs:895-908`，那一格在 `:907`），`submenu()` 构造写死 `disabled: false`（`:122-129`）且 `:914-917` 丢弃 `submenu.disabled`，顶层 `app_menu_bar.rs` 全文 0 次 `disabled`。内核那两格写入照留、差形记档（`src/action/carrier.rs` 模块文档）。三条出路**待用户终审**：
   - **改库**：最小改动面只在 `popup_menu.rs:914-917` 那一格补传 `submenu.disabled`（顶层横条是否该灰另属 `app_menu_bar.rs`，它今天连 `disabled` 这个词都没有）。与"库只读"约束冲突，需先解除该约束。
   - **载体自绘子菜单**：**不需要改库，但它不是"给现有菜单栏加一条自绘弹层"，而是整条替换库的 `AppMenuBar`**（2026-12-16 敌意复核的结论，措辞已按取证改过）。能力面确实公开——库本身会画也会拦禁用子菜单：`PopupMenuItem::disabled` 的 Submenu 臂 `:206-208` 改得动，渲染端 `:1574-1586` 对 disabled 的 submenu 既挂灰态又不注册 `on_click`，悬停也不开 `:1394-1417`，且有实测用例 `:2297`；建项入口 `PopupMenu::build` `:436`、`item` `:824`、`submenu` `:122/:787` 全 `pub`；锚定通路也现成：`DropdownMenu`（`menu/dropdown_menu.rs:12,33`）、`ContextMenuExt`（`context_menu.rs:60,97`）、裸 `deferred(anchored()...)`（gpui 侧）。**但常驻条上没有注入缝**：`AppMenuBar` 是封闭控件——行实体 `AppMenu` 为 `pub(super)`（`app_menu_bar.rs:148,159`）、render 硬编码 `.children(self.menus.clone())`（`:141`）、`with_menu_items` 亦 `pub(super)`（`popup_menu.rs:884`）、全文件 0 次 `disabled`。选这条路要连带重写库栏那些私有行为：左右键导航 `app_menu_bar.rs:68-96`、激活时 hover 切换 `:255`、action context 存取 `:98-116`、横向滚动遮罩 `:143`；且 `ExtendBeyondWindow` 是 `pub(crate)`（`beyond_window.rs:10`，挂在私有模块 `lib.rs:8`），自绘弹层画不出窗口边界而库栏能（`app_menu_bar.rs:312`，那个 `deferred(anchored()...)` 块从 `:300` 起）。另有两处非阻断代价：`MenuItemElement` 为 `pub(crate)`（`menu/mod.rs:13`）只能走 `PopupMenu::item`；`DropdownMenu` 是 click 打开，与库栏的 mouse-down 打开（`app_menu_bar.rs:286-294` 的 `.on_mouse_down(MouseButton::Left, … this.toggle …)`，另附 `.on_click` `:295`）+ 激活时 hover 切换（`:297` 注册、`:255-266` 处理）不同语义。挂点共四处：`src/action/carrier.rs:104`（`install_bar` 的返回类型）、`src/action/carrier.rs:115`（`refresh` 的形参 `bar: &Entity<AppMenuBar>`）、`src/workspace.rs:37`（字段）、`src/chrome/title_bar.rs:16`（字段）——11·6 最终复审 R2 指出原写"三处"漏了 `refresh` 那条签名，且首锚 `:103` 落在文档行上。
   - **接受组不灰**：把 §1/§5 的验收口径改成"空组保留但不置灰"，删掉内核那两格写入。**← 11·7 用户选此条并已落地（见 §12）；本节其余取证行号按 11·6 收官树 `f4972d6` 留档。**

   - **补充取证（不是第四条出路）**：置灰这件事在**平台数据模型层**本来就是逐组一个布尔位——`Presentation.java:90` 的默认 `myFlags` 里置了 `IS_DISABLE_GROUP_IF_EMPTY`（`hideGroupIfEmpty` 默认 `false` 见 `:759-762`，`disableGroupIfEmpty` 默认 `true` 见 `:772-775`），也就是说 IntelliJ 对空组的默认处置是**置灰而非摘掉**。对照我们自己：内核那一位**已经有了**（`src/action/tree.rs:27` `Node::Submenu` 变体、`:31` `enabled` 字段——12·5 更正：原先写的 `:30` 漂了一行，那格是 `icon`），由 `group_enabled` 算出并在 `carrier.rs` 写进 `Menu`/`MenuItem::Submenu`——缺的纯粹是**下游通路**——gpui native 侧 `OwnedMenuItem::Submenu(OwnedMenu)` 无 `disabled` 字段（`gpui/crates/gpui/src/platform/app_menu.rs:255`，同 enum 的 `Action` 臂有，`:261-277`），kit 的转换又在 `popup_menu.rs:914-917` 丢弃它。⇒ 三条出路无论选哪条都不必回头改内核数据结构；要动的只有"谁把这一位画出来"。

## 10. 不做清单

- 载体已按 §3 裁 B（常驻菜单栏）。**本切片不做**的两态相关事：汉堡载体、native 菜单消费者之外的第二个 `Vec<Node>` 投影方（`to_menus` 已是唯一一份，汉堡届时复用同一产出面）。留缝点是 `tree(Place, &App) -> Vec<Node>` 与 `Node` 里那三格（两个 `icon` 加 `Submenu::id`）——常驻条用不上它们（`OwnedMenuItem::Action` 无 icon 字段），但少了它们，做汉堡/工具栏时要回头改内核。
- **本切片不做**：`Place::EditorPopup` / `ToolwindowPopup` 的真载体。表里今天没有任何条目声明这两位，11·4 只断言它们算得出空树（`tree.rs` 的 `the_popup_places_compute_empty_this_slice`），变体本身靠 `#[allow(dead_code)]` 留着并署名切片 12。
- **本切片不做（一）**：12 个顶层组里只有 **2 个**有真内容——`FileMenu`（§8.1 那张实测清单）与 `WindowMenu`（由 `plugin::Registry` 现算，11·3/11·4）。其余 **10 组**全是 `catalog.rs:229-239` 的 `placeholder(...)`（12·4 表体下移后重核），子项只有一格 `unverified:整组待抄`（stub 表里在 `catalog.rs:108`；`catalog.rs:217-226` 是把它统一挂进每个占位组的 `placeholder` 工厂本体，十次调用在 `:229-237,239`）。抄表是后续切片逐组补的活，不是本期漏洞；但**别看表里有 12 组就以为内容齐了**。
- **本切片不做（二）**：组可用态**没有**译平台的"子项全灰 ⇒ 组也灰"。形状要先说准（`ActionUpdater.kt:470-500` 实测）：`:493-495` 的 disable 条件其实是 `!hasVisible`（且 `disableEmpty` 还要 `isPopup && !skipChecks && presentation.isDisableGroupIfEmpty`，`:470`）；"子项全不可用"那个 `!hasEnabled` 命中的是 **hide** 分支（`:500` 的 `!hasEnabled && hideDisabled || !hasVisible && hideEmpty`），不是 disable。我们的 `group_enabled` 只看"有没有可见子项"，等价 `!hasVisible` 那一半；`hideDisabled` 那一半故意不译（第一期没有可隐藏的工程相关组）。完整理由见 `src/action/rules.rs` 文档注释；届时补这条要换签名接上 `place` 与 `cx`。
- SE 全量（多 contributor、tab 体系、双击 Shift 手势）→ 之后。SE contributor 出厂 26 条注册 / 15 个去重，**CLion 自有 0 个**，第一期没有对拍对象。
- 可编辑键位方案与差量持久化、`use-shortcut-of` 孪生消歧、`<abbreviation>`、鼠标/手势快捷键。
- 工具栏（`ActionToolbar` 的 500ms tick + `ActivityTracker` 刷新）→ 属于 M4 视觉与运行配置那条线。
- 平台 `UpdateSession` / fast track 预算 / 激进取消（理由见 §3）。
- 图标美术之外的任何"运行时未验证尺寸"（见 §8 缺口 2）。

## 11. 抄表可信度与待上游复核（11·6 记）

- `src` 里 **`unverified:`** 前缀共 **14 处**（2026-12-16 实测 `grep -o "unverified:" -r src | wc -l`；11·6 记的 28 到切片 12·3 收官时已随注释增量涨到 38，12·4 改表后重数为 14）。其中四处已在切片 12·4 逐条对着描述符/jar 复核并钉到真 id——`NewElementMenu`、`CMake.CreateLists`、`LocalHistory`、`SaveFileAsTemplate`（后者顺带把位集从 `MENU_ONLY` 重判回 `MENU_SEARCH`，该 action 无 `searchable="false"`）。**剩余带前缀的动作 id 只剩一个**：`unverified:整组待抄`——它不是平台行，是 10 个占位顶层组共用的自有合成行「（成员待抄）」，平台上没有这个 action，无 id 可钉，缺口照记；14 处里其余 9 处是注释里对前缀机制本身的说明。这批行一律建成 `Stub`（恒灰、不派发），所以错一个 id 的代价是"将来实现时对不上"，不是"现在崩"。
- `searchable` 子项清单仍是**推测**，但**理由要更正**：先前记的"`Presentation.java` 在 partial clone 上取不到该文件"是**我的路径写错**（克隆真实位置 `D:/Users/ASUS/ZCodeProject/_ref/intellij-community`，在 keyide 仓库之外），不是上游缺文件。该文件在 `platform/editor-ui-api/src/com/intellij/openapi/actionSystem/Presentation.java`，1095 行，可读。spec 原先引的两处**已逐行验真**：`:80` = `IS_POPUP_GROUP = 0x10`、`:90` = 默认 `myFlags` 含 `IS_DISABLE_GROUP_IF_EMPTY`、`:727-737` 罩住 `isPopupGroup`/`setPopupGroup`、`:755-779` 罩住 hide/disable 两组访问器（详见 §9 待决项 2 第三条）。⇒ `searchable` 之所以还是推测，是因为"哪些动作进 SE 候选"这件事本身没有从描述符里逐条读出来，与 `Presentation.java` 可得性无关。
- 第 10 槽（界面写 `Git(G)`）的真实组 id **已钉死**：**`VcsGroups`**，不是先前推的 `Vcs.Import`。证据：`plugins/platform-vcs-plugin/lib/modules/intellij.platform.vcs.impl.jar::META-INF/VcsActions.xml:90` 声明 `<group id="VcsGroups" class="...VcsGroupsActionGroup" popup="true">`，其内部 `:122` 写 `<add-to-group group-id="MainMenu" anchor="after" relative-to-action="ToolsMenu"/>`（缩进 6 空格，属 `VcsGroups` 之子，故被挂进菜单栏的是 `VcsGroups` 本体）；`Vcs.Import` 只是它内部 `:119` 的深子组，先前把"表里出现过的 Vcs.* 组"当成了 MainMenu 成员。同内容副本另见 `platform-vcs-plugin.jar::META-INF/plugin.xml:511,538`。抄表那一格已按实测 id 改名（`catalog.rs:237` 与 §4.1 表同步为 `VcsGroups`，12·4 表体下移后重核），它仍是 `placeholder`——**组名对了不等于内容抄了**，子项照旧待后续切片逐组补。
- 顺带把顶层栏的装配机制钉清了（先前只钉了子项清单）：平台 `MainMenu` 直接子项 **7** 个，其中 `Tools` 那一格是 `<reference ref="ToolsMenu"/>`（克隆 `:614` / jar `:634`），本体声明在 `lib/intellij.clion.main.nolang.jar::META-INF/CLionPlugin.xml:6892`（`popup="true" compact="true"` class `IdeDependentActionGroup`）；而 `Run`/`Build`/`Code`/`Refactor` **不是** MainMenu 的子项，全靠带锚点的插入进来（`intellij.platform.ide.impl.jar`：`idea/ExecutionActions.xml:106` after `RefactoringMenu`、`:114` before `RunMenu`；`idea/LangActions.xml:334` after `GoToMenu`、`:394` after `CodeMenu`）。⇒ 我们这套"每个 place 一份静态子项表"缺 `anchor`/`relative-to` 这条插入缝，插件往别人菜单里挂东西依赖它；新出现的未译旋钮是 `compact`（`ViewMenu` 与 `ToolsMenu` 带）。取证全文与踩坑记录见 `.scratch/m5-research/slot10-and-popup-evidence.md`（不入库）。

## 12. 11·7 收官：三裁定落地（2026-12-16）

用户终审原话：「一选 c，二选 a，三选 c，基础设施要建好」。三条落地如下（提交见 git log 的 `切片 11·7`）：

1. **裁定 C（组不置灰）**：`carrier::to_menus` 的顶层 `Menu.disabled`（`src/action/carrier.rs:37`）与 `carrier::to_item` 的 `MenuItem::Submenu.disabled`（`:53`）都写死 `false`，叶子 `MenuItem::Action` 照旧 `disabled: !enabled`（`:62`）。内核 `Node::Submenu.enabled` 与 `rules::group_enabled` 照留（载体不投影组级灰）。用例：`carrier.rs` 的 `an_empty_top_group_projects_kept_and_never_greyed`（:438，12·5 重核）断空顶层组照画、不置灰；`a_nested_submenu_projects_to_a_submenu_item`（:378）翻转为组不灰 + 叶子第四层仍灰；`tree.rs:193` 用例改名 `an_empty_top_slot_is_kept_and_never_disappears`。
2. **2A（导出是二级菜单）**：11·7 时点代码零改动；`catalog.rs:21` 的注记按 `PlatformActions.xml:423-429` 结案（见 §8.1），**切片 12·3 已落地**——`FileExportGroup` 升为 `Member::Group`（子项 `ExportToHTML`，popup），与 `Print` 平级（`catalog.rs:201-208`）。
3. **3C（统一状态版本源）**：新增 `src/action/state.rs`——`ActionState { revision }`（`:12`，gpui `Global`）、`install`（`:19`）、`bump`（`:24`）；`app::init` 在 `action::install(cx)`（`src/app.rs:90`）之后调 `action::state::install(cx)`（`:91`）；`carrier::watch`（`src/action/carrier.rs:90`）以 `cx.observe_global::<ActionState>` 订阅版本号，变化即 `refresh`（`:99`）；`Workspace::new` 在 `install_bar`（`src/workspace.rs:114`）之后 `watch(...).detach()`（`:116`）；首个生产 bump 点是 dock `DockEvent::LayoutChanged` 分支（`src/workspace.rs:79`）。用例：`state.rs` 3 条 + `carrier.rs` 的 `watch_recomputes_the_snapshot_after_a_state_bump`（`:467`，12·5 重核）。

测试数 11·6 收官 158 项 → **11·7 收官 163 项**（`state.rs` 3 条、`carrier.rs` 2 条）。三门禁与提交见 `PLAN.md` 切片 11 小节。


## 13. 切片 12 收官：命令面板与抄表补齐（2026-12-16）

五棒全部落地，每棒一个提交（提交链见 `PLAN.md`「切片 12 收官」与 `.superpowers` 台账）：

- **12·1 `search.rs` 打分内核**：spec §7 规则表逐条译进纯函数——`calcMatchingDegree` 的 rank + 非组动作 +1、`getRank` 的剥尾 `...` 三档、`compareWeights` 七腿、`Place::ActionSearch` 候选收集。内核（`present`/`tree`）零改动，`search.rs` 是新增的只读消费口。
- **12·2 `palette.rs` 宿主**：预排序候选喂 kit `CommandState` 并关掉库内 `filterable`（面板喂的就是筛完的）；`GotoAction` 绑 `Ctrl+Shift+A`（`keymap.rs:48-51`），动作与开窗分家（`workspace.rs:244-250`）。裁定 R1：确认后**先关浮层再派发**——浮层与 Workspace 视图子树是兄弟，动作冒泡不到视图根的 `on_action`；这条已写进 `CONVENTIONS.md` 决策记录，后面所有宿主都要踩。
- **12·3 导出升二级菜单（2A 结案）**：`FileExportGroup` 升 `Member::Group` + `ExportToHTML` 入表（`catalog.rs:201-208`，bundle 键 `action.ExportToHTML.MainMenu.text` 实测串）。
- **12·4 `unverified:` 抄表补齐**：四处钉真 id——`NewElementMenu`、`CMake.CreateLists`、`LocalHistory`、`SaveFileAsTemplate`（位集 `MENU_ONLY`→`MENU_SEARCH` 重判，该 action 无 `searchable="false"`）；标题沿用 spec §8.1 实测串。前缀计数见 §11（14 处）。
- **12·5 文档同步**：本节与 §6/§7/§8.1/§9/§10/§11/§12 的结案口径与锚点重核、`CONVENTIONS.md` 模块树与决策记录、`PLAN.md` M5 收官。

测试数 11·7 收官 163 项 → **切片 12 收官 180 项**（`search.rs` 打分与比较器、`palette.rs` 宿主与过滤钉、`catalog.rs` 钉 id 后的期望更正）。三门禁全绿。

**缺什么（后续施工面，按依赖排序）**：

1. **图标位**（R2）：面板行首图标不渲染；平台行有图标、`OwnedMenuItem::Action` 无 icon 字段——做汉堡/工具栏载体或换面板组件时一并补。
2. **TopHitProvider 命令表**（R3）：`/` 前缀=命令域，平台 `SearchTopHitProvider.kt:18` 只有一张命令表；keyide 没有命令域，带 `/` 的查询恒空集。等有第一批"可执行命令"（如 dock 开合）时接。
3. **SE 全量**：多 contributor、tab 体系、双击 Shift 手势、100ms 防抖（R5）、多 contributor 上限 15。CLion 自有 contributor 为 0，无对拍对象（§10）。
4. **可编辑键位**：`keymap.rs` 的用户差量表（平台 `<config>/keymaps/<名>.xml` 差量语义）+ `use-shortcut-of` 孪生消歧（§10）。
5. **组名同义词**（`synonyms` 空表）：CLion 描述符 51 条 `<synonym>`，抄表顺手补。
6. **10 个占位顶层组的子项抄表**：逐组进行时顺手摘 `unverified:` 前缀（§10 不做一）；`searchable` 子项清单仍属推测（§11）。
7. **二级弹层的相对位移**（§8 缺口 2）：汉堡载体与子菜单弹层共用。
8. **端到端钉缺口（测试覆盖，非功能缺口）**：R1 确认链（键击 → 弹层 → 确认 → 先关窗再派发全链）与 `Palette::open` 的 `open_dialog` 路径暂无 headless 覆盖——面板测试走 `add_window_view(Palette::new)` 夹具，绕开了生产入口；on_query notify 闭环的真输入路径钉（`ScopedWindow::input` 需 Root/聚焦夹具）同缺。12·2 复审裁定记档，接 SE 全量或真窗口验收时一并补。
