# 切片 11（M5 入口层）实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 给 keyide 装一个动作系统内核（id 主键 + 呈现纯函数 + 载体无关的成员树），并在它上面接第一个消费者——常驻菜单栏（43px 标题带里的一格）。

**Architecture:** 四层，依赖单向：`catalog`（抄来的表）+ `plugin::Registry`（面板注册表）→ `ActionRegistry`（id→Entry、顶层组树）→ `tree()`（按 `Place` 现算的 `Vec<Node>`，不含任何 kit 词汇）→ `carrier`（把 `Vec<Node>` 投成 kit `Vec<Menu>` 喂 `AppMenuBar`）。后期施工只增消费者或增表行，**内核与 `tree()` 不动**。

**Tech Stack:** Rust（`rustup run 1.100.0`）、gpui-kit（path 依赖，`gpui-pre` 后端）、gpui 0.3.0 动作/键位/`AppMenuBar` 原语，全部经 `gpui_kit::` 透传。

**Spec:** `docs/2026-12-16-m5-action-layer-design.md`（提交 `87289c8`）。本计划从 spec 论证，spec 是权威；对 spec 的落地修正见文末「对 spec 的修正」。

## Global Constraints

- 依赖库 `D:/Users/ASUS/ZCodeProject/gpui-kit`（HEAD = tag v1.0.0）**只读，一行都不许改**。库缺能力时的处理见 spec §9 的升级路径：停下报告，不许静默自绘。
- 所有 gpui 类型走 `gpui_kit::` 透传（`crates/kit/src/lib.rs:104-106` `pub use ::gpui::*`）；项目内**零裸 `gpui::` 引用**，不新增 gpui 直接依赖。
- 只 `git add` 本任务触碰的文件；**禁止 `git add -A`**。`keyide/.scratch/`、`local-data/`、任何凭据文件一律不入库。
- **不 `--amend`、不 rebase、不 push**（仓库无远程，永不 push）。提交规范：`<type>(keyide): <中文摘要>（切片 11·N）`。
- 三门禁每片必跑，顺序固定：`rustup run 1.100.0 cargo fmt --all -- --check` → `rustup run 1.100.0 cargo clippy --all-targets -- -D warnings` → `rustup run 1.100.0 cargo test`（起点 107 项全绿）。
- 标题、动作名、键串**一律带出处**（spec §4.1 / §6 / §8.1），**零自创词**；抄不来的行按 Task 2 Step 1 的 `unverified:` 规则登记，不许凭印象编 id。
- 呈现是纯函数：`present()` 必须 **O(1)**（spec §3）。慢数据一律"预先算好再登记"。
- **不许调用 `cx.clear_key_bindings()`**：gpui-kit 在 App 层自己绑了 20+ 处键（`crates/component/src/menu/app_menu_bar.rs:19-25` 的 escape/left/right、`input/base/state.rs:174`、`dialog.rs:95` 等），清了就把库的交互打掉。本片只做增量 `cx.bind_keys`。
- 本片故意留下**只写不读的缝**（`Entry::icon`、`Node` 的两个 `icon`）。keyide 是二进制 crate，`pub` 救不了未使用告警，三门禁的 `clippy -D warnings` 会直接拦下：按仓库既有做法（`src/plugin/mod.rs:49`）在这些字段上写 `#[allow(dead_code)]` + 一句"留给哪个消费者"，**不许为了过门禁把缝删掉**，也不许在模块级别一把 `#![allow(dead_code)]` 蒙过去。
- `_ref/intellij-community` 是 partial clone（位于 `D:/Users/ASUS/ZCodeProject/_ref/`，**不在项目目录内**）：禁止 `git grep` / `git log -S` / `git checkout` / `git sparse-checkout` / 任何改动 index-HEAD-worktree 的操作；只准 `ls-tree` 定位 + `git show HEAD:<path>` 读，不得往 clone 里写。
- 与用户交互全程中文；代码、路径、标识符、报错原文不翻译。临时文件写 D 盘。
- 不做未经提示的中断性操作（不杀不属于本任务的进程、不动用户已开窗口）。

## 载体裁定（待用户追认）

spec §3 顶部注记给了 A/B/C 三个载体选项，用户把裁定权交给了我（"你先出计划吧"）。**本计划按 B 起草：常驻菜单栏优先，汉堡推到切片 12。** 理由三条：① CLion 出厂默认与用户本机都是合并态（spec §2 第 7 条），常驻条有刚量到的几何可直接对拍（§8.1 全套：行高 26、分隔线块 3、图标槽 18、文本列 x≈32）；② kit 的 `AppMenuBar` 已经在库里把 12 条标题的横排、左右键移动、悬停切菜单都做完了，选 B 是复用，选 A 是自绘；③ 汉堡态缺参考图（§8 缺口 2 未结案，02-16-11 那张已证伪为工程部件下拉）。**执行 11·5 之前若用户改判 A，内核 11·1..11·4 与 `tree()` 一行都不用改**——这正是本计划的结构验收点。

## 后期施工的四个接口（留缝清单）

用户要求："不把功能全部实现，但为后期施工留下足够的空间。"落地方式是**每个已知后续功能都钉死一个接入点，并写下它明确不许碰的地方**：

| 后续功能 | 接入点 | 要写什么 | 不许动什么 |
|---|---|---|---|
| 汉堡态（载体二） | `src/action/tree.rs::tree(Place::MainMenu, cx)` 的产出，新增 `src/action/carrier.rs::to_popup_items(&[Node], …) -> Vec<PopupMenuItem>`，喂 kit `PopupMenu::item()` | 一个投影函数 + 一个 43px 带内的按钮位（图标几何已在 §8 缺口 1 结案：4 横线、bbox x51..66 / y12..27、线粗 2px、间距 4.6px、色 ≈#C3C5CB） | `tree.rs`、`catalog.rs`、`keymap.rs`。`Node` 已带 `icon` 字段，这是它存在的唯一理由（见「对 spec 的修正」第 3 条） |
| Search Everywhere 全量 / 命令面板 | `tree(Place::ActionSearch, cx)` + `present()`；打分与权重是 `src/action/search.rs`（新文件，纯函数） | spec §7 的打分表（全等 3 / 前缀 2 / 包含 1，非组动作 +1；权重 0/2；上限 30）+ 预排序后喂 kit `CommandState`，**`Command::new(&state).filterable(false)`** 打掉库内 lowercase-contains（`crates/component/src/command/command.rs:131`） | `catalog.rs` 的 `places` 已在 Task 2 一次性填全（含 `ActionSearch`），切片 12 不许回填表 |
| 可编辑键位（差量 keymap） | `src/action/keymap.rs::bindings()` 从 `&'static [Binding]` 改成"出厂表 + 用户差量表"两张表合并，产出仍是 `Vec<KeyBinding>` 交给同一个 `install` | 读 `<config>/keymaps/<名>.xml`、空 `<action id="X"/>` 表示清除继承键、带上下文时 `KeyBindingContextPredicate::parse`（gpui `src/keymap/context.rs:247`，公开）配 `KeyBinding::load` 第 3 参 | `cx.bind_keys` 这条缝（现为 `src/app.rs:92` 的手写绑定，11·3 起由 `keymap::install` 接管）与"不许 clear"约束不变 |
| 工具栏（`ActionToolbar`） | `tree(Place::EditorPopup / ToolwindowPopup, cx)` 同一产出面 | 一个把 `Vec<Node>` 画成按钮条的投影 | 内核。平台的 500ms tick + `ActivityTracker` 仍按 spec §10 不译 |

## File Structure

| 文件 | 动作 | 责任 |
|---|---|---|
| `src/main.rs:1-7` | 修改 | 加 `mod action;` |
| `src/action/mod.rs` | 新建 | 内核类型（`ActionId`/`Place`/`Kind`/`Entry`/`Member`/`Group`/`Presentation`）、`ActionRegistry`（Global）、`present()`、`install()` |
| `src/action/rules.rs` | 新建 | 平台译形的三条纯规则：分隔线去首/尾/连续、空组置灰不消失、组可用态 |
| `src/action/catalog.rs` | 新建 | 抄来的表：顶层 12 组（§4.1）+ `FileMenu` 整棵（§8.1 + `PlatformActions.xml:369-435`）+ 库动作条目 |
| `src/action/keymap.rs` | 新建 | 集中键位表（§6）+ `KeyBinding::load` 动态装配 |
| `src/action/views.rs` | 新建 | 读 `plugin::Registry` 现算 `Activate<Id>ToolWindow` 条目 + 窗口组成员（滤中心区、按平台比较器排序），交给 `catalog::top_level` 的第 11 号槽位（§4.1 规则 + 切片 10 注册表，见修正第 7 条） |
| `src/action/tree.rs` | 新建 | 载体无关的产出面：`Place` → `Vec<Node>`（含 `tidy`/置灰结果，字段无 kit 词汇） |
| `src/action/carrier.rs` | 新建 | 第一个消费者：`Vec<Node>` → `Vec<Menu>` → `GlobalState::set_app_menus` + `AppMenuBar::reload` |
| `src/app.rs:86-106` | 修改 | **11·2 已接 `action::install(cx)`**（`:90`，紧挨 `panels::register(cx)` 之后，因为不接线就要为无人读的出口新增 `#[allow(dead_code)]`，违反"放行只降不升"）；11·3 只删 `:92-106` 那 5 条手写 `cx.bind_keys` 并接 `action::keymap::install(cx)` |
| `src/chrome/title_bar.rs:11` | 修改 | 多接一个 `Entity<AppMenuBar>` 参数，在 43px 带里插一格（不新增行，spec §2 第 5 条） |
| `src/workspace.rs:263` 与结构体字段 | 修改 | 持 `app_menu_bar`，把它传给 `title_bar` |
| `docs/2026-12-16-m5-action-layer-design.md` | 修改 | §3 裁定结案、§4 对象模型落地修正、§9 切片序改 6 片、§6 撞键裁定 |
| `PLAN.md` | 修改 | §2.1 标题栏左落地上线、§4 缺口表状态更新 |

**每个 `src/action/*.rs` 的单元测试都写在该文件底部的 `#[cfg(test)] mod tests`**——本项目既有约定（`src/app.rs:114`、`src/dock/skin.rs:449`、`src/plugin/mod.rs`），不建 `tests/` 目录。

---

## Task 11·1：内核类型、注册表与三条译形规则

**Files:**
- Create: `src/action/mod.rs`
- Create: `src/action/rules.rs`
- Modify: `src/main.rs`（`mod action;` 加在第 3 行 `mod dock;` 之后，保持字母序）
- Test: `src/action/mod.rs` 底部、`src/action/rules.rs` 底部

**Interfaces:**
- Consumes: 无（本片零外部依赖，只 `use gpui_kit::{Action, App, Global, SharedString}`）
- Produces:
  - `ActionId::new(impl Into<SharedString>) -> ActionId`、`ActionId::as_str(&self) -> &str`
  - `Place::{MainMenu, ActionSearch, EditorPopup, ToolwindowPopup}`
  - `Entry::stub(text, places) -> Entry`、`Entry::live(text, places, make) -> Entry`、`Entry::shortcut_only(text, make) -> Entry`、`Entry::enabled(&self, &App) -> bool`（`enabled` 谓词不进构造器：`Kind::Live` 自带一份默认恒真的 `Rc<dyn Fn(&App) -> bool>`，需要别的判据时由抄表方覆盖）
  - `Member::{Action(ActionId), Group(Group), Separator}`、`Group::new(id, title, popup, children) -> Group`
  - `ActionRegistry::default()`、`impl Global for ActionRegistry`、`entry/groups/register/contribute`
  - `present(ActionId, Place, &App) -> Presentation`
  - `rules::{tidy, has_content, group_enabled}`
  - `Unimplemented`（占位条目垫底的动作值）

- [ ] **Step 1: 写失败的测试**

新建 `src/action/rules.rs`（先只放类型引用不出来的测试，让它编译失败）与 `src/action/mod.rs`。`src/action/rules.rs` 底部测试：

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionId, Group, Member};

    fn a(name: &str) -> Member {
        Member::Action(ActionId::new(name))
    }

    #[test]
    fn tidy_drops_leading_trailing_and_repeated_separators() {
        // 平台语义：分隔线去首/尾/连续（Utils.kt:803-836）。
        let members = vec![
            Member::Separator,
            a("A"),
            Member::Separator,
            Member::Separator,
            a("B"),
            Member::Separator,
        ];
        let kept: Vec<bool> = tidy(&members)
            .iter()
            .map(|m| matches!(m, Member::Separator))
            .collect();
        assert_eq!(kept, vec![false, true, false], "只剩中间那一条分隔线");
    }

    #[test]
    fn has_content_ignores_separators_only() {
        // 空组照画但置灰（Presentation.java:90,755-779）——"空"的定义是分隔线不算内容。
        assert!(!has_content(&[]));
        assert!(!has_content(&[Member::Separator, Member::Separator]));
        assert!(has_content(&[a("A")]));
        // 子组哪怕自身是空的，对父组而言仍是"一个成员"。
        assert!(has_content(&[Member::Group(Group::new(
            ActionId::new("Empty"),
            "空",
            true,
            vec![],
        ))]));
    }

    #[test]
    fn group_enabled_follows_content_not_child_liveness() {
        // 本片裁定：顶层/子组的可用态只看"有没有内容"，不看子项是否全灰。
        // 理由见 rules.rs 文档注释——静态表里 File 组今天全是 Stub，按"子项全不可用则组置灰"
        // 会连菜单都点不开，与 spec §1"照样画出来、恒灰"直接矛盾。
        assert!(group_enabled(&Group::new(
            ActionId::new("FileMenu"),
            "文件(F)",
            true,
            vec![Member::Separator, a("Exit")],
        )));
        assert!(!group_enabled(&Group::new(
            ActionId::new("Empty"),
            "空",
            true,
            vec![Member::Separator],
        )));
    }
}
```

- [ ] **Step 2: 跑测试确认它失败**

Run: `rustup run 1.100.0 cargo test --lib action::rules 2>&1 | tail -20`
Expected: 编译失败——`could not find action in the crate root` / `unresolved import crate::action`（`src/main.rs` 还没 `mod action;`）。

- [ ] **Step 3: 写最小实现**

`src/main.rs` 第 3 行后插入：

```rust
mod action;
```

新建 `src/action/mod.rs`：

```rust
//! M5 动作内核：id 主键、呈现纯函数、载体无关的成员树（spec §4）。
//!
//! 借 IntelliJ Platform 的语义，不借它的机制：平台的 `UpdateSession` 与 fast-track 预算
//! 是为 EDT 阻塞设计的，gpui 单线程没有这个问题（spec §3）。反过来的约束更严——
//! `present()` 必须 O(1)，任何要算的东西都在登记时算完。

use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::{Action, App, Global, SharedString};

pub mod rules;

pub use rules::{group_enabled, has_content, tidy};

/// 动作主键。spec §4 原写 `&'static str`，落地改 `SharedString`（文末「对 spec 的修正」第 1 条）：
/// `Activate<Id去空格>ToolWindow` 是运行时按面板名拼出来的，裸静态串闭不了这个长度。
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ActionId(pub SharedString);

impl ActionId {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self(name.into())
    }

    pub fn as_str(&self) -> &str {
        self.0.as_ref()
    }
}

/// 消费者位。内核按位裁可见性，载体之间互不知情——这是"同一内核多个消费者"的支点。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// 常驻菜单栏与汉堡：顶层 12 组那条路径
    MainMenu,
    /// 命令面板 Actions 一档 / Search Everywhere
    ActionSearch,
    /// 编辑器右键
    EditorPopup,
    /// 面板头部齿轮
    ToolwindowPopup,
}

/// 条目怎么产出动作值。
#[derive(Clone)]
pub enum Kind {
    /// `Rc<dyn Fn>` 而非 spec 写的裸 `fn` 指针：裸指针闭不了数据，而 11·4 的视图组条目
    /// 每条都要把 `PanelName` 装进 `FocusToolWindow`。
    Live {
        make: Rc<dyn Fn() -> Box<dyn Action>>,
        enabled: Rc<dyn Fn(&App) -> bool>,
    },
    /// 只有名字。恒灰、不派发——"全列 + 未实现置灰"就是这一档（spec §1）。
    Stub,
}

#[derive(Clone)]
pub struct Entry {
    pub text: SharedString,
    /// 图标名。常驻条这条路用不上（`OwnedMenuItem::Action` 没有 icon 字段，
    /// gpui-0.3.0 `src/platform/app_menu.rs:261-277`），字段留着是给汉堡/工具栏投影用的。
    /// 本片只写不读 ⇒ 按 `src/plugin/mod.rs:49` 的既有做法显式放行，不删缝。
    #[allow(dead_code)]
    pub icon: Option<SharedString>,
    pub places: &'static [Place],
    pub kind: Kind,
}

impl Entry {
    pub fn stub(text: impl Into<SharedString>, places: &'static [Place]) -> Self {
        Self {
            text: text.into(),
            icon: None,
            places,
            kind: Kind::Stub,
        }
    }

    pub fn live(
        text: impl Into<SharedString>,
        places: &'static [Place],
        make: impl Fn() -> Box<dyn Action> + 'static,
    ) -> Self {
        Self {
            text: text.into(),
            icon: None,
            places,
            kind: Kind::Live {
                make: Rc::new(make),
                enabled: Rc::new(|_| true),
            },
        }
    }

    /// 只吃键位、不进任何菜单的库动作（`kit:` 前缀那条约定见 catalog）。
    pub fn shortcut_only(
        text: impl Into<SharedString>,
        make: impl Fn() -> Box<dyn Action> + 'static,
    ) -> Self {
        Self::live(text, &[], make)
    }

    pub fn enabled(&self, cx: &App) -> bool {
        match &self.kind {
            Kind::Stub => false,
            Kind::Live { enabled, .. } => enabled(cx),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    Action(ActionId),
    Group(Group),
    Separator,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: ActionId,
    pub title: SharedString,
    /// 是否"点开才填"的弹层子组（spec §4.1 的 `popup` 列）。
    pub popup: bool,
    pub children: Vec<Member>,
}

impl Group {
    pub fn new(
        id: ActionId,
        title: impl Into<SharedString>,
        popup: bool,
        children: Vec<Member>,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            popup,
            children,
        }
    }
}

/// 占位条目垫底用的动作值。`MenuItem::Action` 没有"无动作"变体，只能塞一个永不被派发的值。
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = action, no_json)]
pub struct Unimplemented;

/// 一条动作在某个位上该长什么样。
#[derive(Clone, Debug, PartialEq)]
pub struct Presentation {
    pub text: SharedString,
    pub enabled: bool,
    pub visible: bool,
}

#[derive(Default)]
pub struct ActionRegistry {
    entries: HashMap<ActionId, Entry>,
    top_level: Vec<Group>,
}

impl Global for ActionRegistry {}

impl ActionRegistry {
    pub fn entry(&self, id: ActionId) -> Option<&Entry> {
        self.entries.get(&id)
    }

    pub fn groups(&self) -> &[Group] {
        &self.top_level
    }

    /// 登记条目。同 id 二次登记返回人话，由调用方出声（CONVENTIONS §4 不许静默吞掉）。
    pub fn register(&mut self, id: ActionId, entry: Entry) -> Option<String> {
        if self.entries.contains_key(&id) {
            return Some(format!("动作 id 重复登记: {}", id.as_str()));
        }
        self.entries.insert(id, entry);
        None
    }

    /// 挂一棵组。子项引用了未登记的 id 也要出声——抄表错位是这一层最贵的错。
    pub fn contribute(&mut self, group: Group) -> Option<String> {
        if let Some(unknown) = first_unknown(&group, &self.entries) {
            return Some(format!(
                "组 {} 引用了未登记的动作 id: {}",
                group.id.as_str(),
                unknown.as_str()
            ));
        }
        self.top_level.push(group);
        None
    }
}

fn first_unknown(group: &Group, entries: &HashMap<ActionId, Entry>) -> Option<ActionId> {
    for member in &group.children {
        match member {
            Member::Separator => {}
            Member::Action(id) => {
                if !entries.contains_key(id) {
                    return Some(id.clone());
                }
            }
            Member::Group(child) => {
                if let Some(id) = first_unknown(child, entries) {
                    return Some(id);
                }
            }
        }
    }
    None
}

/// 呈现：纯函数、O(1)。未登记 id 一律不可见且置灰，但文本回得去，方便载体出声定位抄漏的行。
pub fn present(id: ActionId, place: Place, cx: &App) -> Presentation {
    match ActionRegistry::global(cx).entry(id) {
        None => Presentation {
            text: SharedString::from(id.as_str()),
            enabled: false,
            visible: false,
        },
        Some(entry) => Presentation {
            text: entry.text.clone(),
            enabled: entry.enabled(cx),
            visible: entry.places.contains(&place),
        },
    }
}
```

`src/action/mod.rs` 底部测试（`present` 与注册表）：

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    #[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
    #[action(namespace = action, no_json)]
    struct Probe;

    fn with_registry(cx: &mut TestAppContext, build: impl FnOnce(&mut ActionRegistry)) {
        cx.update(|cx| {
            let mut registry = ActionRegistry::default();
            build(&mut registry);
            cx.set_global(registry);
        });
    }

    #[gpui_kit::test]
    fn present_hides_an_unregistered_id_but_still_returns_its_text(cx: &mut TestAppContext) {
        with_registry(cx, |_| {});
        cx.read(|cx| {
            let p = present(ActionId::new("Nope"), Place::MainMenu, cx);
            assert!(!p.visible);
            assert!(!p.enabled);
            assert_eq!(p.text, "Nope");
        });
    }

    #[gpui_kit::test]
    fn a_stub_is_grey_but_visible_only_where_its_places_say(cx: &mut TestAppContext) {
        with_registry(cx, |r| {
            r.register(
                ActionId::new("Exit"),
                Entry::stub("退出(X)", &[Place::MainMenu]),
            );
        });
        cx.read(|cx| {
            let bar = present(ActionId::new("Exit"), Place::MainMenu, cx);
            assert!(bar.visible);
            assert!(!bar.enabled, "Stub 永远点不动");
            let search = present(ActionId::new("Exit"), Place::ActionSearch, cx);
            assert!(!search.visible, "places 里没有的位不该出现");
        });
    }

    #[gpui_kit::test]
    fn a_live_entry_is_enabled_and_makes_its_action(cx: &mut TestAppContext) {
        with_registry(cx, |r| {
            r.register(
                ActionId::new("Probe"),
                Entry::live("探测", &[Place::MainMenu], || Box::new(Probe)),
            );
        });
        cx.read(|cx| {
            assert!(present(ActionId::new("Probe"), Place::MainMenu, cx).enabled);
        });
        let made = cx.read(|cx| {
            let entry = ActionRegistry::global(cx).entry(ActionId::new("Probe")).unwrap();
            match &entry.kind {
                Kind::Live { make, .. } => make(),
                Kind::Stub => panic!("上面登记的是 Live"),
            }
        });
        assert!(made.as_any().is::<Probe>());
    }

    #[gpui_kit::test]
    fn register_rejects_a_duplicate_id_out_loud(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut r = ActionRegistry::default();
            assert!(r.register(ActionId::new("X"), Entry::stub("一", &[])).is_none());
            let failure = r.register(ActionId::new("X"), Entry::stub("二", &[]));
            assert_eq!(failure, Some("动作 id 重复登记: X".to_string()));
            cx.set_global(r);
        });
    }

    #[gpui_kit::test]
    fn contribute_refuses_a_group_that_references_an_unregistered_id(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut r = ActionRegistry::default();
            let failure = r.contribute(Group::new(
                ActionId::new("FileMenu"),
                "文件(F)",
                true,
                vec![Member::Action(ActionId::new("Ghost"))],
            ));
            assert_eq!(
                failure,
                Some("组 FileMenu 引用了未登记的动作 id: Ghost".to_string())
            );
            assert!(r.groups().is_empty(), "失败的组不该留在表里");
            cx.set_global(r);
        });
    }
}
```

`src/action/rules.rs` 实现：

```rust
//! 平台译形规则：内核的组树到载体可见形态之间那层纯改写（spec §5 第 2 步）。
//!
//! 出处：`ActionUpdater.kt:853-863`（空组与无可见子项）、`Utils.kt:803-836`（分隔线）。

use crate::action::{Group, Member};

/// 去掉首、尾、连续的分隔线。返回引用：成员树只在启动时建一次，投影阶段零克隆。
pub fn tidy(members: &[Member]) -> Vec<&Member> {
    let mut out: Vec<&Member> = Vec::with_capacity(members.len());
    for member in members {
        if matches!(member, Member::Separator) {
            // 空 = 处在首位；上一条也是分隔线 = 处在连续位。两种都丢。
            if out.is_empty() || matches!(out.last(), Some(Member::Separator)) {
                continue;
            }
        }
        out.push(member);
    }
    if matches!(out.last(), Some(Member::Separator)) {
        out.pop();
    }
    out
}

/// 分隔线不算内容。
pub fn has_content(members: &[Member]) -> bool {
    members.iter().any(|m| !matches!(m, Member::Separator))
}

/// 组的可用态——**只看内容，不看子项是否全灰**。
///
/// 平台那条"无可用子项则组 disable"我们**故意不译**：本切片的表以 Stub 为主，
/// `FileMenu` 今天 20 行全是灰的，按平台语义整组置灰 ⇒ 菜单点不开 ⇒ 与 spec §1
/// "差出来的那些项照样画出来、恒灰"直接冲突。等 11·4 之后有真可用项了，再按
/// `ActionUpdater.kt:853-863` 补这条；`Group::popup` 字段已经留着，判定只多一个 AND。
pub fn group_enabled(group: &Group) -> bool {
    has_content(&group.children)
}
```

- [ ] **Step 4: 跑三门禁**

Run: `rustup run 1.100.0 cargo fmt --all -- --check && rustup run 1.100.0 cargo clippy --all-targets -- -D warnings && rustup run 1.100.0 cargo test`
Expected: 前两条无输出退出 0；`cargo test` 全绿，且比 107 项多出本片新增（rules 3 项 + mod 5 项 = 115）。

- [ ] **Step 5: 提交**

```bash
git add src/action/mod.rs src/action/rules.rs src/main.rs
git commit -m "feat(keyide): 动作内核类型与注册表（切片 11·1）"
```

---

## Task 11·2：抄表——顶层 12 组与 FileMenu 整棵

**Files:**
- Create: `src/action/catalog.rs`
- Modify: `src/action/mod.rs`（加 `pub mod catalog;` 与 `pub fn install`）
- Test: `src/action/catalog.rs` 底部

**Interfaces:**
- Consumes: Task 11·1 的 `ActionId/Entry/Group/Member/Place/ActionRegistry/Kind/Unimplemented`
- Produces:
  - `catalog::id(&str) -> ActionId`
  - `catalog::entries() -> Vec<(ActionId, Entry)>`
  - `catalog::top_level(window_members: Vec<Member>) -> Vec<Group>`（窗口组的**成员由调用方注入**：槽位序归 catalog，成员归视图层，见 Task 11·4）
  - `catalog::MENU_SEARCH: &[Place]`
  - `action::install(&mut App)`（把表灌进 `ActionRegistry`，失败逐条 `eprintln!`）

- [ ] **Step 1: 取证并把表抄进 `catalog.rs`**

读描述符（partial clone 只准 `git show`）：

```bash
cd /d/Users/ASUS/ZCodeProject/_ref/intellij-community
git show HEAD:platform/platform-impl/resources/idea/PlatformActions.xml | sed -n '369,435p'
```

已核到的 `FileMenu`（行 369）直接子项顺序是：`FileOpenGroup`{`OpenFile`,`AttachProject`,`$LRU`(popup),`CloseProject`,`CloseAllProjects`,`CloseOtherProjects`} / sep / `FileMenu.RemoteDevelopmentActions` / sep / `FileMainSettingsGroup`{`ShowSettings`,`ShowPlugins`} / `FilePropertiesGroup`(popup) / sep / `SaveAll`,`Synchronize`,`CacheRecovery`,`InvalidateCaches` / sep / `ExportImportGroup`(popup,searchable=false) / `FileOtherSettingsGroup`{`TemplateProjectProperties`,`FileSettingsGroup`} / `PrintExportGroup`{`FileExportGroup`(popup),`Print`} / `PowerSaveGroup`{`TogglePowerSave`} / sep / `Exit`。

**行序与行数以 spec §8.1 的界面实测为准（20 行 / 11 组），id 以描述符为出处。** 描述符里那些界面上没展开的行（`AttachProject`、`CloseAllProjects`、`CloseOtherProjects`、`CacheRecovery`、子菜单内部的 `ImportSettings`/`ExportSettings`/`RestoreDefaultSettings`/`ConvertTo*LineSeparators`/`ChangeFileEncodingAction` 等）**本期不抄**，11·6 统一登进"待抄"清单——照 §1 的口径，看得见的才该画出来。三点对不上，按下面的规则处置而不是猜：

- §8.1 第一组有 `新建(N)›`，描述符的 `FileMenu` 里没有 `NewGroup` 引用（它由 CLion 侧别处 `add-to-group`）。→ 用 `ActionId::new("unverified:新建(N)")`。

- 任何在描述符里找不到 id 的行，一律同一前缀。前缀 `unverified:` 是自造的，但**可 grep、可整批替换**，Step 4 有一条测试专门守住它。

```rust
//! 抄来的表（spec §4.1 / §8.1）。中文标题全部来自本机合并态实测，零自创词。
//!
//! id 前缀 `unverified:` = 界面有这一行、但描述符里还没钉到 id 的条目。它**只允许出现在
//! Stub 上**（Step 4 有断言），后续切片把真 id 钉出来后整批改名，结构一行不动。

use crate::action::{ActionId, Entry, Group, Member, Place};

/// 平台 `searchable` 默认为真 ⇒ 菜单里看得见的行，命令面板也该看得见（spec §7）。
/// 只占键位的库动作不建常量——`Entry::shortcut_only` 内部就是空位集（`src/action/mod.rs`）。
pub const MENU_SEARCH: &[Place] = &[Place::MainMenu, Place::ActionSearch];

pub fn id(name: &str) -> ActionId {
    ActionId::new(name)
}

pub fn entries() -> Vec<(ActionId, Entry)> {
    // (id, 界面文本)。id 一律逐字抄描述符；文本逐字抄 spec §8.1。
    let stubs: &[(&str, &str)] = &[
        // —— File / FileOpenGroup（非 popup 组，摊平进文件菜单）
        ("unverified:新建(N)", "新建(N)"),
        ("OpenFile", "打开(O)…"),
        ("RecentProjectListGroup", "最近的项目(R)"),
        ("CloseProject", "关闭项目(U)"),
        // —— File / 远程
        ("FileMenu.RemoteDevelopmentActions", "连接到远程…"),
        // —— File / FileMainSettingsGroup（非 popup 组）
        ("ShowSettings", "设置(I)…"),
        ("ShowPlugins", "插件…"),
        // —— File / 其余行
        ("FilePropertiesGroup", "文件属性"),
        ("SaveAll", "全部保存(S)"),
        ("Synchronize", "从磁盘全部重新加载"),
        ("InvalidateCaches", "修复 IDE 使缓存失效…"),
        ("ExportImportGroup", "管理 IDE 设置"),
        ("TemplateProjectProperties", "新建项目设置"),
        ("PrintExportGroup", "将文件另存为模板(L)…"),
        ("FileExportGroup", "导出"),
        ("Print", "打印(P)…"),
        ("TogglePowerSave", "省电模式"),
        ("Exit", "退出(X)"),
        // 另外 11 组这期只钉槽位，成员待抄。它们共用同一条占位行——
        // 界面上会看见一行写着「（成员待抄）」，这是有意的：看得见、不像真菜单，
        // 且 grep `unverified:` 能把它们一次捞全。
        ("unverified:整组待抄", "（成员待抄）"),
    ];
    let mut out: Vec<(ActionId, Entry)> = stubs
        .iter()
        .map(|(entry_id, text)| (id(entry_id), Entry::stub(*text, MENU_SEARCH)))
        .collect();
    // 今天已实现的动作：只有 dock 那一个自定义动作 + kit 的两个（spec §4 末段）。
    // 注意：下面三条 Activate*ToolWindow 只是"表先有行"，Task 11·4 会删掉它们、
    // 改由 plugin::Registry 现算——那才是注册表驱动。
    out.push((
        id("ActivateProjectToolWindow"),
        Entry::live("项目", MENU_SEARCH, || {
            Box::new(crate::dock::FocusToolWindow(crate::plugin::PanelName("project")))
        }),
    ));
    out.push((
        id("ActivateStructureToolWindow"),
        Entry::live("结构", MENU_SEARCH, || {
            Box::new(crate::dock::FocusToolWindow(crate::plugin::PanelName("structure")))
        }),
    ));
    out.push((
        id("ActivateTerminalToolWindow"),
        Entry::live("终端", MENU_SEARCH, || {
            Box::new(crate::dock::FocusToolWindow(crate::plugin::PanelName("terminal")))
        }),
    ));
    out.push((
        id("kit:ClosePanel"),
        Entry::shortcut_only("关闭面板", || Box::new(gpui_kit::component::dock::ClosePanel)),
    ));
    out.push((
        id("kit:ToggleZoom"),
        Entry::shortcut_only("最大化/还原停靠区", || {
            Box::new(gpui_kit::component::dock::ToggleZoom)
        }),
    ));
    out
}
```

`top_level(window_members)` 给 12 组（标题与 `popup` 列照 spec §4.1 表；除 `FileMenu` 外全部只挂一条 `unverified:` 占位行，先把槽位钉住）。**`popup` 这个布尔位决定载体怎么画**：`true` = 一个可点开的子菜单（`RecentProjectListGroup`/`FilePropertiesGroup`/`ExportImportGroup`/`FileExportGroup`/`PowerSaveGroup`/顶层 12 组/`WindowMenu`）；`false` = 容器，Task 11·5 的 `tree()` 会把它**摊平进父级**（`FileOpenGroup`、`FileMainSettingsGroup`），这正是 §8.1 里"打开…/设置…/插件…都是平铺行"的由来，也是平台 `popup="false"` 的语义。非 popup 组的 `title` 因此永远不进界面，写 `""`——**不许给它编一个中文标题**。

窗口组是唯一"成员不来自静态表"的槽位：它的成员是面板注册表现算的（Task 11·4）。所以 `top_level` 收一个 `window_members: Vec<Member>` 参数，**槽位顺序仍在这里定死**，视图层只填内容——这样窗口组永远排在第 11 位，不会因为谁先注册而跑到菜单栏最前面。

```rust
pub fn top_level(window_members: Vec<Member>) -> Vec<Group> {
    let file = Group::new(
        id("FileMenu"),
        "文件(F)",
        true,
        vec![
            Member::Group(Group::new(
                id("FileOpenGroup"),
                "",
                false,
                vec![
                    Member::Action(id("unverified:新建(N)")),
                    Member::Action(id("OpenFile")),
                    Member::Action(id("RecentProjectListGroup")),
                    Member::Action(id("CloseProject")),
                ],
            )),
            Member::Separator,
            Member::Action(id("FileMenu.RemoteDevelopmentActions")),
            Member::Separator,
            Member::Group(Group::new(
                id("FileMainSettingsGroup"),
                "",
                false,
                vec![Member::Action(id("ShowSettings")), Member::Action(id("ShowPlugins"))],
            )),
            Member::Action(id("FilePropertiesGroup")),
            Member::Separator,
            Member::Action(id("SaveAll")),
            Member::Action(id("Synchronize")),
            Member::Action(id("InvalidateCaches")),
            Member::Separator,
            Member::Action(id("ExportImportGroup")),
            Member::Action(id("TemplateProjectProperties")),
            Member::Action(id("PrintExportGroup")),
            Member::Separator,
            Member::Action(id("FileExportGroup")),
            Member::Action(id("Print")),
            Member::Action(id("TogglePowerSave")),
            Member::Separator,
            Member::Action(id("Exit")),
        ],
    );
    let placeholder = |name: &str, title: &str| {
        Group::new(
            id(name),
            title,
            true,
            vec![Member::Action(id("unverified:整组待抄"))],
        )
    };
    vec![
        file,
        placeholder("EditMenu", "编辑(E)"),
        placeholder("ViewMenu", "视图(V)"),
        placeholder("GoToMenu", "导航(N)"),
        placeholder("CodeMenu", "代码(C)"),
        placeholder("RefactoringMenu", "重构(R)"),
        placeholder("BuildMenu", "构建(B)"),
        placeholder("RunMenu", "运行(U)"),
        placeholder("ToolsMenu", "工具(T)"),
        placeholder("VcsGroups", "Git(G)"),
        Group::new(id("WindowMenu"), "窗口(W)", true, window_members),
        placeholder("HelpMenu", "帮助(H)"),
    ]
}
```

`src/action/mod.rs` 加装配入口（**必须在 `plugin::install` 之后调用**，见 `src/app.rs` 现有顺序注释）：

```rust
pub mod catalog;

/// 建表。装配顺序：条目先注册、组后挂（`contribute` 要校验子项 id 存在）。
pub fn install(cx: &mut App) {
    let mut registry = ActionRegistry::default();
    let mut failures = Vec::new();
    for (entry_id, entry) in catalog::entries() {
        if let Some(failure) = registry.register(entry_id, entry) {
            failures.push(failure);
        }
    }
    // 窗口组的成员切片 11·4 起由面板注册表注入；这一片先给空槽，槽位序不变。
    for group in catalog::top_level(Vec::new()) {
        if let Some(failure) = registry.contribute(group) {
            failures.push(failure);
        }
    }
    cx.set_global(registry);
    for failure in failures {
        eprintln!("keyide: 动作表登记失败: {failure}");
    }
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `rustup run 1.100.0 cargo test action::catalog 2>&1 | tail -20`
Expected: 编译通过但零命中（测试还没写）——若报 `unresolved crate::dock` 等，按 Step 1 的 import 补齐。

- [ ] **Step 3: 写表驱动测试**

`src/action/catalog.rs` 底部：

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionRegistry, Kind, present};
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn ids_are_unique_across_the_whole_table(cx: &mut TestAppContext) {
        // 重复 id 会被 register 打回，等价断言：装完表之后失败为零。
        cx.read(|_| ());
        crate::action::install(cx);
        let failures = cx.read(|cx| {
            // install 的失败走 eprintln，这里用"条目数 == 去重后的 id 数"复算唯一性。
            let all = entries();
            let mut seen: Vec<&str> = all.iter().map(|(i, _)| i.as_str()).collect();
            let total = seen.len();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), total, "表里有重复 id");
            assert_eq!(total, all.len());
            total
        });
        assert!(failures > 0);
    }

    #[gpui_kit::test]
    fn every_top_level_group_title_is_measured_chinese(cx: &mut TestAppContext) {
        // 12 组标题逐位对 spec §4.1 的实测顺序。
        let titles: Vec<String> = top_level(Vec::new())
            .iter()
            .map(|g| g.title.to_string())
            .collect();
        assert_eq!(
            titles,
            [
                "文件(F)",
                "编辑(E)",
                "视图(V)",
                "导航(N)",
                "代码(C)",
                "重构(R)",
                "构建(B)",
                "运行(U)",
                "工具(T)",
                "Git(G)",
                "窗口(W)",
                "帮助(H)"
            ]
        );
    }

    #[gpui_kit::test]
    fn unverified_ids_are_always_stubs_never_bound(cx: &mut TestAppContext) {
        // `unverified:` 是"界面有这行、id 还没钉"的临时标记，绝不允许带动作。
        for (entry_id, entry) in entries() {
            if entry_id.as_str().starts_with("unverified:") {
                assert!(
                    matches!(entry.kind, Kind::Stub),
                    "未钉 id 的行不许是 Live: {}",
                    entry_id.as_str()
                );
            }
        }
    }

    #[gpui_kit::test]
    fn stubs_are_visible_in_the_bar_and_the_search_but_grey(cx: &mut TestAppContext) {
        crate::action::install(cx);
        cx.read(|cx| {
            let p = present(id("Exit"), Place::MainMenu, cx);
            assert!(p.visible, "菜单里该看得见（spec §1 全列）");
            assert!(!p.enabled, "但点不动");
            assert!(present(id("Exit"), Place::ActionSearch, cx).visible);
            assert!(
                !present(id("kit:ClosePanel"), Place::MainMenu, cx).visible,
                "纯键位动作不进菜单"
            );
        });
    }

    #[gpui_kit::test]
    fn the_window_group_starts_empty_and_is_filled_from_the_registry(
        cx: &mut TestAppContext,
    ) {
        crate::action::install(cx);
        cx.read(|cx| {
            let registry = ActionRegistry::global(cx);
            let window = registry
                .groups()
                .iter()
                .find(|g| g.id == id("WindowMenu"))
                .expect("12 组里必有窗口组");
            assert!(
                window.children.is_empty(),
                "Task 11·4 之前它就该是空的——空组照画、置灰，不消失"
            );
        });
    }
}
```

- [ ] **Step 4: 跑三门禁**

Run: `rustup run 1.100.0 cargo fmt --all && rustup run 1.100.0 cargo fmt --all -- --check && rustup run 1.100.0 cargo clippy --all-targets -- -D warnings && rustup run 1.100.0 cargo test`
Expected: 全绿。本片新增的测试计数进 `cargo test` 汇总（基线 107 项）。`catalog.rs` 顶部 `use crate::action::{ActionId, Entry, Group, Member, Place};` 五个名字在本片代码里都有用处，不该出现未使用导入。

- [ ] **Step 5: 提交**

```bash
git add src/action/catalog.rs src/action/mod.rs
git commit -m "feat(keyide): 顶层 12 组与 FileMenu 动作表落地（切片 11·2）"
```

---

## Task 11·3：键位表接管派发

**Files:**
- Create: `src/action/keymap.rs`
- Modify: `src/app.rs:92-106`（**只删那 5 条手写绑定**——`action::install(cx)` 已在 11·2 接到 `panels::register(cx)` 之后（现为 `src/app.rs:89`），本片再调一次会重复灌表，见「对 spec 的修正」）
- Test: `src/action/keymap.rs` 底部

**Interfaces:**
- Consumes: Task 11·2 的 `ActionRegistry::entry`、`Kind::Live::make`
- Produces:
  - `keymap::Binding { keystrokes: &'static str, action: &'static str }`
  - `keymap::bindings() -> &'static [Binding]`
  - `keymap::install(&mut App)`（把表变成 `cx.bind_keys`，解析不了的条目返回给人话）

**撞键裁定（spec §2 第 6 条要求 11·2/11·3 逐条核）**：`shift ESCAPE` 平台给 `HideActiveWindow`，本项目已给 kit 的 `ToggleZoom` 并且切片 8 的验收图按它测过。**裁定保持 `ToggleZoom`**，`HideActiveWindow` 不进表（它今天也没实现）；这条结论在 Task 11·6 写回 spec §6。

- [ ] **Step 1: 写失败的测试**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionId, ActionRegistry, Kind};
    use gpui_kit::{AppContext as _, Keystroke, TestAppContext};

    #[gpui_kit::test]
    fn every_binding_points_at_a_registered_live_entry(cx: &mut TestAppContext) {
        // 悬空键位 = 按下去什么也没有。spec §2 第 6 条：不许留悬空。
        // 走完整 `crate::app::init` 而不是单调 `action::install`：切片 11·4 起这三条
        // Activate* 条目由面板注册表现算，只有全装配才和真机一致。
        cx.update(crate::app::init);
        cx.read(|cx| {
            let registry = ActionRegistry::global(cx);
            for binding in bindings() {
                let entry = registry.entry(ActionId::new(binding.action)).unwrap_or_else(|| {
                    panic!(
                        "键位 {} 指向未登记的动作 {}",
                        binding.keystrokes, binding.action
                    )
                });
                assert!(
                    matches!(entry.kind, Kind::Live { .. }),
                    "键位 {} 指向 Stub: {}",
                    binding.keystrokes,
                    binding.action
                );
            }
        });
    }

    #[test]
    fn the_shift_escape_slot_belongs_to_toggle_zoom() {
        // 平台把 shift ESCAPE 给 HideActiveWindow；本片裁定让给已验收的 ToggleZoom。
        let hit: Vec<&'static str> = bindings()
            .iter()
            .filter(|binding| binding.keystrokes == "shift-escape")
            .map(|binding| binding.action)
            .collect();
        assert_eq!(hit, vec!["kit:ToggleZoom"]);
    }

    #[gpui_kit::test]
    fn alt_1_resolves_to_focus_tool_window(cx: &mut TestAppContext) {
        // 表真的进了 keymap：装配完成后按 alt-1 该解析出带 project 名的 FocusToolWindow。
        cx.update(crate::app::init);
        cx.read(|cx| {
            let hits = cx.all_bindings_for_input(&[Keystroke::parse("alt-1").unwrap()]);
            assert!(
                hits.iter()
                    .any(|binding| binding.action().as_any().is::<crate::dock::FocusToolWindow>()),
                "alt-1 没解析到 FocusToolWindow，命中 {} 条",
                hits.len()
            );
        });
    }

    #[gpui_kit::test]
    fn the_table_leaves_library_bindings_alone(cx: &mut TestAppContext) {
        // 明令禁止 `cx.clear_key_bindings()`：kit 在 App 层绑了 escape/left/right
        // （`crates/component/src/menu/app_menu_bar.rs:19-25`）与 input/dialog 一大批。
        // 哨兵用 escape：装配后有，再上一次本片表之后一条不少（只做增量）。
        cx.update(crate::app::init);
        cx.update(|cx| {
            let before = cx
                .all_bindings_for_input(&[Keystroke::parse("escape").unwrap()])
                .len();
            assert!(before > 0, "gpui_kit::init 之后 escape 绑定本就该在");
            assert!(super::install(cx).is_empty());
            let after = cx
                .all_bindings_for_input(&[Keystroke::parse("escape").unwrap()])
                .len();
            assert!(after >= before, "库绑定被打掉了: {before} → {after}");
        });
    }
}
```

> `all_bindings_for_input` 是 `App` 的公开方法（`gpui-0.3.0/src/app.rs:3064` → `Keymap::all_bindings_for_input`，`gpui-0.3.0/src/keymap.rs:138`），它**不查 key context**，所以无头、无焦点元素也能用；`KeyBinding::action()`（`gpui-0.3.0/src/keymap/binding.rs:132`）返回 `&dyn Action`，`impl dyn Action::as_any()`（`gpui-0.3.0/src/action.rs:183-188`）再 `is::<T>()`——这条 downcast 路子就是 kit story 里 `command.rs` 用的同一个。之所以不走"开一扇窗 + `simulate_keystrokes`"：本片的派发落点还在 `Workspace::on_action` 里，那条链切片 8 已经验过，这里只验"表真的进了 keymap"。

- [ ] **Step 2: 跑测试确认失败**

先建 `src/action/keymap.rs`（此刻只放上面那个 `#[cfg(test)] mod tests`）并在 `src/action/mod.rs` 加 `pub mod keymap;`，否则测试根本不参与编译。

Run: `rustup run 1.100.0 cargo test action::keymap 2>&1 | tail -20`
Expected: 编译失败 `E0425 cannot find function bindings/install in this scope`。

- [ ] **Step 3: 写实现**

`src/action/mod.rs` 的 `pub mod catalog;` 下面加一行 `pub mod keymap;`（装配顺序仍由 `src/app.rs` 负责，见本任务末尾）。

```rust
//! 集中一份键位表（spec §3 键位形态、§6 表初版）。
//!
//! 派发仍走 `cx.bind_keys` 那条既有缝（原 `src/app.rs:87`）。显示串不在这里——
//! `PopupMenu` 会沿 key context 自行反查渲染（spec §2 第 2 条）。

use gpui_kit::{App, KeyBinding};

use crate::action::{ActionId, ActionRegistry, Kind};

pub struct Binding {
    /// gpui 串写法（`alt-1` / `alt-f12`），不是平台的 `alt 1` 空格写法。
    pub keystrokes: &'static str,
    /// 目标动作 id；`kit:` 前缀的是库动作（无平台出处）。
    pub action: &'static str,
}

/// 出处：`platform/platform-resources/src/keymaps/$default.xml`。
pub const fn bindings() -> &'static [Binding] {
    &[
        // 已绑、已验收过的三条（原 app.rs:88-100）。
        Binding { keystrokes: "alt-1", action: "ActivateProjectToolWindow" },
        Binding { keystrokes: "alt-7", action: "ActivateStructureToolWindow" },
        Binding { keystrokes: "alt-f12", action: "ActivateTerminalToolWindow" },
        // kit 自家动作，无平台 id，前缀标开（spec §6 最后一行）。
        Binding { keystrokes: "ctrl-w", action: "kit:ClosePanel" },
        Binding { keystrokes: "shift-escape", action: "kit:ToggleZoom" },
    ]
}

/// 把表交给 gpui。返回人话而不是吞掉：id 没登记、键串解析不了，都是抄表错位。
pub fn install(cx: &mut App) -> Vec<String> {
    let registry = ActionRegistry::global(cx);
    let mut failures = Vec::new();
    let mut key_bindings = Vec::new();
    for binding in bindings() {
        let Some(entry) = registry.entry(ActionId::new(binding.action)) else {
            failures.push(format!(
                "键位 {} 指向未登记的动作 {}",
                binding.keystrokes, binding.action
            ));
            continue;
        };
        let Kind::Live { make, .. } = &entry.kind else {
            failures.push(format!(
                "键位 {} 指向未实现的动作 {}",
                binding.keystrokes, binding.action
            ));
            continue;
        };
        match KeyBinding::load(binding.keystrokes, make(), None, false, None, cx) {
            Ok(loaded) => key_bindings.push(loaded),
            Err(invalid) => failures.push(format!(
                "键位串解析失败: {invalid}（{}）",
                binding.action
            )),
        }
    }
    cx.bind_keys(key_bindings);
    failures
}
```

`src/app.rs`：把 `panels::register(cx);`（现第 86 行）之后那整段 `cx.bind_keys(vec![...])`（现 92-106 行）换成：

```rust
    // 键位表接管派发（切片 11·3）。
    // `action::install(cx)` 已在 11·2 接到 `panels::register(cx)` 之后（现 src/app.rs:90），
    // 这里只再装键位——顺序要求：必须在 `plugin::install` 之后，11·4 起视图组条目要从面板注册表生成。
    for failure in action::keymap::install(cx) {
        eprintln!("keyide: 键位登记失败: {failure}");
    }
```

`use crate::action;` 已在切片 11·2 落地时加好（现 `src/app.rs:6`），本片**不要再加、也不要再调一次 `action::install(cx)`**（现 `:90` 已接，重复灌表会让 `register` 对每个 id 出声"动作 id 重复登记"）。删掉那 5 条绑定后会连锁出现四个未使用导入，必须一并清：`gpui_kit::KeyBinding`（`:4`）、`gpui_kit::component::dock::{ClosePanel, ToggleZoom}`（`:2`）、`crate::dock` 的 `self`（`:7`）、`crate::plugin` 的 `PanelName`（`:8`）；`panels::register` 与 `plugin::install/contribute` 仍在用，别误删（clippy `-D warnings` 会替你把关）。

- [ ] **Step 4: 跑三门禁**

Run: `rustup run 1.100.0 cargo fmt --all && rustup run 1.100.0 cargo fmt --all -- --check && rustup run 1.100.0 cargo clippy --all-targets -- -D warnings && rustup run 1.100.0 cargo test`
Expected: 全绿。**`alt-1` / `alt-7` / `alt-f12` / `ctrl-w` / `shift-escape` 的行为必须与改造前完全一致**——切片 8/10 的验收项有按这些键测的，回归了就是本片的错。

- [ ] **Step 5: 提交**

```bash
git add src/action/keymap.rs src/app.rs
git commit -m "feat(keyide): 集中键位表接管派发（切片 11·3）"
```

---

## Task 11·4：视图组接插件注册表

**Files:**
- Create: `src/action/views.rs`
- Modify: `src/action/mod.rs`（`pub mod views;` + `install` 里插一步）、`src/action/catalog.rs`（删三条 `Activate*ToolWindow` 条目，**并同步那三处仍按删前形状写死的断言**，见 Step 3 末）
- Modify: `src/action/keymap.rs`（测试模块末尾补一条整表命中层守卫，见 Step 3 末的 n1）
- Test: `src/action/views.rs` 底部

**Interfaces:**
- Consumes: `crate::plugin::Registry`（`tool_windows()`）、`crate::dock::FocusToolWindow`、`crate::action::keymap::bindings()`（算 mnemonic）、Task 11·1/2 的注册表 API
- Produces:
  - `views::pascal(name: &str) -> String`
  - `views::activate_id(name: &str) -> String`
  - `views::tool_windows(&plugin::Registry) -> Vec<&ToolWindowContribution>`（**唯一**筛选+排序口：滤掉中心区、按平台比较器排）
  - `views::entries(&plugin::Registry, &mut ActionRegistry) -> Vec<String>`（纯函数，只登记条目，返回失败清单）
  - `views::members(&plugin::Registry) -> Vec<Member>`（给 `catalog::top_level` 的窗口组槽位）

规则出处：平台 `Activate<Id去空格>ToolWindow` 由 `ToolWindowManager` 运行时注册（考古报告 `platform-registration-keymap.md`）。本项目面板名是 kebab/snake，所以"去空格"落地为按 `-`/`_` 切词后逐词首字母大写。

**2026-12-16 复核补两条（spec §4.1 第 73 行早已规定，本片初稿漏写，见「对 spec 的修正」第 7 条）**：

- **成员顺序不是注册表顺序**，平台在 `ToolWindowsGroup.java:75-88` 排完才交给菜单：
  `result.sort(comparingMnemonic().thenComparing(it -> it.getToolWindowId(), CASE_INSENSITIVE_ORDER))`；
  `comparingMnemonic`（`:83-88`）取 `ActivateToolWindowAction.kt:89-112` 的
  `getMnemonicForToolWindow`——**只在修饰键恰为 Alt（或 macOS 的 Meta）且主键是 VK_0..VK_9 时**返回该数字字符，否则 `-1`，比较器把 `-1` 折算成 `Integer.MAX_VALUE`。
  本平台没有"按注册顺序"这条路，注册顺序进不了菜单。我们那把"活动键位表"就是 `keymap::bindings()`（纯静态数据，`alt-1` / `alt-7` 命中，`alt-f12` 因主键不是数字而算 `-1`），照它算 mnemonic、再按面板名大小写不敏感字母序，即与平台同形。
- **中心区那块不是工具窗口**。平台 `getToolWindowActions` 只遍历
  `manager.getToolWindows()`（`ToolWindowsGroup.java:51-60`），编辑区从来不在里面；
  本项目 `editor` 却确实占了一条 `ToolWindowContribution`（`src/dock/panels.rs:25-36`，`anchor: Center`），
  切片 10 只用"`icon` 为 `None` ⇒ 上不了竖条"挡住它（`panels.rs:205-228` 那条测试）。
  所以视图层另加一条**结构性**判据 `anchor != DockPlacement::Center`（不写名字，避免又把手写名单请回来），
  `entries` 与 `members` 共用同一个筛选函数——否则会出现"登记了条目却不在菜单里"的裂缝。

- [ ] **Step 1: 写失败的测试**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ActionId, ActionRegistry, Place, present};
    use crate::plugin::{PanelFactory, PanelName, Registry, ToolWindowContribution};
    use gpui_kit::component::dock::DockPlacement;
    use gpui_kit::AppContext as _, TestAppContext;

    #[test]
    fn pascal_splits_on_dash_and_underscore() {
        assert_eq!(pascal("project"), "Project");
        assert_eq!(pascal("pull-requests"), "PullRequests");
        assert_eq!(pascal("build_tool"), "BuildTool");
    }

    #[test]
    fn the_id_follows_the_platform_spelling() {
        // alt 1 在 $default.xml 里的 id 就是 ActivateProjectToolWindow。
        assert_eq!(
            activate_id("project"),
            "ActivateProjectToolWindow".to_string()
        );
    }

    fn fake(name: &'static str) -> ToolWindowContribution {
        anchored(name, DockPlacement::Left)
    }

    fn anchored(name: &'static str, anchor: DockPlacement) -> ToolWindowContribution {
        // 夹具照 `src/plugin/mod.rs:195` 的写法：工厂闭包在注册表测试里绝不该被调到。
        let factory: PanelFactory =
            std::sync::Arc::new(|_| panic!("夹具只读名字，不该建视图"));
        ToolWindowContribution {
            name: PanelName(name),
            // 标题这里直接用面板名，好让下面的断言比的是"注册表给了什么"，不是某个写死的中文串。
            title: name,
            hint: "测试用的贡献。",
            anchor,
            icon: None,
            closable: true,
            split: false,
            order: 0,
            plugin: "fake",
            factory,
        }
    }

    #[test]
    fn members_follow_the_platform_comparator_not_the_registry_order() {
        // 平台比较器：先 Alt+数字 的数字（`ActivateToolWindowAction.kt:89-112`），
        // 其余 Integer.MAX_VALUE，再按 id 大小写不敏感字母序（`ToolWindowsGroup.java:75-88`）。
        // 故意按乱序灌进去，输出必须被排成平台那个序。
        let mut panels = Registry::new();
        for name in ["terminal", "Problems", "structure", "commit", "project"] {
            panels.accept(fake(name)).unwrap();
        }
        let ids: Vec<String> = members(&panels)
            .iter()
            .map(|member| match member {
                Member::Action(id) => id.as_str().to_string(),
                _ => panic!("窗口组不该冒非动作成员"),
            })
            .collect();
        assert_eq!(
            ids,
            vec![
                // project=alt-1、structure=alt-7 抢占前两位；terminal 是 alt-f12，
                // 主键不是数字 ⇒ 与其余面板一起走字母序（commit < problems < terminal）。
                "ActivateProjectToolWindow",
                "ActivateStructureToolWindow",
                "ActivateCommitToolWindow",
                "ActivateProblemsToolWindow",
                "ActivateTerminalToolWindow",
            ],
            "成员序必须等于平台比较器的结果"
        );
    }

    #[test]
    fn the_center_surface_is_not_a_tool_window() {
        // 编辑区占一条 ToolWindowContribution（anchor 为 Center），但它不是工具窗口：
        // 既不进窗口组，也不该登记 ActivateEditorToolWindow 条目。
        let mut panels = Registry::new();
        panels.accept(fake("project")).unwrap();
        panels.accept(anchored("editor", DockPlacement::Center)).unwrap();
        assert_eq!(
            members(&panels),
            vec![Member::Action(ActionId::new(
                "ActivateProjectToolWindow"
            ))],
            "窗口组里冒出了中心区"
        );
        let mut actions = ActionRegistry::default();
        assert!(entries(&panels, &mut actions).is_empty());
        assert!(
            actions
                .entry(ActionId::new("ActivateEditorToolWindow"))
                .is_none(),
            "中心区被登记成了动作"
        );
    }

    #[test]
    fn entries_and_members_follow_the_registry_not_a_hardcoded_list() {
        // 复用切片 10 的"注册表驱动"证明法：换一个名字进去，输出就得跟着变。
        let mut panels = Registry::new();
        panels.accept(fake("project")).unwrap();
        let mut actions = ActionRegistry::default();
        let failures = entries(&panels, &mut actions);
        assert!(failures.is_empty(), "登记失败: {failures:?}");
        assert_eq!(members(&panels), vec![Member::Action(ActionId::new(
            "ActivateProjectToolWindow"
        ))]);
        assert_eq!(
            actions
                .entry(ActionId::new("ActivateProjectToolWindow"))
                .map(|entry| entry.text.to_string()),
            Some("project".to_string()),
            "标题必须取自注册表那条贡献的 title"
        );

        let mut other = Registry::new();
        other.accept(fake("pull-requests")).unwrap();
        let mut second = ActionRegistry::default();
        assert!(entries(&other, &mut second).is_empty());
        assert_eq!(
            members(&other),
            vec![Member::Action(ActionId::new(
                "ActivatePullRequestsToolWindow"
            ))],
            "换注册表内容就该换成员——不是写死的表"
        );
    }

    #[gpui_kit::test]
    fn a_tool_window_entry_is_visible_in_the_bar(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            assert!(present(
                ActionId::new("ActivateTerminalToolWindow"),
                Place::MainMenu,
                cx
            )
            .enabled);
        });
    }
}
```

> `Registry::accept` 是 `pub(crate)`（`src/plugin/mod.rs:130`），同 crate 的测试能直接调，不必绕 `plugin::install`；`entries`/`members` 都是纯函数，所以前两条测试用 `#[test]` 而不是 `#[gpui_kit::test]`——没有 App 可给它们。最后一条走完整 `crate::app::init`，证明生产装配顺序（`plugin::install` → `action::install`）真的把注册表喂给了视图层。

- [ ] **Step 2: 跑测试确认失败**

Run: `rustup run 1.100.0 cargo test action::views 2>&1 | tail -20`
Expected: 编译失败 `E0425 cannot find function pascal/activate_id/entries/members/tool_windows in this scope`（先建只含 tests 模块的 `src/action/views.rs` 并在 `src/action/mod.rs` 加 `pub mod views;`）。

- [ ] **Step 3: 写实现**

```rust
//! 视图组：窗口菜单的成员由插件注册表现算，不是抄来的表（spec §4.1 第 11 组 + 平台
//! `Activate<Id去空格>ToolWindow` 运行时注册规则）。

use gpui_kit::component::dock::DockPlacement;

use crate::action::keymap;
use crate::action::{ActionId, ActionRegistry, Entry, Member, catalog};
use crate::plugin::{Registry, ToolWindowContribution};

/// 平台"Id 去空格"的落地：按 `-`/`_` 切词，逐词首字母大写。
pub fn pascal(name: &str) -> String {
    name.split(|c| c == '-' || c == '_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

pub fn activate_id(name: &str) -> String {
    format!("Activate{}ToolWindow", pascal(name))
}

/// 平台 `getMnemonicForToolWindow`（`ActivateToolWindowAction.kt:89-112`）：
/// 只有"修饰键恰为 Alt 且主键是数字"的快捷键才算数，返回那个数字字符；否则 `-1`。
/// `alt-f12` 主键不是数字 ⇒ 落 `u32::MAX`（平台折成 `Integer.MAX_VALUE`）。
/// 我们的"活动键位表"就是 `keymap::bindings()`；同一动作多条时取最小，
/// 平台取的是键表里第一条命中，这里要的是确定性而不是逐位复刻。
fn mnemonic(action_id: &str) -> u32 {
    keymap::bindings()
        .iter()
        .filter(|binding| binding.action == action_id)
        .filter_map(|binding| match binding.keystrokes.as_bytes() {
            [b'a', b'l', b't', b'-', digit] if digit.is_ascii_digit() => Some(*digit),
            _ => None,
        })
        .min()
        .unwrap_or(u32::MAX)
}

/// **唯一的筛选+排序口**：`entries` 与 `members` 都走它，避免"登记了却不在菜单里"的裂缝。
/// 滤掉中心区（编辑区不是工具窗口，平台只遍历 `manager.getToolWindows()`，
/// `ToolWindowsGroup.java:51-60`），再按平台比较器排（`:75-88`）。
pub fn tool_windows(panels: &Registry) -> Vec<&ToolWindowContribution> {
    let mut out: Vec<&ToolWindowContribution> = panels
        .tool_windows()
        .iter()
        .filter(|panel| panel.anchor != DockPlacement::Center)
        .collect();
    out.sort_by(|a, b| {
        mnemonic(&activate_id(a.name.0))
            .cmp(&mnemonic(&activate_id(b.name.0)))
            .then_with(|| a.name.0.to_lowercase().cmp(&b.name.0.to_lowercase()))
    });
    out
}

/// 纯函数：读面板注册表，往动作注册表里写 `Activate<Id>ToolWindow` 条目。
/// 返回失败清单（id 撞车等），由调用方出声（CONVENTIONS §4）。
pub fn entries(panels: &Registry, actions: &mut ActionRegistry) -> Vec<String> {
    let mut failures = Vec::new();
    for panel in tool_windows(panels) {
        let name = panel.name.0;
        let entry = Entry::live(panel.title, catalog::MENU_SEARCH, move || {
            Box::new(crate::dock::FocusToolWindow(crate::plugin::PanelName(name)))
        });
        if let Some(failure) = actions.register(ActionId::new(activate_id(name)), entry) {
            failures.push(failure);
        }
    }
    failures
}

/// 窗口组的成员。槽位序仍由 `catalog::top_level` 定，这里只给内容——
/// 内容序 = 平台比较器序（见 `tool_windows`），不是注册表灌入序。
pub fn members(panels: &Registry) -> Vec<Member> {
    tool_windows(panels)
        .into_iter()
        .map(|panel| Member::Action(ActionId::new(activate_id(panel.name.0))))
        .collect()
}
```

> 闭包 `move` 捕获的是 `name: &'static str`（Copy），所以每条条目各持一份引用，不存在借用生命周期问题；`panel.title` 本身就是 `&'static str`（`src/plugin/mod.rs:46`），`Entry::live` 收 `impl Into<SharedString>`，直接传不克隆。

`src/action/mod.rs`：`pub mod catalog;` 下面加 `pub mod views;`，`install` 改成把视图层接进装配（窗口组的成员在这里注入）：

```rust
pub fn install(cx: &mut App) {
    let mut registry = ActionRegistry::default();
    let mut failures = Vec::new();
    for (entry_id, entry) in catalog::entries() {
        if let Some(failure) = registry.register(entry_id, entry) {
            failures.push(failure);
        }
    }
    // 视图层先登记条目，再把窗口组成员交给 catalog 的第 11 号槽位。
    // 顺序要求：条目先于组——成员引用的 id 必须已存在（ActionRegistry::contribute 校验）。
    // 面板注册表用 get_global 取：生产装配里 `plugin::install` 一定先跑（src/app.rs:80），
    // 但内核测试允许单独建动作表，此时窗口组退化成空槽，与 11·2 那条"空组照画不消失"吻合。
    let window_members = if let Some(panels) = cx.get_global::<crate::plugin::Registry>() {
        failures.extend(views::entries(panels, &mut registry));
        views::members(panels)
    } else {
        Vec::new()
    };
    for group in catalog::top_level(window_members) {
        if let Some(failure) = registry.contribute(group) {
            failures.push(failure);
        }
    }
    cx.set_global(registry);
    for failure in failures {
        eprintln!("keyide: 动作表登记失败: {failure}");
    }
}
```

`src/action/catalog.rs`：删掉 `entries()` 末尾那三条 `out.push((id("Activate*ToolWindow"), Entry::live(...)))`（`src/action/catalog.rs` 里 Task 11·2 标注"表先有行"的那一段，现 `:99-125`）——它们现在由 `views::entries` 生成，手写正是切片 10 刚清掉的那类枚举化残留，留着会让 `register` 报 id 撞车。删完 `keymap.rs` 的三条 alt 绑定仍解析得到：id 一字不差（`project`/`structure`/`terminal` 三个面板名经 `pascal` 原样还原），只是来源换成了注册表。同时 `top_level()` 里那条注释（"窗口组空槽"）改成"窗口组成员由调用方注入"。

**删完必须同步三处按删前形状写死的断言**（不写清楚，Step 4 必红，而红的地方在测试里最容易被"改断言迁就实现"糊过去——逐条说明该怎么改，不许只把期望值改成新数字）：

1. `catalog.rs:250-254` 的 `count, 26`：`entries()` 是**静态表**，删三条后是 **23**；摘要串同步改成"21 Stub + 2 条 kit: 键位行"。**另外补一句装配后的总数**：`ActionRegistry::global(cx)` 里该有 **32** 条（23 静态 + 9 现算面板），这样"静态表瘦身"和"视图层补上"两件事都被钉住，而不是只看静态表少了几行。
2. `catalog.rs:329-344` 的 `the_window_group_starts_empty_and_is_filled_from_the_registry`：它的名字本来就在等这一片——把 `window.children.is_empty()` 换成按平台比较器排好的 9 条成员，逐字对齐：

```rust
            let ids: Vec<String> = window
                .children
                .iter()
                .map(|member| match member {
                    Member::Action(action) => action.as_str().to_string(),
                    _ => panic!("窗口组只该有动作成员"),
                })
                .collect();
            assert_eq!(
                ids,
                [
                    "ActivateProjectToolWindow",     // alt-1
                    "ActivateStructureToolWindow",   // alt-7
                    "ActivateBuildToolWindow",
                    "ActivateCommitToolWindow",
                    "ActivateNotificationsToolWindow",
                    "ActivateProblemsToolWindow",
                    "ActivatePullRequestsToolWindow",
                    "ActivateTargetsToolWindow",
                    "ActivateTerminalToolWindow", // alt-f12 不算 mnemonic，落字母序
                ],
                "窗口组成员与顺序必须来自注册表 + 平台比较器"
            );
            assert!(
                !ids.iter().any(|s| s.contains("Editor")),
                "中心区不是工具窗口"
            );
```

3. `catalog.rs:346-381` 的 `the_three_live_rows_make_their_dock_actions`：这条走的是 `install` 之后的全局注册表，**不用改**——11·4 之后它恰好变成"现算出来的条目带着对的面板载荷"的集成证明。只把开头注释里"表里唯一那三条真动作"改成"三条键位指向的动作由视图层现算"，免得下片读的人以为 catalog 里还手写着一份。

**顺带补 11·3 复审遗留的 n1**（`src/action/keymap.rs` 测试模块末尾加一条，6~10 行）：复审者实测把 `install` 的循环改成 `.filter(|b| b.keystrokes != "alt-f12")`（表不变、静默少绑一行）之后，**整个 136 条套件全绿**——因为五行里只有 `alt-1` 与 `shift-escape` 有命中层断言。本片正要消费 `bindings()`，把这段守卫一起补齐：

```rust
    #[gpui_kit::test]
    fn every_row_in_the_table_reaches_the_keymap(cx: &mut TestAppContext) {
        // 整表快照钉的是"表写了什么"；"表有没有整条交给 gpui"还得看命中层。
        // 今天只有 alt-1 / shift-escape 两格有断言，静默少绑一行没人管（11·3 复审 n1，控制者已复现）。
        cx.update(crate::app::init);
        cx.read(|cx| {
            for binding in bindings() {
                let hits =
                    cx.all_bindings_for_input(&[Keystroke::parse(binding.keystrokes).unwrap()]);
                assert!(
                    !hits.is_empty(),
                    "键位 {} 没进 keymap：install 是不是漏了这行",
                    binding.keystrokes
                );
            }
        });
    }
```

> 这条与已有的两条精确断言**不重复**：`alt_1_resolves_to_focus_tool_window` 比的是载荷对不对、`shift_escape_reaches_...` 比的是没被 mapper 折掉，这条比的是"五行一行都没漏"。写完自己复现一次那个 filter 变异（改完必须红，然后还原并确认 `git status` 干净），把原文 `test result:` 贴进报告。

- [ ] **Step 4: 跑三门禁**

Run: `rustup run 1.100.0 cargo fmt --all && rustup run 1.100.0 cargo fmt --all -- --check && rustup run 1.100.0 cargo clippy --all-targets -- -D warnings && rustup run 1.100.0 cargo test`
Expected: 全绿。特别确认 Task 11·3 的"每条键位都指向 Live 条目"仍过（它现在依赖视图层生成）。

- [ ] **Step 5: 提交**

```bash
git add src/action/views.rs src/action/mod.rs src/action/catalog.rs src/action/keymap.rs
git commit -m "feat(keyide): 窗口菜单成员改由面板注册表现算（切片 11·4）"
```

---

## Task 11·5：载体层——常驻菜单栏

**Files:**
- Create: `src/action/tree.rs`
- Create: `src/action/carrier.rs`
- Modify: `src/chrome/title_bar.rs`（多接 `Entity<AppMenuBar>`）
- Modify: `src/workspace.rs`（持字段 + `src/workspace.rs:263` 传参）
- Modify: `src/action/mod.rs`（`pub mod tree; pub mod carrier;` + 下面「11·4 再复审顺带修」第 1 条）
- Modify: `src/action/views.rs`（只改一行文档措辞，见第 3 条）
- Test: `src/action/tree.rs`、`src/action/carrier.rs` 底部

**前置（11·3 复审登记，原本挂在 11·4，控制者改挂到这里）**：`keymap.rs` 的 `alt_1_resolves_to_focus_tool_window` 今天断的是
`assert_eq!(names, vec!["project"])`——**恰命中一条**且面板名必须是 `project`。11·4 只往动作注册表里加条目、不追加 `bind_keys`，
所以不会碰它；真会碰它的是本片：载体层如果为了菜单展示再绑一次 alt 系列键（或在 `AppMenuBar` 的 key context 里塞同键动作），
这条用例就先红。红了不要放宽断言，按"重复绑定"查真因。

**2026-12-16 派工前体检（控制者逐条对库源码核过，实现者不必再验，但要在报告里确认按此落地）**：

1. `rules::tidy(members: &[Member]) -> Vec<&Member>`（`src/action/rules.rs:17`）返回的是**引用**。
   下面 Step 3 的 `rules::tidy(members).into_iter().flat_map(|member| …)` 里 `member` 是 `&Member`，
   match 用默认绑定模式即可：`Member::Group(child)` 绑到 `&Group`，正好喂 `build_inline(child, …)`。
   **不许**为了拿 owned 去 `.cloned()`（那是把整棵子树白克隆一遍），也不许改 `tidy` 的签名。
2. `Menu` / `MenuItem` 无 `Clone`、`Menu::owned(self)` 消耗 self —— 已就地改掉 Step 3 的 `menus.clone()`，见那里。
3. 库侧签名锚点（都对过原文）：`AppMenuBar::new(cx: &mut App) -> Entity<Self>`（gpui-kit
   `crates/component/src/menu/app_menu_bar.rs:37`）、`reload(&mut self, cx: &mut Context<Self>)`（`:51`，
   所以 `bar.update(cx, |bar, cx| bar.reload(cx))` 是对的）、`GlobalState::global_mut(&mut App) -> &mut Self`
   （`crates/base/src/global_state.rs:99`）、`set_app_menus(Vec<OwnedMenu>)`（`:139`）、`app_menus() -> &[OwnedMenu]`（`:134`）、
   `App::set_menus(&self, impl IntoIterator<Item = Menu>)`（gpui-0.3.0 `src/app.rs:3164`）。
   导入路径：`gpui_kit::component::menu::AppMenuBar`（`crates/component/src/lib.rs:64` + `menu/mod.rs:9`）、
   `gpui_kit::component::GlobalState`；`Menu`/`MenuItem`/`Entity`/`App` 走 `gpui_kit::`（`crates/kit/src/lib.rs:104` 的 `pub use ::gpui::*`）。
4. `title_bar(...)` 全仓**只有一个调用点**：`src/workspace.rs:263`。Step 3 末尾的"整文件替换"已对过
   现有 `src/chrome/title_bar.rs`（1-21 行，函数体一致），不会打掉别的东西。
5. **allow 交回**：本片是这些缝的真读者。装完载体后重数 `src/action/**` 的真实
   `#[allow(dead_code)]`（11·4 收官基线 **9**：`mod.rs:46,60,80,170,192,242` + `rules.rs:16,35,54`），
   凡本次接上生产读点的**必须摘掉**（`Place`、`Kind::make`、`Presentation`、`groups()`、`present()`、`tidy`、
   `group_enabled` 都在此列），摘不掉的（`Entry::icon` 留给切片 12）在注释里写清留给谁。
   红线仍是**只降不升**：`tree.rs` 顶部若确需为 `Node` 的两个 `icon` 格放行，只挂**一条**、
   并且要相应地从别处摘掉，使总数 **≤ 9**；报告里逐条列"摘了哪几处、为什么"。

**11·4 再复审顺带修（控制者追加，2026-12-16；三条都不扩改动面，报告里逐条回执）**：

1. `src/action/mod.rs:289-294` 的装配顺序降级说明今天挤在通用前缀 `"keyide: 动作表登记失败: {failure}"`
   （`:301-303`）里，而它不是"登记失败"——将来有人按这个前缀判红就会误报。改成在 `else` 分支里**直接**
   `eprintln!`，前缀写 `"keyide: 动作表装配顺序: ..."`，不再 `failures.push` 这一条。
   **不许**用 `#[cfg(not(test))]` 收窄整条降级：`catalog.rs:341-346` 那条 F2 断言依赖的正是"单独 install 时
   窗口组退化为空槽"这条路径，收窄它等于把 F2 的落点抽掉。
2. 窗口组成员的标题证据今天只有 terminal 一块（11·4 再复审 M3）。本片的 `tree()` 测试把这条补全：
   断"窗口组 9 个成员的 `text` 集合 == 面板注册表里那 9 个中文 title"，期望串逐字取自
   `src/plugins/platform.rs:34,57,80,106,129,152`（项目/提交/结构/构建/问题/通知）、
   `src/plugins/cmake.rs:18`（目标）、`src/plugins/terminal.rs:18`（终端）、
   `src/plugins/vcs_github.rs:22`（拉取请求）——共 9 块非中心面板，`editor` 的 anchor 是 Center 故不在内。
   期望值必须这样从生产贡献里抄，**不是**把 `tree()` 算出的值回抄当期望。
3. `src/action/views.rs:31` 文档写"否则 `-1`"，而函数返回的是 `u32::MAX`（`:45`；`-1` 是平台侧的
   `getMnemonicForToolWindow` 哨兵值，我们折成了 `u32::MAX`，`:32` 已另句说明）。把"否则 `-1`"改成
   "否则不计（折成 `u32::MAX`）"。**只改这一行注释，代码一字不动。**

**Interfaces:**
- Consumes: `ActionRegistry::groups()`、`Entry`、`rules::{tidy, group_enabled}`、`present`、`Unimplemented`
- Produces:
  - `tree::Node::{Item, Submenu, Separator}`
  - `tree::tree(Place, &App) -> Vec<Node>`（**载体无关的唯一产出面**）
  - `carrier::to_menus(&[Node], &App) -> Vec<gpui_kit::Menu>`
  - `carrier::install_bar(&mut App) -> Entity<AppMenuBar>`
  - `carrier::refresh(&mut App, &Entity<AppMenuBar>)`（后续状态变更只需再调它）

- [ ] **Step 1: 写失败的测试（树）**

```rust
#[cfg(test)]
mod tests {
    use super::*;
    // `Entry` 是 11·5 复审后新加的（合成注册表那两条用例要造条目）；`ActionRegistry` 走 `action::` 前缀。
    use crate::action::{self, ActionId, Entry, Place};
    use gpui_kit::TestAppContext;

    fn names(nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .map(|n| match n {
                Node::Separator => "|".to_string(),
                Node::Item { title, .. } | Node::Submenu { title, .. } => title.to_string(),
            })
            .collect()
    }

    #[gpui_kit::test]
    fn the_bar_tree_carries_twelve_top_level_groups_in_measured_order(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            assert_eq!(nodes.len(), 12);
            assert_eq!(names(&nodes)[0], "文件(F)");
            assert_eq!(names(&nodes)[11], "帮助(H)");
            // 新产出规则的另一半（见 Step 3 `build_inline`）：`catalog.rs:181-202` 那 10 个
            // `placeholder()` 顶层槽位表里就没写孩子，它们在常驻条上必须"照画 + 置灰 + 不消失"。
            // 不钉这一条，`table_empty_top_slot` 那个布尔就能被随手删掉而全绿——只有本条区分
            // "表里空"（照画）与"本位无可见后代"（消失）。
            let help = &nodes[11];
            assert!(
                matches!(help, Node::Submenu { enabled: false, children, .. } if children.is_empty()),
                "顶层空槽该照画且置灰，实测: {:?}",
                names(std::slice::from_ref(help))
            );
        });
    }

    #[gpui_kit::test]
    fn separators_are_tided_out_of_the_submenu(cx: &mut TestAppContext) {
        // FileMenu 表里首成员是一个子组、其后紧跟分隔线；不应出现首尾分隔线。
        cx.update(crate::app::init);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            let Node::Submenu { children, .. } = &nodes[0] else {
                panic!("文件(F) 该是子菜单");
            };
            assert!(
                !matches!(children.first(), Some(Node::Separator)),
                "首分隔线该去掉，实测: {:?}",
                names(children)
            );
            assert!(
                !matches!(children.last(), Some(Node::Separator)),
                "尾分隔线该去掉，实测: {:?}",
                names(children)
            );
        });
    }

    #[gpui_kit::test]
    fn the_output_side_retides_after_visibility_pruning(cx: &mut TestAppContext) {
        // 11·5 复审 I-3 补的前向修正：上面那条在今天的表上**不可能失败**（`FileMenu` 首成员是子组、
        // 尾成员是 `Exit`、内部无连续分隔线，`rules::tidy` 与产出端第二次整理都无事可做）。
        // 而 `rules.rs:11-15` 把"调用方裁完可见性必须在产出端再去一次重"写成 `tidy` 的**前置条件**，
        // 本片是第一个接这条前置条件的调用方——不合成一份"裁完才出现连续分隔线"的输入，
        // `tree.rs` 的第二次整理整段删掉也全绿。
        // 造法：三条条目，甲/丙的位集含 MainMenu+ActionSearch，乙只含 MainMenu；组 = [甲, Sep, 乙, Sep, 丙]。
        // 输入层 `rules::tidy` 对这份序列无事可做（无首尾线、无连续线）；在 `Place::ActionSearch` 上算
        // ⇒ 乙被 `present().visible` 裁掉 ⇒ 剩 [甲, Sep, Sep, 丙]，**两条相邻分隔线**。产出端必须并成一条，
        // 期望 `["甲","|","丙"]`；不并则 `["甲","|","|","丙"]` 立刻红。这才是第二次整理唯一的存在理由。
        let a = ActionId::new("Tide.A");
        let b = ActionId::new("Tide.B");
        let c = ActionId::new("Tide.C");
        cx.update(|cx| {
            let mut registry = action::ActionRegistry::default();
            registry.register(a.clone(), Entry::stub("甲", &[Place::MainMenu, Place::ActionSearch]));
            registry.register(b.clone(), Entry::stub("乙", &[Place::MainMenu]));
            registry.register(c.clone(), Entry::stub("丙", &[Place::MainMenu, Place::ActionSearch]));
            // `contribute` 返回的是"失败原因"，`None` 才是收下了——写 `.unwrap()` 会在成功时 panic。
            assert!(
                registry
                    .contribute(Group::new(
                        ActionId::new("TideMenu"),
                        "整理(T)",
                        true,
                        vec![
                            Member::Action(a),
                            Member::Separator,
                            Member::Action(b),
                            Member::Separator,
                            Member::Action(c),
                        ],
                    ))
                    .is_none(),
                "三条都登记过了，这个组该收得下"
            );
            cx.set_global(registry);
        });
        cx.read(|cx| {
            // 前提：输入层确实没有首尾/连续线，否则"第二次整理"的功劳会被第一次抢走。
            let raw = tree(Place::MainMenu, cx);
            let Node::Submenu { children: full, .. } = &raw[0] else {
                panic!("整理(T) 该是子菜单，实测: {:?}", names(&raw))
            };
            assert_eq!(
                names(full),
                vec!["甲".to_string(), "|".to_string(), "乙".to_string(), "|".to_string(), "丙".to_string()],
                "MainMenu 上三条都在、两条分隔线分开——这条先钉住输入形状"
            );
            let nodes = tree(Place::ActionSearch, cx);
            let Node::Submenu { children, .. } = &nodes[0] else {
                panic!("整理(T) 该是子菜单，实测: {:?}", names(&nodes))
            };
            assert_eq!(
                names(children),
                vec!["甲".to_string(), "|".to_string(), "丙".to_string()],
                "裁掉乙之后那两条相邻分隔线必须并成一条（产出端第二次整理）"
            );
        });
    }

    #[gpui_kit::test]
    fn an_empty_top_slot_survives_the_assembly_order_degradation(cx: &mut TestAppContext) {
        // 11·5 复审 M-3/M-4 的前向修正：`build_inline` 里 `table_empty_top_slot` 那个布尔
        // **有**生产触发点——`mod.rs` 取不到面板注册表时返回 `Vec::new()`，窗口组就变成表里空的槽。
        // 今天只有合成注册表证过它，而对照腿（换 `EditorPopup` 算一次空树）不具判别力：
        // 布尔自带 `&& place == Place::MainMenu`，删掉它 `EditorPopup` 那侧行为一字不变。
        // 走**裸 `action::install`**（不调 `app::init`，故没有面板注册表）把这条降级后果钉在树上：
        // 删掉布尔 ⇒ 常驻条从 12 格变 11 格（窗口整条消失），本条立刻红。
        cx.update(crate::action::install);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            assert_eq!(nodes.len(), 12, "空槽不许从常驻条上消失");
            let window = nodes
                .iter()
                .find(|n| matches!(n, Node::Submenu { title, .. } if title == "窗口(W)"))
                .expect("窗口组该照画在树上");
            let Node::Submenu {
                enabled, children, ..
            } = window
            else {
                panic!("窗口(W) 该是子菜单")
            };
            assert!(!enabled, "没内容的组置灰");
            assert!(children.is_empty(), "空就是空，不垫任何行");
        });
    }

    #[gpui_kit::test]
    fn stubs_and_live_entries_split_the_enabled_flag(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.read(|cx| {
            let nodes = tree(Place::MainMenu, cx);
            let Node::Submenu { children, .. } = &nodes[0] else {
                panic!("文件(F) 该是子菜单，实测: {:?}", names(&nodes))
            };
            let exit = children.iter().find_map(|n| match n {
                Node::Item { id, .. } if id.as_str() == "Exit" => Some(n),
                _ => None,
            });
            assert!(matches!(exit, Some(Node::Item { enabled: false, .. })));
            let window = nodes.iter().find(|n| matches!(n, Node::Submenu { title, .. } if title == "窗口(W)")).expect("窗口组");
            // 组自身有内容 ⇒ 可点开；里面的条目按 present 各自决定灰不灰。
            assert!(window_enabled(window));
            // 11·5 复审 I-2 补的前向修正：全片原本**没有任何一处**断过 `Node::Item { enabled: true }`
            // ——把 `tree.rs` 的 `enabled: p.enabled` 写成常量 `false` 也全绿，"现算的 9 条窗口条目点得动"
            // 这件本片真正的功能增量零证据。期望串取自生产 `src/plugins/terminal.rs:18` 的 title「终端」。
            let Node::Submenu { children, .. } = window else {
                panic!("窗口(W) 该是子菜单")
            };
            assert!(
                children.iter().any(|n| matches!(n,
                    Node::Item { title, enabled: true, .. } if title == "终端")),
                "Live 行在树里必须 enabled:true，否则窗口菜单整条点不动。实测: {:?}",
                names(children)
            );
        });
    }

    #[gpui_kit::test]
    fn shortcut_only_entries_never_reach_the_tree(cx: &mut TestAppContext) {
        // 11·5 复审 I-1 的前向修正：原写法断的是 `names()`（取 `title`、且不递归），而两条 kit 行的
        // title 是「关闭面板」「最大化/还原停靠区」（`catalog.rs:108,114`），永远不可能以 `kit:` 开头
        // ⇒ 恒真、零证据。`kit:` 只存在于 **id** 侧，且必须**递归**进子菜单才谈得上"不进树"。
        cx.update(crate::app::init);
        cx.read(|cx| {
            // 先证表里确有这两条，否则"不进树"成了同义反复。
            let registry = action::ActionRegistry::global(cx);
            assert!(registry.entry(ActionId::new("kit:ClosePanel")).is_some());
            assert!(registry.entry(ActionId::new("kit:ToggleZoom")).is_some());
            fn collect(nodes: &[Node], out: &mut Vec<String>) {
                for node in nodes {
                    match node {
                        Node::Item { id, .. } => out.push(id.as_str().to_string()),
                        Node::Submenu { children, .. } => collect(children, out),
                        Node::Separator => {}
                    }
                }
            }
            let mut ids = Vec::new();
            collect(&tree(Place::MainMenu, cx), &mut ids);
            assert!(
                !ids.iter().any(|id| id.starts_with("kit:")),
                "纯键位动作不进菜单，实测 {} 个 id: {:?}",
                ids.len(),
                ids
            );
        });
    }

    #[gpui_kit::test]
    fn the_popup_places_compute_empty_this_slice(cx: &mut TestAppContext) {
        // 编辑器右键 / 面板齿轮两个位：这期没有任何条目声明它们，缝必须是"算得出空树"
        // 而不是"没接线就 panic"。这条断言同时是防泄漏的闸门——将来谁往这两个位漏了条目，
        // 这里会先响，而不是等到切片 12 做载体时才发现。
        cx.update(crate::app::init);
        cx.read(|cx| {
            assert!(tree(Place::EditorPopup, cx).is_empty());
            assert!(tree(Place::ToolwindowPopup, cx).is_empty());
        });
    }

    fn window_enabled(node: &Node) -> bool {
        matches!(node, Node::Submenu { enabled, .. } if *enabled)
    }
}
```

- [ ] **Step 2: 跑测试确认失败**

Run: `rustup run 1.100.0 cargo test action::tree 2>&1 | tail -20`
Expected: 编译失败 `E0432 unresolved import crate::action::tree`（先建只含 tests 的 `src/action/tree.rs` 并加 `pub mod tree;`）。

- [ ] **Step 3: 写树与投影**

`src/action/tree.rs`：

```rust
//! 载体无关的产出面：内核表 + 一个 `Place` ⇒ 一棵可直接画的节点树（spec §5 第 2 步）。
//!
//! 这里**不出现任何 kit/gpui 的菜单类型**：常驻条吃 `carrier::to_menus`，汉堡将来吃
//! 同级的 `to_popup_items`，两者共用本文件。`Node` 带 `icon` 与 `id`，就是为了让第二个
//! 消费者不必回头改内核。

use gpui_kit::{App, SharedString};

use crate::action::{self, ActionId, Group, Kind, Member, Place, rules};

// 两个 icon 这期只写不读：常驻条的 `OwnedMenuItem::Action` 没地方放图标，
// 而树必须带得上，否则切片 12 做汉堡/工具栏时要回头改内核（留缝清单第 1 条）。
#[allow(dead_code)]
pub enum Node {
    Item {
        id: ActionId,
        title: SharedString,
        icon: Option<SharedString>,
        enabled: bool,
    },
    Submenu {
        id: ActionId,
        title: SharedString,
        icon: Option<SharedString>,
        enabled: bool,
        children: Vec<Node>,
    },
    Separator,
}

/// 现算一棵树。平台"点开才 fillMenu"的等价物：调用它的时候才算。
pub fn tree(place: Place, cx: &App) -> Vec<Node> {
    let registry = action::ActionRegistry::global(cx);
    registry
        .groups()
        .iter()
        .flat_map(|group| build_inline(group, place, cx))
        .collect()
}

fn build_group(group: &Group, place: Place, cx: &App) -> Node {
    Node::Submenu {
        id: group.id.clone(),
        title: group.title.clone(),
        icon: None,
        enabled: rules::group_enabled(group),
        children: build_members(&group.children, place, cx),
    }
}

/// 子组该不该成为一个节点：`popup` = 一个可点开的子菜单；否则是容器，就地摊平。
/// `FileOpenGroup` / `FileMainSettingsGroup` 走后者，界面上才是"打开…/设置…都是平铺行"。
fn build_inline(group: &Group, place: Place, cx: &App) -> Vec<Node> {
    if group.popup {
        let node = build_group(group, place, cx);
        // 2026-12-16 派工前体检补的产出规则。原计划这里无条件 `vec![node]`，那样
        // `tree(Place::EditorPopup)` 会吐出 12 个空壳子菜单，Step 1 的
        // `the_popup_places_compute_empty_this_slice`（断 `is_empty()`）与实现自相矛盾。
        // 规则本身是平台那条：`ActionUpdater.kt:470-500` 的 `hideEmpty` —— 本位下没有任何
        // 可见后代的 popup 组不进树（`rules.rs:40-56` 记着这条"故意暂不译"的差形，本片就是落点）。
        // 唯一的"照画"例外是 spec §1 的顶层空槽：`catalog.rs:181-202` 有 10 组走 `placeholder()`，
        // 表里根本没写孩子，它们在常驻条上必须照画、置灰、不消失。
        let table_empty_top_slot = group.children.is_empty() && place == Place::MainMenu;
        if node.children.is_empty() && !table_empty_top_slot {
            Vec::new()
        } else {
            vec![node]
        }
    } else {
        build_members(&group.children, place, cx)
    }
}

fn build_members(members: &[Member], place: Place, cx: &App) -> Vec<Node> {
    let nodes: Vec<Node> = rules::tidy(members)
        .into_iter()
        .flat_map(|member| match member {
            Member::Separator => vec![Node::Separator],
            Member::Action(entry_id) => {
                let p = action::present(entry_id.clone(), place, cx);
                if !p.visible {
                    return Vec::new(); // 该位不可见 ⇒ 消失（与"空组置灰"是两回事）
                }
                let icon = action::ActionRegistry::global(cx)
                    .entry(entry_id.clone())
                    .and_then(|entry| entry.icon.clone());
                vec![Node::Item {
                    id: entry_id.clone(),
                    title: p.text,
                    icon,
                    enabled: p.enabled,
                }]
            }
            Member::Group(child) => build_inline(child, place, cx),
        })
        .collect();
    // tidy 只在输入层去了首/尾/连续；子项被 present 打掉或组被摊平之后可能新冒出首尾分隔线，再来一次。
    let mut out: Vec<Node> = Vec::with_capacity(nodes.len());
    for node in nodes {
        if matches!(node, Node::Separator)
            && (out.is_empty() || matches!(out.last(), Some(Node::Separator)))
        {
            continue;
        }
        out.push(node);
    }
    while matches!(out.last(), Some(Node::Separator)) {
        out.pop();
    }
    out
}
```

> 不变式：**`Node::Submenu` 只在 `Group::popup == true` 时产出**，所以它不需要带 `popup` 字段；非 popup 组的成员直接进父级列表，它自己的 `title` 因此永远不上屏（Task 11·2 把那两个容器组的 title 写成 `""` 就是这个道理）。

`src/action/carrier.rs`：

```rust
//! 第一个消费者：常驻菜单栏。`Vec<Node>` → kit `Vec<Menu>` → `GlobalState` 快照 + `reload`。
//!
//! kit 的 `AppMenuBar` 是静态快照（`reload` 从 `GlobalState::app_menus()` 整棵 clone，
//! `crates/component/src/menu/app_menu_bar.rs:51-60`）。本层不改库，用**状态变更即重算**补掉
//! 那个"点开不重算"的缺陷：`refresh` 是唯一入口，谁的状态变了谁调它。

use gpui_kit::component::{GlobalState, menu::AppMenuBar};
use gpui_kit::{App, Entity, Menu, MenuItem};

use crate::action::{ActionRegistry, Kind, Unimplemented};
use crate::action::tree::Node;

pub fn to_menus(nodes: &[Node], cx: &App) -> Vec<Menu> {
    nodes
        .iter()
        .filter_map(|node| match node {
            Node::Submenu {
                title,
                enabled,
                children,
                ..
            } => Some(Menu {
                name: title.clone(),
                items: children.iter().map(|child| to_item(child, cx)).collect(),
                disabled: !enabled,
            }),
            _ => None,
        })
        .collect()
}

fn to_item(node: &Node, cx: &App) -> MenuItem {
    match node {
        Node::Separator => MenuItem::Separator,
        Node::Submenu {
            title,
            enabled,
            children,
            ..
        } => MenuItem::Submenu(Menu {
            name: title.clone(),
            items: children.iter().map(|child| to_item(child, cx)).collect(),
            disabled: !enabled,
        }),
        Node::Item {
            id, title, enabled, ..
        } => MenuItem::Action {
            name: title.clone(),
            action: real_action(id, cx),
            os_action: None,
            checked: false,
            disabled: !enabled,
        },
    }
}

/// Stub 没有动作值可产，垫一个永不被派发的 `Unimplemented`：`MenuItem::Action`
/// 没有"无动作"变体（gpui-0.3.0 `src/platform/app_menu.rs:261-277`）。
fn real_action(id: &crate::action::ActionId, cx: &App) -> Box<dyn gpui_kit::Action> {
    let entry_id = id.clone();
    match ActionRegistry::global(cx).entry(entry_id) {
        Some(entry) => match &entry.kind {
            Kind::Live { make, .. } => make(),
            Kind::Stub => Box::new(Unimplemented),
        },
        None => Box::new(Unimplemented),
    }
}

/// 建条 + 首灌。`Workspace::new` 拿它建字段。
pub fn install_bar(cx: &mut App) -> Entity<AppMenuBar> {
    let bar = AppMenuBar::new(cx);
    refresh(cx, &bar);
    bar
}

/// 重算并推给 kit。状态变更（工程加载、面板开合、主题切换）时再调一次即可——
/// 载体不需要知道为什么变，内核也不需要知道谁在消费它。
pub fn refresh(cx: &mut App, bar: &Entity<AppMenuBar>) {
    let nodes = crate::action::tree::tree(crate::action::Place::MainMenu, cx);
    // 原生菜单那条路（macOS）与 kit 自绘读的那份快照都要喂齐，别留一半新一半旧。
    // 2026-12-16 派工前体检改的一行：原计划写 `cx.set_menus(menus.clone())`，**编译不过**——
    // `Menu` 与 `MenuItem` 在 gpui-0.3.0 都没有 `Clone`（`src/platform/app_menu.rs:3-13`、`:76-97`，
    // `MenuItem::Action` 那格装的是 `Box<dyn Action>`），而 `Menu::owned(self)` 消耗 self（`:38-44`）。
    // 于是投影两次：`to_menus` 是纯函数，两次只是把 `Kind::Live.make` 跑两遍，没有别的副作用。
    cx.set_menus(to_menus(&nodes, cx));
    let owned: Vec<_> = to_menus(&nodes, cx).into_iter().map(|m| m.owned()).collect();
    GlobalState::global_mut(cx).set_app_menus(owned);
    bar.update(cx, |bar, cx| bar.reload(cx));
}
```

carrier 测试（断在**产出面与快照**上，不像素）：

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{Place, tree::tree};
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn the_projection_keeps_every_stub_disabled(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        let menus = cx.read(|cx| to_menus(&tree(Place::MainMenu, cx), cx));
        let file = menus.iter().find(|m| m.name == "文件(F)").expect("文件组");
        let exit = file
            .items
            .iter()
            .find_map(|item| match item {
                MenuItem::Action { name, disabled, .. } if name == "退出(X)" => Some(*disabled),
                _ => None,
            })
            .expect("退出(X) 该在文件组里");
        assert!(exit, "Stub 行必须置灰而不是消失（spec §1 全列）");
    }

    #[gpui_kit::test]
    fn refresh_writes_the_snapshot_kit_will_render(cx: &mut TestAppContext) {
        cx.update(crate::app::init);
        cx.update(|cx| {
            let bar = install_bar(cx);
            let names: Vec<String> = GlobalState::global(cx)
                .app_menus()
                .iter()
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(names.len(), 12);
            assert_eq!(names[0], "文件(F)");
            assert_eq!(names[10], "窗口(W)");
            // 11·5 复审 I-4 补的前向修正：`refresh` 写了**两条**路（`cx.set_menus` 给原生菜单那条，
            // `set_app_menus` 给 kit 自绘读的快照），而 `carrier.rs:82-86` 的整段注释讲的就是
            // "两条都要喂齐，别留一半新一半旧"——原用例只读了快照那一半，`set_menus` 那一写零断言。
            // 通道是现成的：`App::get_menus()`（gpui-0.3.0 `src/app.rs:3170`），测试后端
            // `src/platform/test/platform.rs:756-761` 的 `set_menus` 真把 `Vec<OwnedMenu>` 存下来、
            // `get_menus` 原样返回。任务书只封了 `window.find("app-menu-bar")`，没封这条。
            let native: Vec<String> = cx
                .get_menus()
                .expect("set_menus 写过就该读得到")
                .iter()
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(native, names, "两条通路喂的必须是同一份内容");
            drop(bar);
        });
    }

    #[gpui_kit::test]
    fn refresh_recomputes_from_the_registry_after_a_state_change(cx: &mut TestAppContext) {
        // 11·5 复审 I-4 的第二腿：`refresh` 的对外承诺是"状态变更即重算"，而生产里它只在
        // `install_bar` 内部被调过一次（那次内容必然还是初值）。这条把承诺变成断言：
        // 建条之后换一份只含 1 组的 `ActionRegistry`，再 `refresh`，快照与原生两边都得跟上。
        cx.update(crate::app::init);
        cx.update(|cx| {
            let bar = install_bar(cx);
            assert_eq!(GlobalState::global(cx).app_menus().len(), 12);
            let mut registry = ActionRegistry::default();
            // 同上：`contribute` 的 `None` 才是成功，`.unwrap()` 会 panic。
            assert!(
                registry
                    .contribute(Group::new(
                        ActionId::new("SoloMenu"),
                        "唯一(U)",
                        true,
                        Vec::new(),
                    ))
                    .is_none(),
                "空组没有子项可校验，该收得下"
            );
            cx.set_global(registry);
            refresh(cx, &bar);
            let names: Vec<String> = GlobalState::global(cx)
                .app_menus()
                .iter()
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(names, vec!["唯一(U)".to_string()], "refresh 必须重算，不能吃初值");
            let native: Vec<String> = cx
                .get_menus()
                .expect("原生那条路也得跟着重算")
                .iter()
                .map(|m| m.name.to_string())
                .collect();
            assert_eq!(native, names, "重算之后两边仍须一致");
            drop(bar);
        });
    }

    #[gpui_kit::test]
    fn a_nested_submenu_projects_to_a_submenu_item(cx: &mut TestAppContext) {
        // 11·5 复审 M-5 补的：`to_item` 的 `Node::Submenu` 分支（`carrier.rs:36-45`）在今天的表上
        // **永远走不到**（`catalog.rs:13-21` 把 popup 子组建成了 `Member::Action`），所以"三级菜单"
        // 的投影形状零覆盖，而切片 12 的 File 子树正要吃它。合成一棵三层树证形状，不靠生产表。
        cx.update(crate::app::init);
        let menus = cx.read(|cx| {
            to_menus(
                &[Node::Submenu {
                    id: ActionId::new("L1"),
                    title: "一层".into(),
                    icon: None,
                    enabled: true,
                    children: vec![Node::Submenu {
                        id: ActionId::new("L2"),
                        title: "二层".into(),
                        icon: None,
                        enabled: false,
                        children: vec![Node::Item {
                            id: ActionId::new("L3"),
                            title: "三层".into(),
                            icon: None,
                            enabled: true,
                        }],
                    }],
                }],
                cx,
            )
        });
        let MenuItem::Submenu(inner) = &menus[0].items[0] else {
            panic!("二层该投影成 MenuItem::Submenu");
        };
        assert_eq!(inner.name, "二层");
        assert!(inner.disabled, "enabled:false 该投影成 disabled:true");
        let MenuItem::Action { name, disabled, .. } = &inner.items[0] else {
            panic!("三层该投影成 MenuItem::Action");
        };
        assert_eq!(name, "三层");
        assert!(!disabled);
    }
}
```

**11·5 复审后追加的四处小改（都在本片，别留到 11·6）**：

> 上面三条新 carrier 用例要 `ActionId`/`Group`/`Member` 进 `src/action/carrier.rs` 的测试模块
> （`use crate::action::{ActionId, Group, Member};`；`ActionRegistry`、`MenuItem`、`GlobalState`、
> `Menu`、`refresh` 已在文件头或 `super::*` 里）。按编译器提示补，**不要**为此改生产 import 的形状。

1. **I-5 库侧差形必须记档**（这条最硬）。复审官逐字读了库，控制者已复核：
   `crates/component/src/menu/app_menu_bar.rs` **全文 0 次出现 `disabled`**（顶层 12 个组标题不灰）；
   `crates/component/src/menu/popup_menu.rs:122-129` 的 `submenu()` 构造时**写死 `disabled: false`**，
   `:914-917` 把 `OwnedMenuItem::Submenu` 交给它时丢掉了 `submenu.disabled`（嵌套组标题也不灰）；
   只有叶子 `OwnedMenuItem::Action` 的 `disabled` 被接住（`:895-904`）。
   ⇒ spec §1"空组 disable 而非消失"与 §5"空组置灰不消失"在**组这一级只实现了"不消失"**。
   今天画面看不出来（12 个顶层组全有内容 ⇒ `enabled` 全 true），不是现行 bug，但**必须写进
   `carrier.rs` 模块文档**（库侧事实 + 两个 path:line），并在 `tree.rs` 那条 `assert!(!enabled, ...)`
   旁点明"这是内核侧的灰，载体今天不把它画出来"。库只读，没有别的合法通路；不改代码。
   同时登记为切片 12 的库侧议题（`docs/…-m5-action-layer-design.md` 的留缝清单由 11·6 落）。
2. **M-6**：`the_projection_keeps_every_stub_disabled` 名字里的 "every" 今天只查了 `退出(X)` 一行。
   改成数 `FileMenu` 里 `disabled == true` 的**行数**并钉死——期望值自己从 `src/action/catalog.rs`
   的 `FileMenu` 构造块数出来（写清行号范围），不要凭记忆，也不要从被测函数回算。
3. **M-7**：`Kind::Live` 的文档（`src/action/mod.rs:59-71`）补一句契约——"`make()` 必须是纯构造：
   同一条目在一次 `refresh` 里可能被调用多次（`carrier::refresh` 投影两次）"。复审官核过今天三个
   `make` 闭包确实只装箱、零副作用，但类型 `Rc<dyn Fn() -> Box<dyn Action>>` 不禁副作用，
   这句契约把未证前提换成显式约定。
4. **M-5 的另一半（顶层不变式）**：`tree.rs` 补一腿
   `assert!(nodes.iter().all(|n| matches!(n, Node::Submenu { .. })), "常驻条顶层只该是组")`。
   今天 `to_menus` 的顶层 `_ => None`（`carrier.rs:28`）会静默丢掉非子菜单节点，而这条不变式
   只被 `nodes.len() == 12` 间接挡着——直接断它，比在载体侧出声便宜。
5. **M-1/M-2/M-8c 文档卫生（CONVENTIONS §7 禁止过程性出处注释）**：
   `mod.rs:10-12` 的 allow 台账已过期（`Entry::icon` 摘了、`tree.rs` 那条覆盖三格）；
   `rules.rs:6-7` 仍写"三条规则只有测试读点……逐条放行"（`68a90ae` 之后 `rules.rs` 的 allow 为 0）；
   `rules.rs:38-51` 的 `group_enabled` 文档没提结构版 `hideEmpty` 已在 `tree::build_inline` 落地；
   `carrier.rs:83`、`mod.rs:50`、`mod.rs:290`、`tree.rs:61-64` 四处"原计划写…/11·5 摘掉了…/体检改的一行"
   属评审过程叙述——**只保留"为什么现在这样写"那半句**（`Menu` 无 `Clone`、`owned(self)` 消耗 self、
   `dead_code` 不看 derive），删掉"原计划/体检/第 N 条"那半句。这批句子是我在任务书代码块里逐字带的，
   责任在我，不是实现者。

`src/chrome/title_bar.rs`（整文件替换；43px 带内插一格，不新增行）：

```rust
pub fn title_bar(
    project: Option<&str>,
    menu_bar: Entity<AppMenuBar>,
    cx: &App,
) -> impl IntoElement {
    TitleBar::new().h(theme::chrome(cx).title_bar_height).child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .text_sm()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("keyide"))
            .child(div().child(SharedString::from(project.unwrap_or("未打开工程"))))
            // 常驻菜单栏：CLion 合并态就是 12 个中文标题排在这条 43px 带里（spec §2 第 7 条）。
            // kit 自己管横排、左右键移动与悬停切换，这里只给位置。
            .child(div().flex_1().size_full().child(menu_bar)),
    )
}
```

补 `use gpui_kit::component::menu::AppMenuBar;` 与 `use gpui_kit::{Entity, IntoElement}` 中缺的那几个（现有 import 见文件头 1-9 行）。

`src/workspace.rs`：结构体加字段 `app_menu_bar: Entity<AppMenuBar>`，`Workspace::new` 里 `Self { app_menu_bar: crate::action::carrier::install_bar(cx), … }`（`cx` 此处是 `&mut Context<Self>`，`install_bar` 要 `&mut App`——用 `cx.app_mut()` 或直接以 `cx` 作参数，gpui 的 `Context` 有 deref_mut；按编译器提示取最直的一条，**不要为了它改 carrier 签名**），`src/workspace.rs:263` 改：

```rust
            .child(chrome::title_bar::title_bar(
                None,
                self.app_menu_bar.clone(),
                cx,
            ))
```

- [ ] **Step 4: 跑三门禁 + 起一次真窗口**

Run: `rustup run 1.100.0 cargo fmt --all && rustup run 1.100.0 cargo fmt --all -- --check && rustup run 1.100.0 cargo clippy --all-targets -- -D warnings && rustup run 1.100.0 cargo test`

再人工开一次窗口确认 12 条标题真在带里、文件组能点开且灰行看得见。**不许用 `window.find("app-menu-bar")` 断言**：kit 的 `AppMenuBar` 全文没有 `.test_support()`（已实测），无头 `find` 看不见它；要在像素上断言只能改库 ⇒ 违反只读约束。所以本片把断言压在产出面与快照上，视觉部分靠人工 + 门 4 的无损对拍（spec §1，仍缺载体展开态参考图，见 §8 缺口 2）。

- [ ] **Step 5: 提交**

```bash
git add src/action/tree.rs src/action/carrier.rs src/action/mod.rs src/chrome/title_bar.rs src/workspace.rs
git commit -m "feat(keyide): 常驻菜单栏作为动作内核的第一个消费者（切片 11·5）"
```

---

## Task 11·6：留缝入账与文档同步

**Files:**
- Modify: `docs/2026-12-16-m5-action-layer-design.md`（§3 裁定结案、§4 对象模型落地修正、§6 撞键裁定、§9 切片序改 6 片并把命令面板推到切片 12、§10 追加"本切片不做"的两条）
- Modify: `PLAN.md`（§2.1 标题栏左：常驻条已落地；§4 缺口表：缺口 2/3/4 状态与本切片新增项）
- Modify: `CONVENTIONS.md`（§2 那棵模块树补 `action/` 六个文件与各自职责，并补一条依赖方向约束：`action/` 只读 `plugin::Registry` 与 `dock::FocusToolWindow`（键位派发目标），不得依赖 `chrome/`、`workspace.rs`；`carrier.rs` 是本切片唯一允许触到 kit 菜单类型（`Menu`/`AppMenuBar`/`GlobalState`）的文件，内核其余文件零 kit 词汇）。先例：切片 10 的 `3c480a8 docs(keyide): 同步切片 10 的模块树与规格改动面`。

**Interfaces:**
- Consumes: 前五片的实际落地形态
- Produces: 无代码接口。**交付物是"下一片能照着开工"的三处文字**：spec §9 的切片 12 行（命令面板，含 `Command::filterable(false)` 这个已核事实）、留缝清单表里四个接入点的当前 path:line、`unverified:` 待钉 id 清单。

- [ ] **Step 1: 导出待钉 id 清单**

Run: `grep -rn "unverified:" src/action`
Expected: 输出若干行，逐条抄进 spec §8.1 的"待钉"注记（当前已知：`新建(N)`、除 FileMenu 外 11 组的整组成员）。

- [ ] **Step 2: 改 spec**

§3 顶部注记从"载体待重新裁定"改成结案陈述，写明 B、理由与"若改判 A，`tree()` 与内核零改动"这句结构性结论。§4 追加落地修正三条：`ActionId` 由 `&'static str` 改 `SharedString`（运行时拼 id）、`Kind::Live` 的 `make` 由 `fn` 指针改 `Rc<dyn Fn>`（闭包捕获 `PanelName`）、`Entry` 由 `{Live,Stub}` 枚举改结构体 + `Kind`（present 与每个消费者都要无条件拿文本，分开存逼出 match）。§6 补 shift ESCAPE 的撞键裁定结论。§9 表改成 6 行，命令面板那行换成"切片 12"。§10 追加：`WindowMenu` 之外的 11 组只有 `unverified:` 空壳；组可用态暂未译"子项全灰则组灰"（`ActionUpdater.kt:470-500`：`:493-495` 的 disable 条件其实是 `!hasVisible` 而非 `!hasEnabled`，`!hasEnabled` 走 `:500` 的 hide 分支），理由见 `rules.rs` 文档注释。**另需登记出处缺口**：spec §1 与 `PLAN.md:644` 引的 `Presentation.java:90,755-779` / `:80,90,727-737`（`IS_DISABLE_GROUP_IF_EMPTY` 默认 true）在本地 partial clone 里**取不到该文件**——2026-12-16 实测 `git ls-tree HEAD:platform/ide-core/src/com/intellij/openapi/actionSystem` 只有 `ActionPlaces.java`、`ActionWithDelegate.java`、`IdeActions.java`、`PlatformCoreDataKeys.java`、`SeparatorAction.java` 五项。"空组照画但置灰"这一结论现由已实测的 `ActionUpdater.kt:470`+`:493-495` 单独支撑；默认值那一档在 spec 里标成**待上游复核**，不许伪装成本地已核。

- [ ] **Step 3: 改 PLAN.md**

§2.1「标题栏左」行补落地状态（常驻条已进 43px 带、汉堡待切片 12）；§4 缺口表把"载体展开态取证"标为**门 4 未结**，并写清 `tools/grab_window.py 'clion64.exe'` 是下一步（缺口 5 的色值同批）。

- [ ] **Step 4: 跑三门禁**

Run: `rustup run 1.100.0 cargo fmt --all -- --check && rustup run 1.100.0 cargo clippy --all-targets -- -D warnings && rustup run 1.100.0 cargo test`
Expected: 全绿（纯文档片，测试数不变）。

- [ ] **Step 5: 提交**

```bash
git add docs/2026-12-16-m5-action-layer-design.md PLAN.md
git commit -m "docs(keyide): 同步切片 11 的载体裁定与四个留缝点（切片 11·6）"
```

### 11·5 收官后追加给 11·6 的账

来源是 11·1..11·5 各轮复审与控制者实测，**不在上面 Step 1–5 里**。加了 B 条之后 11·6 不再是纯文档片：它多改 `src/action/mod.rs` 与 `src/action/catalog.rs` 各一处，Step 5 的 `git add` 相应要带上这两个文件。

**A. 注释行号漂移（2026-12-16 实测真值）**——`mod.rs` 因 M1 改动行位整体移动，下列引用已指错：

| 引用处 | 现在写的 | 真值 | 指的是什么 |
| --- | --- | --- | --- |
| `catalog.rs:101` | `mod.rs:110` | `mod.rs:125-126` | `Entry::shortcut_only` 的文档行（`kit:` 约定那条） |
| `catalog.rs:338` | `mod.rs:277` | `mod.rs:287` | `if let Some(panels) = cx.try_global::<crate::plugin::Registry>()`（注记在 `:284`） |
| `catalog.rs:367` | `mod.rs:277` | `mod.rs:287` | 同上那条降级分支 |
| `views.rs:252` | `mod.rs:107` | `mod.rs:120` | `enabled: Rc::new(|_| true)` |
| `views.rs:254` | `mod.rs:243-257` | `mod.rs:253-264` | `present()` 起 `:253`，`visible: entry.places.contains(&place)` 在 `:264` |
| `views.rs:128` | `plugin/mod.rs:141-150` | `plugin/mod.rs:130-146` | `pub(crate) fn accept` 在 `:130` |
| `views.rs:126` | `plugin/mod.rs:195` | **不用改** | 实测 `:195` 正是夹具工厂 `Arc::new(|_| panic!(…))` |

改法：这些注释一律**以符号名为主、行号为辅**（例："本仓 `action::install` 里 `try_global` 那一支"），下次再漂不至于整条失效。

**B. 补做 11·4 复审 Important #3 的注册表计数口。** 当时裁定推后的唯一理由是"`ActionRegistry` 没有生产读点，加了就得挂 `allow`，破只降不升"——**这个前提在 11·5 之后已不成立**：`tree()` 走 `registry.groups()`、`carrier::real_action` 走 `registry.entry()`。做法：给 `ActionRegistry` 加一个只读计数口（`groups()` 已有，补 `entries()` 的长度或一个 `counts()`），把 `catalog.rs:241-260` 那条现在**由被测函数自身现算期望值**的用例换成断绝对条数（动作条目数与组数按 `catalog.rs` 实测写出，不许回算），从而把"`entries` 与 `members` 将来分叉"这条缝变成会响的断言。新口若无生产读者，就只让测试读并把 `allow` 写上留给谁——**但优先选成对有读点的形状**，别凭添放行。

**C. 两个平台锚点的新路径必须回写三处。** 11·4 复审官按旧路径 `openapi/wm/ex/impl/…` 在 clone HEAD `7f5226889` 核不到（该布局已迁移）。实测真值：

- `platform/platform-impl/src/com/intellij/ide/actions/ToolWindowsGroup.java`：`:40` `getChildren`、`:51` `manager.getToolWindows()`、`:75` `sort`、`:79-80` comparator、`:83-86` `Integer.MAX_VALUE`
- `platform/platform-impl/src/com/intellij/ide/actions/ActivateToolWindowAction.kt`：`:80` `"Activate${id.replace(" ", "")}ToolWindow"`、`:89-112` mnemonic、`:106` `VK_0..VK_9`、`:112` 返回 `-1`

要写进：`docs/2026-12-16-m5-action-layer-design.md:73` 一带、`.scratch/m5-research/platform-registration-keymap.md:295-298`、`src/action/views.rs:30-31` 与 `:50-51` 的注释。取证只用 `git ls-tree`（限定目录）+ `git show HEAD:<path>`，**禁止** `git grep`/`log -S`/`checkout`/`sparse-checkout`，且**不得往 `_ref` clone 里写**；全仓 `git ls-tree -r` 会超时，别跑。`.scratch/` 不入库，spec 与注释才是入库件。

**D. 把组级置灰的库侧差形登记为切片 12 议题（I-5）。** 现状只写在 `carrier.rs` 模块文档里，对外台账没有：kit 仅接叶子 `MenuItem::Action` 的 `disabled`（`popup_menu.rs:895-908`，那一格在 `:907`；原文写 `:895-904` 收在 `.item(` 那行，11·6 J 条已更正），`submenu()` 构造写死 `disabled: false`（`:122-129`）且 `:914-917` 丢弃 `submenu.disabled`，顶层 `app_menu_bar.rs` 全文 0 次 `disabled` ⇒ spec §1/§5 的"空组置灰"今天只兑现"不消失"。内核那两格写入照留（差形记档），三条出路（改库 / 载体自绘 / 接受组不灰）**待用户终审**，"库只读"是当前硬约束——spec §9 的切片 12 行要把这条和"命令面板"并列为待决项。

**E. `shortcut_only_entries_never_reach_the_tree` 的真实钉点要更正注释。** 控制者 2026-12-16 变异实测：把 `tree.rs` 的 `if !p.visible { return Vec::new(); }` 关掉，这条**不会变红**——`kit:ClosePanel`/`kit:ToggleZoom` 从没被 `catalog.rs` 放进任何 `Member::Action`，所以它今天钉的是"表里不放"这一事实，可见性裁剪的闸门是 `the_output_side_retides_after_visibility_pruning`（关掉裁剪它立刻红）。当前注释写的"这道闸就是 `present().visible` 那一句"与实测不符，会把下一个改表的人带偏，改成如实描述两条用例的分工。

**F. 计数与措辞更正。** `2decdea` 提交信息里的计数、~~`unverified:` 实测 **27 处**~~、`searchable` 子项是**推测**而非实测（spec 里要标"待钉"）、~~`Vcs.Import` 是第 10 槽的**真实 id**（不是占位符）~~。`Presentation.java:90,755-779` / `:80,90,727-737` ~~取不到该文件~~ 一事 Step 2 已写"待上游复核"，本条只补前面四项。

> **11·6 实测后的三条回改（2026-12-16，控制者；本追加块是派工文本，落笔时三条都还是错的）**：
> ① `unverified:` 是 **28 处**，不是 27；② 第 10 槽的真实 id 是 **`VcsGroups`**（`VcsActions.xml:90` 声明、`:122` 挂进 MainMenu；`Vcs.Import` 是它内部 `:119` 的深子组），本块上方 Step 的样例代码已按此改名；③ `Presentation.java` **取得到**——先前"取不到"是我把克隆路径写成了仓内 `keyide/_ref/`，真身在仓库外的 `D:/Users/ASUS/ZCodeProject/_ref/intellij-community`（`platform/editor-ui-api/...`，1095 行），所引四处钉点逐行验真。三条的取证全表见 spec §11 与 `.superpowers/sdd/…/task-11-6-report.md`。

**G. 派工前必须重生成 brief。** 现存的 `.superpowers/sdd/…/task-11-6-brief.md` 是旧版计划文本生成的，不含本追加块；用 `task-brief docs/2026-12-16-slice-11-m5-action-layer-plan.md 11·6` 重新生成（文件名里是中点 U+00B7）。

### 11·5 再复审（Approved）追加的四条

再复审报告：`.superpowers/sdd/2026-12-16-slice-11-m5-action-layer-plan/task-11-5-rereview.md`（裁定 Approved，13 条里 12 条已修、M-1 部分，新问题 4 条全 Minor）。以下四条与上面的 A–G 并做，**都落在 11·6**。

**H. 产出端第二次整理缺两条腿（N-1，需要动 `tree.rs` 测试）。** 控制者与再复审官**各自独立**实测：

* 删掉去尾支（`tree.rs:121-123` 的 `while matches!(out.last(), Some(Node::Separator)) { out.pop(); }`）⇒ `test result: ok. 156 passed; 0 failed`
* 把去首支的 `out.is_empty()` 改成 `false`（`tree.rs:115`）⇒ `test result: ok. 9 passed; 0 failed`（`cargo test action::tree`）
* 只有"并相邻"支有牙（Mut#6 实测红在 `the_output_side_retides_after_visibility_pruning`，`left: ["甲","|","|","丙"]` vs `right: ["甲","|","丙"]`）

去首支不是死码：在"首个条目被裁掉"的形状下它是可达的。最小修法（写进 `tree.rs:328-396` 那条合成用例，别再新建用例）：把现有三条序列扩成能同时造出**首线**与**尾线**的形状——例如组 = `[Sep, 甲(只 MainMenu), 乙(两位)]` 与 `[甲(只 MainMenu), 乙(两位), Sep]` 两种（或一条组里塞够成员一次造出两端），断 `Place::ActionSearch` 上 `names(children)` **既不以 `|` 开头也不以 `|` 结尾**。改完必须自己重跑上面两条变异，确认它们这回会红，并把输出贴进报告。

**I. 放行计数措辞更正（M-1，源码注释一处）。** `src/action/mod.rs:11` 写"本目录只剩两处放行"，实测 `src/action` 真实属性是 **3 处**：`mod.rs:28 unused_imports`（计划点名的模块根再出口）、`mod.rs:54 dead_code`（`Place` 两个弹层位）、`tree.rs:18 dead_code`（`Node` 的 icon/子菜单 id 缝）。`tree.rs:17` 那句"剩这一条加 `mod.rs` 上为 `Place` 保留的那条"同错。两处改成如实计数（并给 `mod.rs:28` 署上它留给谁，与本目录"每处放行必须写明接手对象"的规矩一致）。基线是 11·4 收官的 9 处（`mod.rs` 6 + `rules.rs` 3），只降不升的结论不变。

**J. 库侧引用区间差 3 行（N-2，`carrier.rs:8-9`）。** 为"叶子那格被读"引的 `popup_menu.rs:895-904` 止于 load-bearing 语句之前——实测 `OwnedMenuItem::Action` 的解构从 `:895` 起，`.disabled(disabled)` 落在 **`:907`**（`.checked(checked)` 在 `:908`）。改成 `:895-908` 或直接把关键行写成 `:907`。同段另外三处引用（`:122-129` 的 `submenu()` 写死 `disabled: false`、`:914-917` 丢弃 `submenu.disabled`、`app_menu_bar.rs` 全文无 `disabled`）再复审官逐条核为真。**但本条原先判"为真"的最后两处经最终复审 R2 否证，此处按实测更正（11·6 收官）：`platform/test/platform.rs:756-761` 是 `write_credentials`/`read_credentials`，测试后端真正存/取菜单的那对是 `:686-688`（`set_menus`）与 `:690-692`（`get_menus`）；`app.rs:3170` 落在 `set_menus`（`:3166`）与 `get_menus`（`:3172`）之间，应写 `:3172`。⇒ 教训：这两处当时是"核为真"进来的，说明再复审官对**相邻行号**的核对是走过场的——只对了符号存在，没对了行号落点。**只这一处**要改 ⇒ 改成两处。**另：本条引用的 `carrier.rs:175` 已随后续改动漂到 `carrier.rs:198-199`。**

**J 再翻案（11·6 终审收口，控制者本人的错）**：上面"`app.rs:3170` … 应写 `:3172`"与"`:686-688`/`:690-692`"取的是**本机 gpui 克隆**的行号，而注释主语是 gpui-0.3.0。`Cargo.lock` 里 `gpui 0.3.0` 带 `source = "registry+https://github.com/rust-lang/crates.io-index"`（keyide 只把 **gpui-kit** 做成 path 依赖，见 `Cargo.toml:9`），编译吃的是注册表那份。注册表实测：`src/app.rs` `set_menus` 在 **`:3164`**、`get_menus` 在 **`:3170`**；`src/platform/test/platform.rs` `set_menus` 在 **`:756`**、`get_menus` 在 **`:760`**，而 `write_credentials` 在 **`:824`**（不是 `:754`——`:754` 是克隆里的位置）。⇒ **R2 对本条的"否证"不成立，原文的 `:3170` 与 `:756-761` 一直是对的**；按本条派下去的 F7 改动已回滚。教训不是"再复审官只对了符号没对行号"，而是**两个 gpui 副本并存时没先问哪份参与编译**（本机另有 `D:/Users/ASUS/ZCodeProject/gpui` 克隆，行号普遍差 2–70）。口径落定：**凡标 `gpui-0.3.0` 的锚点以注册表为准**，克隆号最多作漂移附注（同文件里 `try_global` 的 `:2810`/`:2812` 就是这种附注）。

**L. 模块根再出口已删（R1 I-3，11·6 终审收口）。** 本文件 `:182` 那段代码块里的 `pub use rules::{group_enabled, has_content, tidy};` 已随终审删除，该段自此**只作历史形状**，切片 12 别照它重建。证据：变异探针 P29 单跑（连注释共 7 行一起删）⇒ 编译通过、156 条零失败，即全仓没有一个读点走模块根；而 `mod.rs:26` 本就是 `pub mod rules;`，`rules::` 全路径随时可达，再出口不加能力只加死代码。连带使上面 **I.** 的"3 处放行"过期 ⇒ 现为 **2 处**：`mod.rs:53 dead_code`（`Place` 两个弹层位）与 `tree.rs` 顶部那条 `dead_code`（`Node` 的 icon/子菜单 id 缝）。基线仍是 11·4 收官的 9 处。

**M. 产出端第二次整理提为具名函数（R1 surface-C，11·6 终审收口）。** `build_members` 尾部那段循环提成 `tree::tidy_nodes(Vec<Node>) -> Vec<Node>`（`pub(crate)`），第二载体（命令面板/汉堡/工具栏）**必须调它**，不再抄循环——`rules::tidy` 签名是 `&[Member]`（`rules.rs:19`），接不了 `Vec<Node>`，节点版只有这一份。放 `tree.rs` 而非 `rules.rs`：`Node` 归 tree 所有，放 rules 会让 rules 反向依赖 tree 的类型。提函数后三条腿重跑，断言落点为 `tree.rs:492`（并相邻）/ `:504`（去尾）/ `:521`（去首），每条腿仍只红一段。另有一条同族守卫提成了 `tree::draws_empty_top_slots(place)`（R1 I-4）：加新载体时在那里加一格 `Place`，不要给 `build_inline` 加深度或 `is_root` 参数——探针 P1/P2 实测这条守卫是**位相关**而非深度相关。

**K. 撤掉"换腿严格更强"这句强度声明（N-4，台账/报告侧）。** 再复审官 Mut#2b 实测：在"摘掉 `&& place == Place::MainMenu`"这同一个注入下，把对照腿换回 `tree(Place::EditorPopup, cx)` **仍然红**，且红在同一行 `tree.rs:213`。⇒ ActionSearch 相对 EditorPopup 是**持平**，不是更强；M-4 真正的增益是消除与 `the_popup_places_compute_empty_this_slice` 的**重复**（旧腿断的正是那条用例已经断过的东西）。源码注释 `tree.rs:209-211` 本身准确、可复现，不用改；要改的是 `.superpowers` 里 `task-11-5-fix1-report.md` §2.4/§7.1 与我台账 §24 变异 1 的那句结论（台账文件不入库，就地追加更正即可）。留这句错的代价：下一轮会误以为"同类对照腿都是空转腿"而顺手删掉真有牙的腿。

---

## 对 spec 的修正（本计划主张，11·6 落回文档）

1. **`ActionId` 用 `SharedString` 不用 `&'static str`。** spec §4 写裸静态串是为了"抄表零转换"，但 §4.1 的 `Activate<Id去空格>ToolWindow` 是运行时按面板名拼出来的，长度不是静态的。`SharedString` 是 SmolStr，短名走 inline，代价可忽略。
2. **`Kind::Live::make` 用 `Rc<dyn Fn>` 不用 `fn` 指针。** 裸 `fn` 闭不了数据，视图组每条都要捕获自己的 `PanelName`；否则只能在派发处写 `match id`，正是内核要消灭的东西。
3. **`Entry` 是结构体，`Kind` 才是枚举。** `present()` 无论 Live/Stub 都要回文本与 icon，按 spec 原样拆两个变体会逼每个消费者先 `match`。
4. **组可用态只判"有无内容"，不判"子项是否全可用"。** 见 `rules.rs` 文档注释——静态表时代这条平台规则会让整个 File 菜单点不开，与 spec §1 冲突。切片 12 起有真可用项后补。
5. **命令面板整片推到切片 12。** spec §9 的 11·5 在本计划里变成 11·6 的文档任务。理由：§10 已把 SE 全量列为不做，而"只做 Actions 一档"的净收益低于把两态载体的缝坐实；用户本轮的要求原话是"不把功能全部实现…先把结构前瞻性地做好"。`Place::ActionSearch` 与 `Entry::places` 已在 Task 2 填全，切片 12 只写消费者。
6. **`action::install(cx)` 的接线从 11·3 提前到 11·2。** 计划原文把装配写在 11·3，但 11·2 产出的是"只写不读"的表：不加读点就得为 `install` 新增一条 `#[allow(dead_code)]`，直接违反本片立下的"allow 行数只降不升"。接线代价是 11·3 的步骤文本少一行（只删手写绑定、只装键位），零风险——这一片还没有载体读表，灌错只出声不改画面。Ruling 记在 ledger 11·2 条目。
7. **Task 11·4 补两条平台规则，因为它们写在 spec §4.1 里而本片初稿没接住。** 计划原文让 `views::members` 直接吐注册表顺序、且不排除中心区：前者与 spec 自己引用的 `ToolWindowsGroup.java:75-88`（先 mnemonic 后 id 字母序）矛盾，后者会把 `编辑区` 画进窗口菜单——而平台的 `getToolWindowActions` 只遍历 `manager.getToolWindows()`（`:51-60`），编辑区压根不是工具窗口。两条都是**译形**而不是新增功能，落在 11·4 的成本是一趟排序（面板数个位数）加一条 `anchor != Center` 判据；推到 11·5 反而更贵，因为载体层要拿到的成员顺序已经错了。锚点为 2026-12-16 从 `_ref` 只读复核所得（`git show HEAD:` 两次），非记忆。

## Self-Review 结论

- **spec 覆盖**：对象模型（§4）→ Task 1；三条译形（§5 第 2 步）→ Task 1/5；抄表范围（§4.1、§6、§8.1）→ Task 2/3；视图组（§4.1 第 11 组）→ Task 4；载体（§3 待裁 → B）→ Task 5；命令面板（§7）→ 推到切片 11·6 里写明的接入点，**故意不在本计划**（见修正第 5 条）；不做清单（§10）→ 与 Global Constraints、留缝表一致。
- **占位扫描**：全文无 TBD/TODO/"执行时改成 X"。第一轮自审定位的四处草稿残留（Task 3 的假 API `cx.bindings_matching` 与 `keymap_failure_report` 包装、Task 3 实现里的 `bindings_static()`、Task 4 测试里的 `views_contribute`/`unwrap_or_else(|_| unreachable!())`/写死的 `Some("项目")`、Task 6 的 `cargo install --list` 噪声）已全部在计划里落定，不留给执行者判断。库能力断言全部带 path:line 出处（`all_bindings_for_input`、`KeyBinding::action`、`impl dyn Action::as_any`、`Registry::accept` 的可见性、`ToolWindowContribution` 各字段类型）。
- **类型一致性**：`ActionId::new/as_str`、`Entry::{stub,live,shortcut_only,enabled}`、`Group::new`、`present`、`tidy/has_content/group_enabled`、`tree`、`to_menus`、`install_bar`、`refresh`、`views::{pascal,activate_id,tool_windows,entries,members}` 在消费处与定义处同名同参。`catalog::MENU_SEARCH` 由 Task 2 的 `entries()` 与 Task 4 的 `views::entries` 共用；`catalog` 不再定义 `MENU`/`LIBRARY` 两个没人用的常量（二进制 crate 里未使用的 `pub const` 会触发 `dead_code`，撞 `-D warnings`）。`catalog::top_level(window_members)` 的入参在 Task 2 给 `Vec::new()`、Task 4 给 `views::members(panels)`，返回仍是 `Vec<Group>`，槽位序 12 条不变（Task 2 的标题断言与 Task 5 的"12 组按实测序"断言同批守住）。
- **风险点**：`cx.set_menus` 在 Windows 自绘路径上的实际作用是给原生菜单兜底，若 clippy/类型对 `Menu: Clone` 有异议（`Menu` 派生了 Clone ✓，story 用 `.map(|m| m.owned())` 之前也 clone 过），改为"先 `to_menus` 两次"而不是绕路改库。

---

## 切片 11·7 追加：用户终审三裁定（2026-12-16）

> 11·6 收官后，spec §9 待决项 2 的三条出路与 File「导出」的归属交用户终审。用户原话：「一选 c，二选 a，三选 c，基础设施要建好」。执行落点与验收见 `PLAN.md` 文末「切片 11·7 收官：三裁定落地（2026-12-16）」，spec 同步在 §1/§5/§8.1/§9 与新增 §12。

1. **抉择一 = C「接受组不灰」**：spec §1/§5 验收口径改成"空组保留但不置灰"；删掉 `carrier.rs` 两格组级 `disabled` 写入（顶层 `Menu.disabled` 与嵌套 `MenuItem::Submenu.disabled` 一律 `false`），内核 `Node::Submenu.enabled` 与 `rules::group_enabled` 保留。**Ruling：同时推翻台账 §34.3 I-1 的"refresh 不接线"**——原裁定把接线推到切片 12，但用户同轮裁定"基础设施要建好"，故本轮把状态版本源连同 Workspace 订阅一起建起来（见下方 3）。
2. **抉择二 = A「照描述符结案」**：File 菜单「导出 / 打印」同属一组——`PlatformActions.xml:423-429` 的 `PrintExportGroup`（非 popup 容器）里是 `<separator/>` + `FileExportGroup`（`popup="true"`，唯一子项 `ExportToHTML`）+ `Print`；spec §8.1 转录串里的"（图标实测在下一组，待复核）"删掉并附结案说明；切片 12 把 `FileExportGroup` 由 `Member::Action` 升成 `Member::Group`（子项 `ExportToHTML`），与 `Print` 平级。**现状代码零改动**（`catalog.rs:21` 注记）。
3. **抉择三 = C「建统一的状态版本/广播源」**：新增 `src/action/state.rs`（`ActionState { revision: u64 }` 为 gpui `Global` + `install` / `bump`）；`carrier::watch` = `cx.observe_global::<ActionState>` 回调 `refresh`；`app::init` 在 `action::install` 后装 `action::state::install`；`Workspace::new` 在 `install_bar` 后挂 `watch(...).detach()`；首个生产 bump 点 = dock `DockEvent::LayoutChanged` 分支 `action::state::bump(cx)`。
4. **Ruling：不做 Workspace 级 bump 测试**——`Workspace::new` 要真实窗口并走 `persistence::load/save` 读写真实配置目录（`KEYIDE_CONFIG_DIR` 是进程级 env，隔离有竞态风险）；以 `state.rs` 3 条 + `carrier.rs` 订阅测试 1 条兜住，接线两行靠 review。测试数 158 → 163。
