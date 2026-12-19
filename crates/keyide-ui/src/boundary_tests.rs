//! UIF-0 可执行边界检查：`keyide-ui` 是可复用 GPUI IDE UI 框架。
//!
//! 门禁：
//! - 生产源码不出现产品/生态名称、根包引用、产品资产宏、`std::fs`/`std::process`；
//! - 默认只用 `gpui_kit`；直接 `gpui` 只允许未来 `gpui_ext/` 白名单例外（当前无例外）；
//! - Cargo 正式依赖只允许 `keyide-platform` + `gpui-kit`；根包/平台不得直接依赖 `gpui`；
//! - 扫描器注入违规自测，证明检查不是空转。

use std::fs;
use std::path::{Path, PathBuf};

const ECOSYSTEM_TERMS: &[&str] = &[
    "idea",
    "jetbrains",
    "intellij",
    "cmake",
    "gdb",
    "git",
    "rust",
    "cargo",
    "cpp",
    "java",
    "kotlin",
    "python",
    "clangd",
    "rust-analyzer",
    "xcode",
    "eclipse",
    "vscode",
];

const FORBIDDEN_IMPORTS: &[&str] = &["keyide::", "keyide_product", "keyide_product_idea"];

const FORBIDDEN_ASSET_OR_FS: &[&str] =
    &["include_bytes!", "include_str!", "std::fs", "std::process"];

const ALLOWED_UI_DEPENDENCIES: &[&str] = &["keyide-platform", "gpui-kit"];
const ALLOWED_PRODUCT_DEPENDENCIES: &[&str] = &["keyide-ui", "keyide-platform"];

/// 与计划 §10.2「gpui 例外登记表」同步：只有列在这里的 `gpui_ext/` 文件才允许直接使用 `gpui`。
/// 当前没有例外；新增例外必须先登记计划表格，再改这里与对应边界测试。
const REGISTERED_GPUI_EXT_FILES: &[&str] = &[];

fn strip_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'/' {
            index += 2;
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            continue;
        }
        if byte == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'*' {
            index += 2;
            let mut depth = 1;
            while index < bytes.len() && depth > 0 {
                if bytes[index] == b'/' && index + 1 < bytes.len() && bytes[index + 1] == b'*' {
                    depth += 1;
                    index += 2;
                } else if bytes[index] == b'*'
                    && index + 1 < bytes.len()
                    && bytes[index + 1] == b'/'
                {
                    depth -= 1;
                    index += 2;
                } else {
                    index += 1;
                }
            }
            out.push(' ');
            continue;
        }
        if byte == b'"' {
            out.push('"');
            index += 1;
            while index < bytes.len() {
                let ch = bytes[index];
                out.push(ch as char);
                index += 1;
                if ch == b'\\' && index < bytes.len() {
                    out.push(bytes[index] as char);
                    index += 1;
                } else if ch == b'"' {
                    break;
                }
            }
            continue;
        }
        out.push(byte as char);
        index += 1;
    }
    out
}

fn mask_strings(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'"' {
            out.push('"');
            index += 1;
            while index < bytes.len() {
                let ch = bytes[index];
                if ch == b'\\' && index + 1 < bytes.len() {
                    out.push(' ');
                    out.push(' ');
                    index += 2;
                } else if ch == b'"' {
                    out.push('"');
                    index += 1;
                    break;
                } else {
                    out.push(if ch == b'\n' { '\n' } else { ' ' });
                    index += 1;
                }
            }
            continue;
        }
        out.push(bytes[index] as char);
        index += 1;
    }
    out
}

/// 去掉 `#[cfg(test)]` 独立测试模块声明，并在遇到内联测试模块时截断（生产代码在前）。
fn remove_cfg_test(no_comments: &str) -> String {
    let mut text = no_comments.to_string();
    loop {
        let Some(pos) = text.find("#[cfg(test)]") else {
            return text;
        };
        let after = text[pos + "#[cfg(test)]".len()..].trim_start();
        let is_mod_decl = after.starts_with("mod ") || after.starts_with("pub mod ");
        if is_mod_decl && let Some(semi) = text[pos..].find(';') {
            let brace = text[pos..].find('{').unwrap_or(usize::MAX);
            if brace == usize::MAX || semi < brace {
                let remove_end = pos + semi + 1;
                text.replace_range(pos..remove_end, "");
                continue;
            }
        }
        text.truncate(pos);
        return text;
    }
}

fn production_text(source: &str) -> String {
    remove_cfg_test(&strip_comments(source))
}

fn production_code(source: &str) -> String {
    mask_strings(&production_text(source))
}

fn is_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn find_ident(code: &str, ident: &str) -> bool {
    let mut offset = 0;
    while let Some(pos) = code[offset..].find(ident) {
        let start = offset + pos;
        let end = start + ident.len();
        let before = code[..start].chars().next_back();
        let after = code[end..].chars().next();
        if before.is_none_or(|ch| !is_ident_char(ch)) && after.is_none_or(|ch| !is_ident_char(ch)) {
            return true;
        }
        offset = end;
    }
    false
}

fn scan_ecosystem_terms(source: &str) -> Vec<String> {
    let lower = production_text(source).to_ascii_lowercase();
    let mut hits = Vec::new();
    for term in ECOSYSTEM_TERMS {
        if find_ident(&lower, term) {
            hits.push((*term).to_string());
        }
    }
    if lower.contains("tree-sitter") || lower.contains("tree_sitter") {
        hits.push("tree-sitter".to_string());
    }
    if lower.contains("c++") {
        hits.push("c++".to_string());
    }
    hits
}

fn scan_root_crate_imports(source: &str) -> Vec<String> {
    let code = production_code(source);
    FORBIDDEN_IMPORTS
        .iter()
        .filter(|needle| code.contains(**needle))
        .map(|needle| (*needle).to_string())
        .collect()
}

/// 直接使用 `gpui` 只允许已登记在 §10.2 的 `gpui_ext/` 例外文件；
/// `gpui_kit` 是独立标识符（下划线是标识符字符），不会被这里命中。
fn scan_direct_gpui(relative: &str, source: &str) -> Vec<String> {
    if relative.starts_with("gpui_ext/") && REGISTERED_GPUI_EXT_FILES.contains(&relative) {
        return Vec::new();
    }
    let code = production_code(source);
    let mut hits = Vec::new();
    if find_ident(&code, "gpui") {
        hits.push("gpui".to_string());
    }
    hits
}

fn scan_asset_and_fs(source: &str) -> Vec<String> {
    let code = production_code(source);
    FORBIDDEN_ASSET_OR_FS
        .iter()
        .filter(|needle| code.contains(**needle))
        .map(|needle| (*needle).to_string())
        .collect()
}

fn collect_source_files(path: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if entry_path.is_dir() {
            let name = entry_path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if name == "tests" || name == "test_support" {
                continue;
            }
            collect_source_files(&entry_path, out);
        } else if entry_path.extension().is_some_and(|ext| ext == "rs") {
            let name = entry_path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.ends_with("_tests.rs") || name == "tests.rs" || name == "boundary_tests.rs" {
                continue;
            }
            out.push(entry_path);
        }
    }
}

fn source_files() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_source_files(&root, &mut files);
    files.sort();
    files
}

fn relative_to_src(path: &Path) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    path.strip_prefix(&root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn cargo_dependency_names(manifest: &str, section: &str) -> Vec<String> {
    let mut current = String::new();
    let mut names = Vec::new();
    for raw in manifest.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            current = line.trim_matches(['[', ']']).to_string();
            continue;
        }
        if current != section || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, _)) = line.split_once('=') else {
            continue;
        };
        names.push(name.trim().trim_matches('"').to_string());
    }
    names
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn ui_production_source_has_no_product_or_ecosystem_hardcoding() {
    let mut failures = Vec::new();
    for file in source_files() {
        let source = fs::read_to_string(&file).expect("读取 keyide-ui 源码");
        let rel = relative_to_src(&file);
        for term in scan_ecosystem_terms(&source) {
            failures.push(format!("{rel}: keyide-ui 生产代码出现产品/生态词 `{term}`"));
        }
        for import in scan_root_crate_imports(&source) {
            failures.push(format!(
                "{rel}: keyide-ui 生产代码不得引用根包/产品 crate `{import}`"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "keyide-ui 产品/生态边界违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn ui_production_source_uses_gpui_kit_not_direct_gpui() {
    let mut failures = Vec::new();
    for file in source_files() {
        let source = fs::read_to_string(&file).expect("读取 keyide-ui 源码");
        let rel = relative_to_src(&file);
        for hit in scan_direct_gpui(&rel, &source) {
            failures.push(format!(
                "{rel}: 直接使用 `{hit}`；默认必须用 gpui-kit，只有 `gpui_ext/` 例外并登记计划 §10.2 才可用 gpui"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "keyide-ui gpui-kit 优先边界违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn ui_production_source_has_no_asset_includes_or_fs() {
    let mut failures = Vec::new();
    for file in source_files() {
        let source = fs::read_to_string(&file).expect("读取 keyide-ui 源码");
        let rel = relative_to_src(&file);
        for hit in scan_asset_and_fs(&source) {
            failures.push(format!(
                "{rel}: keyide-ui 生产代码不得使用 `{hit}`（资产由主题/图标包提供，持久化走平台 SettingsStore）"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "keyide-ui 资产/文件系统边界违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn ui_crate_dependencies_stay_platform_and_gpui_kit_only() {
    let root = workspace_root();
    let ui_manifest = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .expect("读取 keyide-ui Cargo.toml");
    let ui_deps = cargo_dependency_names(&ui_manifest, "dependencies");
    let unexpected: Vec<&String> = ui_deps
        .iter()
        .filter(|dep| !ALLOWED_UI_DEPENDENCIES.contains(&dep.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "keyide-ui 正式依赖只允许 {ALLOWED_UI_DEPENDENCIES:?}；新增依赖需先评审并按 gpui-kit 优先规则登记: {unexpected:?}"
    );
    assert!(
        ui_deps.iter().any(|dep| dep == "keyide-platform"),
        "keyide-ui 必须依赖 keyide-platform: {ui_deps:?}"
    );
    assert!(
        ui_deps.iter().any(|dep| dep == "gpui-kit"),
        "keyide-ui 必须依赖 gpui-kit: {ui_deps:?}"
    );
    assert!(
        !ui_deps.iter().any(|dep| dep == "keyide"),
        "keyide-ui 不得依赖根产品 crate: {ui_deps:?}"
    );

    let platform_manifest = fs::read_to_string(root.join("crates/keyide-platform/Cargo.toml"))
        .expect("读取 keyide-platform Cargo.toml");
    let platform_deps = cargo_dependency_names(&platform_manifest, "dependencies");
    assert!(
        !platform_deps
            .iter()
            .any(|dep| dep == "gpui" || dep == "gpui-kit"),
        "keyide-platform 正式依赖不得出现 gpui/gpui-kit: {platform_deps:?}"
    );
    for dep in &ui_deps {
        assert!(
            !dep.starts_with("keyide-product"),
            "keyide-ui 不得依赖产品包: {dep}"
        );
    }
    for dep in &platform_deps {
        assert!(
            !dep.starts_with("keyide-product"),
            "keyide-platform 不得依赖产品包: {dep}"
        );
    }

    let root_manifest = fs::read_to_string(root.join("Cargo.toml")).expect("读取根 Cargo.toml");
    let root_deps = cargo_dependency_names(&root_manifest, "dependencies");
    assert!(
        !root_deps.iter().any(|dep| dep == "gpui"),
        "根包不得直接依赖 gpui（默认只用 gpui-kit；gpui 兜底只允许 keyide-ui::gpui_ext）: {root_deps:?}"
    );
    assert!(
        root_deps.iter().any(|dep| dep == "gpui-kit"),
        "根包应通过 gpui-kit 启动/渲染: {root_deps:?}"
    );
}

#[test]
fn ui_boundary_scanner_catches_injected_violations() {
    let injected = r#"
        use keyide::ProductState;
        use gpui::App;
        use keyide_product_idea::Theme;
        fn bad() {
            let _ = include_bytes!("idea.svg");
            let _ = std::fs::read("x");
            let _ = "IDEA";
        }
    "#;
    assert!(scan_root_crate_imports(injected).contains(&"keyide::".to_string()));
    assert!(scan_root_crate_imports(injected).contains(&"keyide_product_idea".to_string()));
    assert!(!scan_direct_gpui("runtime.rs", injected).is_empty());
    assert!(!scan_asset_and_fs(injected).is_empty());
    assert!(!scan_ecosystem_terms(injected).is_empty());

    // gpui_ext/ 只有登记过的例外文件才放行；未登记的 gpui_ext 与普通文件一样报红。
    let clean = r#"
        use gpui_kit::App;
        use keyide_platform::application::Application;
        fn good(_app: &mut App, _app2: &Application) {}
    "#;
    assert!(scan_root_crate_imports(clean).is_empty());
    assert!(scan_direct_gpui("runtime.rs", clean).is_empty());
    assert!(scan_asset_and_fs(clean).is_empty());
    assert!(scan_ecosystem_terms(clean).is_empty());
    assert!(!scan_direct_gpui("gpui_ext/overlay.rs", "use gpui::App;").is_empty());
    assert!(REGISTERED_GPUI_EXT_FILES.is_empty());
}

/// UIF-7 产品包边界：正式/开发依赖只允许 `keyide-ui` + `keyide-platform`（不直接依赖
/// gpui-kit/gpui）；生产源码不得 `use gpui_kit::`/`gpui::` 或引用根包 `keyide::`。
#[test]
fn product_crates_depend_only_on_ui_and_platform_without_direct_gpui_kit() {
    let root = workspace_root();
    let mut failures = Vec::new();
    for crate_name in [
        "keyide-product-idea",
        "keyide-product-minimal",
        "keyide-plugin-git",
        "keyide-plugin-cmake",
        "keyide-plugin-terminal",
        "keyide-plugin-vcs-github",
        "keyide-plugin-platform",
    ] {
        let manifest_path = root.join("crates").join(crate_name).join("Cargo.toml");
        let manifest = fs::read_to_string(&manifest_path)
            .unwrap_or_else(|_| panic!("读取 {crate_name} Cargo.toml"));
        for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
            for dep in cargo_dependency_names(&manifest, section) {
                if !ALLOWED_PRODUCT_DEPENDENCIES.contains(&dep.as_str()) {
                    failures.push(format!(
                        "{crate_name} [{section}] 出现不允许依赖 `{dep}`；产品包只允许 {ALLOWED_PRODUCT_DEPENDENCIES:?}（不得直接依赖 gpui-kit/gpui）"
                    ));
                }
            }
        }
        let mut files = Vec::new();
        collect_source_files(
            &root.join("crates").join(crate_name).join("src"),
            &mut files,
        );
        for file in files {
            let source = fs::read_to_string(&file).expect("读取产品包源码");
            let code = production_code(&source);
            let rel = file
                .strip_prefix(&root)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            if find_ident(&code, "gpui_kit") || code.contains("gpui_kit") {
                failures.push(format!(
                    "{rel}: 产品包不得直接使用 gpui_kit；请通过 keyide_ui::kit/暴露接口使用"
                ));
            }
            if find_ident(&code, "gpui") {
                failures.push(format!("{rel}: 产品包不得直接使用 gpui"));
            }
            if code.contains("keyide::") {
                failures.push(format!("{rel}: 产品包不得引用根包 keyide::"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "UIF-7 产品包依赖/视图边界违规:\n{}",
        failures.join("\n")
    );
}

/// 根包生产源码同样遵守 gpui-kit 优先：只能 `use gpui_kit::`，不得直接 `use gpui::`。
#[test]
fn root_crate_production_source_uses_gpui_kit_not_direct_gpui() {
    let root_src = workspace_root().join("src");
    let mut files = Vec::new();
    collect_root_source_files(&root_src, &mut files);
    let mut failures = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).expect("读取根包源码");
        let code = production_code(&source);
        if find_ident(&code, "gpui") {
            let rel = file
                .strip_prefix(workspace_root())
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            failures.push(format!(
                "{rel}: 根包生产代码不得直接使用 `gpui`；默认只用 gpui-kit（gpui 兜底只允许 keyide-ui::gpui_ext 已登记例外）"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "根包 gpui-kit 优先边界违规:\n{}",
        failures.join("\n")
    );
}

/// UIF-7 根包收敛白名单：根 `src/` 只允许启动/组合根、产品适配层与尚未迁出的
/// 过渡模块；新增顶层模块必须先登记并说明归属。
const ROOT_TRANSITIONAL_ENTRIES: &[&str] = &[
    "action",
    "app",
    "app.rs",
    "appearance.rs",
    "assets",
    "build_actions.rs",
    "build_runtime",
    "build_runtime.rs",
    "chrome",
    "console_services.rs",
    "debug",
    "debug_actions.rs",
    "debug_panel_service.rs",
    "diff",
    "diff.rs",
    "dock",
    "editor_actions.rs",
    "editor_panel_services.rs",
    "editor_session",
    "editor_session.rs",
    "extension_host_runtime.rs",
    "file_tree.rs",
    "host.rs",
    "i18n.rs",
    "index_runtime",
    "index_runtime.rs",
    "language",
    "language_pack.rs",
    "local_history",
    "local_history.rs",
    "main.rs",
    "notifications.rs",
    "operations.rs",
    "p1_5c_tests.rs",
    "p1_6_tests.rs",
    "p2_1_tests.rs",
    "p2_1b_tests.rs",
    "p2_2_tests.rs",
    "p2_2b_tests.rs",
    "p2_2c_tests.rs",
    "p2_2d_tests.rs",
    "p2_3_tests.rs",
    "plugin",
    "plugins",
    "product.rs",
    "product_conventions.rs",
    "project_import.rs",
    "run",
    "run.rs",
    "run_actions.rs",
    "search_everywhere.rs",
    "settings",
    "settings_actions.rs",
    "settings_entry_menu",
    "settings_pages.rs",
    "settings_schema.rs",
    "targets_service.rs",
    "task_status",
    "task_status.rs",
    "terminal_runtime",
    "test_actions.rs",
    "test_runtime",
    "theme",
    "tree_panel_service.rs",
    "vcs",
    "vcs.rs",
    "vcs_actions.rs",
    "workspace",
    "workspace.rs",
    "workspace_actions.rs",
    "workspace_policy.rs",
    "workspace_runtime.rs",
    "workspace_session.rs",
];

/// 已迁入 keyide-ui / 产品包 / 插件 crate 的根包模块必须保持薄出口/适配器，不得回流实现。
const MIGRATED_THIN_ROOT_FILES: &[&str] = &[
    "chrome/rail.rs",
    "chrome/status_bar.rs",
    "chrome/title_bar.rs",
    "dock/dnd.rs",
    "dock/layout.rs",
    "dock/locator.rs",
    "dock/persistence.rs",
    "dock/skin/chrome.rs",
    "dock/skin/mod.rs",
    "dock/tool_windows.rs",
    "dock/panels.rs",
    "dock/editor.rs",
    "dock/editor_popups.rs",
    "build_runtime.rs",
    "debug/mod.rs",
    "diff.rs",
    "editor_session.rs",
    "extension_host_runtime.rs",
    "file_tree.rs",
    "index_runtime.rs",
    "language/highlighter.rs",
    "language/mod.rs",
    "language/router.rs",
    "language/runtime.rs",
    "language_pack.rs",
    "notifications.rs",
    "project_import.rs",
    "run.rs",
    "search_everywhere.rs",
    "task_status.rs",
    "workspace.rs",
    "action/carrier.rs",
    "action/catalog.rs",
    "action/expanded_menu.rs",
    "action/keymap.rs",
    "action/mod.rs",
    "action/palette.rs",
    "action/rules.rs",
    "action/search.rs",
    "action/state.rs",
    "action/tree.rs",
    "action/views.rs",
    "build_actions.rs",
    "debug_actions.rs",
    "editor_actions.rs",
    "run_actions.rs",
    "settings_actions.rs",
    "test_actions.rs",
    "vcs_actions.rs",
    "workspace_actions.rs",
    "plugin/mod.rs",
    "terminal_runtime/mod.rs",
    "vcs.rs",
    "product_conventions.rs",
    "operations.rs",
    "settings/catalog.rs",
    "settings/mod.rs",
    "settings/tree.rs",
    "dock/build.rs",
    "dock/commit.rs",
    "dock/debug.rs",
    "dock/diff.rs",
    "dock/notifications.rs",
    "dock/problems.rs",
    "dock/run.rs",
    "dock/structure.rs",
    "dock/targets.rs",
    "dock/terminal.rs",
    "dock/tree.rs",
];

#[test]
fn root_crate_source_stays_within_transitional_whitelist() {
    let root_src = workspace_root().join("src");
    let mut unexpected = Vec::new();
    for entry in fs::read_dir(&root_src).expect("读取根包 src") {
        let entry = entry.expect("读取根包 src 条目");
        let name = entry.file_name().to_string_lossy().to_string();
        if !ROOT_TRANSITIONAL_ENTRIES.contains(&name.as_str()) {
            unexpected.push(name);
        }
    }
    assert!(
        unexpected.is_empty(),
        "根包出现未登记顶层模块（请先迁移到 keyide-ui/产品包/插件并更新白名单）: {unexpected:?}"
    );

    let mut failures = Vec::new();
    for relative in MIGRATED_THIN_ROOT_FILES {
        let path = root_src.join(relative);
        let source =
            fs::read_to_string(&path).unwrap_or_else(|_| panic!("读取根包薄出口 {relative}"));
        let code = production_code(&source);
        for needle in [
            "impl Render",
            "impl BasePanel",
            "impl Panel for",
            "gpui_kit::",
        ] {
            if code.contains(needle) {
                failures.push(format!(
                    "src/{relative}: 已迁出的实现不得回流根包（发现 `{needle}`）"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "根包薄出口边界违规:\n{}",
        failures.join("\n")
    );
}

/// F-8.2 显式窗口运行时收敛门禁：根包不得恢复旧的单窗口兼容镜像/全局
/// （`current_runtime`/`current_handle`/`install_compat`/`WorkspaceHandle.tool_layout`），
/// 也不得重新引入已迁出的内核/窗口会话模块文件。
#[test]
fn root_crate_has_no_legacy_window_compat_mirror() {
    let root_src = workspace_root().join("src");
    for removed in [
        "kernel.rs",
        "window_sessions.rs",
        "debug_log.rs",
        "dialogs.rs",
    ] {
        assert!(
            !root_src.join(removed).exists(),
            "已迁出的根包文件 src/{removed} 不得回流（实现应位于 keyide-ui/keyide-platform）"
        );
    }
    let mut files = Vec::new();
    collect_root_source_files(&root_src, &mut files);
    let mut failures = Vec::new();
    for file in files {
        let relative = file
            .strip_prefix(&root_src)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let source = fs::read_to_string(&file).expect("读取根包源码");
        let code = production_code(&source);
        for token in [
            "current_runtime",
            "current_handle",
            "install_compat",
            "with_window_compat",
            ".tool_layout",
        ] {
            if code.contains(token) {
                failures.push(format!("src/{relative}: 出现旧窗口兼容镜像 `{token}`"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "F-8.2 显式窗口运行时收敛违规:\n{}",
        failures.join("\n")
    );
}

/// minimal 第二产品包必须与 IDEA 产品包/资产解耦。
#[test]
fn minimal_product_package_is_independent_of_idea_package_and_assets() {
    let root = workspace_root();
    let manifest = fs::read_to_string(root.join("crates/keyide-product-minimal/Cargo.toml"))
        .expect("读取 minimal Cargo.toml");
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        for dep in cargo_dependency_names(&manifest, section) {
            assert!(
                !dep.contains("product-idea"),
                "minimal 产品包不得依赖 IDEA 产品包: {dep}"
            );
        }
    }
    let mut files = Vec::new();
    collect_source_files(&root.join("crates/keyide-product-minimal/src"), &mut files);
    for file in files {
        let source = fs::read_to_string(&file).expect("读取 minimal 源码");
        let code = production_code(&source);
        for needle in ["keyide_product_idea", "idea-islands", "keyide_plugin_"] {
            assert!(
                !code.contains(needle),
                "{}: minimal 产品包不得引用 IDEA 产品包/插件/资产 `{needle}`",
                file.display()
            );
        }
    }
}

fn collect_root_source_files(path: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if entry_path.is_dir() {
            let name = entry_path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if name == "tests" || name == "test_support" {
                continue;
            }
            collect_root_source_files(&entry_path, out);
        } else if entry_path.extension().is_some_and(|ext| ext == "rs") {
            let name = entry_path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if name.ends_with("_tests.rs") || name == "tests.rs" {
                continue;
            }
            out.push(entry_path);
        }
    }
}
