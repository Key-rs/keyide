//! 产品语言适配薄层：LSP 客户端身份、编译数据库参数策略与语言运行时选项。

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use keyide_platform::application::Project;
use keyide_platform::language::{
    GraziLanguageService, JsonSchemaLanguageService, JsonSchemaRemoteSettings, LanguageClientInfo,
    LanguageServerConfig, LanguageService, merge_language_services,
};
use keyide_ui::api::runtime::language::LanguageRuntimeOptions;

/// IntelliJ Community `jsonSchema/implicitSchemas.json`（Apache-2.0）常用文件名隐式 Schema 列表。
const IMPLICIT_SCHEMAS_JSON: &str = include_str!("../resources/json_schema/implicit_schemas.json");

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
        "yaml": {
            "line": ["#"],
            "comment_directives": ["yaml-language-server:"],
            "strings": true,
            "aliases": ["YAML"]
        },
        "properties": {"line": ["#", "!"], "strings": false, "aliases": ["Properties"]},
        "xml": {"block": ["<!--", "-->"], "strings": false, "aliases": ["XML"]},
        "html": {"block": ["<!--", "-->"], "strings": false, "aliases": ["HTML"]},
        "java": {"line": ["//"], "block": ["/*", "*/"], "strings": true, "aliases": ["Java"]},
        "markdown": {"whole_document": true, "aliases": ["Markdown"]},
        "text": {"whole_document": true, "aliases": ["Plain text", "Plain"]}
    })
}

/// 产品内置语言服务：JSON Schema（JSON/YAML）与 Grazi 校对（注释/文档/字符串/纯文本）。
pub fn builtin_language_service(
    language_id: &str,
    project: &Project,
) -> Option<Arc<dyn LanguageService>> {
    let settings = project.settings_service();
    let mut services: Vec<Arc<dyn LanguageService>> = Vec::new();
    if matches!(language_id, "json" | "yaml") {
        let mappings = settings
            .get_raw(keyide_platform::product_settings_key_prefix!(
                "language.json-schema.mappings"
            ))
            .unwrap_or(keyide_platform::serde_json::Value::Null);
        let bool_setting = |key: &str, default: bool| {
            settings
                .get_raw(key)
                .ok()
                .and_then(|value| value.as_bool())
                .unwrap_or(default)
        };
        let remote = JsonSchemaRemoteSettings {
            remote_activity_enabled: bool_setting(
                keyide_platform::product_settings_key_prefix!(
                    "language.json-schema.remote.remote_activity_enabled"
                ),
                true,
            ),
            catalog_enabled: bool_setting(
                keyide_platform::product_settings_key_prefix!(
                    "language.json-schema.remote.catalog_enabled"
                ),
                true,
            ),
            implicit_schemas_enabled: bool_setting(
                keyide_platform::product_settings_key_prefix!(
                    "language.json-schema.remote.implicit_schemas_enabled"
                ),
                true,
            ),
            prefer_remote_schemas: bool_setting(
                keyide_platform::product_settings_key_prefix!(
                    "language.json-schema.remote.prefer_remote_schemas"
                ),
                false,
            ),
        };
        services.push(Arc::new(
            JsonSchemaLanguageService::new(project.root().map(Path::to_path_buf), &mappings)
                .with_remote_settings(remote)
                .with_implicit_schemas_json(IMPLICIT_SCHEMAS_JSON),
        ));
    }
    if supports_grazi_language(language_id) {
        let value = |key: &str, default: keyide_platform::serde_json::Value| {
            settings.get_raw(key).unwrap_or(default)
        };
        let custom_dictionaries = value(
            keyide_platform::product_settings_key_prefix!("editor.spelling.custom_dictionaries"),
            keyide_platform::serde_json::Value::Null,
        );
        let custom_dictionaries: Vec<_> = custom_dictionaries
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|value| {
                let path = Path::new(value.as_str()?);
                if path.as_os_str().is_empty() {
                    None
                } else if path.is_absolute() {
                    Some(path.to_path_buf())
                } else {
                    Some(project.root()?.join(path))
                }
            })
            .collect();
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
            "languages": grazi_languages(),
            "spelling": {
                "application_words": value(
                    keyide_platform::product_settings_key_prefix!("editor.spelling.application_words"),
                    keyide_platform::serde_json::Value::Null
                ),
                "project_words": value(
                    keyide_platform::product_settings_key_prefix!("editor.spelling.project_words"),
                    keyide_platform::serde_json::Value::Null
                ),
                "custom_dictionaries": custom_dictionaries
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn implicit_schema_resource_contains_known_json_file_names() {
        let entries =
            keyide_platform::language::schema_store::parse_catalog_text(IMPLICIT_SCHEMAS_JSON)
                .expect("解析隐式 Schema 资源");
        assert_eq!(entries.len(), 45);
        assert!(entries.iter().any(|entry| {
            entry
                .file_match
                .iter()
                .any(|mask| mask == "pyrightconfig.json")
        }));
        assert!(entries.iter().any(|entry| {
            entry
                .file_match
                .iter()
                .any(|mask| mask == "CMakePresets.json")
        }));
    }
}
