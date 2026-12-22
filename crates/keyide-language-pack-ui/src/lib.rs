//! 核心语言包的 UI provider 适配层（架构解耦 Phase 4b）。
//!
//! 把平台中性 `LanguageService` 结果转换为 gpui-kit 编辑器 provider trait；与语言包核心
//! （Tree-sitter 语法/PSI provider）分离，使 `keyide-language-pack-core` 只依赖平台层。

pub mod providers;

use keyide_platform::language::PsiService;
use keyide_ui::api::editor::session::EditorSession;
use keyide_ui::api::kit::App;
use keyide_ui::api::kit::component::input::EditorState;
use keyide_ui::api::kit::{Entity, WeakEntity};

fn install_language_providers_hook(
    editor: &Entity<EditorState>,
    path: &std::path::Path,
    language_id: Option<&str>,
    service: std::sync::Arc<dyn keyide_platform::language::LanguageService>,
    psi: Option<PsiService>,
    session: WeakEntity<EditorSession>,
    cx: &mut App,
) {
    providers::install(editor, path, language_id, service, psi, session, cx);
}

fn install_psi_definition_hook(
    editor: &Entity<EditorState>,
    path: &std::path::Path,
    language_id: &str,
    psi: PsiService,
    cx: &mut App,
) {
    providers::install_psi_definition(editor, path, language_id, psi, cx);
}

/// 把核心语言包的 LSP/PSI 编辑器 provider 安装钩子注入通用编辑器宿主。
pub fn install_ui_provider_hooks(cx: &mut App) {
    keyide_ui::api::editor::session::install_language_provider_hooks(
        cx,
        install_language_providers_hook,
        install_psi_definition_hook,
    );
}
