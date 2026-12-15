# 切片 8c 编辑区表面实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 把中心编辑区从占位面板换成与无损参考图逐区域对得上的表面：编辑区标签条 chip、行号 gutter、代码文本、光标行高亮四块。

**Architecture:** 令牌全部落主题层（`Editor` 令牌组 + 内置 JSON 新键，L0→L1→L2 分层不变）；内容区用 gpui-kit 的 `Editor` + `EditorState`（选型 1 路线 B），标签条按实测自绘圆角 chip；新面板自包含在 `src/dock/editor.rs`，`panels.rs` 只换工厂。光标行/编辑区底色通过给 gpui-kit `Theme.highlight_theme` 注入测量色实现。

**Tech Stack:** Rust（rustup 工具链 1.100.0）、gpui-kit（本地 clone `D:/Users/ASUS/ZCodeProject/gpui-kit`，只读不改）、`cargo test` + `#[gpui_kit::test]`/`TestAppContext` 无头窗口、Python + Pillow 取证脚本。

**Spec:** `docs/2026-12-15-editor-surface-design.md`（用户已批）。**先读 spec 再读本计划**：spec 是约束的出处，本计划是它的展开；两者冲突时以 spec 为准并停下来报告。

## Global Constraints（每个任务都隐含适用）

- 工作目录：`D:/Users/ASUS/ZCodeProject/programs/keyide`（嵌套独立 git 仓库，分支 `main`，**不推送**）。
- 三门槛命令一律带工具链钉扎，每个任务收尾全跑：
  - `rustup run 1.100.0 cargo fmt --all -- --check`
  - `rustup run 1.100.0 cargo clippy --all-targets -- -D warnings`
  - `rustup run 1.100.0 cargo test`（基线 77 项，只增不减）
- CONVENTIONS §11/§12：控件里不写字面量，尺寸与颜色只从令牌读（1px hairline/border 沿用 `skin.rs:385 HAIRLINE` 档的模块常量）；主题 JSON 每条新键配 `_note.` 出处；没有消费者的键不进表——`unread_keys` 守卫测试自动把关（`Editor::KEYS` 必须与实际读取的键一一对应）。
- 提交格式 `<type>(keyide): <中文摘要>（切片 8c·N）`；只 `git add` 本任务触碰的文件，禁止 `git add -A`；`keyide/.scratch/`、`local-data/`、任何凭据文件永不入库。
- **不改 gpui-kit 库代码**；所有改动只落 keyide 侧。
- 路径升级规则（spec §9）：若"行距 22"与"gutter 几何"两条在 Task 3 标定后仍对不齐，**停下来向用户报告**，不在切片内静默换成自绘代码区（那会推翻选型 B）。
- gpui-kit 事实速查（本计划已逐条对着源码核过，行号截至 HEAD）：
  - `gpui_kit::component::input::{Editor, EditorState, GutterStyle, Position}`——`Editor::new(&Entity<EditorState>)`(editor.rs:41)、`.gutter_style(GutterStyle)`(:63)、`.appearance(bool)`(:73)、`.bordered(bool)`(:78)、`.readonly(bool)`(:93)。
  - `EditorState`（gpui_base re-export）：`new(&mut Window, &mut Context<Self>)`(state.rs:15824)、builder `.default_value(impl Into<SharedString>)`(:1780)、`.folding(bool)`(:16241)、`.line_number(bool)`(:16401)、`set_cursor_position(impl Into<Position>, &mut Window, &mut Context<Self>)`（:1864，返回 `()`，内部会 `focus`）、布局后 `line_height() -> Option<Pixels>`(:4318)。`Position` 是 `lsp_types::Position` 的 re-export（input/mod.rs:64），`Position::new(line, character)` 为 0-based。
  - `GutterStyle`：`Default` 可派生（gutter_style.rs:14 `#[derive(Clone, Debug, Default, PartialEq)]`），builder `with_gap(impl Into<AbsoluteLength>)`、`with_line_number_color(Hsla)`、`with_active_line_number_color(Hsla)`、`with_line_number_font_family(impl Into<SharedString>)`、`with_line_number_font_size(impl Into<AbsoluteLength>)`(:121-147)。
  - 主题注入点：`Theme::update(cx, |theme| …)`（component/theme/mod.rs:308，**单参闭包**，会同步 base 层并刷新窗口——不许用 `global_mut`，那条不同步）；`Theme.highlight_theme: Arc<HighlightTheme>`(:170)；`HighlightThemeStyle` 的 `editor_background / editor_foreground / editor_active_line / editor_gutter_background` 都是 `Option<Hsla>` 公开字段（highlighter/registry.rs:468-484）。`HighlightTheme` 是 `#[non_exhaustive]`，**不能跨 crate 构造**，只能用 `Arc::make_mut` 就地改字段。
  - 光标行底色在 gpui_base 元素里不按窗口焦点门控（base/input/base/element.rs:4953-4961 只按 `disabled` 降透明度），失焦抓图能命中基线。
  - `cx.theme().mono_font_family: SharedString` / `mono_font_size: Pixels`（默认 13）在 `gpui_kit::component::Theme` 上公开。
- 与用户交互全程中文；代码、路径、标识符原样。

---

## 文件结构

| 文件 | 动作 | 职责 | 任务 |
|---|---|---|---|
| `src/theme/clion-islands-dark.json` | 改 | 新增 3 条 palette、5 条 alias、24 条 EditorTabs.*/keyide.editor.* 部件键（带 `_note.`） | T1 |
| `src/theme/resolve.rs` | 改 | 新增 `Editor` 结构 + `KEYS` + `Parts.editor` + `parts()` 读键 + `unread_keys` 放行 + 两份夹具同步 | T1 |
| `src/theme/mod.rs` | 改 | 再导出 `Editor`、`editor(cx)` 访问器、`RenderTokens.editor()`、两条 shipped/alt 对拍测试、`apply_editor_surface` | T1/T2 |
| `src/dock/editor.rs` | **建** | `EditorPanel`：41 高标签条（自绘 chip + 下沿线）、gutter 分隔竖线、gpui-kit `Editor` 内容、样例源常量、几何与注入测试 | T2/T3 |
| `src/dock/tree.rs` | 改 | `RUST_FILE`、`RUST_FILE_COLOR`、`art()` 提到 `pub(crate)` 供 chip 复用 | T2 |
| `src/dock/panels.rs` | 改 | `editor_contribution` 的 factory 换成 `editor_factory`；新增 `editor_factory` | T2 |
| `src/dock/mod.rs` | 改 | `pub mod editor;` + `#[cfg(test)] mod test_harness;` | T2/T3 |
| `src/dock/test_harness.rs` | **建** | 从 `skin.rs` 测试模块原样迁出的 `Harness`/`open_in`/`open`（仅测试用） | T2 |
| `src/dock/skin.rs` | 改 | 删本地 Harness/open_in/open，改从 `test_harness` 导入 | T2 |
| `src/app.rs` | 改 | `init` 里 `sync_overlay_offsets` 之后调 `theme::apply_editor_surface(cx)` | T2 |
| `D:/Users/ASUS/ZCodeProject/_scratch/compare-8c.py` | 建（不入库） | 运行时无损分区对拍脚本 | T4 |
| `PLAN.md` | 改 | §5 追加切片 8c 进度段 + 偏差 D1–D8 登记 + 欠债登记 | T4 |

---

## Task 1: 主题层 Editor 令牌组

**Files:**
- Modify: `src/theme/mod.rs`（测试先行）、`src/theme/resolve.rs`、`src/theme/clion-islands-dark.json`

**Interfaces:**
- Consumes: 既有 `Env::size/number/color_of`、`close_to`、`RenderTokens`、`loader::builtin_default()`。
- Produces: `resolve::Editor`（字段见下，Task 2/3/4 全按这些名字消费）、`theme::editor(cx) -> &Editor`、JSON 键 24 条。

- [ ] **Step 1: 写失败测试（编译不过即红）**

在 `src/theme/mod.rs` 的 `mod tests` 内、`the_shipped_theme_keeps_the_tab_hover_translucent` 之前追加：

```rust
    #[test]
    fn the_shipped_theme_lands_on_the_measured_editor_tokens() {
        // 对拍 spec §2.1/§4 两张表（无损图 `clion-lossless-2026-12-15.png` 实测 +
        // `.scratch/theme-table/islands-dark-ui.csv` 的 EditorTabs 行）。动数值必须同时动取证记录。
        let theme = RenderTokens(&loader::builtin_default());
        let editor = theme.editor();
        assert_eq!(f32::from(editor.tab_strip_height), 41.);
        assert_eq!(f32::from(editor.chip_height), 28.);
        assert_eq!(f32::from(editor.chip_margin), 6.);
        assert_eq!(f32::from(editor.chip_left), 5.);
        assert_eq!(f32::from(editor.chip_width), 94.);
        assert_eq!(f32::from(editor.chip_radius), 3.);
        assert_eq!(f32::from(editor.chip_icon_offset), 9.);
        assert_eq!(f32::from(editor.chip_text_offset), 29.);
        assert_eq!(f32::from(editor.chip_icon_size), 16.);
        assert_eq!(f32::from(editor.line_pitch), 22.);
        assert_eq!(f32::from(editor.gutter_width), 63.);
        assert_eq!(f32::from(editor.gutter_gap), 34.);
        assert!(close_to(editor.chip_bg_inactive, 0x26_28_2c_ff));
        assert!(close_to(editor.chip_border_inactive, 0x40_43_4a_ff));
        assert!(close_to(editor.chip_bg_active, 0x23_35_58_ff));
        assert!(close_to(editor.chip_border_active, 0x2e_4d_89_ff));
        assert!(close_to(editor.under_tabs_border, 0x26_28_2c_ff));
        assert!(close_to(editor.chip_hover, 0xff_ff_ff_17));
        assert!(close_to(editor.chip_foreground, 0xd1_d3_d9_ff));
        assert!(close_to(editor.caret_row_bg, 0x1f_20_24_ff));
        assert!(close_to(editor.gutter_separator, 0x32_34_38_ff));
        assert!(close_to(editor.line_number_fg, 0x4b_50_59_ff));
        assert!(close_to(editor.line_number_fg_current, 0x9a_9f_a7_ff));
        assert!(close_to(editor.code_text, 0xbc_be_c4_ff));
    }

    #[test]
    fn the_setting_alt_section_inherits_the_editor_tokens() {
        // ManyIslandsDark 的 ui.alt 段没有任何 EditorTabs/keyide.editor 键（spec §2.2 负证），
        // alt 档必须逐键继承常态——防止有人无取证地往 alt 里补编辑区值。
        let theme = RenderTokens(&loader::builtin_default());
        let alt = &theme.theme().alt.editor;
        let act = theme.editor();
        assert_eq!(Rgba::from(alt.chip_bg_inactive), Rgba::from(act.chip_bg_inactive));
        assert_eq!(Rgba::from(alt.under_tabs_border), Rgba::from(act.under_tabs_border));
        assert_eq!(Rgba::from(alt.caret_row_bg), Rgba::from(act.caret_row_bg));
        assert_eq!(f32::from(alt.line_pitch), f32::from(act.line_pitch));
    }
```

在 `src/theme/resolve.rs` 的 `mod tests` 末尾追加逐键回退样本（同 stripe/tree 的先例格式）：

```rust
    #[test]
    fn an_editor_key_omitted_by_the_theme_falls_back_to_the_default_theme() {
        let json = FULL.replace(r#""keyide.editor.line-pitch": "22","#, "");
        assert_ne!(json, FULL, "夹具里必须带这条键，否则替换是空操作");
        let editor = &resolve(&theme(&json), &defaults()).unwrap().active.editor;
        assert_eq!(f32::from(editor.line_pitch), 22.);
    }
```

- [ ] **Step 2: 跑测试确认红**

Run: `rustup run 1.100.0 cargo test`
Expected: 编译失败（`no editor in RenderTokens` / `no field editor on Parts` 一类 E0599/E0609）。这就是红灯，不许跳过。

- [ ] **Step 3: `resolve.rs` 新增 `Editor` 令牌组**

3a. 在 `Tree` 的 `impl` 块之后、`Parts` 之前加结构与 KEYS：

```rust
/// 编辑区表面：标签条 chip、行号 gutter、光标行与代码色的几何令牌（切片 8c）。
///
/// `EditorTabs.*` 五条键照抄真值表（`.scratch/theme-table/islands-dark-ui.csv`），
/// `keyide.editor.*` 是无损图实测（spec §2.1/§4 两张表逐键对应）。`chip_bg_active` /
/// `chip_border_active` / `chip_hover` 三条**已进表未接线**：参考图是失焦抓图，
/// 焦点两态留给后续切片（spec §2.3 / §5 D4），欠债登记在 PLAN §5。
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    /// 标签条整带高：底色 40 行 + 下沿 hairline 1 行（实测 y43..83）。
    pub tab_strip_height: Pixels,
    /// 选中 chip 的描边外框尺寸与落点：28 高、94 宽、距区左 5、上下留白 6。
    pub chip_height: Pixels,
    pub chip_margin: Pixels,
    pub chip_left: Pixels,
    pub chip_width: Pixels,
    /// chip 圆角半径（实测角部缺行 2,1 ⇒ 半径 2–3 取 3）。
    pub chip_radius: Pixels,
    /// chip 内两枚内容落点：rust 图标左缘与文件名墨迹左缘，都相对 chip 元素左缘。
    pub chip_icon_offset: Pixels,
    pub chip_text_offset: Pixels,
    pub chip_icon_size: Pixels,
    /// 代码行距：光标行带高与行号墨迹起点间距两个独立证据同值（实测 22）。
    pub line_pitch: Pixels,
    /// 行号区宽度；分隔竖线画在 x = gutter_width 列。
    pub gutter_width: Pixels,
    /// 行号墨迹右缘到代码左缘的间隙。库 gutter 实宽 = 左内缩 + 三位数字 + 这道 gap，
    /// 34 是按 63 反推的标定值（Task 3 运行时复核），不是直接量到的像素。
    pub gutter_gap: Pixels,
    /// 标签条下沿整宽线，`EditorTabs.underTabsBorderColor` → editor-border → gray-30。
    pub under_tabs_border: Hsla,
    pub chip_bg_active: Hsla,
    pub chip_border_active: Hsla,
    pub chip_bg_inactive: Hsla,
    pub chip_border_inactive: Hsla,
    pub chip_hover: Hsla,
    /// chip 文件名文字色：与面板头标题同源 text-default（alt 语义下标签文字的主题查询点未证，
    /// 取实测墨迹一致的档）。
    pub chip_foreground: Hsla,
    /// 光标行整行底色（palette / ui / 成品主题三处零命中，测量-only）。
    pub caret_row_bg: Hsla,
    pub gutter_separator: Hsla,
    pub line_number_fg: Hsla,
    /// 光标行行号色：整 bbox 计数下最亮像素，样本极少（spec §6 D8 低置信）。
    pub line_number_fg_current: Hsla,
    /// 代码主文本单色基线（真值表 palette 叶 `editor-text`）；参考图的语法多色是偏差 D1。
    pub code_text: Hsla,
}

impl Editor {
    /// 见 [`Stripe::KEYS`]：只给守卫测试反查用，别当配置清单改。
    #[cfg(test)]
    pub const KEYS: &'static [&'static str] = &[
        "keyide.editor.tab-strip-height",
        "keyide.editor.chip-height",
        "keyide.editor.chip-margin",
        "keyide.editor.chip-left",
        "keyide.editor.chip-width",
        "keyide.editor.chip-radius",
        "keyide.editor.chip-icon-offset",
        "keyide.editor.chip-text-offset",
        "keyide.editor.chip-icon-size",
        "keyide.editor.line-pitch",
        "keyide.editor.gutter-width",
        "keyide.editor.gutter-gap",
        "keyide.editor.chip-foreground",
        "keyide.editor.caret-row-bg",
        "keyide.editor.gutter-separator",
        "keyide.editor.line-number-fg",
        "keyide.editor.line-number-fg-current",
        "keyide.editor.code-foreground",
        "EditorTabs.underTabsBorderColor",
        "EditorTabs.underlinedTabBackground",
        "EditorTabs.underlinedBorderColor",
        "EditorTabs.inactiveUnderlinedTabBackground",
        "EditorTabs.inactiveUnderlinedTabBorderColor",
        "EditorTabs.hoverBackground",
    ];
}
```

3b. `Parts` 加字段：`pub tree: Tree,` 之后加 `pub editor: Editor,`。

3c. `parts()` 的 `Ok(Parts { … })` 里 `tree: Tree { … }` 之后加：

```rust
        editor: Editor {
            tab_strip_height: env.size(&maps, "keyide.editor.tab-strip-height")?,
            chip_height: env.size(&maps, "keyide.editor.chip-height")?,
            chip_margin: env.size(&maps, "keyide.editor.chip-margin")?,
            chip_left: env.size(&maps, "keyide.editor.chip-left")?,
            chip_width: env.size(&maps, "keyide.editor.chip-width")?,
            chip_radius: env.size(&maps, "keyide.editor.chip-radius")?,
            chip_icon_offset: env.size(&maps, "keyide.editor.chip-icon-offset")?,
            chip_text_offset: env.size(&maps, "keyide.editor.chip-text-offset")?,
            chip_icon_size: env.size(&maps, "keyide.editor.chip-icon-size")?,
            line_pitch: env.size(&maps, "keyide.editor.line-pitch")?,
            gutter_width: env.size(&maps, "keyide.editor.gutter-width")?,
            gutter_gap: env.size(&maps, "keyide.editor.gutter-gap")?,
            chip_foreground: color_of(&env, &maps, "keyide.editor.chip-foreground")?,
            caret_row_bg: color_of(&env, &maps, "keyide.editor.caret-row-bg")?,
            gutter_separator: color_of(&env, &maps, "keyide.editor.gutter-separator")?,
            line_number_fg: color_of(&env, &maps, "keyide.editor.line-number-fg")?,
            line_number_fg_current: color_of(&env, &maps, "keyide.editor.line-number-fg-current")?,
            code_text: color_of(&env, &maps, "keyide.editor.code-foreground")?,
            under_tabs_border: color_of(&env, &maps, "EditorTabs.underTabsBorderColor")?,
            chip_bg_active: color_of(&env, &maps, "EditorTabs.underlinedTabBackground")?,
            chip_border_active: color_of(&env, &maps, "EditorTabs.underlinedBorderColor")?,
            chip_bg_inactive: color_of(&env, &maps, "EditorTabs.inactiveUnderlinedTabBackground")?,
            chip_border_inactive: color_of(&env, &maps, "EditorTabs.inactiveUnderlinedTabBorderColor")?,
            chip_hover: color_of(&env, &maps, "EditorTabs.hoverBackground")?,
        },
```

3d. `unread_keys` 的过滤链在 `!Tree::KEYS.contains(&k.as_str())` 后加 `&& !Editor::KEYS.contains(&k.as_str())`。

3e. 夹具 `defaults()` 的 `components` 在 `"keyide.tree.chevron-selected": "white"` 之后补 24 键（默认档用原值字面量，不走别名，避免把 FULL 的链抄进兜底档）：

```
"keyide.editor.tab-strip-height": "41",
"keyide.editor.chip-height": "28",
"keyide.editor.chip-margin": "6",
"keyide.editor.chip-left": "5",
"keyide.editor.chip-width": "94",
"keyide.editor.chip-radius": "3",
"keyide.editor.chip-icon-offset": "9",
"keyide.editor.chip-text-offset": "29",
"keyide.editor.chip-icon-size": "16",
"keyide.editor.line-pitch": "22",
"keyide.editor.gutter-width": "63",
"keyide.editor.gutter-gap": "34",
"keyide.editor.chip-foreground": "white",
"keyide.editor.caret-row-bg": "#1F2024",
"keyide.editor.gutter-separator": "#323438",
"keyide.editor.line-number-fg": "#4B5059",
"keyide.editor.line-number-fg-current": "#9A9FA7",
"keyide.editor.code-foreground": "#BCBEC4",
"EditorTabs.underTabsBorderColor": "gray-30",
"EditorTabs.underlinedTabBackground": "#233558",
"EditorTabs.underlinedBorderColor": "#2E4D89",
"EditorTabs.inactiveUnderlinedTabBackground": "gray-30",
"EditorTabs.inactiveUnderlinedTabBorderColor": "#40434A",
"EditorTabs.hoverBackground": "white/9",
```

3f. 夹具 `FULL` 同步：`palette` 补 `"blue-40": "#233558", "blue-60": "#2E4D89", "gray-50": "#40434A", "editor-text": "#BCBEC4"`；`alias` 补 `"tab-selected-bg-active": "blue-40", "tab-selected-border-active": "blue-60", "tab-selected-bg-inactive": "gray-30", "tab-selected-border-inactive": "gray-50", "editor-border": "layer-0-border"`；`components` 补与内置 JSON 逐字相同的 24 键（值走别名链，见 Step 4 的块）。

- [ ] **Step 4: 内置主题 JSON 加键**

`src/theme/clion-islands-dark.json`：

4a. `palette` 末尾（`"transparent-white-40": "#FFFFFF29"` 之后）加：

```json
          ,
          "_note.editor-palette": "切片 8c 三枚新叶：blue-60 与 gray-50 是 EditorTabs 真值表里选中 chip 的两枚描边色（underlinedBorderColor / inactiveUnderlinedTabBorderColor 的落点），editor-text 是代码主文本的 palette 叶——islands 与 Darcula 同源 #BCBEC4。",
          "blue-60": "#2E4D89",
          "gray-50": "#40434A",
          "editor-text": "#BCBEC4"
```

（即把原最后一项补逗号后接这三行；`_note.` 键放最前保持成组。）

4b. `alias` 末尾（`"toolbar-border": "transparent-white-30"` 之后）加：

```json
          ,
          "_note.tab-selected": "四条选中态链与一条 editor-border 链照抄真值表（.scratch/theme-table/islands-dark-ui.csv 的 EditorTabs 行）：blue-40 = underlinedTabBackground，blue-60 = underlinedBorderColor，gray-30 = inactiveUnderlinedTabBackground，gray-50 = inactiveUnderlinedTabBorderColor，layer-0-border 复用竖条那条。",
          "tab-selected-bg-active": "blue-40",
          "tab-selected-border-active": "blue-60",
          "tab-selected-bg-inactive": "gray-30",
          "tab-selected-border-inactive": "gray-50",
          "editor-border": "layer-0-border"
```

4c. `components` 末尾（`"keyide.tree.chevron-selected": "#A1A5AC"` 之后）加：

```json
          ,
          "_note.EditorTabs.group": "六条键全部来自真值表 islands-dark-ui.csv 的 EditorTabs 行。underlined*/inactiveUnderlined* 是焦点两态的选中 chip 底与描边：无损图是失焦抓图，像素只证实 inactive 两条；active 两条与 hoverBackground 进表但暂无消费者（spec §2.3——给没量过的状态接线就是循环论证），接线随焦点两态切片，欠债登记 PLAN §5。underTabsBorderColor 实测命中 y83 整宽 #26282C。",
          "EditorTabs.underTabsBorderColor": "editor-border",
          "EditorTabs.underlinedTabBackground": "tab-selected-bg-active",
          "EditorTabs.underlinedBorderColor": "tab-selected-border-active",
          "EditorTabs.inactiveUnderlinedTabBackground": "tab-selected-bg-inactive",
          "EditorTabs.inactiveUnderlinedTabBorderColor": "tab-selected-border-inactive",
          "EditorTabs.hoverBackground": "tab-bg-hovered",

          "_note.editor.strip": "tab-strip-height 41：带底 y43..82 共 40 行 + 下沿 y83 一条 hairline，与 `ToolWindow.Header.height` 同值但属独立实测区。chip 几何逐边实测：描边环 x503..596 × y49..76（94×28），上下各留 6 行底色（y43..48/y77..82），左缘距编辑区左缘 x498 为 5。chip-width 定宽 94 是工程选择：§7 的 bbox 对拍不能依赖文字宽度；close ✕（墨迹 x581..588）本切片不画（spec §5），宽度已含其位。圆角半径 3 = 实测角部缺行 2,1 取档。图标/文字偏移相对 chip 元素左缘：rust logo 墨迹 x512 起（9），文件名墨迹 x532 起（29）。图标取资产边长 16（viewBox 16，同第 15 档判据）。",
          "keyide.editor.tab-strip-height": "41",
          "keyide.editor.chip-height": "28",
          "keyide.editor.chip-margin": "6",
          "keyide.editor.chip-left": "5",
          "keyide.editor.chip-width": "94",
          "keyide.editor.chip-radius": "3",
          "keyide.editor.chip-icon-offset": "9",
          "keyide.editor.chip-text-offset": "29",
          "keyide.editor.chip-icon-size": "16",
          "_note.editor.gutter": "line-pitch 22 有两个独立证据互证：光标行带高 22、行号墨迹行起点间距恒 22。gutter-width 63 = 行号区 x497..559，右缘分隔线实测在 x560（#323438 竖线，主题三处零命中，测量-only）。gutter-gap 34 是反推标定：63 ≈ 库默认左内缩 6 + 三位数字宽 ~23 + gap，Task 3 运行时对拍后再定稿；行号墨迹高 9 对上 mono@13。普通行号主色 #4B5059 取整 bbox 像素计数的核心值；光标行行号 #9A9FA7 只有个位数像素，低置信（PLAN §6 D8），下次抓图复核。",
          "keyide.editor.line-pitch": "22",
          "keyide.editor.gutter-width": "63",
          "keyide.editor.gutter-gap": "34",
          "keyide.editor.gutter-separator": "#323438",
          "keyide.editor.line-number-fg": "#4B5059",
          "keyide.editor.line-number-fg-current": "#9A9FA7",
          "_note.editor.colors": "caret-row-bg #1F2024：光标行整行底色，palette / ui / ManyIslandsDark 三处零命中（spec §2.2），纯实测令牌。code-foreground 走真值表 palette 叶 editor-text = #BCBEC4；参考图代码是语法多色，本切片单色基线取它（偏差 D1）。chip-foreground 没有独立平台查询点，取标签同源的 text-default = gray-130。",
          "keyide.editor.caret-row-bg": "#1F2024",
          "keyide.editor.code-foreground": "editor-text",
          "keyide.editor.chip-foreground": "text-default"
```

别名链收尾核对（照抄前逐条对）：`EditorTabs.inactiveUnderlinedTabBorderColor` 走 **`tab-selected-border-inactive`** → gray-50；`underlinedBorderColor` 走 `tab-selected-border-active` → blue-60；不许发明新别名。内置 JSON 的 palette 已有 `blue-40`，本次只补 `blue-60`/`gray-50`/`editor-text` 三叶（Task 1 Step 1 的 shipped 测试值以此为准）。

`alt` 段**不动**（无 EditorTabs alt 键，继承由 Task 1 Step 1 第二条测试锁住）。

- [ ] **Step 5: `mod.rs` 接线**

5a. 第 17 行改为：`pub use resolve::{Chrome, Editor, Header, IdeTheme, Insets, Stripe, Tree};`

5b. `pub fn tree(cx: &App)`（:102-105）之后加访问器：

```rust
/// 编辑区表面令牌：chip 几何、行号与光标行颜色。选择规则同 [`stripe`]。
pub fn editor(cx: &App) -> &Editor {
    &theme(cx).active.editor
}
```

5c. `RenderTokens` 的 `fn tree()` 之后加：

```rust
    fn editor(&self) -> &Editor {
        &self.0.active.editor
    }
```

- [ ] **Step 6: 跑三门槛确认绿**

Run: `rustup run 1.100.0 cargo test` → 期望 80 项全绿（77 基线 + 本任务 3 项；`every_component_key_in_the_builtin_theme_is_actually_read` 与 `unread_keys` 守卫必须同时绿——红了就说明 JSON 键与 `Editor::KEYS` 没对上）。
Run: `rustup run 1.100.0 cargo fmt --all -- --check`、`rustup run 1.100.0 cargo clippy --all-targets -- -D warnings` → 期望零输出。

- [ ] **Step 7: 提交**

```bash
git add src/theme/clion-islands-dark.json src/theme/resolve.rs src/theme/mod.rs
git commit -m "feat(keyide): 主题层新增编辑区 Editor 令牌组（切片 8c·1）"
```

---

## Task 2: EditorPanel 骨架、测试夹具抽取与接线

**Files:**
- Create: `src/dock/editor.rs`、`src/dock/test_harness.rs`
- Modify: `src/dock/skin.rs`（删迁出的夹具）、`src/dock/mod.rs`、`src/dock/panels.rs`、`src/dock/tree.rs`、`src/theme/mod.rs`（`apply_editor_surface`）、`src/app.rs`

**Interfaces:**
- Consumes: Task 1 的 `theme::editor(cx) -> &Editor` 全部 24 字段；`tree::RUST_FILE` / `tree::RUST_FILE_COLOR` / `tree::art`。
- Produces: `dock::editor::EditorPanel`、元素 id 常量 `STRIP_ID/STRIP_LINE_ID/CHIP_ID/SEPARATOR_ID/CONTENT_ID`、`theme::apply_editor_surface(&mut App)`、`dock::test_harness::{open, open_in}`（Task 3/4 按这些名字用）。

- [ ] **Step 1: 抽取测试夹具 `src/dock/test_harness.rs`**

把 `src/dock/skin.rs` 测试模块里 `Harness` 结构、`impl Render for Harness`、`open_in`、`open`（skin.rs:464-511，含各自 doc 注释）**逐字原样**搬到新文件，只加可见性与独立导入——搬移不改逻辑，skin.rs 现有测试的行为必须原封不动：

```rust
//! 无头窗口夹具（自 `skin.rs` 测试模块原样迁出，切片 8c·2）。
//!
//! 编辑区面板的渲染契约和 dock 皮肤共用同一套"开一扇窗、画一帧、按 id 找元素"的机器，
//! 留在 skin 里跨模块用会逼出可见性体操，所以独立成文件。仅测试构建存在。

use std::rc::Rc;

use gpui_kit::component::dock::{DockArea, DockLayout, DockPlacement, DockSkin};
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, Context, Entity, ParentElement, Render, Styled, TestAppContext, Window, div,
    px, size,
};

use crate::dock::panels;
use crate::dock::skin::KeyideDock;
use crate::plugin::PanelName;

// `struct Harness` / `impl Render for Harness` / `fn open_in(..)` / `fn open(..)`
// ——从 skin.rs 原样粘贴至此，`struct` 与两个 `fn` 前加 `pub(crate)`；
// `open_in` 体内的 `Rc::new(KeyideDock::new(skin, weak))` 等表达式一字不动。
// 粘贴后按编译器提示补漏掉的导入（如 SharedString），不顺手重构。
```

- skin.rs 测试模块删去这四个定义，在 `use super::*;` 之后加一行 `use crate::dock::test_harness::{open, open_in};`（`HEADER_ID` 等 id 常量留在 skin.rs 不动）。
- `src/dock/mod.rs` 的模块块（6-11 行）加两行：`pub mod editor;` 与 `#[cfg(test)] mod test_harness;`。
- Run: `rustup run 1.100.0 cargo test` → 期望仍 80 项全绿（纯搬移，红了就是搬漏/导入问题）。此步没有新断言，属夹具搬运，不算跳过红灯。

- [ ] **Step 2: 写失败测试（红灯：符号不存在即编译失败）**

创建 `src/dock/editor.rs`，只写文档注释 + 测试模块（常量与面板还不存在，编译失败即红灯）：

```rust
//! 中心编辑区表面：标签条 chip、行号 gutter、代码文本、光标行高亮（切片 8c）。
//!
//! 内容区走 gpui-kit `Editor`（选型 1 路线 B）；标签条按无损实测自绘圆角 chip，
//! 不用库 `TabBar`——库的标签形态对不上"浮起 chip + 1px 描边 + 上下留白"（spec §3）。
//! 几何与颜色全部来自 [`crate::theme::Editor`] 令牌；样例行是参考图 main.rs 的静态照抄，
//! 光标钉在第 9 行（0-based 第 8 行），焦点两态/编辑/多标签都不在本切片（spec §5）。

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::test_harness::open;
    use crate::plugin::PanelName;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn the_editor_panel_takes_the_token_strip_band(cx: &mut TestAppContext) {
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, _cx| {
            window.render_frame(_cx);
            let want = f32::from(crate::theme::editor(_cx).tab_strip_height);
            let band = f32::from(window.find(STRIP_ID).bounds().size.height);
            assert_eq!(band, want, "标签条带高该读令牌，而不是复用面板头那档");
            // 面板头带被 title_bar=false 摘掉：编辑区顶上不应再有 panel-header。
            assert!(
                window.try_find(crate::dock::skin::HEADER_ID).is_none(),
                "编辑区还挂着皮肤层的面板头带"
            );
        })
        .unwrap();
    }

    #[test]
    fn the_sample_keeps_seventeen_lines_and_a_blank_caret_row() {
        // 参考图可见代码行共 17 行，光标行（第 9 行）是空行——对拍的绝对 y 不比，
        // 但行序必须对得上（spec §5/§7）。
        assert_eq!(SAMPLE_SOURCE.matches('\n').count(), 16);
        let lines: Vec<&str> = SAMPLE_SOURCE.split('\n').collect();
        assert_eq!(lines.len(), 17);
        assert_eq!(lines[CARET_ROW as usize], "");
    }
}
```

Run: `rustup run 1.100.0 cargo test` → 编译失败（`cannot find STRIP_ID/SAMPLE_SOURCE/CARET_ROW in this scope`）。这就是红灯。

- [ ] **Step 3: `tree.rs` 三处提可见**

`:43 const RUST_FILE` → `pub(crate) const RUST_FILE`；`:50 const RUST_FILE_COLOR` → `pub(crate) const RUST_FILE_COLOR`；`:52 fn art` → `pub(crate) fn art`。其余不动（tree.rs 自身的 `art(RUST_FILE_COLOR)` 调用点不受影响）。

- [ ] **Step 4: `editor.rs` 生产实现**

在文档注释之后、`mod tests` 之前填入以下代码（这是最终形态，Task 3 只加测试不改结构）：

```rust
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Editor as KitEditor, EditorState, GutterStyle, Position};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    IntoElement, ParentElement as _, Pixels, Render, SharedString, Styled as _, Window, div, px,
};

use crate::dock::tree;
use crate::plugin::PanelFacts;
use crate::theme::{self, Editor};

/// 标签条整带。id 挂带体，测试据此断带高与 chip 的相对落点（对拍 spec §7 标签条行）。
pub const STRIP_ID: &str = "editor-tab-strip";
/// 标签条下沿 `EditorTabs.underTabsBorderColor` 那条整宽线（实测 y83 #26282C）。
pub const STRIP_LINE_ID: &str = "editor-strip-bottom-line";
/// 选中文件 chip（失焦态，spec §5 偏差 D4）。
pub const CHIP_ID: &str = "editor-tab-chip";
/// 内容包装层：gutter 分隔线横坐标相对它取（编辑区视口左缘）。
pub const CONTENT_ID: &str = "editor-content";
/// gutter 与代码区之间的 1px 竖线（实测 x560 #323438，主题零命中，测量-only）。
pub const SEPARATOR_ID: &str = "editor-gutter-separator";

/// 描边/发丝线宽 1 像素：沿用 `skin.rs:385 HAIRLINE` 的档位——绘制点单像素线，
/// 主题里没有"宽度键"（CONVENTIONS §11 的既有豁免档）。
const HAIRLINE: Pixels = px(1.);
const CHIP_BORDER: Pixels = px(1.);

/// 光标钉在样例第 9 行（0-based 行 8，空行）——参考图实测 y392..413 的带落点。
pub const CARET_ROW: u32 = 8;

/// 静态样例：无损参考图里编辑区的 main.rs（17 行、两处空行；code-vision 提示行不在内，
/// spec §6 D5）。与当前 `src/main.rs` 有意不同——那是工作树，这是参照照片。
pub const SAMPLE_SOURCE: &str = r#"mod app;
mod assets;
mod chrome;
mod dock;
mod theme;
mod workspace;

use gpui_kit::{AppContext as _, TaskExt as _, application, open_window};

fn main() {
    application().with_assets(assets::AppAssets).run(|cx: &mut App| {
        app::init(cx);
        open_window(app::window_options(), cx, |window, cx| {
            (&mut *cx).new(|cx: &mut Context<Workspace>| workspace::Workspace::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}
"#;

pub struct EditorPanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    /// `PanelFactory` 闭包只有 `&mut App`，而 `EditorState::new` 要 `&mut Window`，
    /// 所以状态推迟到首次 render 建（这是与无状态的占位面板唯一的构造差异）。
    state: Option<Entity<EditorState>>,
}

impl EditorPanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            state: None,
        }
    }
}

impl EventEmitter<PanelEvent> for EditorPanel {}

impl Focusable for EditorPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for EditorPanel {
    fn panel_name(&self) -> &'static str {
        self.facts.name.0
    }

    fn closable(&self, _: &App) -> bool {
        self.facts.closable
    }
}

impl Panel for EditorPanel {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        SharedString::from(self.facts.title)
    }

    fn title_bar(&self, _: &App) -> bool {
        // 编辑区顶掉皮肤层的 41 高面板头带：CLion 的编辑区第一带就是标签条本身
        // （实测 y43..82 底色 #191A1C ≠ 面板头 #26282C）。skin.rs:194 据此跳过标题带。
        false
    }

    fn inner_padding(&self, _: &App) -> bool {
        false // 带与行距都由本面板自己摆，不吃皮肤层 .pt_2()（同 tree.rs:210 的理由）。
    }
}

impl Render for EditorPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = theme::editor(cx);
        let header = theme::header(cx);
        let kit = cx.theme().clone();
        let editor = editor.clone(); // 后面两处闭包要按值拿令牌，先克隆脱开 `cx` 借用。
        let state = self.state.get_or_insert_with(|| {
            let value = SharedString::from(SAMPLE_SOURCE);
            let entity = cx.new(|cx| {
                EditorState::new(window, cx)
                    .default_value(value)
                    .line_number(true)
                    // 默认开折叠：折叠 hitbox 会把 gutter 撑宽，实测行号区里没有折叠控件。
                    .folding(false)
            });
            // 光标钉到样例第 9 行；`set_cursor_position` 内部会 focus 编辑器，本切片
            // 不做焦点两态（D4），失焦抓图对拍不受影响。
            entity.update(cx, |state, cx| {
                state.set_cursor_position(Position::new(CARET_ROW, 0), window, cx)
            });
            entity
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(header.panel_background)
            .child(strip(&editor, header.panel_background, header.font_size))
            .child(
                div()
                    .id(CONTENT_ID)
                    .relative()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .test_support()
                    .child(
                        KitEditor::new(state)
                            .readonly(true)
                            .bordered(false)
                            .appearance(false)
                            // 库内置 relative(1.5)×mono 字号先落，调用方样式精修覆盖它
                            // （editor.rs:164-170 的注释承诺）；22 由 Task 3 探针验证。
                            .line_height(editor.line_pitch)
                            .gutter_style(
                                GutterStyle::default()
                                    .with_gap(editor.gutter_gap)
                                    .with_line_number_color(editor.line_number_fg)
                                    .with_active_line_number_color(editor.line_number_fg_current)
                                    .with_line_number_font_family(kit.mono_font_family.clone())
                                    .with_line_number_font_size(kit.mono_font_size),
                            )
                            .size_full(),
                    )
                    .child(separator(&editor)),
            )
    }
}

/// 标签条：41 高（40 行带底 + 1 行下沿线），内含失焦态 chip。
fn strip(editor: &Editor, panel_bg: Hsla, font_size: Pixels) -> impl IntoElement {
    div()
        .id(STRIP_ID)
        .relative()
        .w_full()
        .h(editor.tab_strip_height)
        .pb(HAIRLINE)
        .bg(panel_bg)
        .test_support()
        .child(
            div()
                .id(STRIP_LINE_ID)
                .absolute()
                .left_0()
                .bottom_0()
                .w_full()
                .h(HAIRLINE)
                .bg(editor.under_tabs_border)
                .test_support(),
        )
        .child(chip(editor, font_size))
}

/// 选中文件 chip：94×28 圆角描边，固定失焦态配色（close ✕ 与焦点两态不做，spec §5）。
fn chip(editor: &Editor, font_size: Pixels) -> impl IntoElement {
    div()
        .id(CHIP_ID)
        .absolute()
        .left(editor.chip_left)
        .top(editor.chip_margin)
        .w(editor.chip_width)
        .h(editor.chip_height)
        .rounded(editor.chip_radius)
        .border_px(CHIP_BORDER)
        .border_color(editor.chip_border_inactive)
        .bg(editor.chip_bg_inactive)
        .test_support()
        .child(
            Icon::default()
                .data(tree::RUST_FILE)
                .with_size(editor.chip_icon_size)
                .text_color(tree::art(tree::RUST_FILE_COLOR))
                .absolute()
                .left(editor.chip_icon_offset)
                .top((editor.chip_height - editor.chip_icon_size) / 2.0),
        )
        .child(
            div()
                .absolute()
                .left(editor.chip_text_offset)
                .top_0()
                .bottom_0()
                .flex()
                .items_center()
                .text_size(font_size)
                .text_color(editor.chip_foreground)
                .child("main.rs"),
        )
}

/// gutter 右缘分隔竖线：画在内容区 x = gutter_width 列，顶到底。参考图实测线只在代码行
/// 区存在（y84 起），spec §2.1 的"全高"按可视代码视口口径对拍（Task 4 容差 ±2）。
fn separator(editor: &Editor) -> impl IntoElement {
    div()
        .id(SEPARATOR_ID)
        .absolute()
        .left(editor.gutter_width)
        .top_0()
        .bottom_0()
        .w(HAIRLINE)
        .bg(editor.gutter_separator)
        .test_support()
}
```

写码注意（都已对着源码核过）：
- `theme::editor(cx)` 返回 `&Editor`，`get_or_insert_with` 闭包会二次借 `cx`，所以先把令牌 `clone()` 成局部值再用（`Editor` 已 `#[derive(Clone)]`；若 Task 1 落的是 `#[derive(Debug, Clone, PartialEq)]` 就没这问题——照抄的结构已含 Clone）。
- gpui 0.3 的 `Styled::line_height(impl Into<DefiniteLength>)` 直接收 `Pixels`（styled.rs:740）；`border_px` 若在当前版本叫别的名字（如 `border`），按编译报错换成等价的"每边 1px"写法，值仍是 `CHIP_BORDER`。
- `Icon::default().data(...)` 的用法照抄 tree.rs:305-311（`Sizable::with_size` + `text_color`）。
- `EditorPanel` 未消费的 `facts.hint` 沿用既有 `#[allow(dead_code)]` 欠债口径（spec §10），不加新 allow 除非 clippy 真报。

- [ ] **Step 5: 主题注入 `apply_editor_surface`**

`src/theme/mod.rs`（`editor()` 访问器之后）加：

```rust
/// 把编辑区实测色注入 gpui-kit 的高亮主题：编辑区底、行号区底、光标行带、代码前景。
///
/// `HighlightTheme` 是 `#[non_exhaustive]`（registry.rs:498），跨 crate 不能构造，
/// 只能 `Arc::make_mut` 就地改字段。必须在 `Theme::change` 与 [`install`] 之后调用
/// （app::init 里 `sync_overlay_offsets` 旁边）——换主题会重写 `highlight_theme`，
/// 早改等于白改。走 `Theme::update` 而不是 `global_mut`：前者同步 base 层并刷新
/// 已开窗口的主题快照（component/theme/mod.rs:308）。
pub fn apply_editor_surface(cx: &mut App) {
    let caret_row_bg = editor(cx).caret_row_bg;
    let code_text = editor(cx).code_text;
    let panel_bg = header(cx).panel_background;
    gpui_kit::component::Theme::update(cx, |theme| {
        let style = &mut std::sync::Arc::make_mut(&mut theme.highlight_theme).style;
        style.editor_background = Some(panel_bg);
        style.editor_gutter_background = Some(panel_bg);
        style.editor_active_line = Some(caret_row_bg);
        style.editor_foreground = Some(code_text);
    });
}
```

`src/app.rs`：`init` 里 `sync_overlay_offsets(cx);` 之后加：

```rust
    // 编辑区实测色注入高亮主题：同样要在 Theme::change 之后（切片 8c）。
    crate::theme::apply_editor_surface(cx);
```

- [ ] **Step 6: `panels.rs` 工厂换线**

- 导入处 `use crate::dock::tree;` 旁加 `use crate::dock::editor;`。
- `editor_contribution`：`factory: placeholder_factory(facts)` → `factory: editor_factory(facts)`；`hint` 文案**不动**（注册表事实与磁盘名字是契约，spec §3）。
- `project_tree_factory` 之后加：

```rust
/// 编辑区面板工厂（切片 8c 的真实内容）。
pub fn editor_factory(facts: PanelFacts) -> PanelFactory {
    Arc::new(move |cx| panel_handle(cx.new(move |cx| editor::EditorPanel::new(facts, cx))))
}
```

- `placeholder_factory` 与 `PlaceholderPanel` 保留（commit/structure 等占位面板还在用）。
- 换线后全库搜一遍 `PanelName("editor")` 的断言（layout.rs:13、persistence.rs:139、plugins/mod.rs:59——已核过全是名字断言，不检内容），确认无需改动。

- [ ] **Step 7: 跑三门槛确认绿**

Run: `rustup run 1.100.0 cargo test` → 期望 82 项全绿（80 + 本任务 2 条：strip band + sample 不变量）。若 `window.find(STRIP_ID)` panic：先确认断言前跑过 `render_frame`，再核对 `Panel::title_bar` 签名（panel.rs:150 `fn title_bar(&self, cx: &App) -> bool`）与 `HEADER_ID` 为 `pub`。
Run: `rustup run 1.100.0 cargo fmt --all`，然后 `rustup run 1.100.0 cargo fmt --all -- --check`、`rustup run 1.100.0 cargo clippy --all-targets -- -D warnings` → 零输出。

- [ ] **Step 8: 提交**

```bash
git add src/dock/editor.rs src/dock/test_harness.rs src/dock/skin.rs src/dock/mod.rs src/dock/panels.rs src/dock/tree.rs src/theme/mod.rs src/app.rs
git commit -m "feat(keyide): 编辑区落地标签条与行号内容面板骨架（切片 8c·2）"
```

---

## Task 3: 几何契约测试、高亮注入测试与标定

**Files:**
- Modify: `src/dock/editor.rs`（只加测试 + 标定允许的写法调整）、必要时 `src/theme/clion-islands-dark.json`（只动 `keyide.editor.gutter-gap` 的值与 `_note`）

**Interfaces:**
- Consumes: Task 2 的 `EditorPanel`、五个 id 常量、`dock::test_harness::open`、`theme::apply_editor_surface`（已由 `app::init` 跑进夹具）。
- Produces: 四条常驻契约测试（86 项基线的一部分）；标定结论写进 `_note.editor.gutter` 或本计划尾注。

- [ ] **Step 1: 写四条失败/待标定测试（红灯）**

在 `editor.rs` 的 `mod tests` 里追加四条（测试模块的 `use` 块补一行 `use gpui_kit::{Rgba, ReadGlobal as _, size};`；`px`/`Entity`/`Render`/`Context`/`Window`/`div`/`Styled`/`ParentElement`/`IntoElement` 已由 `use super::*;` 从模块顶层带入）：

```rust
    #[gpui_kit::test]
    fn the_editor_chip_lands_on_the_measured_box(cx: &mut TestAppContext) {
        // 实测环 x503..596 × y49..76 = 94×28，距带左缘 5、距带上缘 6（spec §2.1）。
        // 带 1px 描边后外框仍是 94×28（Taffy 边框含在尺寸里）——若断出 96，说明这条假设不成立，
        // 用 w(chip_width - 2*CHIP_BORDER) 修正写法并在此注释记一笔，令牌值不动。
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let tokens = crate::theme::editor(cx).clone();
            let band = window.find(STRIP_ID).bounds();
            let chip = window.find(CHIP_ID).bounds();
            assert_eq!(f32::from(chip.size.width), f32::from(tokens.chip_width));
            assert_eq!(f32::from(chip.size.height), f32::from(tokens.chip_height));
            assert_eq!(
                f32::from(chip.origin.x - band.origin.x),
                f32::from(tokens.chip_left)
            );
            assert_eq!(
                f32::from(chip.origin.y - band.origin.y),
                f32::from(tokens.chip_margin)
            );
            // 闭合式：上下留白 6+6 + chip 28 + 下沿线 1 = 带高 41（1 是 HAIRLINE 的行数）。
            assert_eq!(
                f32::from(tokens.chip_margin) * 2.0 + f32::from(tokens.chip_height) + 1.0,
                f32::from(tokens.tab_strip_height)
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_gutter_separator_marks_the_token_column(cx: &mut TestAppContext) {
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let want = f32::from(crate::theme::editor(cx).gutter_width);
            let content = window.find(CONTENT_ID).bounds();
            let line = window.find(SEPARATOR_ID).bounds();
            assert_eq!(f32::from(line.origin.x - content.origin.x), want);
            assert_eq!(f32::from(line.size.width), 1.0);
            assert_eq!(f32::from(line.size.height), f32::from(content.size.height));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn the_editor_line_pitch_lands_on_the_token(cx: &mut TestAppContext) {
        // 不走 dock 夹具：`update_window` 的闭包首参是 `AnyView`（test_context.rs:94），
        // 拿不到带类型的 EditorPanel，所以照 skin.rs 夹具捕获 area 的同一手法，
        // 用宿主根视图把面板实体捕获出来再读布局探针。
        cx.update(crate::app::init);
        struct Host(Entity<EditorPanel>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }
        let facts = PanelFacts {
            name: PanelName("editor"),
            title: "编辑区",
            hint: "",
            closable: false,
        };
        let mut panel = None;
        let window = cx.open_window(size(px(900.), px(600.)), |_, cx| {
            let this = cx.new(|cx| EditorPanel::new(facts, cx));
            panel = Some(this.clone());
            Host(this)
        });
        cx.update_window(window.into(), |_, window, cx| {
            window.render_frame(cx);
        })
        .unwrap();
        let pitch = cx.read(|app| {
            panel
                .expect("窗口建好后实体必须已捕获")
                .read(app)
                .state
                .clone()
                .expect("render 后 EditorState 必须已建")
                .read(app)
                .line_height()
        });
        assert_eq!(pitch.map(f32::from), Some(22.0), "行距必须落在实测 22 上");
    }

    #[gpui_kit::test]
    fn the_editor_surface_is_injected_into_the_highlight_theme(cx: &mut TestAppContext) {
        // open_in 走 app::init，apply_editor_surface 已经跑过；直接查全局主题快照。
        let handle = open(cx, &[PanelName("editor")]);
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let tokens = crate::theme::editor(cx);
            let style = &gpui_kit::component::Theme::global(cx).highlight_theme.style;
            assert_eq!(
                Rgba::from(style.editor_active_line.expect("光标行色未注入")),
                Rgba::from(tokens.caret_row_bg)
            );
            assert_eq!(
                Rgba::from(style.editor_background.expect("编辑区底色未注入")),
                Rgba::from(crate::theme::header(cx).panel_background)
            );
            assert_eq!(
                Rgba::from(style.editor_foreground.expect("代码前景未注入")),
                Rgba::from(tokens.code_text)
            );
        })
        .unwrap();
    }
```

- [ ] **Step 2: 跑测试，逐条判读红灯**

Run: `rustup run 1.100.0 cargo test`
Expected: 前两条（chip/separator）大概率直接绿（纯令牌驱动）；`the_editor_line_pitch_lands_on_the_token` 是本轮真正的探针——库内置 `relative(1.5)`×mono 13 = 19.5，若调用方精修没透传到布局，探针会给 19.5 或 `None`。注入条若红，先查 `apply_editor_surface` 的调用点是否在 `Theme::change`/`install` 之后。

- [ ] **Step 3: 行距标定（只在红灯时走）**

按序试，每试一次重跑该测试：

1. **确认精修路径**：`Editor` 的 `refine_style` 在 `Input` 之前落（库源码 editor.rs:164-184 注释），若探针是 `None` 说明 render 帧序问题——先 `render_frame` 两次或 `cx.drain_window()` 后再读。
2. **反推字号兜底**（spec §9 的 B 计划）：给 `KitEditor` 追加 `.text_size(px(22.0 / 1.5))`（行高精修不生效时让 1.5× 反乘回 22）。此时行号墨迹高不再是 9，把偏差在本节尾注登记，并同步 `_note.editor.gutter` 一句话——D7（字族不进门槛）已把字形级排除在门外，这条兜底不算翻路线。
3. 两条都不行（探针既非 22 也无法稳定成 22）：**停下来向用户报告**（路径升级规则，spec §9）——这已是"编辑区内容自绘"的翻路线信号，不许静默换。

- [ ] **Step 4: gutter 实宽预标定（可选，运行时 Task 4 才是裁判）**

`the_gutter_separator_marks_the_token_column` 只锁"画在令牌列"，锁不住**库里行号墨迹右缘 + gap 是否 ≈ 63**。无头窗口里可用 `window.find` 拿不到内部行号元素，所以这一步只在 Task 4 截图上判：若代码首字符起点或行号右缘偏出 ±3px，只调 JSON 里 `keyide.editor.gutter-gap` 的数值（当前 34），并更新 `_note.editor.gutter` 的算式记录，然后重跑 Task 4 对拍。`gutter-width`/`separator` 列位不动。

- [ ] **Step 5: 三门槛 + 提交**

Run: `rustup run 1.100.0 cargo fmt --all -- --check`、`rustup run 1.100.0 cargo clippy --all-targets -- -D warnings`、`rustup run 1.100.0 cargo test` → 期望 86 项全绿。

```bash
git add src/dock/editor.rs src/theme/clion-islands-dark.json
git commit -m "test(keyide): 编辑区几何与高亮注入契约测试及行距标定（切片 8c·3）"
```

（`clion-islands-dark.json` 没被改动时从 `git add` 里去掉。）

---

## Task 4: 运行时无损分区对拍与 PLAN 登记

**Files:**
- Create: `D:/Users/ASUS/ZCodeProject/_scratch/compare-8c.py`（工作区级 _scratch，不入库）
- Modify: `PLAN.md`（§5 进度 + 偏差登记）
- 产物（不入库）：`keyide/.scratch/cfg-8c/`、`keyide/.scratch/editor-8c.png`

**Interfaces:**
- Consumes: Task 2/3 后的绿树；`tools/grab_window.py`（工作区根，PrintWindow 被动抓图）；参考图 `programs/keyide/.scratch/clion-lossless-2026-12-15.png`。
- Produces: 对拍证据（PASS 行 + 截图）；PLAN §5 的切片 8c 段落——本切片的第四门。

- [ ] **Step 1: 干净配置起进程、失焦抓图**

```bash
cd "D:/Users/ASUS/ZCodeProject/programs/keyide"
rustup run 1.100.0 cargo build
mkdir -p .scratch/cfg-8c
KEYIDE_CONFIG_DIR="$PWD/.scratch/cfg-8c" ./target/debug/keyide.exe &
sleep 8
cd "D:/Users/ASUS/ZCodeProject"
python tools/grab_window.py 'debug\\keyide.exe' "programs/keyide/.scratch/editor-8c.png"
```

抓完**不要点窗口**（PrintWindow 是被动抓图，失焦态正是 D4 想要的）。若同机有多个 `keyide.exe` 窗口先关掉旧的；抓图进程收尾用 `taskkill //F //IM keyide.exe` 杀掉**自己刚起的那一个**——杀之前先 `tasklist | grep -i keyide` 确认没有别的实例。

- [ ] **Step 2: 写对拍脚本并跑**

`D:/Users/ASUS/ZCodeProject/_scratch/compare-8c.py`（逐字采用；容差口径：颜色 ±2/通道、位置 ±2px，spec §7"比相对几何与颜色，不比绝对 y"）：

```python
"""切片 8c 运行时分区对拍脚本：参考图 vs keyide 失焦无损抓图。只读，不改任何图。"""
import sys
from PIL import Image

REF = r"D:\Users\ASUS\ZCodeProject\programs\keyide\.scratch\clion-lossless-2026-12-15.png"
OUR = r"D:\Users\ASUS\ZCodeProject\programs\keyide\.scratch\editor-8c.png"
TOL = 2

ref = Image.open(REF).convert("RGB")
our = Image.open(OUR).convert("RGB")
rp, op = ref.load(), our.load()
fails = []


def close(a, b, tol=TOL):
    return all(abs(x - y) <= tol for x, y in zip(a, b))


def hx(c):
    return f"#{c[0]:02X}{c[1]:02X}{c[2]:02X}"


def check(name, ok, detail=""):
    print(f"{'PASS' if ok else 'FAIL'} {name} {detail}")
    if not ok:
        fails.append(name)


print("尺寸:", ref.size, our.size)
if our.size != ref.size:
    print("FAIL 抓图尺寸与参考图不一致，后续坐标比较作废（先核窗口尺寸，别调容差）")
    sys.exit(1)

# A. 标签条下沿线：y83 整宽 #26282C（x600..1300 每 50 采样）
line = (0x26, 0x28, 0x2C)
bad = [x for x in range(600, 1301, 50) if not close(op[x, 83], line, 3)]
check("A 下沿线 y83", not bad, f"偏差点 {bad[:4]} 参考图样点 {hx(rp[900, 83])} 我方 {hx(op[900, 83])}")

# B. 选中 chip：描边环 #40434A 的 bbox ≈ x503..596 / y49..76（±3），内芯 #26282C
ring = (0x40, 0x43, 0x4A)
xs, ys = [], []
for y in range(43, 83):
    for x in range(498, 700):
        if close(op[x, y], ring, 6):
            xs.append(x)
            ys.append(y)
ok = bool(xs) and abs(min(xs) - 503) <= 3 and abs(max(xs) - 596) <= 3 and abs(min(ys) - 49) <= 3 and abs(max(ys) - 76) <= 3
check("B chip 描边环 bbox", ok, f"实测 bbox=({min(xs) if xs else '-'},{min(ys) if ys else '-'})..({max(xs) if xs else '-'},{max(ys) if ys else '-'})")
check("B chip 内芯底色", close(op[550, 62], line, 3), f"我方 {hx(op[550, 62])}")

# C. gutter 分隔线：#323438 竖线，列在 x558..562，y90..600 内连续段 ≥200 行
sep = (0x32, 0x34, 0x38)
col = None
for x in range(552, 572):
    run = best = 0
    for y in range(90, 601):
        run = run + 1 if close(op[x, y], sep, 4) else 0
        best = max(best, run)
    if best >= 200:
        col = (x, best)
        break
check("C gutter 分隔线", col is not None, f"命中 {col} 参考图此列 {hx(rp[560, 340])}")

# D. 光标行带：#1F2024 整行，y90..600 找最长连续行段，高 22±1、横向从行号区贯到代码区
band = (0x1F, 0x20, 0x24)
rows = [y for y in range(90, 601) if close(op[700, y], band) and close(op[1200, y], band) and close(op[520, y], band)]
runs, cur = [], []
for y in range(90, 601):
    if y in rows:
        cur.append(y)
    else:
        if cur:
            runs.append((cur[0], cur[-1]))
            cur = []
if cur:
    runs.append((cur[0], cur[-1]))
best = max(runs, key=lambda r: r[1] - r[0]) if runs else None
ok = best is not None and abs((best[1] - best[0] + 1) - 22) <= 1
ref_band = rp[700, 400]
check("D 光标行带几何", ok, f"我方 {best} 高 {(best[1]-best[0]+1) if best else '-'} 参考带色 {hx(ref_band)} 我方 {hx(op[700, best[0]]) if best else '-'}")

# E. 编辑区底色：样例行尾空白处 #191A1C（我方最后一行代码 y≈495 之下取 y520）
check("E 编辑区底色", close(op[1300, 520], (0x19, 0x1A, 0x1C), 3) and close(rp[1300, 520], (0x19, 0x1A, 0x1C), 3),
      f"我方 {hx(op[1300, 520])} 参考 {hx(rp[1300, 520])}")

# F. 行距：gutter 行号墨迹行起点间距（x500..525 排底/带色），相邻起点差应为 22±1
starts, y = [], 90
while y < 520:
    ink = any(not close(op[x, y], (0x19, 0x1A, 0x1C), 3) and not close(op[x, y], band) for x in range(500, 526))
    if ink:
        starts.append(y)
        y += 20
    else:
        y += 1
gaps = [b - a for a, b in zip(starts, starts[1:])]
check("F 行距 22", all(abs(g - 22) <= 1 for g in gaps) and len(gaps) >= 8, f"起点间距 {gaps}")

print("=" * 40)
print("结论:", "全部命中" if not fails else f"未命中 {fails}")
sys.exit(0 if not fails else 1)
```

Run: `python _scratch/compare-8c.py`（工作区根）→ 期望 A–F 全 PASS、exit 0。

- [ ] **Step 3: 未命中项的处理纪律**

任何一条 FAIL：按 systematic-debugging 先定位根因（令牌值错 / 布局偏移 / 注入未生效 / 抓图状态污染），改**代码或 JSON 令牌值**后重跑 Step 1–2。**不许放宽容差来凑绿**；行号墨迹右缘偏差走 Task 3 Step 4 的 `gutter-gap` 单值标定。同一门连败三次仍无根因 → 停下来报告。

- [ ] **Step 4: PLAN.md 登记**

读 `PLAN.md` §5 末尾现有的最后一档进度段，仿其格式在其后追加一段（数字与结论按实际运行输出改，其余逐字）：

```markdown
### 切片 8c 编辑区表面（2026-12-15）

- 落地：`Editor` 令牌组 24 键（6 条 `EditorTabs.*` 平台键 + 18 条 `keyide.editor.*` 测量-only 键，逐键 `_note.` 出处）；`EditorPanel`（自绘失焦 chip 标签条 + gpui-kit `Editor` 内容 + gutter 分隔竖线）；高亮注入四色（光标行 `#1F2024`、编辑区底、行号区底、代码前景）走 `Theme::update` + `Arc::make_mut`。
- 验收：fmt / clippy / 单测 86 项全绿；运行时无损失焦抓图分区对拍 A 下沿线 y83、B chip bbox x503..596/y49..76、C 分隔线 #323438、D 光标带高 22 横贯、E 底色 #191A1C、F 行距 22 全命中（容差 ±2px/±2 通道，`_scratch/compare-8c.py`）。
- 偏差登记（对参考图）：D1 代码文本单色 vs 语法多色；D2 运行线 ▷ 图标不画；D3 面包屑不画；D4 chip 固定失焦集、无焦点两态；D5 code-vision 提示行不画；D6 `underlineHeight`/`underlineArc`/`tabInsets`/`unselectedAlpha` 不实现（缺口 15 precedent）；D7 mono 字族不逐字形进门槛；D8 光标行行号色 `#9A9FA7` 低置信，下次抓图复核。
- 欠债登记：`chip_bg_active`/`chip_border_active`/`chip_hover` 已进表无消费者（随焦点两态切片接线）；`gutter-gap` 34 为反推标定值（运行时对拍已核）；`hint`/`closable` 的 `#[allow(dead_code)]` 不动；右缘竖条 x1344..1383 归属待复核，8c 未碰。
```

- [ ] **Step 5: 三门槛收尾 + 提交**

Run: `rustup run 1.100.0 cargo fmt --all -- --check`、`rustup run 1.100.0 cargo clippy --all-targets -- -D warnings`、`rustup run 1.100.0 cargo test` → 全绿。

```bash
git add PLAN.md
git commit -m "docs(keyide): PLAN 登记切片 8c 进度与偏差 D1–D8（切片 8c·4）"
```

（若标定改过 `keyide.editor.gutter-gap`，把 JSON 一并 `git add` 并在提交信息尾部加"含 gutter-gap 标定"。）

- [ ] **Step 6: 收尾**

按 superpowers:finishing-a-development-branch 的门面走：三门槛 + 对拍证据齐了才报告"8c 完成"；spec 文档与本计划文档此刻仍是未跟踪状态，**是否入库听用户指令**，不擅自 add。

---

## 附：本计划的自查记录（写作时点）

- spec 覆盖核对：§1 四门 → T1–T4；§4 令牌表 24 键 → T1 Step 3/4 逐键；§5 不做清单 → T2 结构里无对应代码（无关闭按钮/无多标签/无空态），D4 固定失焦集在 `chip()` 注释与 T4 抓图纪律落地；§6 D1–D8 → T4 Step 4 登记块；§7 单测三条 + 分区表 → T1 Step 1、T3 Step 1、T4 Step 2；§8 范围外未出现；§9 两条风险 → T3 Step 3/4 + 停报规则。
- 已知 spec 措辞与本计划的口径差：spec §2.1 "分隔线全高"，实测参考图该线只在代码行区（y84 起）——对拍按可视代码视口比较，已在 `separator()` 注释与 T4-F 里写明。
