# 切片 10：插件注册缝 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把 keyide 的面板注册从封闭枚举 `PanelKind` 换成开放注册表，CLion 的九块面板改由四个按 jar 出处划分的内置插件单元贡献，核心只认"一块工具窗口贡献"。

**Architecture:** 新增 `src/plugin/`（扩展点核心：`PanelName` / `PanelFacts` / `ToolWindowContribution` / `Plugin` / `Host` / `Registry`）与 `src/plugins/`（四个内置单元 + `BUILTIN_PLUGINS`）；`dock::panels` 删掉 `PanelKind` 与 `SPECS`，`register` / `handle` 改读注册表；竖条、默认布局、定位器、动作负载全部去枚举化。运行时像素必须与切片 8b 完全一致（差异像素 0）。

**Tech Stack:** Rust 1.100.0（`rustup run 1.100.0 cargo …`）、gpui-kit（本机路径依赖 `../../gpui-kit/crates/kit`）、`gpui_kit::component::dock` 的 `register_panel` / `panel_handle` / `BasePanelView` / `DockPlacement`、gpui 的 `Global`（`gpui_kit::{App, Global}`）。

**Spec:** `programs/keyide/docs/2026-12-15-plugin-architecture-design.md`（commit `776c265`）。写计划时发现规格有三处与代码对不上，Task 5 负责把规格改成与代码一致，见该任务。

## Global Constraints

- 工具链钉死 1.100.0：所有 cargo 命令写成 `rustup run 1.100.0 cargo …`，工作目录 `D:/Users/ASUS/ZCodeProject/programs/keyide`。
- 提交前三条门禁必须全绿：
  - `rustup run 1.100.0 cargo fmt --all -- --check`
  - `rustup run 1.100.0 cargo clippy --all-targets -- -D warnings`
  - `rustup run 1.100.0 cargo test --bin keyide`
  - 基线是 87 项全绿（2026-12-15 实跑）。
- 只提交本切片动到的文件，路径逐个 `git add`。仓库是 `D:/Users/ASUS/ZCodeProject/programs`（不是工作区根）。`programs` 下 `kitchen/`、`tietie-court/`、`wheellegged-lqi/` 三个未跟踪目录与本任务无关，**禁止 `git add -A` / `git add .`**。
- 不推送远端。
- `keyide/.scratch/` 不入库；抓图与对比脚本一律落 `D:/Users/ASUS/ZCodeProject/_scratch/`。
- 十个 `panel_name` 是磁盘契约，一个字都不许改：`project` `commit` `pull-requests` `structure` `build` `terminal` `problems` `notifications` `targets` `editor`（CONVENTIONS.md §5）。
- 图标字节逐字照搬今天的 `SPECS`（从 CLion 安装包逐字节提取的 SVG），不自绘、不换目录、不改名。
- 禁止 `dbg!` / `todo!` / `unimplemented!`；禁止为"将来可能需要"加抽象、配置项、feature flag（CONVENTIONS §10）。本切片只有"工具窗口"一种扩展点。
- 不得修改 `gpui-base`；形状约束按现状适配。
- 单文件目标 250 行以内，超过 400 行必须先拆再提交（CONVENTIONS §2）。
- 渲染路径里禁止 `unwrap` / `expect`；允许的 `expect` 必须写明为什么不可能失败（CONVENTIONS §4）。
- 一次提交只做一件事；提交信息 `<type>(<scope>): <summary>`，正文中文。
- 助手回复与提交信息用中文；代码、命令、路径、报错原文保持原样。

## File Structure

| 文件 | 动作 | 责任 |
| --- | --- | --- |
| `src/plugin/mod.rs` | 新增 | 扩展点核心：`PanelName`、`PanelFacts`、`PanelFactory`、`ToolWindowContribution`、`Plugin`、`Host`、`Registry`、`install_into` / `install` / `contribute`。不认识任何具体面板。 |
| `src/plugins/mod.rs` | 新增 | 四个内置单元的模块声明、`BUILTIN_PLUGINS` 常量表、测试用的 `full_registry()`。 |
| `src/plugins/platform.rs` | 新增 | `platform` 单元：Project、Commit、Structure、Build、Problems、Notifications。 |
| `src/plugins/vcs_github.rs` | 新增 | `vcs-github` 单元：PullRequests。 |
| `src/plugins/terminal.rs` | 新增 | `terminal` 单元：Terminal。 |
| `src/plugins/cmake.rs` | 新增 | `cmake` 单元：Targets。 |
| `src/dock/panels.rs` | 改 | 删 `PanelKind` / `Spec` / `SPECS` / `rail` / `facts_of`；留 `PlaceholderPanel`（改存 `PanelFacts`）、两个工厂函数、核心的 `editor_contribution()`、`register`（遍历注册表）、`handle`（按名字查注册表）。 |
| `src/dock/tree.rs` | 改 | `ProjectTreePanel` 改存 `PanelFacts`，`BasePanel` / `Panel` 实现读自己的事实。 |
| `src/dock/mod.rs` | 改 | `FocusToolWindow(pub PanelName)`。 |
| `src/dock/layout.rs` | 改 | 四个 const 数组存 `PanelName`；`placement_of` 改查注册表并返回 `Option`；`group` 按名字造面板，找不到就跳过并打印。 |
| `src/dock/locator.rs` | 改 | 五个函数参数改 `PanelName`，anchor 从注册表查。 |
| `src/chrome/rail.rs` | 改 | `Slot::Panel(PanelName)`，`slots(&Registry, anchor)` 读注册表并按 `order` 排。 |
| `src/app.rs` | 改 | 装插件、装核心贡献、打印失败清单、绑三条快捷键（传 `PanelName`）。 |
| `src/workspace.rs` | 改 | `on_focus_tool_window` 读 `action.0`（`PanelName`）并从注册表取 anchor。 |
| `src/dock/skin.rs` | 改（仅测试） | 测试夹具的 `panels::PanelKind` 改 `PanelName`；`panels::handle` 现在返回 `Option`。 |
| `src/main.rs` | 改 | 加 `mod plugin; mod plugins;`；顶部注释里 `dock::panels::SPECS` 的说法改成 `src/plugins/`。 |
| `src/dock/persistence.rs`、`src/theme/` | 不改 | — |

---

### Task 1: 插件扩展点核心（`PanelName` + 注册表）

**Files:**
- Create: `src/plugin/mod.rs`
- Modify: `src/main.rs:1-5`（加 `mod plugin;`）
- Test: `src/plugin/mod.rs` 内的 `#[cfg(test)] mod tests`
- Create（不进库）: `D:/Users/ASUS/ZCodeProject/_scratch/diff_png.py`

**Interfaces:**
- Consumes: `gpui_kit::component::dock::{BasePanelView, DockPlacement}`、`gpui_kit::{App, Global}`。
- Produces（后面任务按这些签名用）：
  - `pub struct PanelName(pub &'static str)`（`Clone, Copy, Debug, PartialEq, Eq, Hash`）
  - `pub struct PanelFacts { pub name: PanelName, pub title: &'static str, pub hint: &'static str, pub closable: bool }`（`Clone, Copy, Debug, PartialEq, Eq`）
  - `pub type PanelFactory = Arc<dyn Fn(&mut App) -> Arc<dyn BasePanelView>>`
  - `pub struct ToolWindowContribution { pub name: PanelName, pub title: &'static str, pub hint: &'static str, pub anchor: DockPlacement, pub icon: Option<&'static [u8]>, pub closable: bool, pub split: bool, pub order: u32, pub plugin: &'static str, pub factory: PanelFactory }`
  - `pub trait Plugin { fn id(&self) -> &'static str; fn contribute(&self, host: &mut Host); }`
  - `pub struct Host<'a>`，`impl Host<'_> { pub fn tool_window(&mut self, contribution: ToolWindowContribution) }`
  - `pub struct Registry`（`impl Global for Registry`），方法 `new() -> Self`、`tool_windows(&self) -> &[ToolWindowContribution]`、`find(&self, name: PanelName) -> Option<&ToolWindowContribution>`、`anchor_of(&self, name: PanelName) -> Option<DockPlacement>`、`rail(&self, anchor: DockPlacement) -> Vec<&ToolWindowContribution>`、`pub(crate) fn accept(&mut self, contribution: ToolWindowContribution) -> Result<(), String>`
  - `pub fn install_into(registry: &mut Registry, plugins: &[&dyn Plugin]) -> Vec<String>`
  - `pub fn install(plugins: &[&dyn Plugin], cx: &mut App) -> Vec<String>`
  - `pub fn contribute(contribution: ToolWindowContribution, cx: &mut App) -> Option<String>`

- [ ] **Step 1: 抓改动前的运行时基线，并建对比脚本**

用 Write 工具创建 `D:/Users/ASUS/ZCodeProject/_scratch/diff_png.py`：

```python
import sys
from PIL import Image, ImageChops

a = Image.open(sys.argv[1]).convert("RGB")
b = Image.open(sys.argv[2]).convert("RGB")
if a.size != b.size:
    print(f"尺寸不同: {a.size} vs {b.size}")
    sys.exit(1)
diff = ImageChops.difference(a, b)
bbox = diff.getbbox()
if bbox is None:
    print(f"完全一致 {a.size}")
    sys.exit(0)
px = diff.load()
count = 0
worst = 0
for y in range(a.size[1]):
    for x in range(a.size[0]):
        channel = max(px[x, y])
        if channel:
            count += 1
            worst = max(worst, channel)
print(f"差异像素 {count}，最大通道差 {worst}，包围盒 {bbox}")
sys.exit(1)
```

再按顺序跑（第一条用 Bash 的 `run_in_background` 启动，窗口出现后再跑后三条）：

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
rm -rf D:/Users/ASUS/ZCodeProject/_scratch/cfg-slice10
mkdir -p D:/Users/ASUS/ZCodeProject/_scratch/cfg-slice10
KEYIDE_CONFIG_DIR="D:/Users/ASUS/ZCodeProject/_scratch/cfg-slice10" rustup run 1.100.0 cargo run --bin keyide
```

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
until python tools/grab_window.py --list 2>/dev/null | grep -q 'debug\\keyide.exe'; do sleep 1; done
python tools/grab_window.py 'debug\keyide.exe' D:/Users/ASUS/ZCodeProject/_scratch/keyide-slice10-base.png
pwsh -NoProfile -Command "Stop-Process -Name keyide -Force -ErrorAction SilentlyContinue"
```

Expected: `keyide-slice10-base.png` 落盘（客户区 1384×992 的默认布局）。`KEYIDE_CONFIG_DIR` 指向空目录 ⇒ 存档缺失 ⇒ 走默认布局，不碰用户真实存档。

- [ ] **Step 2: 写失败测试**

创建 `src/plugin/mod.rs`，**只写测试模块**（实现留到 Step 5）：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn contribution(
        name: &'static str,
        anchor: DockPlacement,
        order: u32,
        icon: Option<&'static [u8]>,
    ) -> ToolWindowContribution {
        let factory: PanelFactory = Arc::new(|_| panic!("注册表测试不构建面板视图"));
        ToolWindowContribution {
            name: PanelName(name),
            title: "假面板",
            hint: "测试用的贡献。",
            anchor,
            icon,
            closable: true,
            split: false,
            order,
            plugin: "写错了也会被宿主覆盖",
            factory,
        }
    }

    struct Fake;

    impl Plugin for Fake {
        fn id(&self) -> &'static str {
            "fake"
        }

        fn contribute(&self, host: &mut Host) {
            host.tool_window(contribution("fake", DockPlacement::Left, 7, Some(b"<svg></svg>")));
        }
    }

    struct Late;

    impl Plugin for Late {
        fn id(&self) -> &'static str {
            "late"
        }

        fn contribute(&self, host: &mut Host) {
            host.tool_window(contribution("late", DockPlacement::Left, 1, Some(b"<svg></svg>")));
        }
    }

    struct Hidden;

    impl Plugin for Hidden {
        fn id(&self) -> &'static str {
            "hidden"
        }

        fn contribute(&self, host: &mut Host) {
            host.tool_window(contribution("hidden", DockPlacement::Left, 3, None));
        }
    }

    struct Clash;

    impl Plugin for Clash {
        fn id(&self) -> &'static str {
            "clash"
        }

        fn contribute(&self, host: &mut Host) {
            host.tool_window(contribution("fake", DockPlacement::Left, 9, Some(b"<svg></svg>")));
        }
    }

    struct SameOrder;

    impl Plugin for SameOrder {
        fn id(&self) -> &'static str {
            "same-order"
        }

        fn contribute(&self, host: &mut Host) {
            host.tool_window(contribution("other", DockPlacement::Left, 7, Some(b"<svg></svg>")));
        }
    }

    #[test]
    fn the_rail_is_sorted_by_order_not_by_registration() {
        // 插件把面板插进平台默认表中间时，声明顺序不再等于格子序，所以必须显式给 order。
        let mut registry = Registry::new();
        let failures = install_into(&mut registry, &[&Fake, &Late]);
        assert!(failures.is_empty(), "{failures:?}");
        let names: Vec<_> = registry
            .rail(DockPlacement::Left)
            .into_iter()
            .map(|contribution| contribution.name)
            .collect();
        assert_eq!(names, [PanelName("late"), PanelName("fake")]);
    }

    #[test]
    fn an_iconless_contribution_never_takes_a_rail_slot() {
        let mut registry = Registry::new();
        install_into(&mut registry, &[&Hidden]);
        assert!(registry.rail(DockPlacement::Left).is_empty());
        assert!(
            registry.find(PanelName("hidden")).is_some(),
            "没上竖条不等于没注册"
        );
    }

    #[test]
    fn a_duplicate_name_is_rejected_and_reported() {
        let mut registry = Registry::new();
        let failures = install_into(&mut registry, &[&Fake, &Clash]);
        assert_eq!(registry.tool_windows().len(), 1);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("clash"), "{failures:?}");
        assert!(failures[0].contains("fake"), "{failures:?}");
    }

    #[test]
    fn a_duplicate_order_in_one_anchor_is_rejected_and_reported() {
        let mut registry = Registry::new();
        let failures = install_into(&mut registry, &[&Fake, &SameOrder]);
        assert_eq!(registry.tool_windows().len(), 1);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("same-order"), "{failures:?}");
    }

    #[test]
    fn the_host_records_its_own_plugin_id() {
        let mut registry = Registry::new();
        install_into(&mut registry, &[&Fake]);
        assert_eq!(
            registry.find(PanelName("fake")).expect("已注册").plugin,
            "fake"
        );
    }

    #[test]
    fn an_unknown_name_has_no_anchor() {
        let registry = Registry::new();
        // 用 is_none 而不是 assert_eq!(.., None)：后者会被 clippy 的 eq_op_pattern 判成告警，
        // 而门禁是 -D warnings。
        assert!(registry.anchor_of(PanelName("nope")).is_none());
        assert!(registry.find(PanelName("nope")).is_none());
    }
}
```

- [ ] **Step 3: 把模块挂进 `main.rs`**

把 `src/main.rs` 的模块声明改成（只加一行，其余不动）：

```rust
mod app;
mod chrome;
mod dock;
mod plugin;
mod theme;
mod workspace;
```

- [ ] **Step 4: 跑测试看到红**

Run: `rustup run 1.100.0 cargo test --bin keyide`
Expected: 编译失败，报一批 unresolved（`Arc`、`DockPlacement`、`Plugin`、`Host`、`Registry`、`ToolWindowContribution`、`PanelFactory`、`PanelName`）。**不能是语法错误**——出现语法错误先修测试再跑。

- [ ] **Step 5: 写最小实现**

把 `src/plugin/mod.rs` 整个换成（测试模块原样保留在文件末尾）：

```rust
//! 插件扩展点：核心只认"一块工具窗口贡献"，不认识任何具体面板。
//!
//! 这一层是通用 IDE 外壳的缝（`docs/2026-12-15-plugin-architecture-design.md` §4）：
//! 面板身份是开放的 [`PanelName`]，静态事实随贡献进 [`Registry`]，竖条格序由显式 `order` 决定
//! ——插件把面板插进平台默认表中间时，声明顺序就不再等于格子序（实测左竖条是
//! Project、Commit、PullRequests、Structure，而 PullRequests 出自 `vcs-github`）。
//!
//! 本切片只有"工具窗口"一种扩展点。编辑区也不经 [`Plugin`] trait：它是框架自己的中心表面，
//! 由 `app::init` 用 [`contribute`] 直接写注册表（规格 §3.1）。

use std::sync::Arc;

use gpui_kit::component::dock::{BasePanelView, DockPlacement};
use gpui_kit::{App, Global};

/// 一块面板的身份。磁盘契约：存档里写的就是这个字符串，改名等于让已有布局找回不到面板
/// （CONVENTIONS.md §5）。
///
/// `'static` 不是装饰：gpui-base 的 `Panel::panel_name(&self) -> &'static str` 要的是它。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelName(pub &'static str);

/// 面板自己必须随身带着的静态事实。
///
/// `BasePanel::panel_name(&self)` 与 `Panel::title(&mut self, ..)` 都没有 `cx`，面板拿不到
/// 注册表；这四项只能在造工厂时拷给它。插件把同一份字面量既写进贡献、又拷进工厂，
/// 注册表才只有一处事实来源。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelFacts {
    pub name: PanelName,
    pub title: &'static str,
    pub hint: &'static str,
    pub closable: bool,
}

/// 造一块面板的带外观句柄。`Arc` 是因为注册表要在 `register_panel` 的 `'static` 闭包里留住它。
pub type PanelFactory = Arc<dyn Fn(&mut App) -> Arc<dyn BasePanelView>>;

/// 一块工具窗口贡献：注册表里的一行。
///
/// 字段对着平台侧的两处形状：`RegisterToolWindowTaskData`（id / anchor / icon /
/// canCloseContent）与 `defaultToolWindowlayoutProvider.kt` 的 `ToolWindowDescriptor`
/// （anchor / isShowStripeButton / isSplit / order）。
pub struct ToolWindowContribution {
    pub name: PanelName,
    pub title: &'static str,
    pub hint: &'static str,
    /// 落在哪条竖条 / 中心区，对应平台的 `ToolWindowAnchor`。
    pub anchor: DockPlacement,
    /// 竖条图标的 SVG 字节。`None` = 这块不上竖条，竖条上没有它的格子。
    pub icon: Option<&'static [u8]>,
    pub closable: bool,
    /// 这块格子之前要不要插一道分隔线，对应平台的 `ToolWindowDescriptor.isSplit`。
    pub split: bool,
    /// 同一 `anchor` 内的格子序。必须显式给：插件把面板插进平台默认表中间时，
    /// 声明顺序不再等于格子序（规格 §4.2）。
    pub order: u32,
    /// 贡献它的插件 id。宿主会以 [`Host`] 记下的 id 覆盖这个字段——写错也诊断不错。
    pub plugin: &'static str,
    pub factory: PanelFactory,
}

/// 一个插件：自带 id，声明自己贡献什么。
pub trait Plugin {
    fn id(&self) -> &'static str;
    fn contribute(&self, host: &mut Host);
}

/// 插件写注册表的入口。它替插件记账：id 覆盖到每条贡献上，失败进清单而不打断启动。
pub struct Host<'a> {
    registry: &'a mut Registry,
    plugin: &'static str,
    failures: &'a mut Vec<String>,
}

impl Host<'_> {
    pub fn tool_window(&mut self, mut contribution: ToolWindowContribution) {
        contribution.plugin = self.plugin;
        if let Err(reason) = self.registry.accept(contribution) {
            self.failures.push(reason);
        }
    }
}

/// 全部工具窗口贡献。两条不变量由 [`Registry::accept`] 守：
/// 名字全局唯一；同一 `anchor` 内 `order` 唯一。
#[derive(Default)]
pub struct Registry {
    tool_windows: Vec<ToolWindowContribution>,
}

impl Global for Registry {}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tool_windows(&self) -> &[ToolWindowContribution] {
        &self.tool_windows
    }

    pub fn find(&self, name: PanelName) -> Option<&ToolWindowContribution> {
        self.tool_windows
            .iter()
            .find(|contribution| contribution.name == name)
    }

    /// 这块面板属于哪条竖条 / 中心区；没注册的名字没有归属。
    pub fn anchor_of(&self, name: PanelName) -> Option<DockPlacement> {
        self.find(name).map(|contribution| contribution.anchor)
    }

    /// 某条竖条上的格子，按 `order` 排。没有图标的贡献不上竖条。
    pub fn rail(&self, anchor: DockPlacement) -> Vec<&ToolWindowContribution> {
        let mut out: Vec<_> = self
            .tool_windows
            .iter()
            .filter(|contribution| contribution.anchor == anchor && contribution.icon.is_some())
            .collect();
        out.sort_by_key(|contribution| contribution.order);
        out
    }

    /// 注册表唯一的写入入口。冲突返回原因，不写入。
    pub(crate) fn accept(&mut self, contribution: ToolWindowContribution) -> Result<(), String> {
        if self
            .tool_windows
            .iter()
            .any(|other| other.name == contribution.name)
        {
            return Err(format!(
                "插件 {} 重复贡献了面板名 {}",
                contribution.plugin, contribution.name.0
            ));
        }
        if self
            .tool_windows
            .iter()
            .any(|other| other.anchor == contribution.anchor && other.order == contribution.order)
        {
            return Err(format!(
                "插件 {} 在 {:?} 上重复用了 order {}",
                contribution.plugin, contribution.anchor, contribution.order
            ));
        }
        self.tool_windows.push(contribution);
        Ok(())
    }
}

/// 把一组插件装进注册表，返回失败清单。纯函数：不碰 `App`，测试不用开窗口。
pub fn install_into(registry: &mut Registry, plugins: &[&dyn Plugin]) -> Vec<String> {
    let mut failures = Vec::new();
    for plugin in plugins {
        let mut host = Host {
            registry: &mut *registry,
            plugin: plugin.id(),
            failures: &mut failures,
        };
        plugin.contribute(&mut host);
    }
    failures
}

/// 装进全局并返回失败清单。启动只调一次。
pub fn install(plugins: &[&dyn Plugin], cx: &mut App) -> Vec<String> {
    let mut registry = Registry::new();
    let failures = install_into(&mut registry, plugins);
    cx.set_global(registry);
    failures
}

/// 核心自己的贡献：不经 [`Plugin`] trait，直接写全局注册表。失败返回原因。
pub fn contribute(contribution: ToolWindowContribution, cx: &mut App) -> Option<String> {
    Registry::global_mut(cx).accept(contribution).err()
}
```

- [ ] **Step 6: 跑三条门禁**

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
rustup run 1.100.0 cargo fmt --all -- --check
rustup run 1.100.0 cargo clippy --all-targets -- -D warnings
rustup run 1.100.0 cargo test --bin keyide
```

Expected: 三条全绿，测试 `test result: ok. 93 passed; 0 failed`（87 基线 + 6 条新测）。fmt 若报差异先跑 `rustup run 1.100.0 cargo fmt --all` 再复检。

- [ ] **Step 7: 提交**

```bash
cd /d/Users/ASUS/ZCodeProject/programs
git add keyide/src/plugin/mod.rs keyide/src/main.rs
git commit -m "$(cat <<'EOF'
feat(keyide): 插件扩展点核心——PanelName 与注册表（切片 10·1）

面板身份从封闭枚举改成开放的 PanelName，工具窗口贡献进注册表。
注册表守住两条不变量：名字全局唯一、同一 anchor 内 order 唯一，冲突进失败清单。
核心不认识任何具体面板。
EOF
)"
```

---

### Task 2: 四个内置单元 + 面板事实化

**Files:**
- Create: `src/plugins/mod.rs`、`src/plugins/platform.rs`、`src/plugins/vcs_github.rs`、`src/plugins/terminal.rs`、`src/plugins/cmake.rs`
- Modify: `src/dock/panels.rs`、`src/dock/tree.rs`、`src/main.rs`
- Test: `src/dock/panels.rs` 的 tests 模块新增三条（此时 `SPECS` 还在，用来逐字对拍）

**Interfaces:**
- Consumes: Task 1 的全部类型；`dock::panels` 现有 `PanelKind` / `SPECS`。
- Produces:
  - `panels::placeholder_factory(facts: PanelFacts) -> PanelFactory`
  - `panels::project_tree_factory(facts: PanelFacts) -> PanelFactory`
  - `panels::editor_contribution() -> ToolWindowContribution`（`plugin: "core"`、anchor `Center`、`icon: None`、`closable: false`）
  - `panels::PlaceholderPanel::new(facts: PanelFacts, cx: &mut Context<Self>)`（`pub(crate)`）
  - `tree::ProjectTreePanel::new(facts: PanelFacts, cx: &mut Context<Self>)`（`pub(crate)`）
  - `plugins::BUILTIN_PLUGINS: &[&dyn Plugin]`
  - `#[cfg(test)] plugins::builtin_registry() -> Registry`、`#[cfg(test)] plugins::full_registry() -> Registry`
  - 本任务**不改** `panels::handle(kind: PanelKind, cx: &mut App) -> Arc<dyn BasePanelView>` 与 `panels::register(cx)` 的签名，运行时路径照旧。

- [ ] **Step 1: 写失败测试**

在 `src/dock/panels.rs` 的 `#[cfg(test)] mod tests` 末尾追加三条：

```rust
    #[test]
    fn the_builtin_registry_matches_the_shipped_specs_row_for_row() {
        // 切片 10 的第一道保险：内置单元搬到 src/plugins/ 之后，注册表里的每条贡献必须与今天
        // SPECS 的那一行逐字相同——名字、标题、提示、归属、图标字节、closable、split，
        // 一个字段都不许漂。SPECS 在切片 10·3 删除，这条测试随之迁走。
        let registry = crate::plugins::full_registry();
        assert_eq!(registry.tool_windows().len(), SPECS.len());
        for spec in SPECS {
            let contribution = registry
                .find(PanelName(spec.name))
                .unwrap_or_else(|| panic!("{} 没有进注册表", spec.name));
            assert_eq!(contribution.title, spec.title, "{}", spec.name);
            assert_eq!(contribution.hint, spec.hint, "{}", spec.name);
            assert_eq!(contribution.anchor, spec.anchor, "{}", spec.name);
            assert_eq!(contribution.icon, spec.icon, "{}", spec.name);
            assert_eq!(contribution.closable, spec.closable, "{}", spec.name);
            assert_eq!(contribution.split, spec.split, "{}", spec.name);
        }
    }

    #[test]
    fn the_rail_order_matches_the_measured_stripe_sequence() {
        // 格序由 order 决定，不是注册顺序：platform 先装，PullRequests 后装，但左竖条
        // 实测是 Project、Commit、PullRequests、Structure。
        let registry = crate::plugins::full_registry();
        let names = |anchor| {
            registry
                .rail(anchor)
                .into_iter()
                .map(|contribution| contribution.name.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(DockPlacement::Left),
            ["project", "commit", "pull-requests", "structure"]
        );
        assert_eq!(
            names(DockPlacement::Bottom),
            ["build", "terminal", "problems"]
        );
        assert_eq!(names(DockPlacement::Right), ["notifications", "targets"]);
    }

    #[test]
    fn every_contribution_names_the_plugin_that_owns_it() {
        let registry = crate::plugins::full_registry();
        let owner = |name| registry.find(PanelName(name)).expect("已注册").plugin;
        assert_eq!(owner("project"), "platform");
        assert_eq!(owner("pull-requests"), "vcs-github");
        assert_eq!(owner("terminal"), "terminal");
        assert_eq!(owner("targets"), "cmake");
        assert_eq!(owner("editor"), "core");
    }
```

同时把 `src/dock/panels.rs` 顶部的 `use crate::dock::tree;` 换成：

```rust
use crate::dock::tree;
use crate::plugin::{PanelFacts, PanelFactory, PanelName, ToolWindowContribution};
```

- [ ] **Step 2: 跑测试看到红**

Run: `rustup run 1.100.0 cargo test --bin keyide`
Expected: 编译失败，`error[E0433]: failed to resolve: use of undeclared crate::plugins`（或 `use of undeclared type PanelName`）。

- [ ] **Step 3: 面板事实化（`panels.rs` + `tree.rs`）**

`src/dock/panels.rs`：把 `PlaceholderPanel` 的定义、三个 impl 以及 `handle` 改成下面这样（`register`、`SPECS`、`PanelKind`、`rail` 这一轮不动）：

```rust
/// 还没有真实内容的面板共用的占位实现；Project 已换 [`crate::dock::tree::ProjectTreePanel`]。
pub struct PlaceholderPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
}

impl PlaceholderPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        Self {
            facts,
            focus_handle: cx.focus_handle(),
        }
    }
}

/// 占位面板工厂。
///
/// 面板自己存一份静态事实：`BasePanel::panel_name(&self)` 与 `Panel::title(&mut self, ..)`
/// 都没有 `cx`，拿不到注册表，所以这四项只能在造工厂时拷给它。
pub fn placeholder_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |cx| panel_handle(cx.new(move |cx| PlaceholderPanel::new(facts, cx))))
}

/// 项目树面板工厂（切片 8b 的真实内容）。
pub fn project_tree_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |cx| panel_handle(cx.new(move |cx| tree::ProjectTreePanel::new(facts, cx))))
}

/// 核心自己的中心表面贡献：编辑区不经 `Plugin` trait，由 `app::init` 直接写注册表。
pub fn editor_contribution() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("editor"),
        title: "编辑区",
        hint: "编辑器占位：拖拽标签可以把它拆成两栏。",
        closable: false,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        anchor: DockPlacement::Center,
        icon: None,
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "core",
        factory: placeholder_factory(facts),
    }
}

fn facts_of(kind: PanelKind) -> PanelFacts {
    PanelFacts {
        name: PanelName(kind.name()),
        title: kind.title(),
        hint: kind.hint(),
        closable: kind.closable(),
    }
}

/// 带外观的句柄。
///
/// `DockLayout::panel` 走的是裸实体适配，皮肤层按具体句柄类型向下转型取标题、
/// 工具栏与菜单，转不出来就全部退化掉——所以布局一律经过这里构建。
/// Project 面板已经有真实内容（切片 8b 的树），其余仍是占位。
pub fn handle(kind: PanelKind, cx: &mut App) -> Arc<dyn BasePanelView> {
    let facts = facts_of(kind);
    match kind {
        PanelKind::Project => project_tree_factory(facts)(cx),
        _ => placeholder_factory(facts)(cx),
    }
}

impl EventEmitter<PanelEvent> for PlaceholderPanel {}

impl Focusable for PlaceholderPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for PlaceholderPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for PlaceholderPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }
}

impl Render for PlaceholderPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(self.facts.title),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.facts.hint),
            )
    }
}
```

`src/dock/tree.rs`：把 `use crate::dock::panels::PanelKind;` 换成 `use crate::plugin::PanelFacts;`，并把结构体与四个 impl 改成：

```rust
/// Project 面板的真实内容：静态演示树（切片 8b）。契约与
/// [`crate::dock::panels::PlaceholderPanel`] 相同，只换渲染。
pub struct ProjectTreePanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
}

impl ProjectTreePanel {
    /// 焦点句柄从构建闭包的 `Context` 拿，与 [`crate::dock::panels::PlaceholderPanel`] 同一条路。
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        Self {
            facts,
            focus_handle: cx.focus_handle(),
        }
    }
}

impl EventEmitter<PanelEvent> for ProjectTreePanel {}

impl Focusable for ProjectTreePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for ProjectTreePanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for ProjectTreePanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        // 皮肤层默认给内容加 `.pt_2()`（8 像素），CLion 的树只有 `Tree.border` 的 4 像素
        // 上内缩；实测（2026-12-15 对拍）不关掉会整体下移 4 像素。缩进由本面板自己画。
        false
    }
}
```

`ProjectTreePanel` 的 `Render` 实现、`row_element`、两个 SVG 常量与五个测试原样不动。

- [ ] **Step 4: 写 `src/plugins/`**

创建 `src/plugins/mod.rs`：

```rust
//! 内置插件：CLion 的功能按 jar 出处分成四个来源单元。
//!
//! 单元边界就是"图标出自哪个 jar"——`src/dock/panels.rs` 的 `SPECS` 每一行注释里都记着这个
//! 出处，切片 10 把它升格成插件边界。编辑区是框架自己的中心表面，不在这里。

pub mod cmake;
pub mod platform;
pub mod terminal;
pub mod vcs_github;

use crate::plugin::{Plugin, Registry, install_into};

/// 启动时装的全部内置插件。注册顺序不代表竖条格序——格序由每条贡献的 `order` 决定。
pub const BUILTIN_PLUGINS: &[&dyn Plugin] = &[
    &platform::PlatformPlugin,
    &vcs_github::VcsGithubPlugin,
    &terminal::TerminalPlugin,
    &cmake::CMakePlugin,
];

/// 测试用：四个内置单元 + 核心的编辑区贡献，也就是运行时注册表的全部内容。
#[cfg(test)]
pub fn full_registry() -> Registry {
    let mut registry = Registry::new();
    let failures = install_into(&mut registry, BUILTIN_PLUGINS);
    assert!(
        failures.is_empty(),
        "内置插件不该有注册失败：{failures:?}"
    );
    registry
        .accept(crate::dock::panels::editor_contribution())
        .expect("核心的编辑区贡献不该注册失败");
    registry
}
```

创建 `src/plugins/platform.rs`：

```rust
//! `platform` 单元：图标全部出自 CLion 的 `lib/intellij.platform.icons.jar`。
//!
//! 每一行的出处注释从 `src/dock/panels.rs` 的 `SPECS` 逐字搬过来（切片 10·3 删除那张表）。

use gpui_kit::component::dock::DockPlacement;

use crate::dock::panels;
use crate::plugin::{Host, PanelFacts, PanelName, Plugin, ToolWindowContribution};

pub struct PlatformPlugin;

impl Plugin for PlatformPlugin {
    fn id(&self) -> &'static str {
        "platform"
    }

    fn contribute(&self, host: &mut Host) {
        for contribution in [
            project(),
            commit(),
            structure(),
            build(),
            problems(),
            notifications(),
        ] {
            host.tool_window(contribution);
        }
    }
}

fn project() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("project"),
        title: "项目",
        hint: "工程树占位：M4 接 LSP 与文件系统。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 平台默认表 LEFT stripe 第 1 枚，`isVisible = true`。
        anchor: DockPlacement::Left,
        // AllIcons.Toolwindows.ToolWindowProject → expui/toolwindows/project@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/project@20x20_dark.svg")),
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "platform",
        factory: panels::project_tree_factory(facts),
    }
}

fn commit() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("commit"),
        title: "提交",
        hint: "本地变更与提交占位：M5 接版本控制。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 平台默认表 LEFT stripe 第 2 枚。
        anchor: DockPlacement::Left,
        // AllIcons.Toolwindows.ToolWindowCommit → expui/toolwindows/commit@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/commit@20x20_dark.svg")),
        closable: facts.closable,
        split: false,
        order: 1,
        plugin: "platform",
        factory: panels::placeholder_factory(facts),
    }
}

fn structure() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("structure"),
        title: "结构",
        hint: "当前文件符号占位。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 平台默认表 LEFT stripe 第 3 枚，带 `isSplit = true`——见下面 `split`。在本表的竖条
        // 格序里它排第 4，因为 `Pull Requests` 由描述符注册插在它之前。
        anchor: DockPlacement::Left,
        // AllIcons.Toolwindows.ToolWindowStructure → expui/toolwindows/structure@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/structure@20x20_dark.svg")),
        closable: facts.closable,
        // 平台默认表 V2 的 LEFT stripe 里**只有** `Structure` 带 `isSplit = true`
        // （`defaultToolWindowlayoutProvider.kt:284-287`），所以它是唯一改动画线的格子。
        split: true,
        order: 3,
        plugin: "platform",
        factory: panels::placeholder_factory(facts),
    }
}

fn build() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("build"),
        title: "构建",
        hint: "构建输出占位。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 实测在左竖条下组第 3 格；平台默认表里没有 CLion 的 Build，出处只有截图。
        anchor: DockPlacement::Bottom,
        // AllIcons.Toolwindows.ToolWindowBuild → expui/toolwindows/build@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/build@20x20_dark.svg")),
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "platform",
        factory: panels::placeholder_factory(facts),
    }
}

fn problems() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("problems"),
        title: "问题",
        hint: "编译与分析诊断占位。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 平台默认表 BOTTOM stripe 有 `Problems` 与 `Problems View`，实测下组末段那枚感叹号。
        anchor: DockPlacement::Bottom,
        // AllIcons.Toolwindows.ToolWindowProblems → expui/toolwindows/problems@20x20_dark.svg
        icon: Some(include_bytes!("../assets/icons/problems@20x20_dark.svg")),
        closable: facts.closable,
        split: false,
        order: 2,
        plugin: "platform",
        factory: panels::placeholder_factory(facts),
    }
}

fn notifications() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("notifications"),
        title: "通知",
        hint: "通知中心占位。",
        closable: true,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        // 平台默认表 RIGHT stripe 第 1 枚，也在 CLion 自己的 `CLionPlugin.xml` 里声明过。
        anchor: DockPlacement::Right,
        // AllIcons.Toolwindows.ToolWindowNotifications → expui/toolwindows/notifications@20x20_dark.svg
        icon: Some(include_bytes!(
            "../assets/icons/notifications@20x20_dark.svg"
        )),
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "platform",
        factory: panels::placeholder_factory(facts),
    }
}
```

创建 `src/plugins/vcs_github.rs`：

```rust
//! `vcs-github` 单元：图标出自 `plugins/vcs-github/lib/intellij.vcs.github.jar`。
//!
//! 平台默认表里没有它——出处是插件自己的 `<toolWindow id="Pull Requests" anchor="left">`，
//! 描述符注册的窗口按自己的 anchor 直接上条（`ToolWindowManagerImpl.kt:789-805`）。
//! 它排在 `Structure` 之前，这正是"格序必须显式给 order"的来由。

use gpui_kit::component::dock::DockPlacement;

use crate::dock::panels;
use crate::plugin::{Host, PanelFacts, PanelName, Plugin, ToolWindowContribution};

pub struct VcsGithubPlugin;

impl Plugin for VcsGithubPlugin {
    fn id(&self) -> &'static str {
        "vcs-github"
    }

    fn contribute(&self, host: &mut Host) {
        let facts = PanelFacts {
            name: PanelName("pull-requests"),
            title: "拉取请求",
            hint: "GitHub 拉取请求占位：M5 接版本控制。",
            closable: true,
        };
        host.tool_window(ToolWindowContribution {
            name: facts.name,
            title: facts.title,
            hint: facts.hint,
            // 不在平台默认表里；实测在左竖条上组第 3 枚，本机 `programs` 仓库 remote 是 GitHub。
            anchor: DockPlacement::Left,
            // GithubIcons.PullRequestsToolWindow 是 load(expuiPath, path) 双路径加载，expui 优先
            // → org/jetbrains/plugins/github/expui/pullRequests_dark.svg
            icon: Some(include_bytes!("../assets/icons/pullRequests_dark.svg")),
            closable: facts.closable,
            split: false,
            order: 2,
            plugin: "vcs-github",
            factory: panels::placeholder_factory(facts),
        });
    }
}
```

创建 `src/plugins/terminal.rs`：

```rust
//! `terminal` 单元：图标出自 `plugins/terminal/lib/terminal.jar`。

use gpui_kit::component::dock::DockPlacement;

use crate::dock::panels;
use crate::plugin::{Host, PanelFacts, PanelName, Plugin, ToolWindowContribution};

pub struct TerminalPlugin;

impl Plugin for TerminalPlugin {
    fn id(&self) -> &'static str {
        "terminal"
    }

    fn contribute(&self, host: &mut Host) {
        let facts = PanelFacts {
            name: PanelName("terminal"),
            title: "终端",
            hint: "终端占位。",
            closable: true,
        };
        host.tool_window(ToolWindowContribution {
            name: facts.name,
            title: facts.title,
            hint: facts.hint,
            // 平台默认表 BOTTOM stripe；实测在下组第 5 格。
            anchor: DockPlacement::Bottom,
            // TerminalIcons.OpenTerminal_13x13 是 load(expuiPath, path) 双路径加载，expui 优先
            // → icons/expui/toolwindow/terminal@20x20_dark.svg
            icon: Some(include_bytes!("../assets/icons/terminal@20x20_dark.svg")),
            closable: facts.closable,
            split: false,
            order: 1,
            plugin: "terminal",
            factory: panels::placeholder_factory(facts),
        });
    }
}
```

创建 `src/plugins/cmake.rs`：

```rust
//! `cmake` 单元：图标出自 `plugins/cmake/lib/modules/intellij.cmake.core.jar`。

use gpui_kit::component::dock::DockPlacement;

use crate::dock::panels;
use crate::plugin::{Host, PanelFacts, PanelName, Plugin, ToolWindowContribution};

pub struct CMakePlugin;

impl Plugin for CMakePlugin {
    fn id(&self) -> &'static str {
        "cmake"
    }

    fn contribute(&self, host: &mut Host) {
        let facts = PanelFacts {
            name: PanelName("targets"),
            title: "目标",
            hint: "CMake 目标与工具链占位。",
            closable: true,
        };
        host.tool_window(ToolWindowContribution {
            name: facts.name,
            title: facts.title,
            hint: facts.hint,
            // 归口未定（PLAN §2.5 缺口 4）：平台默认表把 `Services` 放在 BOTTOM，而实测右竖条
            // 没有一枚明显是目标管理的按钮。核实之前先按现状留在 RIGHT，不改名也不挪。
            anchor: DockPlacement::Right,
            // 归口未定，图标先取 CMake 工程 flavor 的工具窗字形：
            // CMakePlainProjectFlavor.getToolwindowIcon() → CLionCMakeIcons.CMakeToolWindow
            // → icons/expui/CMakeToolWindow@20x20_dark.svg（cmake core jar）
            icon: Some(include_bytes!(
                "../assets/icons/CMakeToolWindow@20x20_dark.svg"
            )),
            closable: facts.closable,
            split: false,
            order: 1,
            plugin: "cmake",
            factory: panels::placeholder_factory(facts),
        });
    }
}
```

`src/main.rs` 的模块声明改成：

```rust
mod app;
mod chrome;
mod dock;
mod plugin;
mod plugins;
mod theme;
mod workspace;
```

- [ ] **Step 5: 跑三条门禁**

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
rustup run 1.100.0 cargo fmt --all -- --check
rustup run 1.100.0 cargo clippy --all-targets -- -D warnings
rustup run 1.100.0 cargo test --bin keyide
```

Expected: 三条全绿，`test result: ok. 96 passed; 0 failed`（87 + Task 1 的 6 + 本任务 3）。三条新测试尤其要绿——它们证明注册表与 `SPECS` 逐字一致。

- [ ] **Step 6: 像素对拍（渲染必须没变）**

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
rm -rf D:/Users/ASUS/ZCodeProject/_scratch/cfg-slice10
mkdir -p D:/Users/ASUS/ZCodeProject/_scratch/cfg-slice10
KEYIDE_CONFIG_DIR="D:/Users/ASUS/ZCodeProject/_scratch/cfg-slice10" rustup run 1.100.0 cargo run --bin keyide
```

（用 `run_in_background` 启动，窗口出现后跑下面三条）

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
until python tools/grab_window.py --list 2>/dev/null | grep -q 'debug\\keyide.exe'; do sleep 1; done
python tools/grab_window.py 'debug\keyide.exe' D:/Users/ASUS/ZCodeProject/_scratch/keyide-slice10-t2.png
pwsh -NoProfile -Command "Stop-Process -Name keyide -Force -ErrorAction SilentlyContinue"
python D:/Users/ASUS/ZCodeProject/_scratch/diff_png.py D:/Users/ASUS/ZCodeProject/_scratch/keyide-slice10-base.png D:/Users/ASUS/ZCodeProject/_scratch/keyide-slice10-t2.png
```

Expected: `完全一致 (1384, 992)`。出现任何差异像素都要逐个定位，不许放过。

- [ ] **Step 7: 提交**

```bash
cd /d/Users/ASUS/ZCodeProject/programs
git add keyide/src/plugins keyide/src/dock/panels.rs keyide/src/dock/tree.rs keyide/src/main.rs
git commit -m "$(cat <<'EOF'
feat(keyide): 九块面板改由四个内置插件单元贡献（切片 10·2）

按图标出自哪个 jar 划出 platform / vcs-github / terminal / cmake 四个单元，
每条贡献带显式 order。面板改存 PanelFacts，BasePanel 与 Panel 的实现读自己的事实。
注册表与旧 SPECS 逐字一致由三条对拍测试锁住，运行时像素不变。
EOF
)"
```

---

### Task 3: 去枚举化（原子切换）

**Files:**
- Modify: `src/dock/mod.rs`、`src/dock/panels.rs`、`src/dock/layout.rs`、`src/dock/locator.rs`、`src/chrome/rail.rs`、`src/app.rs`、`src/workspace.rs`、`src/dock/skin.rs`（仅测试）、`src/main.rs`（注释）
- Test: `src/dock/layout.rs`、`src/chrome/rail.rs` 的测试模块先改（红），随后 `src/dock/panels.rs` 的测试整体迁移

**Interfaces:**
- Consumes: Task 1 的 `PanelName` / `Registry`；Task 2 的 `plugins::full_registry()`、两个工厂、`editor_contribution()`。
- Produces:
  - `panels::register(cx: &mut App)`（遍历注册表）
  - `panels::handle(name: PanelName, cx: &mut App) -> Option<Arc<dyn BasePanelView>>`
  - `layout::{CENTER, LEFT, RIGHT, BOTTOM}: [PanelName; N]`
  - `layout::panels_of(placement: DockPlacement) -> &'static [PanelName]`
  - `layout::placement_of(registry: &Registry, name: PanelName) -> Option<DockPlacement>`
  - `locator::{panel_id, is_active, is_shown, reveal}` 参数改 `PanelName`
  - `chrome::rail::slots(registry: &Registry, anchor: DockPlacement) -> Vec<Slot>`，`Slot::Panel(PanelName)`
  - `dock::FocusToolWindow(pub PanelName)`

这一组改动**编译耦合**，必须在一个任务里落地——中间状态既编译不过，也没有可评审的交付物。

- [ ] **Step 1: 写失败测试（layout.rs 与 rail.rs）**

`src/dock/layout.rs` 的 tests 模块里，把三条测试改成：

```rust
    #[test]
    fn every_default_open_panel_lands_in_exactly_one_region() {
        // 口径从"注册表全集"收窄成"默认打开的子集"：注册了但没打开的面板照样上竖条，
        // 只是不该在标签组里凭空多出一格。
        let placed = DOCK_PLACEMENTS
            .iter()
            .flat_map(|placement| panels_of(*placement))
            .chain(&CENTER)
            .copied()
            .collect::<Vec<_>>();
        assert!(!placed.is_empty());
        for name in &placed {
            assert_eq!(
                placed.iter().filter(|placed| *placed == name).count(),
                1,
                "{} 在默认布局里出现次数不对",
                name.0
            );
        }
    }

    #[test]
    fn the_center_holds_nothing_but_the_editor() {
        // 中心区一旦掺进侧栏面板，关闭编辑区时布局就没有落点了。
        assert_eq!(CENTER, [PanelName("editor")]);
    }

    #[test]
    fn every_panel_maps_back_to_the_region_it_sits_in() {
        let registry = crate::plugins::full_registry();
        for placement in DOCK_PLACEMENTS {
            for name in panels_of(placement) {
                assert_eq!(placement_of(&registry, *name), Some(placement));
            }
        }
        assert_eq!(
            placement_of(&registry, PanelName("editor")),
            Some(DockPlacement::Center),
            "编辑区不在三块侧栏里，只能落回中心区"
        );
        // is_none 而不是 assert_eq!(.., None)：后者会被 clippy 判成告警，门禁是 -D warnings。
        assert!(
            placement_of(&registry, PanelName("nope")).is_none(),
            "没注册的名字没有归属"
        );
    }
```

`src/chrome/rail.rs` 的 tests 模块里，把三条测试改成：

```rust
    #[test]
    fn the_separator_takes_a_slot_of_its_own() {
        // 分隔线不是叠在按钮上画一线，它是**占一格高度**的插入式组件（`StripeButtonSeparator`
        // 的首选尺寸 32×11），它后面的格子整体下移。落点必须先建模成序列才数得对。
        let registry = crate::plugins::full_registry();
        assert_eq!(
            slots(&registry, DockPlacement::Left),
            [
                Slot::Panel(PanelName("project")),
                Slot::Panel(PanelName("commit")),
                Slot::Panel(PanelName("pull-requests")),
                Slot::Separator,
                Slot::Panel(PanelName("structure")),
            ]
        );
    }

    #[test]
    fn a_stripe_without_a_split_cell_draws_no_separator() {
        // V2 默认表只给 `Structure` 设了 `isSplit`，其余竖条全是普通按钮格子。
        let registry = crate::plugins::full_registry();
        for anchor in [DockPlacement::Right, DockPlacement::Bottom] {
            assert!(
                slots(&registry, anchor)
                    .iter()
                    .all(|slot| matches!(slot, Slot::Panel(_))),
                "{anchor:?} 竖条上冒出了分隔线"
            );
        }
    }

    #[test]
    fn the_panel_slots_keep_the_registry_order() {
        let registry = crate::plugins::full_registry();
        for anchor in [
            DockPlacement::Left,
            DockPlacement::Bottom,
            DockPlacement::Right,
        ] {
            let names = slots(&registry, anchor)
                .iter()
                .filter_map(|slot| match slot {
                    Slot::Panel(name) => Some(*name),
                    Slot::Separator => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(
                names,
                registry
                    .rail(anchor)
                    .into_iter()
                    .map(|contribution| contribution.name)
                    .collect::<Vec<_>>()
            );
        }
    }
```

- [ ] **Step 2: 跑测试看到红**

Run: `rustup run 1.100.0 cargo test --bin keyide`
Expected: 编译失败——`CENTER` 期望 `[PanelName; 1]` 实得 `[PanelKind; 1]`、`slots` 参数不符、`placement_of` 返回类型不符。

- [ ] **Step 3: 改 `dock/mod.rs` 与 `panels.rs`**

`src/dock/mod.rs`：把 `use crate::dock::panels::PanelKind;` 换成 `use crate::plugin::PanelName;`，并把动作定义改成：

```rust
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = dock, no_json)]
pub struct FocusToolWindow(pub PanelName);
```

`src/dock/panels.rs`：**整个文件**换成下面这份（`SPECS` / `PanelKind` / `Spec` / `rail` / `facts_of` / `handle(kind)` 与 Task 2 的三条对拍测试全部删除；测试模块整体迁到注册表口径）：

```rust
//! 面板注册：把注册表里的每条贡献登记给 gpui-kit，并给出两种面板实现的工厂。
//!
//! 面板的静态事实（名字、标题、归属、图标、order）不再住在这里：它们由 [`crate::plugins`]
//! 的四个内置单元与核心的 [`editor_contribution`] 贡献，运行时一律从
//! [`crate::plugin::Registry`] 读。接真实内容时替换 `render`，契约与名称不动。

use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::dock::{
    BasePanel, BasePanelView, DockPlacement, Panel, PanelEvent, panel_handle, register_panel,
};
use gpui_kit::{
    App, AppContext as _, Context, EventEmitter, FocusHandle, Focusable, FontWeight, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div,
};

use crate::dock::tree;
use crate::plugin::{PanelFacts, PanelFactory, PanelName, Registry, ToolWindowContribution};

/// 核心自己的中心表面贡献：编辑区不经 `Plugin` trait，由 `app::init` 直接写注册表。
///
/// 切片 10 里它仍是占位面板；8c 落地后换成 `dock::editor` 的真实面板，注册路径与磁盘名字都不变。
pub fn editor_contribution() -> ToolWindowContribution {
    let facts = PanelFacts {
        name: PanelName("editor"),
        title: "编辑区",
        hint: "编辑器占位：拖拽标签可以把它拆成两栏。",
        closable: false,
    };
    ToolWindowContribution {
        name: facts.name,
        title: facts.title,
        hint: facts.hint,
        anchor: DockPlacement::Center,
        icon: None,
        closable: facts.closable,
        split: false,
        order: 0,
        plugin: "core",
        factory: placeholder_factory(facts),
    }
}

/// 占位面板工厂。
///
/// 面板自己存一份静态事实：`BasePanel::panel_name(&self)` 与 `Panel::title(&mut self, ..)`
/// 都没有 `cx`，拿不到注册表，所以这四项只能在造工厂时拷给它。
pub fn placeholder_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |cx| panel_handle(cx.new(move |cx| PlaceholderPanel::new(facts, cx))))
}

/// 项目树面板工厂（切片 8b 的真实内容）。
pub fn project_tree_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |cx| panel_handle(cx.new(move |cx| tree::ProjectTreePanel::new(facts, cx))))
}

/// 名称注册：恢复存档时按 `panel_name` 找回面板类型。
///
/// 先把工厂拷出来再逐条登记：`Registry::global` 借的是 `&App`，而 `register_panel` 要 `&mut App`。
pub fn register(cx: &mut App) {
    let entries: Vec<(PanelName, PanelFactory)> = Registry::global(cx)
        .tool_windows()
        .iter()
        .map(|contribution| (contribution.name, contribution.factory.clone()))
        .collect();
    for (name, factory) in entries {
        register_panel(cx, name.0, move |_, _, cx| factory(cx));
    }
}

/// 按名字造一块面板的带外观句柄；名字没注册就返回 `None`。
pub fn handle(name: PanelName, cx: &mut App) -> Option<Arc<dyn BasePanelView>> {
    let factory = Registry::global(cx).find(name)?.factory.clone();
    Some(factory(cx))
}

/// 还没有真实内容的面板共用的占位实现；Project 已换 [`crate::dock::tree::ProjectTreePanel`]。
pub struct PlaceholderPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
}

impl PlaceholderPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        Self {
            facts,
            focus_handle: cx.focus_handle(),
        }
    }
}

impl EventEmitter<PanelEvent> for PlaceholderPanel {}

impl Focusable for PlaceholderPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for PlaceholderPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for PlaceholderPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }
}

impl Render for PlaceholderPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p_4()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().foreground)
                    .child(self.facts.title),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.facts.hint),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> Registry {
        crate::plugins::full_registry()
    }

    fn rail_names(anchor: DockPlacement) -> Vec<&'static str> {
        registry()
            .rail(anchor)
            .into_iter()
            .map(|contribution| contribution.name.0)
            .collect()
    }

    #[test]
    fn the_rail_groups_come_from_the_registry_in_measured_order() {
        // 竖条内容不等于"默认打开了哪些面板"：格子序按 2026-12-14 实测的 CLion 竖条，
        // 左组前两枚与平台默认表 `defaultToolWindowlayoutProvider.kt:277-288` 逐个对上，
        // 第 3 枚 `Pull Requests` 不在默认表里——它由 `vcs-github` 的 `<toolWindow anchor="left">`
        // 直接注册上条（`ToolWindowManagerImpl.kt:789-805`），且本机 `programs` 仓库的 remote 是 GitHub。
        assert_eq!(
            rail_names(DockPlacement::Left),
            ["project", "commit", "pull-requests", "structure"]
        );
        assert_eq!(
            rail_names(DockPlacement::Bottom),
            ["build", "terminal", "problems"]
        );
        assert_eq!(
            rail_names(DockPlacement::Right),
            ["notifications", "targets"]
        );
    }

    #[test]
    fn a_rail_button_does_not_require_the_panel_to_be_open() {
        // 注册了、上了竖条，但默认布局里没有这块面板——点它才显出 `reveal` 的价值。
        let registry = registry();
        for name in [
            PanelName("commit"),
            PanelName("pull-requests"),
            PanelName("problems"),
            PanelName("notifications"),
        ] {
            let anchor = registry.anchor_of(name).expect("这四块都已注册");
            let open = crate::dock::layout::panels_of(anchor);
            assert!(!open.contains(&name), "{} 不该默认打开", name.0);
            assert!(
                registry
                    .rail(anchor)
                    .into_iter()
                    .any(|contribution| contribution.name == name),
                "{} 在竖条上缺一格",
                name.0
            );
        }
    }

    #[test]
    fn the_editor_never_takes_a_rail_slot() {
        // 编辑区是中心区，CLion 的竖条上没有它；`icon` 为 None 就是这一格画不出东西。
        let registry = registry();
        assert_eq!(
            registry
                .find(PanelName("editor"))
                .expect("编辑区已注册")
                .icon,
            None
        );
        for anchor in [
            DockPlacement::Left,
            DockPlacement::Bottom,
            DockPlacement::Right,
            DockPlacement::Center,
        ] {
            assert!(
                registry
                    .rail(anchor)
                    .into_iter()
                    .all(|contribution| contribution.name != PanelName("editor")),
                "{anchor:?} 竖条上冒出了编辑区"
            );
        }
    }

    #[test]
    fn structure_is_the_only_panel_that_splits_its_stripe() {
        // 平台默认表 V2 的 LEFT stripe 只给 `Structure` 设了 `isSplit = true`
        // （`defaultToolWindowlayoutProvider.kt:284-287`），分隔线就画在它这一格之前。
        // 断言打在整张注册表上：多一格少一格都会红，不靠逐行排除。
        let split = registry()
            .tool_windows()
            .iter()
            .filter(|contribution| contribution.split)
            .map(|contribution| contribution.name)
            .collect::<Vec<_>>();
        assert_eq!(split, [PanelName("structure")]);
    }

    #[test]
    fn every_contribution_owns_one_disk_name() {
        // 磁盘契约：十个名字一个字都不许改（CONVENTIONS §5）。这里按名字排序后逐字对拍，
        // 不用注册顺序——注册顺序是"先 platform 后 vcs-github"，不等于竖条格序。
        let registry = registry();
        let mut names = registry
            .tool_windows()
            .iter()
            .map(|contribution| contribution.name.0)
            .collect::<Vec<_>>();
        for name in &names {
            assert_eq!(
                names.iter().filter(|other| *other == name).count(),
                1,
                "{name} 在注册表里出现多次"
            );
        }
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "build",
                "commit",
                "editor",
                "notifications",
                "problems",
                "project",
                "pull-requests",
                "structure",
                "targets",
                "terminal"
            ]
        );
    }

    #[test]
    fn only_the_editor_stays_when_everything_else_closes() {
        for contribution in registry().tool_windows() {
            if contribution.name == PanelName("editor") {
                assert!(!contribution.closable, "编辑区关掉以后中心区会空掉");
            } else {
                assert!(contribution.closable, "{} 应当可关闭", contribution.name.0);
            }
        }
    }

    #[test]
    fn only_rail_panels_carry_an_icon() {
        // 竖条上不该出现编辑区，所以它没有图标；其余面板都必须有，否则竖条会画出一个空位。
        for contribution in registry().tool_windows() {
            if contribution.name == PanelName("editor") {
                assert!(contribution.icon.is_none());
            } else {
                assert!(
                    contribution.icon.is_some(),
                    "{} 缺一枚竖条图标",
                    contribution.name.0
                );
            }
        }
    }

    #[test]
    fn the_rail_icons_are_verbatim_platform_svgs() {
        // 用户指令（2026-12-15）：所有图标从 CLion 安装包里逐字节提取，不许自绘或拿别的目录顶替。
        // GPUI 把 SVG 栅格化后只留 alpha 掩模、再单色填充（见 dock/tree.rs 的运行时对拍），
        // 多彩图标会被压成一种颜色——所以这里断言每枚图标只用 `#CED0D6`/`none`/`currentColor`。
        // 将来换进多彩资产，这条必须先红，逼着把掩模分层叠色做出来。
        for contribution in registry().tool_windows() {
            match contribution.icon {
                None => assert_eq!(
                    contribution.name,
                    PanelName("editor"),
                    "{} 不该没有竖条图标",
                    contribution.name.0
                ),
                Some(bytes) => {
                    let text = std::str::from_utf8(bytes).expect("SVG 必须是 UTF-8 文本");
                    assert!(text.contains("<svg"), "{} 的图标不是 SVG", contribution.name.0);
                    assert!(
                        text.contains("</svg>"),
                        "{} 的图标被截断了",
                        contribution.name.0
                    );
                    for attr in ["fill=\"", "stroke=\""] {
                        let mut rest = text;
                        while let Some(p) = rest.find(attr) {
                            rest = &rest[p + attr.len()..];
                            let end = rest.find('"').expect("属性值要闭合");
                            let color = &rest[..end];
                            assert!(
                                matches!(color, "#CED0D6" | "none" | "currentColor"),
                                "{} 的图标出现规格外颜色 {color}",
                                contribution.name.0
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn titles_are_not_the_disk_names() {
        // 标签上显示的是中文标题，存档里是稳定的英文标识，两者必须分开。
        for contribution in registry().tool_windows() {
            assert_ne!(contribution.title, contribution.name.0);
            assert!(!contribution.title.is_empty() && !contribution.hint.is_empty());
        }
    }
}
```

- [ ] **Step 4: 改 `layout.rs` 与 `locator.rs`**

`src/dock/layout.rs`：
- 把 `use crate::dock::panels;` 换成 `use crate::dock::panels;` + `use crate::plugin::{PanelName, Registry};`（两行都保留）。
- 四个 const 数组改成：

```rust
/// 区域划分本身：数组顺序就是标签顺序。
pub const CENTER: [PanelName; 1] = [PanelName("editor")];
pub const LEFT: [PanelName; 2] = [PanelName("project"), PanelName("structure")];
pub const RIGHT: [PanelName; 1] = [PanelName("targets")];
pub const BOTTOM: [PanelName; 2] = [PanelName("build"), PanelName("terminal")];
```

- `panels_of` 的签名改成 `pub fn panels_of(placement: DockPlacement) -> &'static [PanelName]`，函数体不动。
- `placement_of` 与 `group` 改成：

```rust
/// 面板归属的竖条/中心区。出处只有注册表一处，这里只是转发，免得布局与注册表各存一份。
///
/// 与 [`panels_of`] 是两件事：注册表说这块面板属于底部竖条，不代表默认布局就把它打开了。
/// 没注册的名字没有归属，返回 `None`。
pub fn placement_of(registry: &Registry, name: PanelName) -> Option<DockPlacement> {
    registry.anchor_of(name)
}

/// 一块区域内的面板排成一个标签组：M2 不做区域内分栏。
fn group(placement: DockPlacement, cx: &mut App) -> DockLayout {
    panels_of(placement)
        .iter()
        .fold(DockLayout::tabs(), |layout, name| {
            match panels::handle(*name, cx) {
                Some(view) => layout.panel_view(view, cx),
                None => {
                    eprintln!("keyide: 默认布局里的面板 {} 没有注册，已跳过", name.0);
                    layout
                }
            }
        })
}
```

`src/dock/locator.rs`：**整个文件**换成：

```rust
//! 面板身份：从停靠区的**实时状态**里查"这块面板现在叫什么、当前显示的是哪一块"，
//! 以及把某一块重新显示出来需要动的那些手。
//!
//! 只读不存副本，所以面板被关掉或标签被点走后不会留下过期的映射；`reveal` 是唯一会改
//! 布局的入口，改完仍以实时状态为准。面板属于哪条竖条查 [`crate::plugin::Registry`]，
//! 查不到的名字在这里一律当作"不存在"。

use gpui_kit::component::dock::{DockArea, DockPlacement, PaneRef, PanelId};
use gpui_kit::{App, Context, Window};

use crate::dock::layout;
use crate::dock::panels;
use crate::plugin::{PanelName, Registry};

/// 该面板此刻在布局里的身份；已被关掉或从未建出来则没有。
pub fn panel_id(area: &DockArea, name: PanelName, cx: &App) -> Option<PanelId> {
    let placement = layout::placement_of(Registry::global(cx), name)?;
    let tree = area.layout(placement)?;
    tree.panels()
        .find(|id| panel_name(area, *id, cx) == Some(name.0))
}

/// 某个停靠区当前显示的那一块面板。区内分栏时取第一个标签组（M2 不做区域内分栏）。
pub fn active_panel(area: &DockArea, placement: DockPlacement) -> Option<PanelId> {
    let tree = area.layout(placement)?;
    tree.node_ids().iter().find_map(|node| {
        tree.find_node(*node).and_then(|node| match node.kind() {
            PaneRef::Tabs { panels, active_ix } => panels.get(active_ix).copied(),
            _ => None,
        })
    })
}

/// 这块面板是不是所在区域当前显示的那一块（不管侧栏开没开）。
pub fn is_active(area: &DockArea, name: PanelName, cx: &App) -> bool {
    let Some(placement) = layout::placement_of(Registry::global(cx), name) else {
        return false;
    };
    match (panel_id(area, name, cx), active_panel(area, placement)) {
        (Some(id), Some(active)) => id == active,
        _ => false,
    }
}

/// 竖条按钮该不该画成选中态：面板正在显示**且**侧栏是展开的。
pub fn is_shown(area: &DockArea, name: PanelName, cx: &App) -> bool {
    match layout::placement_of(Registry::global(cx), name) {
        Some(placement) => area.is_dock_open(placement) && is_active(area, name, cx),
        None => false,
    }
}

/// 展开所在侧栏、聚焦这一块面板；面板已经被用户关掉时按默认宽度重新加回来。
///
/// 布局存档里没有的东西这里都不碰：尺寸传 `None`，让 `DockArea` 用它自己的当前值。
pub fn reveal(
    area: &mut DockArea,
    name: PanelName,
    window: &mut Window,
    cx: &mut Context<DockArea>,
) {
    let Some(placement) = layout::placement_of(Registry::global(cx), name) else {
        return;
    };
    if !area.is_dock_open(placement) {
        area.toggle_dock(placement, window, cx);
    }
    if panel_id(area, name, cx).is_none() {
        if let Some(view) = panels::handle(name, cx) {
            area.add_panel_view(view, placement, None, window, cx);
        }
    }

    // 加回来之后按实时状态取身份：`add_panel_view` 不返回结果，没落位就不聚焦。
    if let Some(id) = panel_id(area, name, cx) {
        area.select_panel(id, window, cx);
    }
}

fn panel_name(area: &DockArea, id: PanelId, cx: &App) -> Option<&'static str> {
    area.panel(id).map(|panel| panel.panel_name(cx))
}
```

- [ ] **Step 5: 改 `chrome/rail.rs`、`app.rs`、`workspace.rs`**

`src/chrome/rail.rs`：
- import 行 `use crate::dock::{FocusToolWindow, locator, panels, panels::PanelKind};` 换成：

```rust
use crate::dock::{FocusToolWindow, locator};
use crate::plugin::{PanelName, Registry};
```

- 文件头注释里"格子内容读**面板注册表** `panels::rail`"改成"格子内容读**注册表** `plugin::Registry::rail`"。
- `column` 里取一次注册表并传下去：

```rust
fn column(
    area: &Entity<DockArea>,
    top: DockPlacement,
    bottom: Option<DockPlacement>,
    cx: &App,
) -> impl IntoElement {
    let rail = theme::stripe(cx);
    let state = area.read(cx);
    let registry = Registry::global(cx);
    // 竖条外沿**不描边**：CLion 的竖条与工具窗口直接相邻——无损抓图里 x41 就是面板底色
    // #191A1C，从 y52 连续 570 行没有一条亮线。先前这里借 `ToolWindow.Stripe.separatorColor`
    // 描了一像素外沿，那把键的出处只覆盖格与格之间 24×1 的横线；而且这一格上边框画在盒外，
    // 竖条实测被撑成 42 宽、整块停靠区跟着右移 1 像素（见 `the_rail_box_is_exactly_the_stripe_width`；
    // 纵轴上的面板头相反，那条底边框是吃进盒内的，见 `dock::skin`）。
    let strip = div().flex().flex_col().bg(rail.background);

    let strip = render(strip, slots(registry, top), rail, state, cx);
    let strip = match bottom {
        // 中间那根弹簧把下组顶到竖条末端，CLion 的底部按钮贴着状态栏上沿排。
        Some(bottom) => render(
            strip.child(div().flex_1()),
            slots(registry, bottom),
            rail,
            state,
            cx,
        ),
        None => strip,
    };
    strip
        .id(match top {
            DockPlacement::Left => RAIL_LEFT_ID,
            DockPlacement::Right => RAIL_RIGHT_ID,
            DockPlacement::Bottom | DockPlacement::Center => RAIL_LEFT_ID,
        })
        .test_support()
}
```

- `Slot`、`slots`、`render`、`cell` 改成：

```rust
/// 竖条上一格画什么：按钮格子，还是分隔线格子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Panel(PanelName),
    Separator,
}

/// 一条竖条的格子序列 = 注册表按 `order` 排好的顺序 + 分隔线按 `split` 插进去。
///
/// 分隔线在平台侧是**占一格高度的组件**，不是叠在按钮上画一线：`StripeButtonSeparator`
/// 的首选尺寸就是 32×11，它后面的格子整体下移（PLAN §2.5 第 6 档）。所以这里把它排进序列，
/// 而不是在画按钮时顺手画一笔——那样算不出真实的累计偏移。
fn slots(registry: &Registry, anchor: DockPlacement) -> Vec<Slot> {
    registry
        .rail(anchor)
        .into_iter()
        .fold(Vec::new(), |mut out, contribution| {
            if contribution.split {
                out.push(Slot::Separator);
            }
            out.push(Slot::Panel(contribution.name));
            out
        })
}

fn render(
    mut strip: Div,
    slots: impl IntoIterator<Item = Slot>,
    rail: &Stripe,
    area: &DockArea,
    cx: &App,
) -> Div {
    for slot in slots {
        match slot {
            Slot::Separator => strip = strip.child(separator(rail)),
            Slot::Panel(name) => {
                if let Some(cell) = cell(name, rail, area, cx) {
                    strip = strip.child(cell);
                }
            }
        }
    }
    strip
}

/// 一格竖条按钮：整格接受点击，高亮是格内一枚 30×30 的圆角块（PLAN §2.5 第 5 档）。
///
/// 拆成「块 + 透明按钮」两层是不得已：gpui-kit 把按钮的状态底色铺满整个按钮盒，改颜色改不出
/// 内缩的形状。块由这里画，点击、焦点、tooltip 仍然只有 `Button` 一份，不重复派发。
///
/// 用 `custom` 而不是 `ghost`：ghost 的 hover 底色写在**状态样式**里，调用点的 `.bg()` 只进
/// base 层，顶得住 selected（selected 状态末尾会 replay 调用方样式）顶不住 hover。
/// `custom` 变体的 normal/hover/pressed 三档底色默认全是透明，形状才轮得到我们说话。
///
/// 图标落点靠内缩 padding 对齐：内容盒就是那块 30×30，`Button` 把图标在内容盒居中，
/// 于是字形中心落在格内 (20, 20)，与 CLion 实测的 x10..29 一致。
fn cell(name: PanelName, rail: &Stripe, area: &DockArea, cx: &App) -> Option<impl IntoElement> {
    let contribution = Registry::global(cx).find(name)?;
    // 图标是 CLion 安装包里逐字节提出的 SVG（出处见各插件单元的 `icon` 字段）。GPUI 只取
    // alpha 掩模再按 text_color 单色染——竖条字形正好是单色资产，染色即原效果；
    // 前景色仍走按钮的 foreground/text_color，selected 与 hover 不变。
    let icon = Icon::default().data(contribution.icon?);
    let shown = locator::is_shown(area, name, cx);
    let group = SharedString::from(format!("rail-{}", name.0));
    let fg = if shown { rail.icon_selected } else { rail.icon };
    // 块在 41 宽的格里是左 5 右 6，不是左右均分，所以右边距从令牌算而不能照抄内缩。
    let inset = rail.highlight_inset;
    let block = rail.highlight_size;
    let pad_right = px(f32::from(rail.width) - f32::from(inset) - f32::from(block));
    let pad_bottom = px(f32::from(rail.cell_height) - f32::from(inset) - f32::from(block));

    Some(
        div()
            .relative()
            .w(rail.width)
            .h(rail.cell_height)
            .group(group.clone())
            .child(
                div()
                    .absolute()
                    .top(inset)
                    .left(inset)
                    .w(block)
                    .h(block)
                    .rounded(rail.highlight_radius)
                    .bg(if shown {
                        rail.highlight
                    } else {
                        Hsla::transparent_black()
                    })
                    .when(!shown, |this| {
                        this.group_hover(&group, |this| this.bg(rail.highlight_hover))
                    }),
            )
            .child(
                Button::new(ElementId::Name(SharedString::from(name.0)))
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .foreground(fg)
                            .hover_foreground(fg),
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(rail.width)
                    .h(rail.cell_height)
                    .pt(inset)
                    .pb(pad_bottom)
                    .pl(inset)
                    .pr(pad_right)
                    .with_size(theme::button_icon_token(rail.icon_size))
                    .icon(icon)
                    .tooltip(contribution.title)
                    .selected(shown)
                    .text_color(fg)
                    .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        window.dispatch_action(Box::new(FocusToolWindow(name)), cx);
                    }),
            ),
    )
}
```

`src/app.rs`：import 换成

```rust
use crate::dock::{self, panels};
use crate::plugin::{self, PanelName};
use crate::plugins;
```

`init` 里 `panels::register(cx);` 那一行换成下面这一段（顺序不能变：注册表必须先成形）：

```rust
    // 插件先装、核心贡献后写：注册表必须在 `panels::register` 之前成形。
    // 失败只记账并出声，不打断启动——但不许静默吞掉（CONVENTIONS §4）。
    for failure in plugin::install(plugins::BUILTIN_PLUGINS, cx) {
        eprintln!("keyide: 插件注册失败，该面板未加入: {failure}");
    }
    if let Some(failure) = plugin::contribute(panels::editor_contribution(), cx) {
        eprintln!("keyide: 核心面板注册失败: {failure}");
    }
    panels::register(cx);
```

三条键位改成：

```rust
        KeyBinding::new("alt-1", dock::FocusToolWindow(PanelName("project")), None),
        KeyBinding::new("alt-7", dock::FocusToolWindow(PanelName("structure")), None),
        KeyBinding::new(
            "alt-f12",
            dock::FocusToolWindow(PanelName("terminal")),
            None,
        ),
```

`src/workspace.rs`：加 import `use crate::plugin::Registry;`（只这一项——`PanelName` 在本文件只出现在 `action.0` 的类型推断里，写进来会被 clippy 判未使用），并把 `on_focus_tool_window` 换成：

```rust
    /// 竖条按钮与快捷键走的是同一件事：按 CLion 的语义展开/收起并聚焦这一块面板。
    fn on_focus_tool_window(
        &mut self,
        action: &dock::FocusToolWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = action.0;
        let Some(placement) = layout::placement_of(Registry::global(cx), name) else {
            return;
        };
        let decision = {
            let area = self.dock_area.read(cx);
            dock::click_semantics(
                area.is_dock_open(placement),
                locator::is_active(area, name, cx),
            )
        };

        self.dock_area.update(cx, |area, cx| match decision {
            dock::Click::Collapse => area.toggle_dock(placement, window, cx),
            dock::Click::Activate => locator::reveal(area, name, window, cx),
        });
    }
```

（若 clippy 还报别的未使用 import，按提示删掉再复检，不许用 `#[allow]` 压。）

- [ ] **Step 6: 改 `skin.rs` 的测试夹具与 `main.rs` 的注释**

`src/dock/skin.rs` 的 tests 模块：
- import 行 `use crate::dock::panels;` 下面加一行 `use crate::plugin::PanelName;`
- `open_in` 的签名与折包体改成：

```rust
    fn open_in(
        cx: &mut TestAppContext,
        placement: DockPlacement,
        names: &[PanelName],
    ) -> AnyWindowHandle {
```

```rust
            let layout = names.iter().fold(DockLayout::tabs(), |layout, name| {
                let view = panels::handle(*name, cx).expect("夹具里的面板名必须已注册");
                layout.panel_view(view, cx)
            });
```

- `open` 改成 `fn open(cx: &mut TestAppContext, names: &[PanelName]) -> AnyWindowHandle { open_in(cx, DockPlacement::Center, names) }`
- `open_in` 的文档注释里"把 `kinds` 排进"改成"把 `names` 排进"。
- 全部调用点的枚举换成名字：`panels::PanelKind::Project` → `PanelName("project")`、`panels::PanelKind::Commit` → `PanelName("commit")`、`panels::PanelKind::Targets` → `PanelName("targets")`、`panels::PanelKind::Build` → `PanelName("build")`（共 7 处调用点）。

`src/main.rs` 顶部注释第 10-13 行改成：

```rust
    // 竖条图标不再走组件的 Lucide 资产目录：它们是从 CLion 安装包逐字节提取的 SVG，
    // 由 `src/plugins/` 的四个内置单元直接 `include_bytes!` 内嵌（出处见
    // `tools/extract-platform-icons.py`）。组件默认资产只剩 workspace 状态条那枚
    // CircleAlert 还在用，直接喂 `gpui_kit::assets::Assets` 即可。
```

- [ ] **Step 7: 跑三条门禁**

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
rustup run 1.100.0 cargo fmt --all -- --check
rustup run 1.100.0 cargo clippy --all-targets -- -D warnings
rustup run 1.100.0 cargo test --bin keyide
```

Expected: 三条全绿。测试数 = 96 − 3（Task 2 的三条对拍测试随 `SPECS` 删除）= 93 项，仍是 0 failed。若 clippy 报 `unused_imports`，按提示删掉多余的 import 再复检，不许用 `#[allow]` 压。

- [ ] **Step 8: 像素对拍**

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
rm -rf D:/Users/ASUS/ZCodeProject/_scratch/cfg-slice10
mkdir -p D:/Users/ASUS/ZCodeProject/_scratch/cfg-slice10
KEYIDE_CONFIG_DIR="D:/Users/ASUS/ZCodeProject/_scratch/cfg-slice10" rustup run 1.100.0 cargo run --bin keyide
```

（`run_in_background` 启动，窗口出现后跑下面三条）

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
until python tools/grab_window.py --list 2>/dev/null | grep -q 'debug\\keyide.exe'; do sleep 1; done
python tools/grab_window.py 'debug\keyide.exe' D:/Users/ASUS/ZCodeProject/_scratch/keyide-slice10-t3.png
pwsh -NoProfile -Command "Stop-Process -Name keyide -Force -ErrorAction SilentlyContinue"
python D:/Users/ASUS/ZCodeProject/_scratch/diff_png.py D:/Users/ASUS/ZCodeProject/_scratch/keyide-slice10-base.png D:/Users/ASUS/ZCodeProject/_scratch/keyide-slice10-t3.png
```

Expected: `完全一致 (1384, 992)`。有差异就是这一刀切错了，逐个定位到像素，不许放过。

- [ ] **Step 9: 提交**

```bash
cd /d/Users/ASUS/ZCodeProject/programs
git add keyide/src/dock/mod.rs keyide/src/dock/panels.rs keyide/src/dock/layout.rs keyide/src/dock/locator.rs keyide/src/dock/skin.rs keyide/src/dock/tree.rs keyide/src/chrome/rail.rs keyide/src/app.rs keyide/src/workspace.rs keyide/src/main.rs
git commit -m "$(cat <<'EOF'
refactor(keyide): 面板身份去枚举化，全部改读插件注册表（切片 10·3）

删掉 PanelKind 与 SPECS：动作负载、默认布局、定位器、竖条、快捷键一律改传 PanelName，
register 与 handle 改读注册表。十个磁盘名字、图标字节、split/closable 取值全部不变，
运行时像素与切片 8b 逐像素一致。
EOF
)"
```

---

### Task 4: 证明这条缝是真的（假插件上竖条 + 可 reveal）

**Files:**
- Modify: `src/chrome/rail.rs`（tests 模块加两条 + 一个 `fake_contribution` 夹具）
- Modify: `src/plugins/mod.rs`（tests 模块加一条）

**Interfaces:**
- Consumes: Task 1 的 `plugin::contribute` / `ToolWindowContribution` / `PanelFacts`；Task 2 的 `panels::placeholder_factory`；Task 3 的 `slots(&Registry, anchor)` 与 `locator::reveal`。
- Produces: 仅测试代码，无新生产接口。

> 这一任务写的是**验收测试**，不是新功能。三条测试断言的行为在 Task 3 收尾时就该成立，所以
> 它们写完直接绿是预期结果，不要为了"先看到红"去改坏生产代码。红只有一种合法来源：Task 3
> 的缝有洞（`Registry::rail` 的 `order` 排序、`slots` 的分隔线插入、`reveal` 落位任一没做对）。
> 如果三条测试一次全绿，那就正好证明缝是通的——这本身就是本任务的结论。

- [ ] **Step 1: 写三条验收测试**

`src/plugins/mod.rs` 末尾加测试模块：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_table_lists_the_four_jar_units() {
        // 单元边界就是"图标出自哪个 jar"，不许合并也不许顺手加一个空单元。
        let ids: Vec<_> = BUILTIN_PLUGINS.iter().map(|plugin| plugin.id()).collect();
        assert_eq!(ids, ["platform", "vcs-github", "terminal", "cmake"]);
    }
}
```

`src/chrome/rail.rs` 的 tests 模块里，把 `open_rails` 改成薄壳并新增带句柄的版本，同时加两条测试与一个夹具：

```rust
    fn open_rails(cx: &mut TestAppContext) -> AnyWindowHandle {
        open_rails_with_area(cx).0
    }

    fn open_rails_with_area(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<DockArea>) {
        cx.update(crate::app::init);
        let mut area = None;
        let window = cx.open_window(size(px(900.), px(600.)), |window, cx| {
            let this = cx.new(|cx| {
                DockArea::new(
                    "rail-test",
                    Some(crate::dock::persistence::LAYOUT_VERSION),
                    window,
                    cx,
                )
            });
            // 句柄要留一份给测试自己用，`RailHarness` 那份是给渲染的，不能 `take()` 掉。
            area = Some(this.clone());
            RailHarness { area: this }
        });
        (window.into(), area.expect("上面刚建好"))
    }

    /// 缝是真的：一个测试用的假插件贡献一块面板，核心一行不改。
    fn fake_contribution() -> ToolWindowContribution {
        let facts = PanelFacts {
            name: PanelName("fake"),
            title: "假面板",
            hint: "测试用的贡献。",
            closable: true,
        };
        ToolWindowContribution {
            name: facts.name,
            title: facts.title,
            hint: facts.hint,
            anchor: DockPlacement::Left,
            icon: Some(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
            closable: facts.closable,
            split: false,
            order: 9,
            plugin: "fake",
            factory: crate::dock::panels::placeholder_factory(facts),
        }
    }

    #[test]
    fn a_plugin_contribution_takes_a_rail_slot_without_touching_the_core() {
        let mut registry = crate::plugins::full_registry();
        registry
            .accept(fake_contribution())
            .expect("假插件的贡献不该被拒");
        let names = slots(&registry, DockPlacement::Left)
            .iter()
            .filter_map(|slot| match slot {
                Slot::Panel(name) => Some(name.0),
                Slot::Separator => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            ["project", "commit", "pull-requests", "structure", "fake"]
        );
        // 默认布局是框架自己的定表（平台的 defaultToolWindowlayoutProvider），
        // 插件面板不会被自动打开——要靠竖条按钮或 reveal 显出来。
        assert!(
            !crate::dock::layout::panels_of(DockPlacement::Left).contains(&PanelName("fake")),
            "插件面板不该凭空出现在默认布局里"
        );
    }

    #[gpui_kit::test]
    fn a_runtime_plugin_panel_can_be_revealed(cx: &mut TestAppContext) {
        let (handle, area) = open_rails_with_area(cx);
        cx.update(|cx| {
            assert_eq!(
                crate::plugin::contribute(fake_contribution(), cx),
                None,
                "假插件的贡献被拒了"
            );
        });
        cx.update_window(handle, |_, window, cx| {
            let name = PanelName("fake");
            assert!(
                locator::panel_id(area.read(cx), name, cx).is_none(),
                "假面板不该凭空出现在布局里"
            );
            area.update(cx, |area, cx| locator::reveal(area, name, window, cx));
            assert!(
                locator::panel_id(area.read(cx), name, cx).is_some(),
                "reveal 之后假面板应当落进左栏"
            );
        })
        .unwrap();
    }
```

tests 模块的 import 补上（放在现有 `use super::*;` 之后）：

```rust
    use crate::plugin::{PanelFacts, ToolWindowContribution};
```

- [ ] **Step 2: 跑测试，读红的信息（如果有）**

Run: `rustup run 1.100.0 cargo test --bin keyide`
Expected: 三条全绿。若 `a_plugin_contribution_takes_a_rail_slot_without_touching_the_core` 红在 `names` 少了 `fake` 或顺序不对，说明 `Registry::rail` 的 `order` 排序或 `slots` 的分隔线插入有洞；若 `a_runtime_plugin_panel_can_be_revealed` 红在 `panel_id` 仍为 `None`，说明 `locator::reveal` 没按注册表里的 anchor 落位。这些都要**改生产代码**修，不许改测试迁就。

- [ ] **Step 3: 三条门禁**

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
rustup run 1.100.0 cargo fmt --all -- --check
rustup run 1.100.0 cargo clippy --all-targets -- -D warnings
rustup run 1.100.0 cargo test --bin keyide
```

Expected: 三条全绿，测试 `test result: ok. 96 passed; 0 failed`（Task 3 收尾的 93 + 本任务 3）。

- [ ] **Step 4: 提交**

```bash
cd /d/Users/ASUS/ZCodeProject/programs
git add keyide/src/chrome/rail.rs keyide/src/plugins/mod.rs
git commit -m "$(cat <<'EOF'
test(keyide): 用假插件证明注册缝是真的（切片 10·4）

运行时往注册表加一条贡献，核心不改一行：竖条多一格、reveal 能把它按进左栏。
默认布局是框架自己的定表，插件面板不会被自动打开，这条边界也一并锁住。
EOF
)"
```

---

### Task 5: 文档同步与规格修正

**Files:**
- Modify: `CONVENTIONS.md`（§2 模块树、§5 `panel_name` 条）
- Modify: `PLAN.md`（M5"不做"那条、"之后"那条、进展记录追加一行）
- Modify: `docs/2026-12-15-plugin-architecture-design.md`（§6 改动面表、§10 缝的验收句）

**Interfaces:** 无代码接口。

- [ ] **Step 1: 改 `CONVENTIONS.md`**

§2 模块树（当前 `CONVENTIONS.md:22-38`）整块替换成下面这段。变化只有两处：`app.rs` 下新增 `plugin/` 与 `plugins/` 两个兄弟节点（`theme/` 因此从 `└─` 变 `├─`，它自己的子行前缀不受影响），以及 `dock/panels.rs` 那行描述改写；其余行逐字照抄，替换时不要顺手改动。

```
main.rs          仅 bootstrap：构造 application、挂 assets::AppAssets、调 app::init、开窗口。不写业务。
  ├─ assets.rs   图标资源表：本程序用到的 Lucide 名字 + 与组件自带包的合并。只读，不依赖任何模块。
  └─ app.rs      全局装配：主题、keymap、action 注册、生命周期钩子。
      ├─ plugin/        插件扩展点核心：PanelName、工具窗口贡献、Host、注册表与两条不变量。不认识任何具体面板。
      ├─ plugins/       内置插件单元（platform / vcs-github / terminal / cmake）+ BUILTIN_PLUGINS 常量表。
      ├─ theme/         设计令牌层：尺寸与颜色的唯一数值来源，任何层都可以引用它。
      │   ├─ mod.rs      `IdeTheme` 结构 + gpui `Global` + 取值入口 `theme(cx)`、`stripe(cx, window_active)`、`chrome(cx, window_active)`。不认识文件，不认识 view。
      │   ├─ schema.rs   主题 JSON 里 `ide` 段的形状（palette / alias / components / alt）。纯数据，无解析逻辑。
      │   ├─ resolve.rs  纯函数：JSON 值 → `IdeTheme`。别名递归展开、环检测、缺键回退都在这，可脱开文件系统单测。
      │   └─ loader.rs   只读 IO 边界：从主题目录取 `ide` 段交给 `resolve`。不写文件，不认识任何 view 类型。
      └─ workspace.rs   根 view：把下面几块拼成一个窗口，订阅 dock 事件，处理本层的 Action。
          ├─ chrome/    窗口装饰：标题栏、状态栏、边缘竖条。读停靠区实时状态画样式，开合走 dock 的动作，不自己拼布局。
          │   └─ rail.rs    工具窗口竖条：只画按钮、只发 FocusToolWindow，判定与改布局都不在这里。
          └─ dock/      停靠布局：
              ├─ mod.rs          子模块聚合 + 本层对外的 Action 定义（FocusToolWindow）与点击语义判定。
              ├─ layout.rs       纯构建默认布局树，无 IO、无文件路径知识。
              ├─ panels.rs       面板实现与工厂；把注册表里的每条贡献登记给 gpui-kit。panel_name 的事实来源是 plugin::Registry。
              ├─ locator.rs      按实时布局反查 panel_name → PanelId，以及把某块面板重新显示出来。
              └─ persistence.rs  唯一的**写** IO 边界；除它与 `theme/loader.rs` 外任何文件不得出现 `std::fs`。
```

§5 的那一条

```
- `panel_name` 是磁盘上的契约，不是类型名：一经确定不得改名，改名等同于破坏已有用户布局。集中定义在 `panels.rs`。
```

改成

```
- `panel_name` 是磁盘上的契约，不是类型名：一经确定不得改名，改名等同于破坏已有用户布局。事实来源是 `plugin::Registry`（由 `src/plugins/` 的单元与核心贡献写入），`dock/panels.rs` 只做登记。
```

- [ ] **Step 2: 改 `PLAN.md`**

把 M5 入口层那一条

```
- 不做：插件贡献点（属于插件宿主）。
```

改成

```
- 不做：插件市场、热加载、OpenIDEA/Wasm 宿主（另起里程碑）；工具窗口贡献点已由切片 10 落地。
```

"之后 — 不在第一版排期"下面那一行保持不动（插件宿主仍在之后）。

在进展记录表末尾（`2026-12-14 | M4 切片 4b…` 那张表最后一行之后）追加一行：

```
| 2026-12-15 | **切片 10（插件注册缝）完成**：面板身份从封闭枚举 `PanelKind` 换成开放的 `PanelName`；新增 `src/plugin/`（`ToolWindowContribution` / `Plugin` / `Host` / `Registry`，两条不变量：名字全局唯一、同一 anchor 内 order 唯一）与 `src/plugins/` 四个按 jar 出处划分的单元（platform / vcs-github / terminal / cmake）+ 核心的 editor 贡献；`SPECS` 删除，`register` / `handle` / 竖条 / 默认布局 / 定位器 / 动作负载全部改读注册表。十个 `panel_name`、图标字节、`split` / `closable` 取值逐字不变，运行时与切片 8b 无损图逐像素一致。缝由假插件测试证明：核心不改一行，竖条多一格、reveal 可打开。OpenIDEA/Wasm 宿主另起里程碑 |
```

- [ ] **Step 3: 修正规格 §6 与 §10**

`docs/2026-12-15-plugin-architecture-design.md` §6：

把表里这两行

```
| `src/dock/panels.rs` | 删 `PanelKind` 枚举与 `SPECS`；保留 `PlaceholderPanel`；`register`/`handle` 改读注册表 | 十个 `panel_name`、图标字节、`split`/`closable` 取值全部不变 |
```

保持不动；把表下面那句

```
`src/dock/tree.rs`、`src/dock/skin.rs`、`src/dock/persistence.rs`、`src/theme/` **不改**。
```

改成

```
`src/dock/tree.rs` 改存 `PanelFacts`（`BasePanel::panel_name` 与 `Panel::title` 都没有 `cx`，面板拿不到注册表）；`src/dock/skin.rs` 只改测试夹具（`PanelKind` → `PanelName`，`handle` 现在返回 `Option`）；`src/main.rs` 加两个模块声明并更新顶部注释。`src/dock/persistence.rs`、`src/theme/` **不改**。
```

§10 那条

```
- **缝是真的**：一个测试用的假插件贡献一块面板，核心不改一行即可出现在竖条与默认布局里。
```

改成

```
- **缝是真的**：一个测试用的假插件贡献一块面板，核心不改一行即可出现在竖条里，并能被 `locator::reveal` 打开。默认布局是框架自己的定表（平台的 `defaultToolWindowlayoutProvider`），插件面板不会被自动打开。
```

- [ ] **Step 4: 跑三条门禁并核对 diff**

```bash
cd /d/Users/ASUS/ZCodeProject/programs/keyide
rustup run 1.100.0 cargo fmt --all -- --check
rustup run 1.100.0 cargo clippy --all-targets -- -D warnings
rustup run 1.100.0 cargo test --bin keyide
cd /d/Users/ASUS/ZCodeProject/programs
git status --short
git diff -- keyide/CONVENTIONS.md keyide/PLAN.md keyide/docs
```

Expected: 三条门禁全绿（96 项）；`git diff` 里只有本任务写的那几处文本改动，没有顺手改到别的行。

- [ ] **Step 5: 提交**

```bash
cd /d/Users/ASUS/ZCodeProject/programs
git add keyide/CONVENTIONS.md keyide/PLAN.md keyide/docs/2026-12-15-plugin-architecture-design.md
git commit -m "$(cat <<'EOF'
docs(keyide): 同步切片 10 的模块树与规格改动面（切片 10·5）

CONVENTIONS §2/§5 的 panel_name 事实来源改成 plugin::Registry；PLAN 记下切片 10 落地。
规格 §6 与 §10 按实际改动面更正：tree.rs 要存 PanelFacts、skin.rs 只改测试夹具、
默认布局是框架定表，插件面板上竖条但不会被自动打开。
EOF
)"
```

---

## 收尾验收

- 三条门禁全绿：`fmt --check` 无差异、`clippy --all-targets -D warnings` 无告警、`cargo test --bin keyide` 96 项 0 失败（87 基线 + Task 1 的 6 + Task 2 的 3 − Task 3 删掉的 3 + Task 4 的 3）。
- 运行时无损对拍：`keyide-slice10-base.png`（改动前）与切片 10 落地后的抓图差异像素 0。
- 十个 `panel_name` 与改动前逐字相同；`git diff 776c265..HEAD -- keyide/src` 里没有任何一处动到图标字节。
- 五个提交，每个只做一件事；没有推送远端。
- `programs` 下 `kitchen/`、`tietie-court/`、`wheellegged-lqi/` 仍是未跟踪状态，未被提交。
