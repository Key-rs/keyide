//! 由 `tools/extract-light-icons.py` 生成：逻辑图标名 → 深/浅字节。
//! 不要手改；重新提取时更新源图标并重跑脚本。

pub(crate) struct IconAsset {
    pub(crate) key: &'static str,
    pub(crate) dark: &'static [u8],
    pub(crate) light: Option<&'static [u8]>,
}

pub(crate) const ICON_TABLE: &[IconAsset] = &[
    IconAsset {
        key: "CMakeToolWindow@20x20",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/CMakeToolWindow@20x20_dark.svg"
        ),
        light: None,
    },
    IconAsset {
        key: "arrowRight@14x14",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/arrowRight@14x14_dark.svg"
        ),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/arrowRight@14x14.svg"
        )),
    },
    IconAsset {
        key: "back",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/back_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/back.svg"
        )),
    },
    IconAsset {
        key: "build@20x20",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/build@20x20_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/build@20x20.svg"
        )),
    },
    IconAsset {
        key: "build",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/build_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/build.svg"
        )),
    },
    IconAsset {
        key: "c",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/c_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/c.svg"
        )),
    },
    IconAsset {
        key: "changelist",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/changelist_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/changelist.svg"
        )),
    },
    IconAsset {
        key: "changes",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/changes_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/changes.svg"
        )),
    },
    IconAsset {
        key: "checked",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/checked_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/checked.svg"
        )),
    },
    IconAsset {
        key: "chevronDown",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/chevronDown_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/chevronDown.svg"
        )),
    },
    IconAsset {
        key: "chevronRight",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/chevronRight_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/chevronRight.svg"
        )),
    },
    IconAsset {
        key: "closeSmall",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/closeSmall_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/closeSmall.svg"
        )),
    },
    IconAsset {
        key: "close",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/close_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/close.svg"
        )),
    },
    IconAsset {
        key: "commit@20x20",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/commit@20x20_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/commit@20x20.svg"
        )),
    },
    IconAsset {
        key: "cpp",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/cpp_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/cpp.svg"
        )),
    },
    IconAsset {
        key: "database",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/database_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "debug",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/debug_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/debug.svg"
        )),
    },
    IconAsset {
        key: "diff",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/diff_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/diff.svg"
        )),
    },
    IconAsset {
        key: "folder",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/folder_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/folder.svg"
        )),
    },
    IconAsset {
        key: "forward",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/forward_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/forward.svg"
        )),
    },
    IconAsset {
        key: "h",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/h_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/h.svg"
        )),
    },
    IconAsset {
        key: "help",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/help_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/help.svg"
        )),
    },
    IconAsset {
        key: "history",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/history_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/history.svg"
        )),
    },
    IconAsset {
        key: "home",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/home_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/home.svg"
        )),
    },
    IconAsset {
        key: "json",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/json_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/json.svg"
        )),
    },
    IconAsset {
        key: "markdown",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/markdown_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/markdown.svg"
        )),
    },
    IconAsset {
        key: "maximize",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/maximize_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/maximize.svg"
        )),
    },
    IconAsset {
        key: "minimize",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/minimize_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/minimize.svg"
        )),
    },
    IconAsset {
        key: "moreVertical",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/moreVertical_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/moreVertical.svg"
        )),
    },
    IconAsset {
        key: "newChat",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/newChat_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "nextOccurence",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/nextOccurence_dark.svg"
        ),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/nextOccurence.svg"
        )),
    },
    IconAsset {
        key: "notifications@20x20",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/notifications@20x20_dark.svg"
        ),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/notifications@20x20.svg"
        )),
    },
    IconAsset {
        key: "pinSelected",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/pinSelected_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/pinSelected.svg"
        )),
    },
    IconAsset {
        key: "pin",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/pin_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/pin.svg"
        )),
    },
    IconAsset {
        key: "previousOccurence",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/previousOccurence_dark.svg"
        ),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/previousOccurence.svg"
        )),
    },
    IconAsset {
        key: "problems@20x20",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/problems@20x20_dark.svg"
        ),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/problems@20x20.svg"
        )),
    },
    IconAsset {
        key: "project@20x20",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/project@20x20_dark.svg"
        ),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/project@20x20.svg"
        )),
    },
    IconAsset {
        key: "pullRequests",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/pullRequests_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "pythonConsoleToolWindow@20x20",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/pythonConsoleToolWindow@20x20_dark.svg"
        ),
        light: None,
    },
    IconAsset {
        key: "refresh",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/refresh_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/refresh.svg"
        )),
    },
    IconAsset {
        key: "rerun",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/rerun_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/rerun.svg"
        )),
    },
    IconAsset {
        key: "restore",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/restore_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/restore.svg"
        )),
    },
    IconAsset {
        key: "revert",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/revert_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/revert.svg"
        )),
    },
    IconAsset {
        key: "runAnything",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/runAnything_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/runAnything.svg"
        )),
    },
    IconAsset {
        key: "run",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/run_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/run.svg"
        )),
    },
    IconAsset {
        key: "rust@20x20",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/rust@20x20_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "rustFile",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/rustFile_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/rustFile.svg"
        )),
    },
    IconAsset {
        key: "search@20x20",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/search@20x20_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/search@20x20.svg"
        )),
    },
    IconAsset {
        key: "settings@20x20",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/settings@20x20_dark.svg"
        ),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/settings@20x20.svg"
        )),
    },
    IconAsset {
        key: "settings",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/settings_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/settings.svg"
        )),
    },
    IconAsset {
        key: "shell",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/shell_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/shell.svg"
        )),
    },
    IconAsset {
        key: "sideBySide",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/sideBySide_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/sideBySide.svg"
        )),
    },
    IconAsset {
        key: "statusDisabled",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/statusDisabled_dark.svg"
        ),
        light: None,
    },
    IconAsset {
        key: "stop",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/stop_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/stop.svg"
        )),
    },
    IconAsset {
        key: "structure@20x20",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/structure@20x20_dark.svg"
        ),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/structure@20x20.svg"
        )),
    },
    IconAsset {
        key: "success",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/success_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/success.svg"
        )),
    },
    IconAsset {
        key: "terminal@20x20",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/terminal@20x20_dark.svg"
        ),
        light: None,
    },
    IconAsset {
        key: "text",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/text_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/text.svg"
        )),
    },
    IconAsset {
        key: "toml",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/toml_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/toml.svg"
        )),
    },
    IconAsset {
        key: "unified",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/unified_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/unified.svg"
        )),
    },
    IconAsset {
        key: "unknown",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/unknown_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/unknown.svg"
        )),
    },
    IconAsset {
        key: "vcs",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/vcs_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/vcs.svg"
        )),
    },
    IconAsset {
        key: "windowsMenu@20x20",
        dark: include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/windowsMenu@20x20_dark.svg"
        ),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/windowsMenu@20x20.svg"
        )),
    },
    IconAsset {
        key: "xml",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/xml_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/xml.svg"
        )),
    },
    IconAsset {
        key: "yaml",
        dark: include_bytes!("../../crates/keyide-product-idea/assets/icons/yaml_dark.svg"),
        light: Some(include_bytes!(
            "../../crates/keyide-product-idea/assets/icons/light/yaml.svg"
        )),
    },
];
