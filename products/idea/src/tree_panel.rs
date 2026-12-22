//! 项目树面板数据投影服务（UIF-7 阶段 3aa）：把根包 FileTreeState/EditorSession/图标资产
//! 投影为 `keyide_ui::api::panels::tree::ProjectTreePanelService` 行视图与点击回调。

use std::path::Path;
use std::sync::Arc;

use keyide_platform::vfs::{FileKind, FileType};
use keyide_ui::api::kit::component::try_parse_color;
use keyide_ui::api::kit::{App, AppContext as _, Entity, Hsla};
use keyide_ui::api::panels::tree::{
    ProjectTreePanelService, TreeBranchView, TreeIconView, TreeRowView,
};
use keyide_ui::api::panels::{PanelDataSignal, register_named_panel_service};

use keyide_ui::api::editor::session::EditorSession;
use keyide_ui::api::runtime::file_tree::{FileTreeState, TreeBranch};

pub const FOLDER_BODY: &[u8] = br##"<!-- Copyright 2000-2022 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license. -->
<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M8.10584 4.34613L8.25344 4.5H8.46667H13C13.8284 4.5 14.5 5.17157 14.5 6V12.1333C14.5 12.9529 13.932 13.5 13.3667 13.5H2.63333C2.06804 13.5 1.5 12.9529 1.5 12.1333V3.86667C1.5 3.04707 2.06804 2.5 2.63333 2.5H6.1217C6.25792 2.5 6.38824 2.55557 6.48253 2.65387L8.10584 4.34613Z" fill="currentColor"/>
</svg>"##;

pub const FOLDER_OUTLINE: &[u8] = br##"<!-- Copyright 2000-2022 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license. -->
<svg width="16" height="16" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
<path d="M8.10584 4.34613L8.25344 4.5H8.46667H13C13.8284 4.5 14.5 5.17157 14.5 6V12.1333C14.5 12.9529 13.932 13.5 13.3667 13.5H2.63333C2.06804 13.5 1.5 12.9529 1.5 12.1333V3.86667C1.5 3.04707 2.06804 2.5 2.63333 2.5H6.1217C6.25792 2.5 6.38824 2.55557 6.48253 2.65387L8.10584 4.34613Z" stroke="currentColor"/>
</svg>"##;

#[doc(hidden)]
pub const RUST_FILE: &[u8] = include_bytes!("../assets/icons/rustFile_dark.svg");

pub const FOLDER_BODY_COLOR: &str = "#43454A";
pub const FOLDER_OUTLINE_COLOR: &str = "#CED0D6";
pub const RUST_FILE_COLOR: &str = "#C77D55";

pub fn art(hex: &str) -> Hsla {
    try_parse_color(hex).expect("资产自带色必须是合法 hex 字面量")
}

/// 产品文件类型 id → 图标主题逻辑名。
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

/// 当前图标主题下的文件类型图标。
pub fn file_type_icon_for(cx: &App, file_type: &FileType) -> Arc<[u8]> {
    crate::icons::icon(cx, file_type_icon_key(file_type))
}

/// 按路径扩展名解析当前图标主题下的文件类型图标（供面板宿主注入文件图标 provider）。
pub fn file_icon_for_path(cx: &App, path: &Path) -> Arc<[u8]> {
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

/// 按路径解析文件图标着色（当前仅参考产品的源文件按品牌色渲染）。
pub fn file_color_for_path(path: &Path) -> Option<Hsla> {
    (path.extension().and_then(|ext| ext.to_str()) == Some("rs")).then(|| art(RUST_FILE_COLOR))
}

#[doc(hidden)]
pub fn file_type_icon(file_type: &FileType) -> &'static [u8] {
    match file_type_icon_key(file_type) {
        "rustFile" => RUST_FILE,
        "c" => include_bytes!("../assets/icons/c_dark.svg"),
        "cpp" => include_bytes!("../assets/icons/cpp_dark.svg"),
        "h" => include_bytes!("../assets/icons/h_dark.svg"),
        "text" => include_bytes!("../assets/icons/text_dark.svg"),
        "json" => include_bytes!("../assets/icons/json_dark.svg"),
        "markdown" => {
            include_bytes!("../assets/icons/markdown_dark.svg")
        }
        "toml" => include_bytes!("../assets/icons/toml_dark.svg"),
        "yaml" => include_bytes!("../assets/icons/yaml_dark.svg"),
        "xml" => include_bytes!("../assets/icons/xml_dark.svg"),
        "shell" => include_bytes!("../assets/icons/shell_dark.svg"),
        _ => include_bytes!("../assets/icons/unknown_dark.svg"),
    }
}

pub fn install(cx: &mut App, tree: Entity<FileTreeState>, editor: Option<Entity<EditorSession>>) {
    let signal = cx.new(|cx| {
        let mut signal = PanelDataSignal::new();
        let subscription = cx.observe(&tree, |signal: &mut PanelDataSignal, _, cx| {
            signal.notify(cx)
        });
        signal.hold(subscription);
        signal
    });
    let tree_for_snapshot = tree.clone();
    let tree_for_row = tree.clone();
    let tree_for_chevron = tree.clone();
    let project_handle = keyide_ui::api::runtime::window::active_handle::<
        keyide_ui::api::runtime::workspace::WorkspaceRuntime,
    >(cx);
    let project_for_row = project_handle.clone();
    let editor_for_row = editor;
    register_named_panel_service(
        cx,
        "project",
        ProjectTreePanelService::new(
            move |cx| snapshot(cx, &tree_for_snapshot),
            move |window, cx, row, clicks| {
                if let Some(module_id) = &row.module {
                    tree_for_row.update(cx, |state, cx| state.toggle_module(module_id, cx));
                    return;
                }
                tree_for_row.update(cx, |state, cx| state.select(&row.path, cx));
                if clicks < 2 {
                    return;
                }
                let vfs = project_for_row
                    .as_ref()
                    .map(|handle| handle.project().vfs().clone())
                    .or_else(|| {
                        keyide_ui::api::runtime::window::active_handle::<
                            keyide_ui::api::runtime::workspace::WorkspaceRuntime,
                        >(cx)
                        .map(|handle| handle.project())
                        .map(|project| project.vfs().clone())
                    });
                if row.is_dir {
                    let Some(vfs) = vfs else {
                        return;
                    };
                    tree_for_row.update(cx, |state, cx| state.toggle_dir(&row.path, &vfs, cx));
                } else {
                    let (Some(vfs), Some(editor)) = (vfs, editor_for_row.clone()) else {
                        return;
                    };
                    let error = editor.update(cx, |session, cx| {
                        session.open_file(&row.path, &vfs, window, cx).err()
                    });
                    if let Some(error) = error {
                        keyide_ui::api::notifications::warning(
                            window,
                            cx,
                            keyide_platform::notifications::WORKSPACE_GROUP,
                            format!("无法打开文件：{error}"),
                        );
                    }
                }
            },
            move |window, cx, path, module| {
                if let Some(module_id) = module {
                    tree_for_chevron.update(cx, |state, cx| state.toggle_module(module_id, cx));
                    return;
                }
                let vfs = project_handle
                    .as_ref()
                    .map(|handle| handle.project().vfs().clone())
                    .or_else(|| {
                        keyide_ui::api::runtime::window::active_handle::<
                            keyide_ui::api::runtime::workspace::WorkspaceRuntime,
                        >(cx)
                        .map(|handle| handle.project())
                        .map(|project| project.vfs().clone())
                    });
                let Some(vfs) = vfs else {
                    return;
                };
                let _ = window;
                tree_for_chevron.update(cx, |state, cx| state.toggle_dir(path, &vfs, cx));
            },
            signal,
        ),
    );
}

fn snapshot(cx: &App, tree: &Entity<FileTreeState>) -> Vec<TreeRowView> {
    tree.read(cx)
        .visible_rows()
        .into_iter()
        .map(|row| {
            let icon = match row.kind {
                FileKind::Directory => TreeIconView::Directory {
                    body: Arc::from(FOLDER_BODY),
                    body_color: art(FOLDER_BODY_COLOR),
                    outline: Arc::from(FOLDER_OUTLINE),
                    outline_color: art(FOLDER_OUTLINE_COLOR),
                },
                FileKind::File if row.file_type.id() == "rust" => TreeIconView::TintedFile {
                    bytes: crate::icons::icon(cx, "rustFile"),
                    color: art(RUST_FILE_COLOR),
                },
                FileKind::File => TreeIconView::File {
                    bytes: file_type_icon_for(cx, &row.file_type),
                },
            };
            TreeRowView {
                path: row.path,
                label: row.label,
                depth: row.depth,
                branch: match row.branch {
                    TreeBranch::Leaf => TreeBranchView::Leaf,
                    TreeBranch::Collapsed => TreeBranchView::Collapsed,
                    TreeBranch::Expanded => TreeBranchView::Expanded,
                },
                selected: row.selected,
                path_hint: row.path_hint,
                module: row.module,
                icon,
                is_dir: row.kind == FileKind::Directory,
            }
        })
        .collect()
}
