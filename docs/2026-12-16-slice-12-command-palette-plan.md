# 切片 12（M5 收尾：命令面板 + 抄表补齐）实现计划

> **给执行的 agent：** REQUIRED SUB-SKILL: 用 superpowers:subagent-driven-development（或 superpowers:executing-plans）逐任务实现本计划。步骤用 checkbox（`- [ ]`）跟踪。

**Goal:** 落地 spec §7 命令面板（打分内核 + `Ctrl+Shift+A` 宿主），结掉 2A（「导出」升二级菜单），并把 4 处 `unverified:` 抄表钉成真实 id。

**Architecture:** 沿用切片 11 的单向分层：`catalog` + `plugin::Registry` → `ActionRegistry` → `tree(Place, cx)` → 载体。本切片在 `tree` 之上新增两条只读消费口：`action::search`（纯函数：摊平候选、打分、排序）与 `action::palette`（kit `CommandState` 宿主，把 `search` 的结果**预排序后**喂给外壳并关掉库内过滤）。内核（`catalog`/`tree`/`carrier`/`views`）不为面板改一行——除 `keymap.rs` 加一条绑定与 `shortcut_text`、`catalog.rs` 加一条 `shortcut_only` 登记。

**Tech Stack:** Rust 2021、gpui-kit（path 依赖 `D:/Users/ASUS/ZCodeProject/gpui-kit`，HEAD=v1.0.0，**只读**）、`cargo` 1.100.0。

**Spec:** `docs/2026-12-16-m5-action-layer-design.md`（§7 命令面板、§8.1 2A 结案、§9 切片 12 待决项、§11 `unverified:` 台账）

## Global Constraints

逐条继承 `docs/2026-12-16-slice-11-m5-action-layer-plan.md` 的 Global Constraints，本切片再补：

- 只 `git add` 本任务触碰的文件，**禁止 `git add -A` / `git add .`**；`.scratch/`、`local-data/`、任何凭据文件不入库。
- 依赖库 `D:/Users/ASUS/ZCodeProject/gpui-kit` **一行都不许改**；库缺旋钮就停下报告，不许静默自绘、不许绕过。
- 永不 `push`、永不 `--amend`、永不 rebase；每个任务一次本地提交，消息 `<type>(keyide): <中文摘要>（切片 12·N）`。
- 所有 gpui 类型走 `gpui_kit::` 透传，零裸 `gpui::`；不许调用 `cx.clear_key_bindings()`。
- 标题 / 动作名 / 键串一律带出处，零自创词；出处写在本机 CLion 安装的中文 bundle（`plugins/localization-zh/lib/localization-zh.jar`）或 `_ref/intellij-community` 克隆时，锚点格式与既有注释一致。
- 注释纪律：默认不写注释；只在「为什么不是另一种写法」处写，且行号锚点必须自己开文件核到。
- **锚点中性**：任何带 `:NNN` 锚点引用的文件（`src/action/*.rs`、`src/app.rs`、`src/workspace.rs`、`src/plugin/mod.rs`、`src/dock/mod.rs`），改完之后必须全仓 grep 锚点并逐条修正到新的真实行号（含跨文件引用，如 `catalog.rs:102` 指 `mod.rs:125-131`）。改完跑：`grep -rn "现居 :\|\.rs:[0-9]" src docs CONVENTIONS.md PLAN.md` 逐条核。
- `_ref/intellij-community` 是 partial clone（`D:/Users/ASUS/ZCodeProject/_ref/`，仓库外）：禁止 `git grep`/`git log -S`/`git checkout`/`git sparse-checkout`/任何改动 index-HEAD-worktree 的操作；只准 `git ls-tree`（限定目录）定位 + `git show HEAD:<path>` 读取，不得往克隆里写。凡标 `gpui-0.3.0` 的锚点以 registry 副本为准：`D:/DevTools/rust/cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.3.0`。
- 断言的期望值从表里/实测串里数，**不从被测函数回算**。
- 三门禁（顺序不可换，全部 `rustup run 1.100.0`）：`cargo fmt --all -- --check` → `cargo clippy --all-targets -- -D warnings` → `cargo test`（binary crate，不带 `--lib`）。
- 本机 `python3` 是 WindowsApps 桩（exit 49）；用 `/d/Users/ASUS/python311/python`。打印中文前 `sys.stdout.reconfigure(encoding="utf-8")`。`rustfmt` 默认 `fn_call_width`=60：要单行钉行号的断言消息必须短（CJK 显示宽度按 2 算，可用 `node -e` 量）。
- 与用户交互全程中文；代码、路径、标识符、报错原文不翻译。临时文件写 `.scratch/`（已 gitignore）。

---

## 文件结构

| 文件 | 动作 | 职责 |
|---|---|---|
| `src/action/search.rs` | 新建 | 命令面板内核：把 `tree(Place::ActionSearch, cx)` 摊平成候选，按平台比较器打分排序截断。纯函数，零视图依赖。 |
| `src/action/palette.rs` | 新建 | `GotoAction` 动作 + `Palette` 视图（kit `CommandState` 宿主）：自绘行（命中高亮名 + 行内快捷键尾串 + 右侧组名），确认后关窗再派发。 |
| `src/action/mod.rs` | 改 | 两条 `pub mod`；其余不动。 |
| `src/action/keymap.rs` | 改 | 加 `("ctrl-shift-a", "GotoAction")` 一行；新增 `shortcut_text()`（键串 → `Ctrl+Shift+A` 展示形）。 |
| `src/action/catalog.rs` | 改 | 登记 `GotoAction`（`shortcut_only`）；2A：`FileExportGroup` 由 `Member::Action` 升 `Member::Group`，子项 `ExportToHTML`；4 处 `unverified:` 钉真 id。 |
| `src/action/carrier.rs` | 改（只改测试） | 2A 后文件组出现 1 条 `MenuItem::Submenu`，stub 计数与断言随之更正。 |
| `src/workspace.rs` | 改 | 持 `Entity<Palette>`，根 div 挂 `on_goto_action`。 |
| `docs/2026-12-16-m5-action-layer-design.md` | 改 | §7 落地注记、§9 待决项结案、§11 `unverified:` 重数、文末 §13 收官。 |
| `CONVENTIONS.md` / `PLAN.md` | 改 | 模块树加两文件、grep 口径、M5 剩余。 |

---

## 已核实的事实（实现时直接引用，不要再猜）

### 平台侧（`GotoActionModel.java`，行号已开原文核过）

- `calcMatchingDegree()` `:315-321`：`degree = getRank(text)`；`value instanceof ActionWrapper && !isGroupAction()` 才 `+1`。
- `getRank(text)` `:324-329`：`equalsIgnoreCase(trimEnd(text,"..."), pattern)` → 3；`startsWithIgnoreCase(text, pattern)` → 2；`containsIgnoreCase(text, pattern)` → 1；否则 0。注意 3 用的是**剥尾**后的串，2/1 用原串。
- `MatchedValue.compareWeights(o)` `:331-353`：degree 降 → `getTypeWeight(o) - getTypeWeight(value)` 升 → 两侧都是 ActionWrapper 时 `value1.compareWeights(value2)` → 文本长度升 → OptionDescription → `o.hashCode() - hashCode()`。
- `getTypeWeight(value)` `:355-367`：ActionWrapper 可用（`isAvailable()` = `isEnabledAndVisible()`）→ 0，否则 → 2；OptionDescription → 1/3（本期不做）。
- `ActionWrapper.compareWeights(o)` `:634-654`：`myMode.compareTo(o.getMode())` 升 → `compare(trimEnd(myText,"..."), trimEnd(oText,"..."), ignoreCase=true)` → 原文长度升 → `Comparing.compare(myGroupMapping, o.myGroupMapping)` → description → 类 hash → 实例 hash。
- `actionMatches(pattern, matcher, action)` `:521-561`：域优先级 text(NAME) → synonyms(SYNONYM) → description(DESCRIPTION) → group 名拼串(GROUP)。`MatchMode` 声明序：NONE(0) INTENTION(1) NAME(2) DESCRIPTION(3) GROUP(4) NON_MENU(5) SYNONYM(6) ⇒ **NAME 排在 GROUP 前**。
- `GroupMapping.appendGroupName`：只有 popup 组且组名非空白才拼接，`prefix.isEmpty() ? groupName : prefix + " | " + groupName`。
- `/` 前缀 = 命令：`SearchTopHitProvider.kt:18` `getTopHitAccelerator(): String = "/"`。
- 列表上限 30（单 contributor）/ 15（多 contributor）、重建防抖 100ms：`SearchEverywhereUI.java:216-217, 909`。
- 行式（`GotoActionListCellRenderer` `:710-810`）：图标 + `appendWithColoredMatches(name)` + `" " + shortcutText`（`STYLE_SMALLER | STYLE_BOLD`，颜色 = `groupFg`）+ 右侧组名 JLabel（`inactiveTextColor`）。快捷键串来自 `KeymapUtil.getPreferredShortcutText(...)`。
- 高亮差形：`appendWithColoredMatches` `:947-973` **只对当前选中行**、且**只高亮第 1 次出现**。

### 本机 CLion 中文 bundle（`plugins/localization-zh/lib/localization-zh.jar`，键名逐字）

- `messages/ActionsBundle.properties`：`action.GotoAction.text=查找操作(_F)…`、`action.GotoAction.description=通过名称快速导航到操作`、`action.ExportToHTML.text=将文件或选区导出到 HTML(_H)…`、`action.ExportToHTML.MainMenu.text=将文件或选区导出到 HTML(_H)…`。
- `messages/LocalHistoryBundle.properties`：`group.LocalHistory.text=本地历史记录(_H)`。
- `messages/CMakeCLionBundle.properties`：`action.CMake.CreateLists.text=创建 CMakeLists.txt`。
- 全 jar 无任何键的值是「本地历史记录(U)」——实测串与 bundle 助记符不一致，见裁定 R9。

### 平台 XML 里钉到的真实 id（切片 12·4 用）

| 现 id | 真 id | 出处 |
|---|---|---|
| `unverified:新建(N)` | `NewElementMenu` | `intellij.clion.ide.core.jar::intellij.clion.ide.core.xml:48-51`：`<group id="NewElementMenu" class="com.intellij.ide.actions.NewActionGroup" popup="true"/>` + `<add-to-group group-id="FileOpenGroup" anchor="first"/>`；文本键 `group.NewElementMenu.text=新建(_N)` |
| `unverified:创建 CMakeLists.txt` | `CMake.CreateLists` | `cmake.jar::META-INF/plugin.xml:682-684` 声明，`:358-379` 经 `CMake.GeneralProjectActionsGroup` → `CMake.FileMenu` 挂 `FileMenu`（`anchor=after relative-to-action=FileMainSettingsGroup`） |
| `unverified:本地历史记录(U)` | `LocalHistory` | `CLionPlugin.xml:536-570`：`<group id="LocalHistory" popup="true">` :556，`LocalHistory.MainMenuGroup` :565-570 经 `<add-to-group group-id="FileMenu" relative-to-action="SaveAll" anchor="before"/>` :569 挂入 |
| `unverified:将文件另存为模板(L)…` | `SaveFileAsTemplate` | `intellij.platform.lang.impl.jar::intellij.platform.lang.impl.actions.xml:27` 声明；`idea/LangActions.xml:70-72` `<reference ref="SaveFileAsTemplate">` add-to-group `FileMenu anchor=after relative-to-action=FileOtherSettingsGroup`。**该 action 无 `searchable="false"`** ⇒ 位集从 `MENU_ONLY` 改 `MENU_SEARCH` |
| `unverified:整组待抄` | 无真 id | 10 个占位顶层组共用的**自有**占位行「（成员待抄）」，不是平台行 ⇒ 前缀保留，缺口照记 |
| 2A 子项 | `ExportToHTML` | `intellij.platform.lang.impl.jar::intellij.platform.lang.impl.actions.xml:341`、`CLionPlugin.xml:4658-4660`（带 `<override-text place="MainMenu"/>`）；容器 `idea/PlatformActions.xml:423-433` `PrintExportGroup` = `<separator/>` + `FileExportGroup`(popup, 唯一子项 `ExportToHTML`) + `Print` |

### kit 侧（`crates/component/src/`，只读；已开文件核过）

- `Command::new(&Entity<CommandState>)` → `.item/.items(impl IntoIterator<Item=CommandItem>)/.separator/.searchable(bool)/.filterable(bool)/.highlight_matches(bool)/.on_query(Fn(&str,&mut Window,&mut App))/.on_confirm(Fn(IndexPath,&mut Window,&mut App))/.placeholder(impl Into<SharedString>)/.empty(Fn(&CommandState,&mut Window,&mut App)->E)/.max_h(impl Into<DefiniteLength>)/.bordered(bool)/.header/.footer`；`impl Styled`、`impl Sizable`。默认 `max_h` = `rems(18.75)` = 300px。
- `CommandItem::new().label(impl Into<SharedString>).keywords(...).icon(...).action(Box<dyn Action>).checked(bool).disabled(bool).child(builder: Fn(&mut Window,&mut App)->E)`；`is_disabled()`、`label_text()` 可读；`same_layout` 对 `content.is_some()` 的行恒 false。
- `CommandState` 公开面只有：`new(&mut Window,&mut Context<Self>)`、`query(&self,&App)->SharedString`、`set_query(impl Into<SharedString>,&mut Window,&mut Context<Self>)`、`selected_index()`、`set_selected_index(...)`、`matched_count()`、`focus(&self,&mut Window,&mut App)`、`set_loading(bool,&mut Window,&mut Context<Self>)`、`is_loading()`。**没有公开 setter 灌条目**——条目只能随 `Command` 元素每次渲染重装。
- `filterable(false)` 语义（`command.rs:131` 文档）：外部已经按查询答过时关掉库内过滤，所有传入条目保持可见，query 变化仍走 `on_query`，且高亮交回第一项而不是本地文本匹配。
- `Confirm`：`disabled` 项直接 return；取 `item.action` 先 `window.dispatch_action(action, cx)`，再 `window.defer(cx, on_confirm(index_path, ...))`。**不确认时把 `.action()` 留空即可只走 `on_confirm`**（见 R1）。
- `Escape`：`on_action_cancel` `state.rs:690-703`——query 非空时先清空并 return，之后 `cx.propagate()` 交给 Dialog 的 `close_on_escape` ⇒ 宿主**不要**自己接 Cancel。
- 行渲染：`item.content.is_some()` ⇒ `item_binding` 返回 `None`（默认 Kbd 尾槽不画），行内容完全由 `.child()` 自绘；外层 `item_row` 已给 `px_2 py_1p5 text_sm rounded` 与选中底色 `accent`。
- `IndexPath { pub section: usize, pub row: usize, pub column: usize }`；`row` 就是 matched 序（`update_matches` 里 Item 的 `IndexPath::new(item_ix).section(0)`）。
- `window.open_dialog(cx, |dialog, window, cx| dialog.close_button(false).p_0().content(|content, window, cx| ...))` / `window.close_dialog(cx)` / `window.defer(cx, f)`：均在 `gpui_kit::component::WindowExt`（`root.rs:535`、`window_ext.rs:75-112`）。`Entity<T: Render>` 可直接作 `.child()`（`workspace.rs:291` 已这么用）。
- `gpui_kit::component::label`：`Label::new(text)`（`#[track_caller]` 默认 id ⇒ 循环里必须 `.id(...)` 唯一化）、`.id(impl Into<ElementId>)`、`.highlights(impl Into<HighlightsMatch>)`；`HighlightsMatch::{Prefix, Full}`，`From<&str>/From<String>/From<SharedString>` → `Full`（**所有**大小写不敏感出现，色 `theme().blue`）。库内 `highlight_matches` 是 `pub(crate)`，调不到。
- `IconName`（`icon.rs:22` 宏生成的 `#[non_exhaustive]` enum）**没有** `FromStr`/字符串构造 ⇒ `Entry.icon: Option<SharedString>` 这个名字串暂时无法变成图标（见 R2）。

---

## 裁定记录（控制者已定，实现者照做并在报告里回执）

- **R1 确认后派发，不靠浮层冒泡。** 对话框浮层在 kit `Root` 里与 Workspace 视图子树是兄弟，`FocusToolWindow` 的 handler 挂在 `workspace.rs` 根 div 上，从浮层内冒泡**冒不到**。所以条目**不带** `.action()`；`on_confirm` 里按 `IndexPath::row` 取回候选，先 `window.close_dialog(cx)`（kit 会把焦点还给开窗前的节点），再 `window.defer(cx, …window.dispatch_action(action, cx))`。平台语义一致：`GotoAction` 是把动作交给主窗口的 data context，不是交给弹出层。
- **R2 图标位暂不渲染。** `Entry.icon` 是图标名字符串，kit `IconName` 无字符串构造；本切片不造映射表（那会是 21 条无出处的自创对应）。行式先做「名称 + 行内快捷键 + 右侧组名」三段，图标作为已登记缺口写进 spec §13 与 PLAN。
- **R3 `/` 前缀 = 命令模式，本期恒空。** keyide 至今没有任何 TopHitProvider/命令缩写表（`ActionsTopHitProvider` 的 17 行 `{"op","open ","OpenFile"}` 矩阵未译）。`search` 见到 `/` 前缀直接返回空，面板落空态；测试钉 `/文件`、`/op`、`/` 三种输入全空，接入点留在 `search` 的参数缝上。
- **R4 组动作 +1 的差形。** `Entry` 没有「这是 ActionGroup」的位，故本平台 `!isGroupAction()` 的 `+1` 对我们全体候选一致；差别只体现在「组名行与动作行同 rank 时平台让动作先行」，代码里注一句，不伪造位。
- **R5 不做 100ms 防抖。** 本期候选全在内存、无异步贡献者，`on_query` 同步重算即可；平台防抖是为异步 contributor 让路（`SearchEverywhereUI.java:909`），登记为差形。
- **R6 上限 30**（单 contributor，`SearchEverywhereUI.java:216-217`）。
- **R7 平局破法用 id，不用 hashCode。** 平台末尾是 `o.hashCode() - hashCode()` / 类 hash / 实例 hash，进程内不稳定；我们改用 `ActionId` 升序做最后一道，确定性可测，注为差形。
- **R8 高亮差形。** 平台只高亮选中行的首次出现；我们用公共 `Label::highlights`（全行、全次、`theme().blue`），与 kit 默认行一致。差形记进注释与 spec §13。
- **R9 实测串优先。** `LocalHistory` 的标题继续用 spec §8.1 实测的「本地历史记录(U)」，不改成 bundle 的「本地历史记录(_H)」——本仓库的界面文案口径是实测串，bundle 只作 id 与助记符的证据；差异在注释里写明。
- **R10 `GotoAction` 用 `Entry::shortcut_only`。** 平台上 `GotoAction` 挂在 `Other.KeymapGroup`（`$default.xml:270-272` control shift A），不在菜单栏 ⇒ 不占 `MainMenu`/`ActionSearch` 位集，只占键位。

---

## Task 12·1: `src/action/search.rs` —— 打分内核（纯函数）

**Files:**
- Create: `src/action/search.rs`
- Modify: `src/action/mod.rs`（在 `pub mod rules;` 之前加 `pub mod search;`——按字母序 carrier/catalog/keymap/**search**/state/tree/views 会插在 `rules` 与 `state` 之间；以现文件实际顺序为准）
- Test: `src/action/search.rs` 内 `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: `crate::action::{ActionId, Place, tree::{self, Node}}`、`crate::action::ActionRegistry`、`crate::plugin::Registry`
- Produces:
  - `pub const LIMIT: usize`、`pub const COMMAND_PREFIX: char`
  - `pub enum Mode { Name, Group }`（派生 `PartialOrd/Ord`，`Name < Group`）
  - `pub struct Candidate { pub id: ActionId, pub title: SharedString, pub group: SharedString, pub icon: Option<SharedString>, pub enabled: bool }`
  - `pub fn candidates(cx: &App) -> Vec<Candidate>`
  - `pub fn search(query: &str, candidates: &[Candidate]) -> Vec<&Candidate>`

- [ ] **Step 1：写失败测试**（表驱动，期望值从上面的平台规则手算，不从实现回算）

覆盖至少这 8 条：

1. `rank` 四档：`"全部保存(S)"` 对 `"全部保存(S)"` → 3；`"全部保存"` 对 `"全部"` → 2；`"查找操作"` 对 `"找操"` → 1；无交集 → 0；`"退出(X)..."` 对 `"退出(X)"` → 3（剥尾 `...`）。
2. degree = rank + 1（R4：全体一致）。
3. weight：`enabled=true` → 0，`enabled=false` → 2。
4. 排序主序：degree 降 → weight 升（同 rank 时可用动作压过不可用）。
5. 同级内 Name 压过 Group（`MatchMode` 声明序）。
6. 全平局时的兜底链：文本忽略大小写升 → 原文长度升 → 组名升 → `ActionId` 升（R7）。
7. 空查询：全体入选（`starts_with("")` 恒真 ⇒ rank 2），可用在前，其余按文本序。
8. `LIMIT`：喂 35 条候选，返回恰 30 条，且是排序后的前 30。
9. `/` 前缀（R3）：`"/文件"`、`"/op"`、`"/"` 三种查询都返回空。
10. `candidates()` 结构（用 `crate::action::install(cx)` 起全量注册表，写法照 `src/action/carrier.rs` 现有测试）：
    - 同一 id 在多个占位组里出现（`unverified:整组待抄` 在 10 个顶层组）只留**首次**出现，组名取自首次路径（「编辑(E)」）。
    - popup 组链以 `" | "` 连接：Task 12·3 之后 `ExportToHTML` 的组名应是 `"文件(F) | 导出"`；12·1 阶段先钉一条现存 popup 链（如 `RecentProjectListGroup` 的组名 `"文件(F)"`）。
    - 总数 28 = 19 条 `MENU_SEARCH` stub（21 条表行 − 2 条 `MENU_ONLY`）+ 9 条 `Activate*`（kit 的 2 条 `shortcut_only` 位集为空，不进候选）。**这个数字要在注释里写明怎么数出来的。**

- [ ] **Step 2：跑测试确认失败**（`rustup run 1.100.0 cargo test search` 应报模块不存在/未定义）

- [ ] **Step 3：实现**

骨架（标识符与常量名照抄；实现者按编译反馈微调）：

```rust
//! 命令面板的打分与排序内核（spec §7）。纯函数、零视图依赖：面板只管
//! 把这里排好序的结果喂给 kit `CommandState` 并关掉库内过滤。

use std::cmp::Ordering;
use std::collections::HashSet;

use gpui_kit::{App, SharedString};

use crate::action::{ActionId, Place, tree};

/// 单 contributor 的列表上限（`SearchEverywhereUI.java:216-217`）。
pub const LIMIT: usize = 30;

/// `/` = 命令前缀（`SearchTopHitProvider.kt:18`）。
pub const COMMAND_PREFIX: char = '/';

/// 命中域，只两档（`GotoActionModel.java:521-561` 的 `MatchMode`：
/// NAME 的声明序在 GROUP 之前，其余档本期无数据）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mode {
    Name,
    Group,
}

/// 一条候选：`tree(Place::ActionSearch)` 摊平出来的一个动作行。
pub struct Candidate {
    pub id: ActionId,
    pub title: SharedString,
    /// popup 组链，以 `" | "` 连接（`GroupMapping.appendGroupName`）。
    pub group: SharedString,
    pub icon: Option<SharedString>,
    pub enabled: bool,
}

/// 摊平 + 去重（同一 id 取首次出现，平台 `myActionGroups` 也是 first-wins）。
pub fn candidates(cx: &App) -> Vec<Candidate> { … }

fn walk(nodes: &[tree::Node], path: &mut Vec<SharedString>, seen: &mut HashSet<ActionId>, out: &mut Vec<Candidate>) { … }

/// `GotoActionModel.java:324-329`。`3` 用剥掉尾巴 `...` 的串比，`2/1` 用原串。
fn rank(text: &str, pattern: &str) -> u8 { … }

/// `:315-321` + R4。
fn degree(candidate: &Candidate, pattern: &str) -> u8 { … }

/// `:355-367`，本期只有 0 与 2 两档。
fn weight(candidate: &Candidate) -> u8 { … }

/// `:521-561` 的两档版：名字命中 → `Name`；否则组名拼串命中 → `Group`；都不中 → 剔除。
fn mode(candidate: &Candidate, pattern: &str) -> Option<Mode> { … }

/// `:331-353` + `:634-654` 的合并链，末档换 id（R7）。
fn compare(a: &Ranked, b: &Ranked) -> Ordering { … }

pub fn search(query: &str, candidates: &[Candidate]) -> Vec<&Candidate> { … }
```

要点：
- 大小写不敏感统一走 `to_lowercase()`（`str` 无 `equalsIgnoreCase`）；「忽略尾部 `...`」用 `strip_suffix("...")` 而不是 `trim_end_matches("...")`（后者会连剥多次）。
- `candidates()` 只读：`tree::tree(Place::ActionSearch, cx)` 的返回按 `Node::{Item, Submenu, Separator}` 分派；`Submenu` 进 `path`、递归、出 `path`；`Separator` 跳过。
- `search()` 开头先判 `query.starts_with(COMMAND_PREFIX)` → 返回空（R3，注释里点名"本期无 TopHitProvider 命令表"）；否则 `mode()` 过滤 → `Ranked{candidate, degree, weight, mode}` → `sort_by(compare)` → `truncate(LIMIT)`。

- [ ] **Step 4：跑测试确认通过**，再跑三门禁（`fmt` / `clippy -D warnings` / `test`）。
- [ ] **Step 5：锚点修正**——`mod.rs` 加了一行，`mod.rs:27` 之后的所有裸行号锚点全部 +1（至少 `catalog.rs:102` 指的 `mod.rs:125-131`、`catalog.rs:347/:377` 的「现居 :296」、`views.rs:258` 的 `:120`、`views.rs:262` 的 `:261-273`/`:272`、`tree.rs` 顶部注释的 `mod.rs:54`、以及 CONVENTIONS.md 里若有 `mod.rs:NN` 引用）。逐条开文件核到再改。
- [ ] **Step 6：提交**

```bash
git add src/action/search.rs src/action/mod.rs src/action/catalog.rs src/action/views.rs src/action/tree.rs CONVENTIONS.md
git commit -m "feat(keyide): 命令面板打分内核（切片 12·1）"
```
（只 add 真实改动过的文件；上面是预期清单。）

---

## Task 12·2: 命令面板宿主与 `Ctrl+Shift+A`

**Files:**
- Create: `src/action/palette.rs`
- Modify: `src/action/mod.rs`（`pub mod palette;`）、`src/action/keymap.rs`（绑定行 + `shortcut_text`）、`src/action/catalog.rs`（`GotoAction` 登记）、`src/workspace.rs`（字段 + `on_action`）
- Test: `src/action/palette.rs`、`src/action/keymap.rs` 内测试

**Interfaces:**
- Consumes: `search::{search, candidates, Candidate}`、`crate::action::{ActionRegistry, Entry, Kind, Place}`、`crate::action::catalog::MENU_SEARCH`
- Produces:
  - `pub struct GotoAction;`（`#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)] #[action(namespace = action, no_json)]`，写法照 `src/dock/mod.rs` 的 `FocusToolWindow`）
  - `pub struct Palette` + `Palette::new(&mut Window, &mut Context<Self>) -> Self` + `Palette::open(&Entity<Palette>, &mut Window, &mut App)`
  - `crate::action::keymap::shortcut_text(action: &str) -> Option<SharedString>`

- [ ] **Step 1：`keymap.rs`**——`bindings()` 末尾加 `("ctrl-shift-a", "GotoAction")`；把测试 `the_table_is_exactly_those_five_slots` 改名 `the_table_is_exactly_those_six_slots` 并补第 6 行期望（期望串从表里数）。新增：

```rust
/// spec §7 的行内快捷键尾串：把键表里的 `"ctrl-shift-a"` 排成 `"Ctrl+Shift+A"`。
/// 同一动作多条绑定取第一条（要确定性，与 `views::mnemonic` 取最小值同因）。
pub fn shortcut_text(action: &str) -> Option<SharedString>
```
映射：`ctrl→Ctrl`、`alt→Alt`、`shift→Shift`、`meta→Meta`、`escape→Esc`、`space→Space`、`tab→Tab`、`enter→Enter`，其余词首字母大写（`f12→F12`、`w→W`、`1→1`），以 `+` 连接。测试钉：`alt-1→"Alt+1"`、`alt-f12→"Alt+F12"`、`shift-escape→"Shift+Esc"`、`ctrl-w→"Ctrl+W"`、`ctrl-shift-a→"Ctrl+Shift+A"`、未登记的动作 → `None`。

- [ ] **Step 2：`catalog.rs`**——在两条 kit `shortcut_only` 之后追加：

```rust
out.push((
    id("GotoAction"),
    Entry::shortcut_only("查找操作(F)…", || Box::new(crate::action::palette::GotoAction)),
));
```
注释里钉两处出处：`localization-zh.jar::messages/ActionsBundle.properties` 的 `action.GotoAction.text=查找操作(_F)…`（按本仓库惯例把助记符 `_F` 写成 `(F)`）与 `$default.xml:270-272` 的 `control shift A`；并写明 R10（不进位集，故面板里看不到「查找操作」自己这一行，与平台一致）。

- [ ] **Step 3：`palette.rs` 的失败测试**（先写测试）
  - `rows` 是纯的：`fn rows(query: &str, candidates: &[Candidate], cx: &App) -> Vec<CommandItem>`（或等价签名），断言：
    - 第一项的 `label_text()` 是可用面板的标题（空查询时 weight 0 压过 2，`sort` 后首个来自 9 条 `Activate*`；期望串取自 `src/plugins/*.rs` 的实际 title，不要现算）。
    - stub 行 `is_disabled() == true`。
    - 每行都有自绘 `content`（无法直接读，退而断 `label_text()` 与 `is_disabled()` 成对存在即可，别为测试加公开口）。
  - `action_for`：`ActivateTerminalToolWindow` → `Some`（Live）；`OpenFile`（stub）→ `None`。这是 R1 的根据：不可用行既不派发也不确认。
  - `#[gpui_kit::test] fn a_query_change_rerenders_the_rows`：`cx.update(crate::app::init)` 起全量；建 `Palette`；把 query 设成 `"终端"` 后渲染（`window.draw(cx)`），断言 `matched_count() == 1`；再把 query 设成 `"/"`，断言 `matched_count() == 0`（R3）。用 kit 测试里现成的 `cx.add_window_view` / `TestAppContext` 写法（参考 `src/views.rs` 与 kit `command/state.rs` 的测试夹具）。

- [ ] **Step 4：`palette.rs` 实现**

结构（照 kit story 的"外部搜索"范式 `crates/story/src/stories/command_story.rs:375-447`，浮层内容挂 `Entity<Palette>` 而不是每次重建闭包——这样 `cx.notify()` 一定让条目重算）：

```rust
pub struct Palette {
    state: Entity<CommandState>,
}

impl Palette {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self { … }

    /// 打开面板：先把上一次的 query 清掉，再开浮层，最后 `defer` 把焦点交给输入框。
    pub fn open(this: &Entity<Palette>, window: &mut Window, cx: &mut App) {
        this.update(cx, |this, cx| {
            this.state.update(cx, |state, cx| {
                state.set_query("", window, cx);
                state.set_loading(false, window, cx);
            });
        });
        let palette = this.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let palette = palette.clone();
            dialog.close_button(false).p_0().content(move |content, _, _| content.child(palette.clone()))
        });
        let state = this.read(cx).state.clone();
        window.defer(cx, move |window, cx| state.read(cx).focus(window, cx));
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.state.read(cx).query(cx);
        let candidates = search::candidates(cx);
        let hits = search::search(&query, &candidates);
        Command::new(&self.state)
            .bordered(false)
            .filterable(false)          // 打分在 search 里做完了，打掉库内 lowercase-contains
            .placeholder("键入操作名称")
            .empty(|_, _, _| div().px_3().py_4().text_sm().child("没有匹配的操作"))
            .on_query({ /* 存下来并 notify，见下 */ })
            .on_confirm({ /* R1：关窗后 defer 派发 */ })
            .items(rows_from(&hits, &query, cx))
    }
}
```

- `on_query`：`let this = cx.entity(); move |query, _window, cx| { this.update(cx, |this, cx| { this.state … 不需要——query 已在 state 里；this 只需 cx.notify(); }) }`。即回调体只 `cx.notify()`（Palette 重渲染 → `Command` 重装 → 新条目）。
- `on_confirm`：`let this = cx.entity(); move |index, window, cx| { let Some(id) = this.read(cx).hit_id(index, cx) else { return; }; window.close_dialog(cx); let action = this.read(cx).action_for(&id, cx); if let Some(action) = action { window.defer(cx, move |window, cx| window.dispatch_action(action, cx)); } }`。
  - `hit_id` 用**当前 query 重新算一遍** `search` 再取 `index.row`（与渲染同源，避免模型与列表错位）；越界返回 `None`。
- `action_for(&ActionId, &App) -> Option<Box<dyn Action>>`：读 `ActionRegistry::global(cx).entry(id)`，`Kind::Live { make, .. } => Some(make())`，`Kind::Stub => None`（契约同 `carrier::real_action`，但不回落到 `Unimplemented`——不可用行压根不该确认）。
- 行自绘（spec §7 第 4 行）：

```rust
CommandItem::new()
    .label(title.clone())
    .disabled(!candidate.enabled)
    .child(move |_, cx| {
        h_flex().w_full().items_center().justify_between().gap_3()
            .child(
                h_flex().items_center().gap_2().min_w_0().overflow_hidden()
                    .child(Label::new(title.clone()).id(ElementId::Name(format!("palette-{title}").into())).highlights(query.clone()))
                    .when_some(shortcut.clone(), |this, hint| this.child(
                        div().flex_none().text_xs().font_bold().child(hint)))
            )
            .when(!group.is_empty(), |this| this.child(div().flex_none().text_sm().child(group.clone())))
    })
```
图标位按 R2 留空。快捷键尾串来自 `keymap::shortcut_text(candidate.id.as_str())`（**在构建条目时算好**，闭包只捕获字符串，别在 `child` 里读注册表）。

- [ ] **Step 5：`workspace.rs`**——`Workspace` 加字段 `palette: Entity<Palette>`；`new` 里在建完 `app_menu_bar` 之后 `let palette = cx.new(|cx| Palette::new(window, cx));`；根 div 上追加 `.on_action(cx.listener(Self::on_goto_action))`（紧跟既有 `.on_action(cx.listener(Self::on_focus_tool_window))`）；新 handler：

```rust
fn on_goto_action(&mut self, _: &palette::GotoAction, window: &mut Window, cx: &mut Context<Self>) {
    Palette::open(&self.palette, window, cx);
}
```

- [ ] **Step 6：跑测试 + 三门禁**；若有断言红，先怀疑期望值（期望从表里数），再怀疑实现。
- [ ] **Step 7：锚点修正**——`mod.rs` 再 +1 行、`catalog.rs` 加 3~4 行（`GotoAction` 登记）、`keymap.rs` 加行：把受影响锚点全部核到真实行号（`catalog.rs` 内部的 `entries()`/`top_level()` 行区间引用、`keymap.rs:18-49`/`:56-84`、别的文件对 `catalog.rs:NNN` 的引用、CONVENTIONS/PLAN/spec 里的行号）。
- [ ] **Step 8：提交** `git add src/action/{mod.rs,palette.rs,keymap.rs,catalog.rs} src/workspace.rs CONVENTIONS.md` → `feat(keyide): 命令面板宿主与 Ctrl+Shift+A（切片 12·2）`

---

## Task 12·3: 2A 结案——「导出」升为二级菜单

**Files:**
- Modify: `src/action/catalog.rs`、`src/action/carrier.rs`（测试）
- Test: 两个文件内既有测试的期望值更正

- [ ] **Step 1：stub 表新增一行**（紧跟 `("FileExportGroup", "导出", MENU_SEARCH)` 之后，保持与实测行序同构）：

```rust
("ExportToHTML", "将文件或选区导出到 HTML(H)…", MENU_SEARCH),
```
出处注释：`localization-zh.jar::messages/ActionsBundle.properties` 的 `action.ExportToHTML.MainMenu.text=将文件或选区导出到 HTML(_H)…`（`_H` 按本仓库惯例写作 `(H)`），容器见 `idea/PlatformActions.xml:423-433`。

- [ ] **Step 2：`top_level()` 里把 `Member::Action(id("FileExportGroup"))` 换成**

```rust
Member::Group(Group::new(
    id("FileExportGroup"),
    "导出",
    true,
    vec![Member::Action(id("ExportToHTML"))],
)),
```
与紧随其后的 `Member::Action(id("Print"))` 平级（`catalog.rs:21` 的 2A 结案注记就是这条的依据，改完把那句"切片 12 把…升成"的措辞改成已落地）。`FileExportGroup` 的 stub 行**保留**：平台它本身就是一个 ActionGroup 动作行（`isGroupAction()`），文本测试 `every_file_menu_row_carries_its_measured_text` 继续按 `present("FileExportGroup")` 取「导出」。

- [ ] **Step 3：更正受影响测试（期望值从表里数）**
  - `ids_are_unique_across_the_whole_table`：静态表条数 23 → 24（注释里"21 Stub + 2 条 kit"改 22 + 2；若 12·2 的 `GotoAction` 已落地则一并算进去）；装配后总数相应 +1。
  - `file_menu_rows_are_pinned_in_measured_order`：`rows()` 对 popup 子组 push 的是**组 id**，所以行序列里 `"FileExportGroup"` 位置不变——先跑一遍看实际，若与预测不符，用实测串（spec §8.1「[导出› 打印(P)…]」）判定谁对。
  - `every_file_menu_row_carries_its_measured_text`：新增行不在这 20 条里（它是子项），确认不受影响。
  - `two_searchable_false_rows_stay_out_of_the_command_palette`：本任务不动（12·4 才动）。
  - `only_the_two_flattened_containers_drop_their_popup_bit`：现在数的是**所有** `Member::Group` 子组；`FileExportGroup` 变成 popup 组后必须只数 `!child.popup` 的那两个（`FileOpenGroup`、`FileMainSettingsGroup`），否则 `len == 2` 与 title 断言会红。
  - `const FILE_MENU_ROW_COUNT: usize = 20` 不变（逻辑行数不变，「导出」仍占一行）。
  - `carrier.rs::the_projection_keeps_every_stub_disabled`：文件组投影现在含 1 条 `MenuItem::Submenu`；把「全不是 Submenu」的断言改成「恰 1 条 Submenu 且其标题是导出、子项 1 条且为灰」，`rows == 20` 保持，`greyed` 计数按顶层灰行重数（Submenu 自身不算灰行，因为 `to_item` 对子组走 `MenuItem::Submenu` 且 1C 已定"组不灰"）。`STUB_IDS` 加 `ExportToHTML`（21 → 22），`stub_texts.len()` 同步。`payloads.len()`/`surveyed` 按实际树重数后**手算**填。
- [ ] **Step 4：三门禁**（`cargo test` 全绿才算完；12·1 的候选总数 28 → 29，那条计数测试也要跟着改并更新注释里的数法）。
- [ ] **Step 5：锚点修正 + 提交** `feat(keyide): 导出升为二级菜单（切片 12·3）`

---

## Task 12·4: `unverified:` 抄表补齐

**Files:**
- Modify: `src/action/catalog.rs`（4 个 id + `SaveFileAsTemplate` 位集 + `MENU_ONLY` 文档注释）、受影响的 `src/action/*.rs` 测试期望、`docs/2026-12-16-m5-action-layer-design.md` §11

- [ ] **Step 1：改名**（标题一律沿用 spec §8.1 实测串，只换 id）：
  - `unverified:新建(N)` → `NewElementMenu`，标题 `新建(N)` 不变。
  - `unverified:创建 CMakeLists.txt` → `CMake.CreateLists`，标题 `创建 CMakeLists.txt` 不变。
  - `unverified:本地历史记录(U)` → `LocalHistory`，标题不变（R9）。
  - `unverified:将文件另存为模板(L)…` → `SaveFileAsTemplate`，标题不变，**位集 `MENU_ONLY` → `MENU_SEARCH`**（该 action 无 `searchable="false"`；原 `MENU_ONLY` 是按推测的 `FileSettingsGroup` 空容器给的）。
  - `unverified:整组待抄` → 保留原样（自有占位行，无真 id），注释里写明"平台无此行动作，是 10 个占位顶层组共用的合成行"。
  - 每处改动的注释里带上表「平台 XML 里钉到的真实 id」给出的出处。
- [ ] **Step 2：跟着位集走的测试全部更正**
  - `unverified_ids_are_always_stubs_never_bound`：`unverified:` 前缀只剩 `整组待抄`，测试语义照旧（前缀 ⇒ Stub），注释补一句"其余四处已在 12·4 钉真 id，仍是 Stub 行但不再带前缀"。
  - `two_searchable_false_rows_stay_out_of_the_command_palette`：列表缩到只剩 `"ExportImportGroup"`（改名并调整断言：`SaveFileAsTemplate` 现在要断它在 `ActionSearch` **可见**，与 `OpenFile` 同组）。
  - `file_menu_rows_are_pinned_in_measured_order` / `every_file_menu_row_carries_its_measured_text` / `carrier.rs::STUB_IDS` / `12·1` 的候选总数（29 → 30）等所有出现旧 id 字面量的地方，全仓 `grep -rn "unverified:" src docs` 逐条处理。
  - `MENU_ONLY` 上方的文档注释（`catalog.rs:39` 附近）：原文说"`unverified:将文件另存为模板(L)…` 对应推测 `:420` FileSettingsGroup、11·6 钉出真 id 后位集要重判"——重判已发生，改成结论口径并只留 `ExportImportGroup` 为例。
- [ ] **Step 3：重数台账**：`grep -o "unverified:" -r src | wc -l` 得到新计数（原 28），更新 spec §11 那句话与 PLAN 的对应行；把 §11 的"28 处"改成新数并列出剩余前缀清单。
- [ ] **Step 4：三门禁 + 锚点修正 + 提交** `refactor(keyide): 四处 unverified 抄表钉真 id（切片 12·4）`

---

## Task 12·5: 文档同步与收官

**Files:**
- Modify: `docs/2026-12-16-m5-action-layer-design.md`、`docs/2026-12-16-slice-12-command-palette-plan.md`（本文件，追加实施记录）、`CONVENTIONS.md`、`PLAN.md`

- [ ] spec §7：表格下补「12·1/12·2 落地」注记，逐条写明已抄与已登记的差形（R1 确认后派发、R2 图标位、R3 `/` 空表、R4 组动作 +1、R5 无防抖、R7 id 破平、R8 高亮）。
- [ ] spec §9 待决项第 1 条 → 结案；§8.1 2A 结案注记 → 指向已落地的 `catalog.rs` 行。
- [ ] spec §11 → `unverified:` 新计数 + 剩余清单；文末新增 `## 13. 切片 12 收官`（做了什么、缺什么：图标位、TopHitProvider 命令表、SE 全量、可编辑键位）。
- [ ] CONVENTIONS.md：模块树加 `src/action/search.rs`、`src/action/palette.rs` 两行并写职责；grep 口径补新文件；键位表从 5 条改 6 条；决策记录追加 R1（浮层不冒泡到视图根）——这条是后面所有宿主都要踩的点，必须成文。
- [ ] PLAN.md：M5 剩余清空（改写成"M5 已收官，缺口清单见 spec §13"）；文末 `### 切片 12 收官`。
- [ ] 三门禁复跑（文档改动也要跑，`fmt` 会碰 `//!` 注释）+ 提交 `docs(keyide): 同步切片 12 到规格与模块树（切片 12·5）`。

---

## 验收

- `Ctrl+Shift+A` 弹出面板，输入「终端」只剩 1 行且右侧显示「窗口(W)」（组名以实测为准，`search.rs:466` 钉住 `terminal.group == "窗口(W)"`；12·5 更正：原写「视图(V)」与实测不符），行尾显示 `Alt+F12`；回车 → 面板关闭且终端面板展开/聚焦（R1 链路，属 spec §13 第 8 条的手工项）。
- 输入 `/` 或 `/任何` → 空态。
- 灰行（未接线的 stub）仍在列表里、排在可用动作之后、确认无效。
- File 菜单里「导出」变成可展开二级菜单，子项「将文件或选区导出到 HTML(H)…」。
- `grep -rn "unverified:" src` 只剩 `整组待抄` 一个 id；spec §11 与之一致。
- 三门禁全绿，测试数从 163 起增，无既有测试被放宽成永真断言。

---

## 实施记录（2026-12-16，切片 12 收官）

五棒全部落地，测试 163 → **180**，三门禁全程全绿；提交链与每棒复审裁定见 `.superpowers/sdd/2026-12-16-slice-12-command-palette-plan/progress.md`（gitignored）与 `PLAN.md`「切片 12 收官」。

- 12·0 计划 `0e76585` → 12·1 打分内核 `259c98d`（修复 `37f1c3e`）→ 12·2 宿主 `7539fc8`（修复 `bfc0797`）→ 12·3 导出升二级菜单 `fa3e885`（修复 `a07f6dd`）→ 12·4 钉真 id `5d0d05c`（一词修复 `dd10b6e`）→ 12·5 文档同步（本提交）。
- 计划自身的两处偏差由控制者裁定：12·3 简报预测候选 28→29 与计划 :213 的 candidates() 分派规则矛盾（实测 28 正确，组行不进候选登记为 R4 同源差形）；12·5 的"键位表 5→6 条"文件归因写在 CONVENTIONS.md，实际该表在 spec §6——按实际落笔。
- 验收清单（本文件末尾）由实现与单测覆盖大部分；R1 确认链与 `Palette::open` 的 `open_dialog` 路径、on_query 真输入路径暂无 headless 端到端钉（需 Root/聚焦夹具，12·2 复审裁定记档）——缺口已记入 spec §13 第 8 条，真窗口验收属手工项。
