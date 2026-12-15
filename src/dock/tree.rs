//! 项目面板树区的真实行：展开箭头、节点图标、文件名与选中行块（切片 8b）。
//!
//! 行的几何与颜色全部来自 [`Tree`] 令牌（PLAN §2.5 第 15 档两张表），本模块只负责把令牌
//! 摆到画面上，不自己算缩进、不自己混色。演示行是参照图树结构的静态照抄（去掉 target）；
//! 忽略态橙、source-root 蓝文件夹与项目根徽标是已知差异，不画（第 15 档否定证据 ②）。

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{Icon, Sizable as _, try_parse_color};
use gpui_kit::{
    App, Context, EventEmitter, FocusHandle, Focusable, Hsla, IntoElement, ParentElement as _,
    Pixels, Render, SharedString, Styled as _, Window, div, px,
};

use crate::plugin::PanelFacts;
use crate::theme::{self, Insets, Tree};

/// 展开箭头：逐字节取自 CLion `lib/intellij.platform.icons.jar` 的
/// `expui/general/chevronRight_dark.svg` / `chevronDown_dark.svg`（提取脚本与出处见
/// `tools/extract-platform-icons.py`）。原图描边 #B4B8BF 会被 GPUI 掩模丢弃，这里用
/// `keyide.tree.chevron` / `chevron-selected` 令牌重新染（PLAN §2.5 第 15 档实测色）。
const CHEVRON_RIGHT: &[u8] = include_bytes!("../assets/icons/chevronRight_dark.svg");
const CHEVRON_DOWN: &[u8] = include_bytes!("../assets/icons/chevronDown_dark.svg");

/// 文件夹图标：`expui/nodes/folder_dark.svg`（逐字节提取，出处见 `tools/extract-platform-icons.py`）
/// 是 fill #43454A + stroke #CED0D6 的**双色**资产。GPUI 把整幅 SVG 栅格化后只取 alpha 通道做
/// 掩模、再以单一 `text_color` 填充（`gpui/src/elements/svg.rs` 的 `paint_animated_svg` →
/// `svg_renderer.rs` 的 `render_alpha_mask`，产物是 `MonochromeSprite`），双色会丢，所以把同一条
/// path 拆成填充实底与描边两个单色层、各染各的色叠出原效果。两层共用同一条 `d`，几何才不脱缝；
/// stroke 覆在 fill 上与 SVG 原生绘制顺序一致。path 与提取文件逐字一致（测试锁住）。
const FOLDER_BODY: &[u8] = br##"<!-- Copyright 2000-2022 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license. -->
<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M8.10584 4.34613L8.25344 4.5H8.46667H13C13.8284 4.5 14.5 5.17157 14.5 6V12.1333C14.5 12.9529 13.932 13.5 13.3667 13.5H2.63333C2.06804 13.5 1.5 12.9529 1.5 12.1333V3.86667C1.5 3.04707 2.06804 2.5 2.63333 2.5H6.1217C6.25792 2.5 6.38824 2.55557 6.48253 2.65387L8.10584 4.34613Z" fill="currentColor"/>
</svg>"##;

const FOLDER_OUTLINE: &[u8] = br##"<!-- Copyright 2000-2022 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license. -->
<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M8.10584 4.34613L8.25344 4.5H8.46667H13C13.8284 4.5 14.5 5.17157 14.5 6V12.1333C14.5 12.9529 13.932 13.5 13.3667 13.5H2.63333C2.06804 13.5 1.5 12.9529 1.5 12.1333V3.86667C1.5 3.04707 2.06804 2.5 2.63333 2.5H6.1217C6.25792 2.5 6.38824 2.55557 6.48253 2.65387L8.10584 4.34613Z" stroke="currentColor"/>
</svg>"##;

/// Rust 文件图标：逐字节取自 CLion `plugins/intellij-rust/lib/intellij.rustrover.light.base.jar`
/// 的 `icons/expui/rustFile_dark.svg`（提取脚本与出处见 `tools/extract-platform-icons.py`）。
/// 单色资产（fill #C77D55），掩模染色即可；随插件分发原样再分发。
pub(crate) const RUST_FILE: &[u8] = include_bytes!("../assets/icons/rustFile_dark.svg");

/// 资产自带色：文件夹原图的 fill #43454A / stroke #CED0D6，rust 文件原图的 fill #C77D55。
/// GPUI 掩模丢弃 SVG 原色，这三个值只能在渲染侧逐层带回来。它们不进主题表：
/// 是图标资产的属性而不是主题的键（第 15 档的判据同"本体出处"那条）。
const FOLDER_BODY_COLOR: &str = "#43454A";
const FOLDER_OUTLINE_COLOR: &str = "#CED0D6";
pub(crate) const RUST_FILE_COLOR: &str = "#C77D55";

pub(crate) fn art(hex: &str) -> Hsla {
    try_parse_color(hex).expect("资产自带色必须是合法 hex 字面量")
}

/// 节点字形。演示树只用到这两种；source-root 蓝文件夹与根徽标不进表（第 15 档否定证据 ②）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Glyph {
    Folder,
    Rust,
}

/// 展开态。`Leaf` 不画箭头但照占缩进——平台叶子行与箭头盒同宽。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Branch {
    Leaf,
    Collapsed,
    Expanded,
}

#[derive(Clone, Copy, Debug)]
struct DemoRow {
    depth: u32,
    label: &'static str,
    branch: Branch,
    glyph: Glyph,
    selected: bool,
    /// 选中行右侧的灰路径（第 15 档：实测值等于 text-secondary → gray-80）。
    path: Option<&'static str>,
}

/// 演示行：参照图树结构的静态照抄（去掉 target）。`.scratch` 的忽略态橙是已知差异，
/// 这里按普通文件夹画。
const DEMO_ROWS: &[DemoRow] = &[
    DemoRow {
        depth: 0,
        label: "keyide",
        branch: Branch::Expanded,
        glyph: Glyph::Folder,
        selected: true,
        path: Some(r"D:\Users\ASUS\ZCodeProject\programs\keyide"),
    },
    DemoRow {
        depth: 1,
        label: ".scratch",
        branch: Branch::Collapsed,
        glyph: Glyph::Folder,
        selected: false,
        path: None,
    },
    DemoRow {
        depth: 1,
        label: "src",
        branch: Branch::Expanded,
        glyph: Glyph::Folder,
        selected: false,
        path: None,
    },
    DemoRow {
        depth: 2,
        label: "chrome",
        branch: Branch::Collapsed,
        glyph: Glyph::Folder,
        selected: false,
        path: None,
    },
    DemoRow {
        depth: 2,
        label: "dock",
        branch: Branch::Collapsed,
        glyph: Glyph::Folder,
        selected: false,
        path: None,
    },
    DemoRow {
        depth: 2,
        label: "theme",
        branch: Branch::Collapsed,
        glyph: Glyph::Folder,
        selected: false,
        path: None,
    },
    DemoRow {
        depth: 2,
        label: "app.rs",
        branch: Branch::Leaf,
        glyph: Glyph::Rust,
        selected: false,
        path: None,
    },
    DemoRow {
        depth: 2,
        label: "main.rs",
        branch: Branch::Leaf,
        glyph: Glyph::Rust,
        selected: false,
        path: None,
    },
];

/// 行内三个水平落点（箭头盒 / 图标盒 / 文字墨迹左缘），都相对面板左缘。
///
/// 公式来自 PLAN §2.5 第 15 档：箭头 C+19d、图标 C+21+19d、文字 C+40+19d，
/// C 即 `Tree.border` 的左内缩。
fn row_lefts(
    insets: &Insets,
    indent_step: Pixels,
    icon_offset: Pixels,
    text_offset: Pixels,
    depth: u32,
) -> (Pixels, Pixels, Pixels) {
    let step = indent_step * depth as f32;
    (
        insets.left + step,
        insets.left + icon_offset + step,
        insets.left + text_offset + step,
    )
}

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

impl Render for ProjectTreePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx);
        let font_size = theme::header(cx).font_size;
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(
                DEMO_ROWS
                    .iter()
                    .map(|row| row_element(row, tree, font_size)),
            )
    }
}

fn row_element(row: &DemoRow, tree: &Tree, font_size: Pixels) -> impl IntoElement {
    let (chevron_x, icon_x, text_x) = row_lefts(
        &tree.insets,
        tree.indent_step,
        tree.icon_offset,
        tree.text_offset,
        row.depth,
    );
    // 箭头盒与图标盒都在行内垂直居中：(行高 - 盒边长) / 2，实测两盒同为 4 像素上沿。
    let box_top = (tree.row_height - tree.chevron_size) / 2.0;

    let mut el = div().relative().h(tree.row_height);
    if row.selected {
        // 选中块吃满行高、左右到 `Tree.border` 内缩，圆角半径来自 `Tree.Selection.arc` ÷2。
        el = el.child(
            div()
                .absolute()
                .left(tree.insets.left)
                .right(tree.insets.right)
                .top_0()
                .bottom_0()
                .rounded(tree.selection_radius)
                .bg(tree.selected_background),
        );
    }
    let chevron_svg = match row.branch {
        Branch::Leaf => None,
        Branch::Collapsed => Some(CHEVRON_RIGHT),
        Branch::Expanded => Some(CHEVRON_DOWN),
    };
    if let Some(svg) = chevron_svg {
        let tint = if row.selected {
            tree.chevron_selected
        } else {
            tree.chevron
        };
        el = el.child(
            Icon::default()
                .data(svg)
                .with_size(px(f32::from(tree.chevron_size)))
                .text_color(tint)
                .absolute()
                .left(chevron_x)
                .top(box_top),
        );
    }
    let icon_size = px(f32::from(tree.icon_size));
    match row.glyph {
        // 两层同位叠放：填充实底在下、描边在上，顺序与 SVG 原生一致（FOLDER_* 的注释）。
        Glyph::Folder => {
            el = el
                .child(
                    Icon::default()
                        .data(FOLDER_BODY)
                        .with_size(icon_size)
                        .text_color(art(FOLDER_BODY_COLOR))
                        .absolute()
                        .left(icon_x)
                        .top(box_top),
                )
                .child(
                    Icon::default()
                        .data(FOLDER_OUTLINE)
                        .with_size(icon_size)
                        .text_color(art(FOLDER_OUTLINE_COLOR))
                        .absolute()
                        .left(icon_x)
                        .top(box_top),
                )
        }
        Glyph::Rust => {
            el = el.child(
                Icon::default()
                    .data(RUST_FILE)
                    .with_size(icon_size)
                    .text_color(art(RUST_FILE_COLOR))
                    .absolute()
                    .left(icon_x)
                    .top(box_top),
            )
        }
    }
    let label_color = if row.selected {
        tree.selected_foreground
    } else {
        tree.foreground
    };
    // 标签与灰路径的间隙：实测标签墨迹右缘 ~135、路径墨迹左缘 143（第 15 档），
    // 取组件的 8 像素档；不是主题键。
    let mut text = div()
        .absolute()
        .left(text_x)
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_size(font_size)
                .text_color(label_color)
                .child(row.label),
        );
    if let Some(path) = row.path {
        text = text.child(
            div()
                .text_size(font_size)
                .text_color(tree.path_foreground)
                .child(path),
        );
    }
    el.child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_layers_share_one_path_geometry() {
        // GPUI 掩模只留 alpha，两层靠同一条 `d` 叠出原图；path 写岔一个字面量，
        // 填充实底与描边就会脱缝，运行时肉眼可查但测试必须先红。
        fn path_d(svg: &[u8]) -> Option<&str> {
            let text = std::str::from_utf8(svg).ok()?;
            let start = text.find("d=\"")? + 3;
            let end = start + text[start..].find('"')?;
            Some(&text[start..end])
        }
        let body = path_d(FOLDER_BODY).expect("填充层要有 path");
        let outline = path_d(FOLDER_OUTLINE).expect("描边层要有 path");
        assert_eq!(body, outline);
        // 单层单色：填充层不得带 stroke，描边层不得带 fill，否则掩模互相污染。
        let body_text = std::str::from_utf8(FOLDER_BODY).unwrap();
        let outline_text = std::str::from_utf8(FOLDER_OUTLINE).unwrap();
        assert!(!body_text.contains("stroke"));
        assert!(outline_text.contains("stroke=\"currentColor\""));
        assert!(!outline_text.contains("fill=\"#"));
    }

    #[test]
    fn the_folder_layers_match_the_extracted_platform_svg() {
        // 用户指令（2026-12-15）：图标从 CLion 安装包逐字节提取，不自绘。箭头与 rust 文件
        // 常量直接 include_bytes! 提取文件本体；文件夹是双色资产拆的两层，path 必须与提取
        // 文件逐字一致——换 CLion 版本重跑提取脚本后，这条测试会逼着同步派生层。
        fn path_d(svg: &[u8]) -> Option<&str> {
            let text = std::str::from_utf8(svg).ok()?;
            let start = text.find("d=\"")? + 3;
            let end = start + text[start..].find('"')?;
            Some(&text[start..end])
        }
        let folder = include_bytes!("../assets/icons/folder_dark.svg");
        let body = path_d(FOLDER_BODY).expect("填充层要有 path");
        let outline = path_d(FOLDER_OUTLINE).expect("描边层要有 path");
        let folder_d = path_d(folder).expect("提取文件要有 path");
        assert_eq!(body, folder_d, "填充层 path 与 folder_dark.svg 不一致");
        assert_eq!(outline, folder_d, "描边层 path 与 folder_dark.svg 不一致");
    }

    #[test]
    fn the_asset_colors_are_parseable_hex() {
        // 三个自带色常量拼错不会编译失败，只会静默画错色。
        for hex in [FOLDER_BODY_COLOR, FOLDER_OUTLINE_COLOR, RUST_FILE_COLOR] {
            assert!(try_parse_color(hex).is_ok(), "{hex} 解析失败");
        }
    }

    #[test]
    fn row_lefts_follow_the_measured_landing_points() {
        // 对拍 PLAN §2.5 第 15 档三档实测：d0 图标/文字左缘 74/93（窗口坐标，面板左缘 41），
        // d2 为 112/131，逐档差 19。这里断言面板相对坐标：C = 左内缩 12。
        let insets = Insets {
            top: px(4.),
            left: px(12.),
            bottom: px(4.),
            right: px(12.),
        };
        let (chevron, icon, text) = row_lefts(&insets, px(19.), px(21.), px(40.), 0);
        assert_eq!(chevron, px(12.));
        assert_eq!(icon, px(33.));
        assert_eq!(text, px(52.));
        let (chevron, icon, text) = row_lefts(&insets, px(19.), px(21.), px(40.), 2);
        assert_eq!(chevron, px(50.));
        assert_eq!(icon, px(71.));
        assert_eq!(text, px(90.));
    }

    #[test]
    fn the_demo_rows_keep_the_reference_tree_structure() {
        // 演示行只许是参照图那棵树的照抄（去掉 target）：选中行唯一、深度序列合法、
        // 只有选中行带灰路径。结构变了运行时的对拍基准就没了。
        let selected: Vec<_> = DEMO_ROWS.iter().filter(|row| row.selected).collect();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].label, "keyide");
        assert!(selected[0].path.is_some());
        assert!(
            DEMO_ROWS
                .iter()
                .filter(|row| !row.selected)
                .all(|row| row.path.is_none())
        );
        let mut last = 0u32;
        for row in DEMO_ROWS {
            assert!(row.depth <= last + 1, "{:?} 的深度跳过了层级", row.label);
            last = row.depth;
        }
    }
}
