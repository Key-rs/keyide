//! Windows welcome-frame menu sections measured from the native product menu.
//! IDs refer to the same action catalog used by project windows.

use keyide_ui::api::actions::kernel::MainMenuLayout;

use crate::menu_data::MenuItem;

pub(super) fn layout(id: &str, home: bool) -> MainMenuLayout {
    let (width, sections): (f32, &[&[&str]]) = match id {
        "FileMenu" => (289., &[]),
        "EditMenu" => (
            371.,
            &[
                &["$Undo", "$Redo"],
                &["$Cut", "$Copy", "CopyAsPlainText", "$Delete"],
                &[
                    "ToggleFindInSelection",
                    "FindMenuGroup",
                    "FindUsagesMenuGroup",
                ],
                &[
                    "$SelectAll",
                    "EditorAddCaretPerSelectedLine",
                    "EditorSelectWord",
                    "EditorUnSelectWord",
                ],
                &[
                    "EditorToggleCase",
                    "EditorJoinLines",
                    "EditorDuplicate",
                    "FillParagraph",
                    "EditorSortLines",
                    "EditorReverseLines",
                    "EditorTranspose",
                ],
                &[
                    "EditorIndentSelection",
                    "EditorUnindentSelection",
                    "ConvertIndentsGroup",
                ],
                &["EscapeEntities", "EditBookmarksGroup"],
            ],
        ),
        "ViewMenu" => (
            257.,
            &[
                &["ToolWindowsGroup", "ViewAppearanceGroup"],
                &[
                    "QuickImplementations",
                    "ShowSiblings",
                    "QuickTypeDefinition",
                ],
                &[
                    "RecentLocations",
                    "RecentFiles",
                    "RecentChangedFiles",
                    "RecentChanges",
                ],
                &["QuickChangeScheme"],
                &["EditorResetFontSizeGlobal"],
                &["EditorBidiTextDirection"],
            ],
        ),
        "GoToMenu" => (
            315.,
            &[
                &["Back", "Forward"],
                &["SearchEverywhere"],
                &["GotoFile", "GotoText"],
                &["GotoNextError", "GotoPreviousError"],
                &[
                    "EmmetNextEditPoint",
                    "EmmetPreviousEditPoint",
                    "JumpToLastChange",
                    "JumpToNextChange",
                ],
                &["NavigateInFileGroup"],
                &["ShowNavBar"],
                &[
                    "GotoDeclaration",
                    "GotoImplementation",
                    "GotoTypeDeclaration",
                    "GotoSuperMethod",
                    "GotoRelated",
                ],
                &[
                    "FileStructurePopup",
                    "TypeHierarchy",
                    "MethodHierarchy",
                    "CallHierarchy",
                ],
            ],
        ),
        "CodeMenu" => (
            341.,
            &[
                &[
                    "OverrideMethods",
                    "ImplementMethods",
                    "DelegateMethods",
                    "Generate",
                ],
                &["CodeCompletionGroup"],
                &[
                    "InspectCode",
                    "CodeCleanup",
                    "AnalyzeActionsPopup",
                    "Unscramble",
                ],
                &["InsertLiveTemplate", "SaveAsTemplate"],
                &["SurroundWith", "Unwrap"],
                &["FoldingGroup"],
                &[
                    "CommentByLineComment",
                    "CommentByBlockComment",
                    "ReformatCode",
                    "ShowReformatFileDialog",
                    "AutoIndentLines",
                    "OptimizeImports",
                    "RearrangeCode",
                ],
                &[
                    "MoveStatementDown",
                    "MoveStatementUp",
                    "MoveElementLeft",
                    "MoveElementRight",
                    "MoveLineDown",
                    "MoveLineUp",
                ],
                &["GenerateModuleDescriptors", "UpdateCopyright"],
            ],
        ),
        "RefactoringMenu" => (
            269.,
            &[
                &["Refactorings.QuickListPopupAction", "RenameElement"],
                &["CopyElement"],
                &["MigrationMenu"],
            ],
        ),
        "BuildMenu" => (
            225.,
            &[
                &["CompileDirty", "MakeModule", "Compile", "CompileFile"],
                &["CompileProject"],
                &["BuildArtifact"],
            ],
        ),
        "RunMenu" => (
            443.,
            &[
                &[
                    "RunCurrentFile",
                    "DebugCurrentFile",
                    "RunCurrentFileWithCoverage",
                ],
                &[
                    "ChooseRunConfiguration",
                    "ChooseDebugConfiguration",
                    "AttachToProcess",
                    "editRunConfigurations",
                ],
                &[
                    "Stop",
                    "StopBackgroundProcesses",
                    "ShowLiveRunConfigurations",
                ],
                &[
                    "DebuggingActionsGroup",
                    "BreakpointActionsGroup",
                    "ViewBreakpoints",
                ],
                &[
                    "TestHistory",
                    "ImportTestsFromFile",
                    "ManageCoverageReports",
                ],
            ],
        ),
        "ToolsMenu" => (
            255.,
            &[
                &["GenerateJavadoc", "CreateLauncherScript"],
                &[
                    "ServicesMenu",
                    "Markdown.Tools",
                    "ShowPluginLoadingState",
                    "DevKit.Bootstrap",
                    "ToolsXmlGroup",
                ],
            ],
        ),
        "VcsGroups" => (225., &[]),
        "WindowMenu" => (
            289.,
            &[
                &["LayoutsGroup"],
                &[
                    "ActiveToolwindowGroup",
                    "EditorTabsGroup",
                    "Notifications",
                    "BackgroundTasks",
                ],
                &["NextProjectWindow", "PreviousProjectWindow"],
            ],
        ),
        "HelpMenu" => (
            253.,
            &[
                &["GotoAction"],
                &["HelpTopics"],
                &["ShowLearnPanel", "WhatsNewAction"],
                &[
                    "OnlineDocAction",
                    "Help.JetBrainsTV",
                    "Help.KeymapReference",
                ],
                &["ReportProblem", "SendFeedback"],
                &["ShowLog", "CollectZippedLogs", "DumpHeap"],
                &[
                    "HelpDiagnosticTools",
                    "performancePlugin.ShowMemoryDialogAction",
                    "EditCustomProperties",
                    "EditCustomVmOptions",
                    "DeleteOldAppDirs",
                ],
                &["CheckForUpdate", "About"],
            ],
        ),
        _ => return MainMenuLayout::default(),
    };
    MainMenuLayout {
        width: Some(width),
        sections: (home && id != "FileMenu").then_some(sections),
        show_current_window: home && id == "WindowMenu",
    }
}

// Contextual commands shown by the welcome menu but not part of the project
// menu inventory. They are visibly unavailable when there is no editor/project.
pub(super) const CONTEXT_COMMANDS: &[MenuItem] = &[
    MenuItem {
        id: "CopyAsPlainText",
        title: "复制为纯文本",
        shortcut: None,
        icon: None,
    },
    MenuItem {
        id: "EditorIndentSelection",
        title: "缩进选区",
        shortcut: Some("Tab"),
        icon: None,
    },
    MenuItem {
        id: "GotoText",
        title: "文本…",
        shortcut: Some("Ctrl+Alt+Shift+E"),
        icon: None,
    },
    MenuItem {
        id: "DelegateMethods",
        title: "委托方法…",
        shortcut: None,
        icon: None,
    },
    MenuItem {
        id: "RunCurrentFile",
        title: "无法运行当前文件：编辑器未聚焦",
        shortcut: Some("Shift+F10"),
        icon: Some("run"),
    },
    MenuItem {
        id: "DebugCurrentFile",
        title: "无法运行当前文件：编辑器未聚焦",
        shortcut: Some("Shift+F9"),
        icon: Some("debug"),
    },
    MenuItem {
        id: "RunCurrentFileWithCoverage",
        title: "无法运行当前文件：编辑器未聚焦",
        shortcut: None,
        icon: Some("run"),
    },
    MenuItem {
        id: "AttachToProcess",
        title: "附加到进程…",
        shortcut: Some("Ctrl+Alt+F5"),
        icon: Some("debug"),
    },
    MenuItem {
        id: "ImportTestsFromFile",
        title: "从文件导入测试…",
        shortcut: None,
        icon: Some("export"),
    },
    MenuItem {
        id: "ManageCoverageReports",
        title: "管理覆盖率报告…",
        shortcut: Some("Ctrl+Alt+F6"),
        icon: None,
    },
    MenuItem {
        id: "DumpHeap",
        title: "捕获内存快照",
        shortcut: None,
        icon: Some("history"),
    },
];
