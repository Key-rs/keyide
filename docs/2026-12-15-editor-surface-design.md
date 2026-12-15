# 切片 8c 编辑区表面设计规格

日期 2026-12-15 · 状态：待用户审 · 关联：`PLAN.md` §2 第 8 条（8c）、§2.5 第 13/14/15 档、`docs/2026-12-15-plugin-architecture-design.md`

## 1. 目标与验收

把中心编辑区从占位面板换成与无损参考图逐区域对得上的表面：**编辑区标签条、行号 gutter、代码文本、光标行高亮**四块。

参考图：`programs/keyide/.scratch/clion-lossless-2026-12-15.png`（1384×992，失焦态被动抓图，`tools/grab_window.py` PrintWindow）。

验收四门：

1. `cargo fmt --all -- --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test` 全绿（现有 77 项 + 本切片新增）
4. 运行时无损对拍（干净 `KEYIDE_CONFIG_DIR`）：按 §7 的分区比较表逐区命中

不做清单见 §5 与 §8。

## 2. 证据与更正

### 2.1 表面几何（无损图实测）

| 区域 | 实测 | 出处档 |
|---|---|---|
| 标题栏 | y0..42 `#26282C` | 既有切片 |
| 标签条底色 | y43..82 `#191A1C`（= editor-bg = tool-window-bg） | palette `gray-10` |
| 标签条下沿 | y83 `#26282C` 整宽 | `EditorTabs.underTabsBorderColor` |
| 选中标签 chip | x503..596、y49..76（28 行）、1px 圆角描边；上下各留 6 行底色（y43..48 / y77..82） | 失焦抓图 ⇒ **inactive 集**：底 `#26282C`（`inactiveUnderlinedTabBackground`）、描边 `#40434A`（`inactiveUnderlinedTabBorderColor`） |
| 标签 active 集 | 底 `#233558`（`underlinedTabBackground`）、描边 `#2E4D89`（`underlinedBorderColor`） | 主题键；图为失焦抓图，这两条**无像素**，只有真值表作源 |
| 光标行高亮 | `#1F2024`，y392..413（22 行）× x498..1342 | 测量-only（palette / ui / ManyIslandsDark 三处均无此色） |
| 行距 | 22 | 光标行带高 + 行号墨迹逐行间距一致 |
| 编辑区底色 | `#191A1C` | `editor-bg` |
| 行号 gutter | x497..559（63px）；行号右对齐于 x517（个位 x511..517、两位 x504..517），墨迹高 9；普通行核心色 `#4B5059`；光标行更亮（最亮 `#9A9FA7`，像素少、置信度低） | 测量-only |
| gutter 右分隔线 | x560 `#323438` 全高 | 测量-only |
| 代码左缘 | x563 | 测量-only |
| 运行线图标 | 绿 ▷ 核心 `#57965C`，x≈525..536，仅可运行行 | 测量-only；8c 不做（偏差 D2） |
| 代码文本 | 语法多色 | M4 偏差 D1 |
| 右缘竖条 | x1344..1383 `#26282C` 实底纵条（y400 实测；全览图见图标组） | 归属切片待复核，**不在 8c 范围** |

### 2.2 更正记录

- 取证第三轮的探针窗口开在 x497..510，漏在行号数字（实际 x504..523）左边，得出"参考图没有行号"的错结论；第四轮裁图放大证实**行号在**。"CLion 默认 vs 参考图"的 A/B 分叉因此不成立：参考图就是行号开着的 CLion，与用户日常一致。
- 左缘棕块 `#291F1C`（x440..491，y≈326..351）是项目树选中节点（workspace.rs），不在编辑区。
- `.scratch/theme-table/` 真值表没有 "Editor" 区域、只有 `EditorTabs`；`#1F2024` 在 palette / ui / ManyIslandsDark 均无键 ⇒ 光标行色只能走测量-only 令牌。

### 2.3 Precedent 约束

- **缺口 15 precedent**：旧 painter 的键未必适用于新 UI。`EditorTabs.underlineHeight=4` / `underlineArc=4` / `tabInsets` / `unselectedAlpha` 一律不实现——实测选中标签是 1px 圆角描边 chip，不是 4px 下划线条（偏差 D6）。
- **失焦抓图洞察**：无损图是被动抓的，选中标签像素是 inactive 集；active 集无像素、只有主题键作源。给一个没量过的状态接线就是缺口 14 那种循环论证 ⇒ 8c 不做焦点两态（偏差 D4），active 集令牌进表但暂无消费者，与 `hint`/`closable` 的欠债同档登记。

## 3. 组件路线与模块落点

- **编辑区内容**：用 gpui-kit `Editor` + `EditorState`（`gpui_kit::component::input`）。行号开（`EditorState::line_number(true)`），gutter 几何按实测调（宽 63、分隔线、行号色、行距 22），mono 字体取 `cx.theme().mono_font_family` / `mono_font_size`；参照 `gpui-kit/examples/editor/src/main.rs`。改动只落 keyide 侧，不动库。
- **编辑区标签条**：自绘圆角 chip div，**不用** gpui-kit `TabBar`——库的标签形态对不上实测的"浮起 chip + 1px 描边 + 上下留白"。选型 1 选 B（优先库组件）在内容区成立，在标签条不成立，自绘理由登记在此。
- **面板落点**：新增 `src/dock/editor.rs` 提供 `editor_factory`；`dock::panels::editor_contribution` 的 factory 从 `placeholder_factory` 换成它。名字 `editor`、plugin `core`、order 0 不变，`plugins/mod.rs` 的 `("editor","core")` 归属断言不动。
- **令牌落点**：`src/theme/resolve.rs` 新增 `Editor` 结构挂到 `Parts`；`src/theme/clion-islands-dark.json` 的 `ide.components` 加一档：平台键（`EditorTabs.*`）+ 测量-only 键（`keyide.editor.*`）；`loader` / `schema` 与已消费键守卫列表同步。

## 4. 令牌清单

平台键（源 = `.scratch/theme-table/islands-dark-ui.csv` 的 EditorTabs 行）：

| 令牌字段 | JSON 键 | 值 |
|---|---|---|
| tab_selected_bg_active | `EditorTabs.underlinedTabBackground` | `#233558`（blue-40） |
| tab_selected_border_active | `EditorTabs.underlinedBorderColor` | `#2E4D89`（palette 按真值表别名链补） |
| tab_selected_bg_inactive | `EditorTabs.inactiveUnderlinedTabBackground` | `#26282C`（gray-30） |
| tab_selected_border_inactive | `EditorTabs.inactiveUnderlinedTabBorderColor` | `#40434A`（palette 按真值表补） |
| editor_border | `EditorTabs.underTabsBorderColor` | `#26282C` |
| tab_hover | `EditorTabs.hoverBackground` | `#FFFFFF17`（transparent-white-20） |

测量-only 键（源 = 无损图）：

| 令牌字段 | JSON 键 | 值 | 置信度 |
|---|---|---|---|
| caret_row_bg | `keyide.editor.caret-row-bg` | `#1F2024` | 高 |
| line_pitch | `keyide.editor.line-pitch` | 22 | 高 |
| gutter_width | `keyide.editor.gutter-width` | 63 | 高 |
| gutter_separator | `keyide.editor.gutter-separator` | `#323438` | 高 |
| line_number_fg | `keyide.editor.line-number-fg` | `#4B5059` | 高 |
| line_number_fg_current | `keyide.editor.line-number-fg-current` | `#9A9FA7` | 低（像素少，下次抓图复核） |
| chip_height / chip_margin | `keyide.editor.chip-height` / `keyide.editor.chip-margin` | 28 / 6 | 高 |

复用既有别名：编辑区底色 = `tool-window-bg` = `gray-10`；`editor-text` `#BCBEC4` 按真值表 palette 补。

## 5. 状态与交互边界（8c 不做）

- 单标签；无关闭按钮、无中键关闭。
- 不做焦点两态：chip 固定画 **inactive 集**（参考图证到的那套）。运行时对拍按 8a 先例用失焦抓图，chip 像素即可命中基线；active 集键已进表，接线留到焦点两态那片。
- 无空态（`EditorState::placeholder` 不启用）。
- 无面包屑（参考图 y84 起直接是代码行，无条状区域）。
- 无 code-vision 提示行、无运行线图标。
- 代码内容为只读静态样例（参考图可见的代码行，去掉提示行）；光标行固定在样例的第 9 行。

## 6. 登记偏差（切片完成时进 PLAN 缺口清单）

| 编号 | 偏差 |
|---|---|
| D1 | 代码文本单色（M4 遗留）vs 参考图语法多色 |
| D2 | 运行线 gutter 图标（绿 ▷）不画 |
| D3 | 面包屑不画 |
| D4 | 标签 chip 不做焦点两态，固定 inactive 集 |
| D5 | code-vision 提示行不画 |
| D6 | `underlineHeight` / `underlineArc` / `tabInsets` / `unselectedAlpha` 不实现（缺口 15 precedent） |
| D7 | mono 字族可能与 CLion 的 JetBrains Mono 不同 ⇒ 字形级不进门槛，门槛比表面几何与颜色 |
| D8 | 光标行行号色 `#9A9FA7` 置信度低 |

## 7. 测试与验收

单测：

- 令牌对拍 `the_shipped_theme_lands_on_the_measured_editor_tokens`：钉 §4 全部值（precedent：`the_shipped_theme_lands_on_the_measured_stripe_geometry`）。
- alt 继承断言：EditorTabs 无 alt 键 ⇒ alt 档同值（precedent：缺口 12）。
- 几何（`test_support` + 快照）：chip 高 28 且上下留白 6；gutter 宽 63 且分隔线列在右缘；光标带高 22 且横贯 gutter + 代码区。

三门槛 + 运行时无损分区比较表：

| 区域 | 比较点 |
|---|---|
| 标签条 | chip bbox x503..596 / y49..76、描边色、下沿 y83 |
| gutter | 分隔线列 `#323438`、行号墨迹列存在、行距 22 |
| 光标行 | `#1F2024`、高 22、横贯 x498..1342 等价跨度 |
| 底色 | `#191A1C` |

绝对 y 不比（样例行数可与参考图不同）；比相对几何与颜色。chip 的绝对 x 可比，前提是左栏几何不变（346 宽，已锁）。

## 8. 范围外（post-v1 / 后续切片）

真实 buffer 与 clangd、语法高亮引擎、code-vision、运行标记、多标签与标签交互、面包屑、焦点两态、空态、行号开关设置项、右缘竖条（x1344..1383，归属待复核）。

## 9. 风险与退路

- gpui-kit `Editor` 行高是 `relative(1.5)` × mono 字号，未必等于 22：需反推字号，或库暴露行高覆盖。
- gutter 宽度 / 分隔线 / 行号色未必能在 `GutterStyle` 调齐。
- 两条都对不齐时退路是自绘代码区（弃 `Editor` 组件），那会推翻选型 B ⇒ **停下来报告，不在切片内静默换路线**（路径升级规则）。

## 10. 携带欠债

`hint` / `closable` 的 `#[allow(dead_code)]` 不动（8c 不消费）；切片 10 的 `cell()` 与 Registry 透传、reveal-test 的 dock 断言、`on_focus_tool_window` 的 eprintln 继续 deferred（8c 不碰竖条）。