//! 通用语言层查询辅助（F-9）：语言/文件类型注册表解析与初始语法快照。
//!
//! 平台默认注册表为空；语言、文件类型与语法 grammar 由产品/语言包经扩展点与
//! `SyntaxRegistry` 注入，本模块只做通用查询与降级。

use std::path::Path;

use gpui_kit::App;
use keyide_platform::file_types::FileTypeRegistry;
use keyide_platform::language::{
    LanguageDescriptor, LanguageRegistry, SyntaxEngine, SyntaxError, SyntaxSnapshot,
};

use crate::host;

pub fn registry(cx: &App) -> LanguageRegistry {
    host::current_application(cx)
        .and_then(|application| application.services().get::<LanguageRegistry>())
        .map(|registry| (*registry).clone())
        .unwrap_or_default()
}

pub fn file_types(cx: &App) -> FileTypeRegistry {
    host::current_application(cx)
        .and_then(|application| application.services().get::<FileTypeRegistry>())
        .map(|registry| (*registry).clone())
        .unwrap_or_default()
}

pub fn descriptor_for_path(cx: &App, path: &Path) -> Option<LanguageDescriptor> {
    registry(cx).descriptor_for_path_with_file_types(path, &file_types(cx))
}

/// 初始语法快照：语法引擎不可用/解析失败时退回空快照并记录告警。
pub fn initial_snapshot(language_id: Option<&str>, text: &str) -> SyntaxSnapshot {
    let Some(language_id) = language_id else {
        return SyntaxSnapshot::empty("");
    };
    match SyntaxEngine::parse(language_id, text) {
        Ok(snapshot) => snapshot,
        Err(SyntaxError::UnsupportedLanguage(_)) => SyntaxSnapshot::empty(language_id),
        Err(err) => {
            keyide_platform::debug_log::warn(format!("语法解析暂不可用（{language_id}）: {err}"));
            SyntaxSnapshot::empty(language_id)
        }
    }
}

pub use keyide_platform::language::{
    MAX_SYNTAX_FILE_BYTES, MAX_SYNTAX_LINE_BYTES, byte_offset_to_line_column,
    line_column_to_byte_offset, line_column_to_char_column, syntax_within_budget,
    within_syntax_budget,
};
