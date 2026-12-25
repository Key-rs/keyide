//! 产品语言适配薄层：LSP 客户端身份、编译数据库参数策略与语言运行时选项。

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use keyide_platform::application::Project;
use keyide_platform::language::{
    GraziLanguageService, JsonSchemaLanguageService, LanguageClientInfo, LanguageServerConfig,
    LanguageService, merge_language_services,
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

/// IDEA `editor.grazi` Scope 页签支持的语言及其文本提取方式。
fn supports_grazi_language(language_id: &str) -> bool {
    matches!(
        language_id,
        "json" | "toml" | "yaml" | "properties" | "xml" | "html" | "markdown" | "text" | "java"
    )
}

fn grazi_languages() -> keyide_platform::serde_json::Value {
    use keyide_platform::serde_json::json;
    json!({
        "json": {"line": ["//"], "block": ["/*", "*/"], "strings": true, "aliases": ["JSON"]},
        "toml": {"line": ["#"], "strings": true, "aliases": ["TOML"]},
        "yaml": {"line": ["#"], "strings": true, "aliases": ["YAML"]},
        "properties": {"line": ["#", "!"], "strings": false, "aliases": ["Properties"]},
        "xml": {"block": ["<!--", "-->"], "strings": false, "aliases": ["XML"]},
        "html": {"block": ["<!--", "-->"], "strings": false, "aliases": ["HTML"]},
        "java": {"line": ["//"], "block": ["/*", "*/"], "strings": true, "aliases": ["Java"]},
        "markdown": {"whole_document": true, "aliases": ["Markdown"]},
        "text": {"whole_document": true, "aliases": ["Plain text", "Plain"]}
    })
}

/// 产品内置语言服务：JSON Schema（JSON）与 Grazi 校对（注释/文档/字符串/纯文本）。
pub fn builtin_language_service(
    language_id: &str,
    project: &Project,
) -> Option<Arc<dyn LanguageService>> {
    let settings = project.settings_service();
    let mut services: Vec<Arc<dyn LanguageService>> = Vec::new();
    if language_id == "json" {
        let mappings = settings
            .get_raw(keyide_platform::product_settings_key_prefix!(
                "language.json-schema.mappings"
            ))
            .unwrap_or(keyide_platform::serde_json::Value::Null);
        let remote_enabled = settings
            .get_raw(keyide_platform::product_settings_key_prefix!(
                "language.json-schema.remote.remote_activity_enabled"
            ))
            .ok()
            .and_then(|value| value.as_bool())
            .unwrap_or(true);
        services.push(Arc::new(
            JsonSchemaLanguageService::new(project.root().map(Path::to_path_buf), &mappings)
                .with_remote_enabled(remote_enabled),
        ));
    }
    if supports_grazi_language(language_id) {
        let value = |key: &str, default: keyide_platform::serde_json::Value| {
            settings.get_raw(key).unwrap_or(default)
        };
        let config = keyide_platform::serde_json::json!({
            "checking_context": value(
                keyide_platform::product_settings_key_prefix!("editor.grazi.checking_context"),
                keyide_platform::serde_json::json!({
                    "check_in_commit_messages": true,
                    "check_in_string_literals": false,
                    "check_in_comments": true,
                    "check_in_documentation": true,
                    "disabled_languages": [],
                    "enabled_languages": []
                })
            ),
            "suppressed": value(
                keyide_platform::product_settings_key_prefix!("editor.grazi.suppressed"),
                keyide_platform::serde_json::json!([])
            ),
            "rule_changes": value(
                keyide_platform::product_settings_key_prefix!("editor.grazi.rule_changes"),
                keyide_platform::serde_json::json!({
                    "user_enabled_rules": [],
                    "user_disabled_rules": [],
                    "domain_enabled_rules": {},
                    "domain_disabled_rules": {}
                })
            ),
            "languages": grazi_languages()
        });
        services.push(Arc::new(GraziLanguageService::new(&config)));
    }
    merge_language_services(services)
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
