//! 产品语言适配薄层：LSP 客户端身份、编译数据库参数策略与语言运行时选项。

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use keyide_platform::application::Project;
use keyide_platform::language::{
    JsonSchemaLanguageService, LanguageClientInfo, LanguageServerConfig, LanguageService,
};
use keyide_ui::api::runtime::language::LanguageRuntimeOptions;

/// 产品 LSP 客户端身份（平台 `clientInfo` 由产品注入，不硬编码进平台层）。
pub fn language_client_info() -> LanguageClientInfo {
    LanguageClientInfo::new("keyide").with_version(env!("CARGO_PKG_VERSION"))
}

/// 产品编译数据库参数策略：对 C/C++ 语言服务器追加 clangd 编译数据库目录参数。
pub fn apply_compile_commands_dir(
    config: &mut LanguageServerConfig,
    language_id: &str,
    dir: Option<&Path>,
) {
    if !matches!(language_id, "c" | "cpp") {
        return;
    }
    let Some(dir) = dir else {
        return;
    };
    if config
        .args
        .iter()
        .any(|arg| arg.starts_with("--compile-commands-dir="))
    {
        return;
    }
    config
        .args
        .push(format!("--compile-commands-dir={}", dir.display()));
}

/// 产品内置语言服务：为 JSON 文档注入本地 JSON Schema 校验（映射来自项目设置）。
pub fn builtin_language_service(
    language_id: &str,
    project: &Project,
) -> Option<Arc<dyn LanguageService>> {
    if language_id != "json" {
        return None;
    }
    let mappings = project
        .settings_service()
        .get_raw(keyide_platform::product_settings_key_prefix!(
            "language.json-schema.mappings"
        ))
        .unwrap_or(keyide_platform::serde_json::Value::Null);
    Some(Arc::new(JsonSchemaLanguageService::new(
        project.root().map(Path::to_path_buf),
        &mappings,
    )))
}

/// 产品语言运行时选项（语言包约定/客户端身份/编译数据库参数留在此，不污染通用层）。
pub fn product_options() -> LanguageRuntimeOptions {
    LanguageRuntimeOptions {
        compile_commands_artifact: crate::product_conventions::COMPILE_COMMANDS_ARTIFACT_ID
            .to_string(),
        client_info: language_client_info(),
        compile_commands_languages: vec!["c".to_string(), "cpp".to_string()],
        compile_commands_arg: Rc::new(|dir: &Path| {
            format!("--compile-commands-dir={}", dir.display())
        }),
        builtin_language_service: Some(Rc::new(builtin_language_service)),
    }
}
