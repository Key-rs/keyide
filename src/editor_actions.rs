//! 编辑区产品动作（INF-P1.3c）：重命名、参数信息与高亮用法。

use gpui_kit::Action;

/// `Shift+F6`：重命名光标处符号（`prepareRename` + `rename` + 跨文件编辑）。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = editor, no_json)]
pub struct RenameSymbolAction;

/// `Ctrl+P`：显示光标处函数/方法的参数信息。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = editor, no_json)]
pub struct ShowParameterInfoAction;

/// `Ctrl+Shift+F7`：在文件中高亮当前符号的用法。
#[derive(Action, Clone, Copy, Debug, PartialEq, Eq)]
#[action(namespace = editor, no_json)]
pub struct HighlightUsagesInFileAction;
