//! 由 `tools/extract-light-icons.py` / `tools/rebuild-icon-table.py` 生成：逻辑图标名 → 深/浅字节。
//! 不要手改；重新提取时更新源图标并重跑脚本。

pub struct IconAsset {
    pub key: &'static str,
    pub dark: &'static [u8],
    pub light: Option<&'static [u8]>,
}

pub const ICON_TABLE: &[IconAsset] = &[
    IconAsset {
        key: "CMakeToolWindow@20x20",
        dark: include_bytes!("../assets/icons/CMakeToolWindow@20x20_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "arrowRight@14x14",
        dark: include_bytes!("../assets/icons/arrowRight@14x14_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/arrowRight@14x14.svg")),
    },
    IconAsset {
        key: "back",
        dark: include_bytes!("../assets/icons/back_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/back.svg")),
    },
    IconAsset {
        key: "breakpoint",
        dark: include_bytes!("../assets/icons/breakpoint.svg"),
        light: None,
    },
    IconAsset {
        key: "build@20x20",
        dark: include_bytes!("../assets/icons/build@20x20_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/build@20x20.svg")),
    },
    IconAsset {
        key: "build",
        dark: include_bytes!("../assets/icons/build_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/build.svg")),
    },
    IconAsset {
        key: "c",
        dark: include_bytes!("../assets/icons/c_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/c.svg")),
    },
    IconAsset {
        key: "changelist",
        dark: include_bytes!("../assets/icons/changelist_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/changelist.svg")),
    },
    IconAsset {
        key: "changes",
        dark: include_bytes!("../assets/icons/changes_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/changes.svg")),
    },
    IconAsset {
        key: "checked",
        dark: include_bytes!("../assets/icons/checked_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/checked.svg")),
    },
    IconAsset {
        key: "chevronDown",
        dark: include_bytes!("../assets/icons/chevronDown_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/chevronDown.svg")),
    },
    IconAsset {
        key: "chevronRight",
        dark: include_bytes!("../assets/icons/chevronRight_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/chevronRight.svg")),
    },
    IconAsset {
        key: "closeSmall",
        dark: include_bytes!("../assets/icons/closeSmall_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/closeSmall.svg")),
    },
    IconAsset {
        key: "close",
        dark: include_bytes!("../assets/icons/close_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/close.svg")),
    },
    IconAsset {
        key: "commit@20x20",
        dark: include_bytes!("../assets/icons/commit@20x20_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/commit@20x20.svg")),
    },
    IconAsset {
        key: "copy",
        dark: include_bytes!("../assets/icons/copy_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/copy.svg")),
    },
    IconAsset {
        key: "cpp",
        dark: include_bytes!("../assets/icons/cpp_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/cpp.svg")),
    },
    IconAsset {
        key: "cut",
        dark: include_bytes!("../assets/icons/cut_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/cut.svg")),
    },
    IconAsset {
        key: "database",
        dark: include_bytes!("../assets/icons/database_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "debug",
        dark: include_bytes!("../assets/icons/debug_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/debug.svg")),
    },
    IconAsset {
        key: "delete",
        dark: include_bytes!("../assets/icons/delete_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/delete.svg")),
    },
    IconAsset {
        key: "diff",
        dark: include_bytes!("../assets/icons/diff_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/diff.svg")),
    },
    IconAsset {
        key: "export",
        dark: include_bytes!("../assets/icons/export_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/export.svg")),
    },
    IconAsset {
        key: "folder",
        dark: include_bytes!("../assets/icons/folder_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/folder.svg")),
    },
    IconAsset {
        key: "forward",
        dark: include_bytes!("../assets/icons/forward_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/forward.svg")),
    },
    IconAsset {
        key: "gitAdd",
        dark: include_bytes!("../assets/icons/gitAdd_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitAdd.svg")),
    },
    IconAsset {
        key: "gitAnnotate",
        dark: include_bytes!("../assets/icons/gitAnnotate_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitAnnotate.svg")),
    },
    IconAsset {
        key: "gitBranch",
        dark: include_bytes!("../assets/icons/gitBranch_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitBranch.svg")),
    },
    IconAsset {
        key: "gitClone",
        dark: include_bytes!("../assets/icons/gitClone_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitClone.svg")),
    },
    IconAsset {
        key: "gitCommit",
        dark: include_bytes!("../assets/icons/gitCommit_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitCommit.svg")),
    },
    IconAsset {
        key: "gitFetch",
        dark: include_bytes!("../assets/icons/gitFetch_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitFetch.svg")),
    },
    IconAsset {
        key: "gitGithub",
        dark: include_bytes!("../assets/icons/gitGithub_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitGithub.svg")),
    },
    IconAsset {
        key: "gitGitlab",
        dark: include_bytes!("../assets/icons/gitGitlab_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitGitlab.svg")),
    },
    IconAsset {
        key: "gitLog",
        dark: include_bytes!("../assets/icons/gitLog_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitLog.svg")),
    },
    IconAsset {
        key: "gitMerge",
        dark: include_bytes!("../assets/icons/gitMerge_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitMerge.svg")),
    },
    IconAsset {
        key: "gitPatch",
        dark: include_bytes!("../assets/icons/gitPatch_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitPatch.svg")),
    },
    IconAsset {
        key: "gitPush",
        dark: include_bytes!("../assets/icons/gitPush_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitPush.svg")),
    },
    IconAsset {
        key: "gitRemove",
        dark: include_bytes!("../assets/icons/gitRemove_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitRemove.svg")),
    },
    IconAsset {
        key: "gitRollback",
        dark: include_bytes!("../assets/icons/gitRollback_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitRollback.svg")),
    },
    IconAsset {
        key: "gitStash",
        dark: include_bytes!("../assets/icons/gitStash_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitStash.svg")),
    },
    IconAsset {
        key: "gitTag",
        dark: include_bytes!("../assets/icons/gitTag_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitTag.svg")),
    },
    IconAsset {
        key: "gitUpdate",
        dark: include_bytes!("../assets/icons/gitUpdate_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitUpdate.svg")),
    },
    IconAsset {
        key: "gitWorktree",
        dark: include_bytes!("../assets/icons/gitWorktree_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/gitWorktree.svg")),
    },
    IconAsset {
        key: "h",
        dark: include_bytes!("../assets/icons/h_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/h.svg")),
    },
    IconAsset {
        key: "help",
        dark: include_bytes!("../assets/icons/help_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/help.svg")),
    },
    IconAsset {
        key: "history",
        dark: include_bytes!("../assets/icons/history_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/history.svg")),
    },
    IconAsset {
        key: "home",
        dark: include_bytes!("../assets/icons/home_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/home.svg")),
    },
    IconAsset {
        key: "json",
        dark: include_bytes!("../assets/icons/json_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/json.svg")),
    },
    IconAsset {
        key: "lineComment",
        dark: include_bytes!("../assets/icons/lineComment.svg"),
        light: None,
    },
    IconAsset {
        key: "markdown",
        dark: include_bytes!("../assets/icons/markdown_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/markdown.svg")),
    },
    IconAsset {
        key: "maximize",
        dark: include_bytes!("../assets/icons/maximize_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/maximize.svg")),
    },
    IconAsset {
        key: "menuOpen",
        dark: include_bytes!("../assets/icons/menuOpen_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/menuOpen.svg")),
    },
    IconAsset {
        key: "menuPlugins",
        dark: include_bytes!("../assets/icons/menuPlugins_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/menuPlugins.svg")),
    },
    IconAsset {
        key: "menuProjectStructure",
        dark: include_bytes!("../assets/icons/menuProjectStructure_dark.svg"),
        light: Some(include_bytes!(
            "../assets/icons/light/menuProjectStructure.svg"
        )),
    },
    IconAsset {
        key: "menuSaveAll",
        dark: include_bytes!("../assets/icons/menuSaveAll_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/menuSaveAll.svg")),
    },
    IconAsset {
        key: "menuSearch",
        dark: include_bytes!("../assets/icons/menuSearch_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/menuSearch.svg")),
    },
    IconAsset {
        key: "menuSettings",
        dark: include_bytes!("../assets/icons/menuSettings_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/menuSettings.svg")),
    },
    IconAsset {
        key: "minimize",
        dark: include_bytes!("../assets/icons/minimize_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/minimize.svg")),
    },
    IconAsset {
        key: "moreVertical",
        dark: include_bytes!("../assets/icons/moreVertical_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/moreVertical.svg")),
    },
    IconAsset {
        key: "newChat",
        dark: include_bytes!("../assets/icons/newChat_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "nextOccurence",
        dark: include_bytes!("../assets/icons/nextOccurence_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/nextOccurence.svg")),
    },
    IconAsset {
        key: "notifications@20x20",
        dark: include_bytes!("../assets/icons/notifications@20x20_dark.svg"),
        light: Some(include_bytes!(
            "../assets/icons/light/notifications@20x20.svg"
        )),
    },
    IconAsset {
        key: "paste",
        dark: include_bytes!("../assets/icons/paste_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/paste.svg")),
    },
    IconAsset {
        key: "pinSelected",
        dark: include_bytes!("../assets/icons/pinSelected_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/pinSelected.svg")),
    },
    IconAsset {
        key: "pin",
        dark: include_bytes!("../assets/icons/pin_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/pin.svg")),
    },
    IconAsset {
        key: "previousOccurence",
        dark: include_bytes!("../assets/icons/previousOccurence_dark.svg"),
        light: Some(include_bytes!(
            "../assets/icons/light/previousOccurence.svg"
        )),
    },
    IconAsset {
        key: "print",
        dark: include_bytes!("../assets/icons/print_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/print.svg")),
    },
    IconAsset {
        key: "problems@20x20",
        dark: include_bytes!("../assets/icons/problems@20x20_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/problems@20x20.svg")),
    },
    IconAsset {
        key: "project@20x20",
        dark: include_bytes!("../assets/icons/project@20x20_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/project@20x20.svg")),
    },
    IconAsset {
        key: "pullRequests",
        dark: include_bytes!("../assets/icons/pullRequests_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "pythonConsoleToolWindow@20x20",
        dark: include_bytes!("../assets/icons/pythonConsoleToolWindow@20x20_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "rebuild",
        dark: include_bytes!("../assets/icons/rebuild.svg"),
        light: None,
    },
    IconAsset {
        key: "redo",
        dark: include_bytes!("../assets/icons/redo_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/redo.svg")),
    },
    IconAsset {
        key: "reformat",
        dark: include_bytes!("../assets/icons/reformat.svg"),
        light: None,
    },
    IconAsset {
        key: "refresh",
        dark: include_bytes!("../assets/icons/refresh_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/refresh.svg")),
    },
    IconAsset {
        key: "rerun",
        dark: include_bytes!("../assets/icons/rerun_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/rerun.svg")),
    },
    IconAsset {
        key: "restore",
        dark: include_bytes!("../assets/icons/restore_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/restore.svg")),
    },
    IconAsset {
        key: "revert",
        dark: include_bytes!("../assets/icons/revert_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/revert.svg")),
    },
    IconAsset {
        key: "runAnything",
        dark: include_bytes!("../assets/icons/runAnything_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/runAnything.svg")),
    },
    IconAsset {
        key: "run",
        dark: include_bytes!("../assets/icons/run_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/run.svg")),
    },
    IconAsset {
        key: "rust@20x20",
        dark: include_bytes!("../assets/icons/rust@20x20_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "rustFile",
        dark: include_bytes!("../assets/icons/rustFile_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/rustFile.svg")),
    },
    IconAsset {
        key: "search@20x20",
        dark: include_bytes!("../assets/icons/search@20x20_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/search@20x20.svg")),
    },
    IconAsset {
        key: "settings@20x20",
        dark: include_bytes!("../assets/icons/settings@20x20_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/settings@20x20.svg")),
    },
    IconAsset {
        key: "settings",
        dark: include_bytes!("../assets/icons/settings_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/settings.svg")),
    },
    IconAsset {
        key: "shell",
        dark: include_bytes!("../assets/icons/shell_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/shell.svg")),
    },
    IconAsset {
        key: "sideBySide",
        dark: include_bytes!("../assets/icons/sideBySide_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/sideBySide.svg")),
    },
    IconAsset {
        key: "statusDisabled",
        dark: include_bytes!("../assets/icons/statusDisabled_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "stop",
        dark: include_bytes!("../assets/icons/stop_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/stop.svg")),
    },
    IconAsset {
        key: "structure@20x20",
        dark: include_bytes!("../assets/icons/structure@20x20_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/structure@20x20.svg")),
    },
    IconAsset {
        key: "success",
        dark: include_bytes!("../assets/icons/success_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/success.svg")),
    },
    IconAsset {
        key: "terminal@20x20",
        dark: include_bytes!("../assets/icons/terminal@20x20_dark.svg"),
        light: None,
    },
    IconAsset {
        key: "text",
        dark: include_bytes!("../assets/icons/text_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/text.svg")),
    },
    IconAsset {
        key: "toml",
        dark: include_bytes!("../assets/icons/toml_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/toml.svg")),
    },
    IconAsset {
        key: "undo",
        dark: include_bytes!("../assets/icons/undo_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/undo.svg")),
    },
    IconAsset {
        key: "unified",
        dark: include_bytes!("../assets/icons/unified_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/unified.svg")),
    },
    IconAsset {
        key: "unknown",
        dark: include_bytes!("../assets/icons/unknown_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/unknown.svg")),
    },
    IconAsset {
        key: "vcs",
        dark: include_bytes!("../assets/icons/vcs_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/vcs.svg")),
    },
    IconAsset {
        key: "windowsMenu@20x20",
        dark: include_bytes!("../assets/icons/windowsMenu@20x20_dark.svg"),
        light: Some(include_bytes!(
            "../assets/icons/light/windowsMenu@20x20.svg"
        )),
    },
    IconAsset {
        key: "xml",
        dark: include_bytes!("../assets/icons/xml_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/xml.svg")),
    },
    IconAsset {
        key: "yaml",
        dark: include_bytes!("../assets/icons/yaml_dark.svg"),
        light: Some(include_bytes!("../assets/icons/light/yaml.svg")),
    },
];
