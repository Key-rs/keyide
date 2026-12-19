//! 项目面板树区：真实 VFS 行（P2）沿用 IDEA `Tree` 令牌与几何。
//!
//! 行内容由 [`crate::file_tree::FileTreeState`] 提供；本模块只负责把 `visible_rows()` 摆到
//! 画面上、处理选中/展开/双击打开。图标全部来自本机 IDEA 的 `intellij.platform.icons.jar`
//! （逐字节提取，出处见 `tools/extract-platform-icons.py`）：文件夹与 rust 是单色掩模资产，
//! 走双层/单层 `Icon` 染色；其余文件类型是多色 SVG，走 `img(ImageFormat::Svg)` 原色绘制。

use std::sync::Arc;

use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::{Icon, Sizable as _, try_parse_color};
use gpui_kit::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla, Image,
    ImageFormat, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _,
    Window, div, img, px,
};
use keyide_platform::vfs::{FileKind, FileType};

use crate::file_tree::{FileTreeState, TreeBranch, TreeRow};
use crate::plugin::PanelFacts;
use crate::theme::{self, Insets, Tree};

/// 展开箭头走图标主题（`chevronRight`/`chevronDown`）；文件类型图标由 [`file_type_icon_for`] 取。
///
/// 文件夹图标：`expui/nodes/folder_dark.svg` 是 fill #43454A + stroke #CED0D6 的双色资产。
/// GPUI 掩模只取 alpha 并用单一 `text_color` 填充，所以拆成同一条 path 的填充层与描边层。
const FOLDER_BODY: &[u8] = br##"<!-- Copyright 2000-2022 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license. -->
<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M8.10584 4.34613L8.25344 4.5H8.46667H13C13.8284 4.5 14.5 5.17157 14.5 6V12.1333C14.5 12.9529 13.932 13.5 13.3667 13.5H2.63333C2.06804 13.5 1.5 12.9529 1.5 12.1333V3.86667C1.5 3.04707 2.06804 2.5 2.63333 2.5H6.1217C6.25792 2.5 6.38824 2.55557 6.48253 2.65387L8.10584 4.34613Z" fill="currentColor"/>
</svg>"##;

const FOLDER_OUTLINE: &[u8] = br##"<!-- Copyright 2000-2022 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license. -->
<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M8.10584 4.34613L8.25344 4.5H8.46667H13C13.8284 4.5 14.5 5.17157 14.5 6V12.1333C14.5 12.9529 13.932 13.5 13.3667 13.5H2.63333C2.06804 13.5 1.5 12.9529 1.5 12.1333V3.86667C1.5 3.04707 2.06804 2.5 2.63333 2.5H6.1217C6.25792 2.5 6.38824 2.55557 6.48253 2.65387L8.10584 4.34613Z" stroke="currentColor"/>
</svg>"##;

/// Rust 文件图标：逐字节取自 IDEA `plugins/intellij-rust/lib/intellij.rustrover.light.base.jar`
/// 的 `icons/expui/rustFile_dark.svg`（单色资产 fill #C77D55，掩模染色）。
#[cfg(test)]
pub(crate) const RUST_FILE: &[u8] =
    include_bytes!("../../crates/keyide-product-idea/assets/icons/rustFile_dark.svg");

/// 资产自带色：文件夹原图的 fill #43454A / stroke #CED0D6，rust 文件原图的 fill #C77D55。
const FOLDER_BODY_COLOR: &str = "#43454A";
const FOLDER_OUTLINE_COLOR: &str = "#CED0D6";
pub(crate) const RUST_FILE_COLOR: &str = "#C77D55";

pub(crate) fn art(hex: &str) -> Hsla {
    try_parse_color(hex).expect("资产自带色必须是合法 hex 字面量")
}

/// 产品文件类型 id → 图标主题逻辑名（产品侧映射；平台文件类型层保持中性）。
pub(crate) fn file_type_icon_key(file_type: &FileType) -> &'static str {
    match file_type.id() {
        "rust" => "rustFile",
        "c" => "c",
        "cpp" => "cpp",
        "header" => "h",
        "text" => "text",
        "json" => "json",
        "markdown" => "markdown",
        "toml" => "toml",
        "yaml" => "yaml",
        "xml" => "xml",
        "shell" => "shell",
        _ => "unknown",
    }
}

/// 当前图标主题下的文件类型图标（逻辑名来自产品图标表）。
pub(crate) fn file_type_icon_for(cx: &App, file_type: &FileType) -> std::sync::Arc<[u8]> {
    theme::icons::icon(cx, file_type_icon_key(file_type))
}

/// 按路径扩展名解析当前图标主题下的文件类型图标（供面板宿主注入文件图标 provider）。
pub(crate) fn file_icon_for_path(cx: &App, path: &std::path::Path) -> std::sync::Arc<[u8]> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    let file_type = match extension.as_deref() {
        Some("rs") => FileType::new("rust"),
        Some("c") => FileType::new("c"),
        Some("cpp" | "cc" | "cxx") => FileType::new("cpp"),
        Some("h" | "hpp" | "hh") => FileType::new("header"),
        Some("json") => FileType::new("json"),
        Some("md" | "markdown") => FileType::new("markdown"),
        Some("toml") => FileType::new("toml"),
        Some("yaml" | "yml") => FileType::new("yaml"),
        Some("xml") => FileType::new("xml"),
        Some("sh" | "bash" | "zsh") => FileType::new("shell"),
        _ => FileType::unknown(),
    };
    file_type_icon_for(cx, &file_type)
}

#[cfg(test)]
pub(crate) fn file_type_icon(file_type: &FileType) -> &'static [u8] {
    match file_type_icon_key(file_type) {
        "rustFile" => RUST_FILE,
        "c" => include_bytes!("../../crates/keyide-product-idea/assets/icons/c_dark.svg"),
        "cpp" => include_bytes!("../../crates/keyide-product-idea/assets/icons/cpp_dark.svg"),
        "h" => include_bytes!("../../crates/keyide-product-idea/assets/icons/h_dark.svg"),
        "text" => include_bytes!("../../crates/keyide-product-idea/assets/icons/text_dark.svg"),
        "json" => include_bytes!("../../crates/keyide-product-idea/assets/icons/json_dark.svg"),
        "markdown" => {
            include_bytes!("../../crates/keyide-product-idea/assets/icons/markdown_dark.svg")
        }
        "toml" => include_bytes!("../../crates/keyide-product-idea/assets/icons/toml_dark.svg"),
        "yaml" => include_bytes!("../../crates/keyide-product-idea/assets/icons/yaml_dark.svg"),
        "xml" => include_bytes!("../../crates/keyide-product-idea/assets/icons/xml_dark.svg"),
        "shell" => include_bytes!("../../crates/keyide-product-idea/assets/icons/shell_dark.svg"),
        _ => include_bytes!("../../crates/keyide-product-idea/assets/icons/unknown_dark.svg"),
    }
}

/// 行内三个水平落点（箭头盒 / 图标盒 / 文字墨迹左缘），都相对面板左缘。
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

/// Project 面板：渲染 `WorkspaceSession.tree` 的真实行。
pub struct ProjectTreePanel {
    facts: PanelFacts,
    focus_handle: FocusHandle,
    tree: Option<Entity<FileTreeState>>,
    editor: Option<Entity<crate::editor_session::EditorSession>>,
    handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    _observe: Option<Subscription>,
}

impl ProjectTreePanel {
    pub(crate) fn new(facts: PanelFacts, cx: &mut Context<Self>) -> Self {
        let tree = crate::workspace_session::tree(cx);
        let editor = crate::workspace_session::editor(cx);
        let handle = crate::workspace_runtime::current_handle(cx);
        let observe = tree
            .as_ref()
            .map(|handle| cx.observe(handle, |_, _, cx| cx.notify()));
        Self {
            facts,
            focus_handle: cx.focus_handle(),
            tree,
            editor,
            handle,
            _observe: observe,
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

    fn visible(&self, cx: &App) -> bool {
        crate::dock::tool_windows::is_visible_in(self.handle.as_ref(), cx, self.facts.name)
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
        // 皮肤层默认给内容加 `.pt_2()`（8 像素），IDEA 的树只有 `Tree.border` 的 4 像素上内缩。
        false
    }
}

impl Render for ProjectTreePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tree = theme::tree(cx).clone();
        let font_size = theme::header(cx).font_size;
        let rows = self
            .tree
            .as_ref()
            .map(|handle| handle.read(cx).visible_rows())
            .unwrap_or_default();
        let tree_handle = self.tree.clone();
        let editor_handle = self.editor.clone();
        let project_handle = self.handle.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .pt(tree.insets.top)
            .children(rows.iter().enumerate().map(|(index, row)| {
                row_element(
                    index,
                    row,
                    &tree,
                    font_size,
                    tree_handle.clone(),
                    editor_handle.clone(),
                    project_handle.clone(),
                    cx,
                )
            }))
    }
}

#[allow(clippy::too_many_arguments)]
fn row_element(
    index: usize,
    row: &TreeRow,
    tree: &Tree,
    font_size: Pixels,
    tree_handle: Option<Entity<FileTreeState>>,
    editor_handle: Option<Entity<crate::editor_session::EditorSession>>,
    project_handle: Option<crate::workspace_runtime::WorkspaceHandle>,
    cx: &App,
) -> impl IntoElement {
    let (chevron_x, icon_x, text_x) = row_lefts(
        &tree.insets,
        tree.indent_step,
        tree.icon_offset,
        tree.text_offset,
        row.depth,
    );
    let box_top = (tree.row_height - tree.chevron_size) / 2.0;

    let path = row.path.clone();
    let is_dir = row.kind == FileKind::Directory;
    let module_id = row.module.clone();
    let tree_for_row = tree_handle.clone();
    let editor_for_row = editor_handle.clone();
    let project_for_row = project_handle.clone();
    let path_for_row = path.clone();
    let mut el = div()
        .id(("tree-row", index))
        .relative()
        .h(tree.row_height)
        .flex_none()
        .test_support()
        .on_click(
            move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                let Some(tree_handle) = tree_for_row.clone() else {
                    return;
                };
                if let Some(module_id) = &module_id {
                    if event.click_count() >= 1 {
                        tree_handle.update(cx, |state, cx| state.toggle_module(module_id, cx));
                    }
                    return;
                }
                tree_handle.update(cx, |state, cx| state.select(&path_for_row, cx));
                if event.click_count() < 2 {
                    return;
                }
                let vfs = project_for_row
                    .as_ref()
                    .map(|handle| handle.project().vfs().clone());
                if is_dir {
                    let Some(vfs) = vfs else {
                        return;
                    };
                    tree_handle.update(cx, |state, cx| {
                        state.toggle_dir(&path_for_row, &vfs, cx);
                    });
                } else {
                    let Some(vfs) = vfs else {
                        return;
                    };
                    let Some(editor) = editor_for_row.clone() else {
                        return;
                    };
                    let error = editor.update(cx, |session, cx| {
                        session.open_file(&path_for_row, &vfs, window, cx).err()
                    });
                    if let Some(error) = error {
                        crate::notifications::warning(
                            window,
                            cx,
                            keyide_platform::notifications::WORKSPACE_GROUP,
                            format!("无法打开文件：{error}"),
                        );
                    }
                }
            },
        );
    if row.selected {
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
    let chevron_svg: Option<std::sync::Arc<[u8]>> = match row.branch {
        TreeBranch::Leaf => None,
        TreeBranch::Collapsed => Some(theme::icons::icon(cx, "chevronRight")),
        TreeBranch::Expanded => Some(theme::icons::icon(cx, "chevronDown")),
    };
    if let Some(svg) = chevron_svg {
        let tint = if row.selected {
            tree.chevron_selected
        } else {
            tree.chevron
        };
        let tree_for_chevron = tree_handle;
        let project_for_chevron = project_handle;
        let path_for_chevron = path.clone();
        let module_for_chevron = row.module.clone();
        el = el.child(
            div()
                .id(("tree-chevron", index))
                .absolute()
                .left(chevron_x)
                .top(box_top)
                .w(tree.chevron_size)
                .h(tree.chevron_size)
                .flex()
                .items_center()
                .justify_center()
                .test_support()
                .on_click(move |_: &ClickEvent, _window: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    let Some(tree_handle) = tree_for_chevron.clone() else {
                        return;
                    };
                    if let Some(module_id) = &module_for_chevron {
                        tree_handle.update(cx, |state, cx| state.toggle_module(module_id, cx));
                        return;
                    }
                    let Some(vfs) = project_for_chevron
                        .as_ref()
                        .map(|handle| handle.project().vfs().clone())
                    else {
                        return;
                    };
                    tree_handle.update(cx, |state, cx| {
                        state.toggle_dir(&path_for_chevron, &vfs, cx);
                    });
                })
                .child(
                    Icon::default()
                        .data(&svg)
                        .with_size(px(f32::from(tree.chevron_size)))
                        .text_color(tint),
                ),
        );
    }
    let icon_size = px(f32::from(tree.icon_size));
    match row.kind {
        FileKind::Directory => {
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
                );
        }
        FileKind::File if row.file_type.id() == "rust" => {
            el = el.child(
                Icon::default()
                    .data(&theme::icons::icon(cx, "rustFile"))
                    .with_size(icon_size)
                    .text_color(art(RUST_FILE_COLOR))
                    .absolute()
                    .left(icon_x)
                    .top(box_top),
            );
        }
        FileKind::File => {
            let bytes = file_type_icon_for(cx, &row.file_type);
            el = el.child(
                img(Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    bytes.to_vec(),
                )))
                .w(icon_size)
                .h(icon_size)
                .absolute()
                .left(icon_x)
                .top(box_top),
            );
        }
    }
    let label_color = if row.selected {
        tree.selected_foreground
    } else {
        tree.foreground
    };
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
                .child(row.label.clone()),
        );
    if let Some(path) = row.path_hint.as_deref() {
        text = text.child(
            div()
                .text_size(font_size)
                .text_color(tree.path_foreground)
                .child(path.to_string()),
        );
    }
    el.child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_layers_share_one_path_geometry() {
        fn path_d(svg: &[u8]) -> Option<&str> {
            let text = std::str::from_utf8(svg).ok()?;
            let start = text.find("d=\"")? + 3;
            let end = start + text[start..].find('"')?;
            Some(&text[start..end])
        }
        let body = path_d(FOLDER_BODY).expect("填充层要有 path");
        let outline = path_d(FOLDER_OUTLINE).expect("描边层要有 path");
        assert_eq!(body, outline);
        let body_text = std::str::from_utf8(FOLDER_BODY).unwrap();
        let outline_text = std::str::from_utf8(FOLDER_OUTLINE).unwrap();
        assert!(!body_text.contains("stroke"));
        assert!(outline_text.contains("stroke=\"currentColor\""));
        assert!(!outline_text.contains("fill=\"#"));
    }

    #[test]
    fn the_folder_layers_match_the_extracted_platform_svg() {
        fn path_d(svg: &[u8]) -> Option<&str> {
            let text = std::str::from_utf8(svg).ok()?;
            let start = text.find("d=\"")? + 3;
            let end = start + text[start..].find('"')?;
            Some(&text[start..end])
        }
        let folder =
            include_bytes!("../../crates/keyide-product-idea/assets/icons/folder_dark.svg");
        let body = path_d(FOLDER_BODY).expect("填充层要有 path");
        let outline = path_d(FOLDER_OUTLINE).expect("描边层要有 path");
        let folder_d = path_d(folder).expect("提取文件要有 path");
        assert_eq!(body, folder_d, "填充层 path 与 folder_dark.svg 不一致");
        assert_eq!(outline, folder_d, "描边层 path 与 folder_dark.svg 不一致");
    }

    #[test]
    fn the_asset_colors_are_parseable_hex() {
        for hex in [FOLDER_BODY_COLOR, FOLDER_OUTLINE_COLOR, RUST_FILE_COLOR] {
            assert!(try_parse_color(hex).is_ok(), "{hex} 解析失败");
        }
    }

    #[test]
    fn row_lefts_follow_the_measured_landing_points() {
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
    fn every_file_type_maps_to_an_extracted_platform_svg() {
        let types = [
            "rust", "c", "cpp", "header", "text", "json", "markdown", "toml", "yaml", "xml",
            "shell", "unknown",
        ];
        let mut seen: Vec<&[u8]> = Vec::new();
        for id in types {
            let file_type = FileType::new(id);
            let svg = file_type_icon(&file_type);
            assert!(
                svg.starts_with(b"<svg") || svg.starts_with(b"<!--"),
                "{id} 不是 SVG"
            );
            assert!(!seen.contains(&svg), "{id} 复用了别的类型图标");
            seen.push(svg);
        }
        assert_eq!(seen.len(), 12);
        // rust 是单色掩模资产；其余类型都含多色或原始色，走 img。
        assert!(
            std::str::from_utf8(RUST_FILE)
                .expect("rust SVG 文本")
                .contains("fill=\"#C77D55\"")
        );
    }
}
