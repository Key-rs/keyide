//! 独立核心语言包（F-9）：Rust/C/C++ Tree-sitter 语法与 PSI provider、Markdown 注入
//! 语言包以及 gpui-kit LSP provider seam；不依赖根包、产品包或平台内核内部实现。

pub mod markdown_psi;
pub mod providers;
pub mod psi;
pub mod syntax;

use keyide_platform::Application;
use keyide_platform::contribution::{ContributionBatch, ContributionOwner, ContributionReceipt};
use keyide_platform::file_types::FileTypeDescriptor;
use keyide_platform::language::LanguageDescriptor;
use keyide_platform::plugin::PluginId;

pub const LANGUAGE_PACK_PLUGIN: PluginId = PluginId("core");

fn owner() -> ContributionOwner {
    ContributionOwner::new(LANGUAGE_PACK_PLUGIN, "Core")
}

/// 核心语言包贡献批次：语法/PSI provider 来自本 crate，文件类型/语言描述由产品数据注入。
pub fn contribution_batch(
    file_types: Vec<FileTypeDescriptor>,
    languages: Vec<LanguageDescriptor>,
) -> ContributionBatch {
    ContributionBatch {
        file_types,
        languages,
        syntax: syntax::builtin_syntax_contributions(),
        psi: psi::builtin_psi_contributions(),
        ..ContributionBatch::new()
    }
}

/// 经统一贡献流水线装配核心语言包（owner `core`，可回滚重装）。
pub fn install_contributions(
    application: &Application,
    file_types: Vec<FileTypeDescriptor>,
    languages: Vec<LanguageDescriptor>,
) -> Result<ContributionReceipt, String> {
    let receipt = application
        .contribution_pipeline()
        .apply(
            application,
            &owner(),
            &contribution_batch(file_types, languages),
        )
        .map_err(|error| error.to_string())?;
    application.register_builtin_plugin_descriptor(keyide_platform::plugin::PluginDescriptor::new(
        LANGUAGE_PACK_PLUGIN.0,
        "Core Language Pack",
        env!("CARGO_PKG_VERSION"),
    ));
    Ok(receipt)
}

/// 安装语言包并在失败时写入应用日志（组合根/独立测试入口）。
pub fn install_registries(
    application: &Application,
    file_types: Vec<FileTypeDescriptor>,
    languages: Vec<LanguageDescriptor>,
) {
    if let Err(error) = install_contributions(application, file_types, languages) {
        let _ = application
            .logs()
            .error("language-pack", format!("核心语言包贡献失败: {error}"));
    }
}

fn install_language_providers_hook(
    editor: &keyide_ui::api::kit::Entity<keyide_ui::api::kit::component::input::EditorState>,
    path: &std::path::Path,
    language_id: Option<&str>,
    service: std::sync::Arc<dyn keyide_platform::language::LanguageService>,
    psi: Option<keyide_platform::language::PsiService>,
    session: keyide_ui::api::kit::WeakEntity<keyide_ui::api::editor::session::EditorSession>,
    cx: &mut keyide_ui::api::kit::App,
) {
    providers::install(editor, path, language_id, service, psi, session, cx);
}

fn install_psi_definition_hook(
    editor: &keyide_ui::api::kit::Entity<keyide_ui::api::kit::component::input::EditorState>,
    path: &std::path::Path,
    language_id: &str,
    psi: keyide_platform::language::PsiService,
    cx: &mut keyide_ui::api::kit::App,
) {
    providers::install_psi_definition(editor, path, language_id, psi, cx);
}

/// 把核心语言包的 LSP/PSI 编辑器 provider 安装钩子注入通用编辑器宿主。
pub fn install_ui_provider_hooks(cx: &mut keyide_ui::api::kit::App) {
    keyide_ui::api::editor::session::install_language_provider_hooks(
        cx,
        install_language_providers_hook,
        install_psi_definition_hook,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyide_platform::file_types::{FILE_TYPE_EP, FileTypeRegistry};
    use keyide_platform::language::{LANGUAGE_EP, LanguageRegistry};
    use keyide_platform::vfs::FileType;
    use std::path::Path;

    fn descriptors() -> (Vec<FileTypeDescriptor>, Vec<LanguageDescriptor>) {
        (
            vec![
                FileTypeDescriptor::new("rust", "Rust").with_extension("rs"),
                FileTypeDescriptor::new("markdown", "Markdown").with_extension("md"),
            ],
            vec![
                LanguageDescriptor::new("rust", "Rust", [FileType::new("rust")])
                    .with_syntax("rust"),
                LanguageDescriptor::new("markdown", "Markdown", [FileType::new("markdown")])
                    .with_syntax("markdown"),
            ],
        )
    }

    #[test]
    fn core_language_pack_installs_rolls_back_and_reinstalls() {
        let root = std::env::temp_dir().join(format!(
            "keyide-language-pack-core-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let _ = std::fs::remove_dir_all(&root);
        let app = Application::new(&root);
        keyide_platform::file_types::declare_extensions(&app).expect("声明文件类型 EP");
        app.extensions().declare(&LANGUAGE_EP).expect("声明语言 EP");
        let (file_types, languages) = descriptors();
        let receipt =
            install_contributions(&app, file_types.clone(), languages.clone()).expect("安装语言包");
        let syntax = app.syntax_registry();
        let psi = app.psi_registry();
        assert!(syntax.supports("rust"));
        assert!(psi.supports("rust"));
        assert!(psi.supports("markdown"));
        let registry = app
            .services()
            .get::<FileTypeRegistry>()
            .expect("FileTypeRegistry");
        assert_eq!(registry.classify(Path::new("src/lib.rs")).as_str(), "rust");
        let languages_registry = app
            .services()
            .get::<LanguageRegistry>()
            .expect("LanguageRegistry");
        assert!(languages_registry.descriptor("rust").is_some());
        assert!(
            app.plugin_catalog()
                .descriptors()
                .iter()
                .any(|descriptor| descriptor.id == LANGUAGE_PACK_PLUGIN)
        );

        let removed = app.contribution_pipeline().rollback(&app, &receipt);
        assert!(removed > 0);
        assert!(!syntax.supports("rust"));
        assert!(!psi.supports("rust"));
        assert!(app.extensions().items(&FILE_TYPE_EP).is_empty());
        assert!(app.extensions().items(&LANGUAGE_EP).is_empty());

        install_registries(&app, file_types, languages);
        assert!(syntax.supports("rust"));
        assert!(psi.supports("rust"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
