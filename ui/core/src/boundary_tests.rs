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

const ALLOWED_UI_DEPENDENCIES: &[&str] = &["keyide-platform", "keyide-ui-model", "gpui-kit"];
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
    let mut dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    loop {
        if let Ok(manifest) = fs::read_to_string(dir.join("Cargo.toml"))
            && manifest.contains("[workspace]")
        {
            return dir.to_path_buf();
        }
        dir = dir
            .parent()
            .expect("从 keyide-ui 源码目录向上应能找到包含 [workspace] 的根 Cargo.toml");
    }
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

    let platform_manifest = fs::read_to_string(root.join("platform/Cargo.toml"))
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

    let root_manifest =
        fs::read_to_string(root.join("app/Cargo.toml")).expect("读取根包 app/Cargo.toml");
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
        let crate_dir = match crate_name {
            "keyide-product-idea" => root.join("products/idea"),
            "keyide-product-minimal" => root.join("products/minimal"),
            "keyide-plugin-git" => root.join("plugins/git"),
            "keyide-plugin-cmake" => root.join("plugins/cmake"),
            "keyide-plugin-terminal" => root.join("plugins/terminal"),
            "keyide-plugin-vcs-github" => root.join("plugins/vcs-github"),
            "keyide-plugin-platform" => root.join("plugins/platform"),
            other => panic!("未登记产品/插件目录映射: {other}"),
        };
        let manifest_path = crate_dir.join("Cargo.toml");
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
        collect_source_files(&crate_dir.join("src"), &mut files);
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
    let root_src = workspace_root().join("app/src");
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

/// F-10 最终白名单：根 `src/` 顶层只允许启动/组合根与产品边界，外加仅 `#[cfg(test)]`
/// 引用的 `tests/` 测试目录；新增生产顶层模块必须先迁入 keyide-ui/产品包/插件。
const ROOT_FINAL_ENTRIES: &[&str] = &["app.rs", "main.rs", "plugins", "product.rs", "tests"];
const ROOT_PRODUCTION_ENTRIES: &[&str] = &["app.rs", "main.rs", "plugins", "product.rs"];

/// F-10 起已迁出根包的旧薄出口/适配模块路径：不得回流（测试入口统一归 `src/tests/`）。
const MIGRATED_ROOT_PATHS: &[&str] = &[
    "action",
    "appearance.rs",
    "build_actions.rs",
    "build_runtime",
    "build_runtime.rs",
    "chrome",
    "debug",
    "debug_actions.rs",
    "diff",
    "diff.rs",
    "dock",
    "editor_actions.rs",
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
    "notifications.rs",
    "operations.rs",
    "plugin",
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
    "task_status",
    "task_status.rs",
    "terminal_runtime",
    "test_actions.rs",
    "test_runtime",
    "theme",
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

fn scan_root_main_module_declarations(main_source: &str) -> Vec<String> {
    let mut failures = Vec::new();
    let mut test_attr = false;
    for raw in main_source.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line == "#[cfg(test)]" {
            test_attr = true;
            continue;
        }
        if line.starts_with("#[path = ") {
            if line.contains("\"tests/") && !test_attr {
                failures.push(format!("测试模块路径缺少 #[cfg(test)] 守卫: {line}"));
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("mod ")
            && let Some(name) = rest.strip_suffix(';')
        {
            if test_attr {
                if line.contains("mod app;") || line.contains("mod product;") {
                    failures.push(format!("生产模块不得标记为测试模块: {line}"));
                }
            } else if !ROOT_PRODUCTION_ENTRIES.contains(&format!("{name}.rs").as_str())
                && !name.starts_with("plugins")
            {
                failures.push(format!("根包出现未登记生产模块声明: {line}"));
            }
            test_attr = false;
        }
    }
    failures
}

fn scan_root_production_impls(source: &str) -> Vec<String> {
    let code = production_code(source);
    let mut hits = Vec::new();
    for needle in [
        "impl Render",
        "impl BasePanel",
        "impl Panel for",
        "impl FrameHost for",
        "std::fs",
    ] {
        if code.contains(needle) {
            hits.push(needle.to_string());
        }
    }
    hits
}

#[test]
fn root_crate_source_stays_within_final_whitelist() {
    let root_src = workspace_root().join("app/src");
    let mut entries = Vec::new();
    for entry in fs::read_dir(&root_src).expect("读取根包 src") {
        let entry = entry.expect("读取根包 src 条目");
        entries.push(entry.file_name().to_string_lossy().to_string());
    }
    entries.sort();
    let mut expected: Vec<String> = ROOT_FINAL_ENTRIES
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    expected.sort();
    assert_eq!(
        entries, expected,
        "根包 src 顶层白名单必须精确等于最终白名单 {ROOT_FINAL_ENTRIES:?}（实现应位于 keyide-ui/产品包/插件，测试入口归 tests/）"
    );

    for removed in MIGRATED_ROOT_PATHS {
        assert!(
            !root_src.join(removed).exists(),
            "已迁出的根包路径 src/{removed} 不得回流（实现归 keyide-ui/产品包/插件，测试归 src/tests/）"
        );
    }

    let main_source = fs::read_to_string(root_src.join("main.rs")).expect("读取 main.rs");
    let failures = scan_root_main_module_declarations(&main_source);
    assert!(
        failures.is_empty(),
        "根包 main.rs 模块声明边界违规:\n{}",
        failures.join("\n")
    );

    let mut impl_failures = Vec::new();
    for relative in ["app.rs", "main.rs", "product.rs", "plugins/mod.rs"] {
        let source = fs::read_to_string(root_src.join(relative)).expect("读取根包生产源码");
        for hit in scan_root_production_impls(&source) {
            impl_failures.push(format!(
                "src/{relative}: 根包生产源码不得包含 UI/运行时实现或文件系统访问（发现 `{hit}`）"
            ));
        }
    }
    assert!(
        impl_failures.is_empty(),
        "根包最终收口边界违规:\n{}",
        impl_failures.join("\n")
    );

    // 注入自测：扫描器必须能发现缺失 cfg(test) 的测试模块声明与回流实现。
    let injected = "mod action;\n#[path = \"tests/foo.rs\"]\nmod foo;\nmod app;\n";
    assert!(!scan_root_main_module_declarations(injected).is_empty());
    assert!(!scan_root_production_impls("impl Render for X {}").is_empty());
}

/// F-8.2 显式窗口运行时收敛门禁：根包不得恢复旧的单窗口兼容镜像/全局
/// （`current_runtime`/`current_handle`/`install_compat`/`WorkspaceHandle.tool_layout`），
/// 也不得重新引入已迁出的内核/窗口会话模块文件。
#[test]
fn root_crate_has_no_legacy_window_compat_mirror() {
    let root_src = workspace_root().join("app/src");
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
    let manifest = fs::read_to_string(root.join("products/minimal/Cargo.toml"))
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
    collect_source_files(&root.join("products/minimal/src"), &mut files);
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

fn scan_non_api_ui_paths(source: &str) -> Vec<String> {
    let code = production_code(source);
    let mut hits = Vec::new();
    let mut rest = code.as_str();
    while let Some(pos) = rest.find("keyide_ui::") {
        let after = &rest[pos + "keyide_ui::".len()..];
        let ident: String = after
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
            .collect();
        if ident != "api" {
            if ident.is_empty() {
                hits.push("keyide_ui::".to_string());
            } else {
                hits.push(format!("keyide_ui::{ident}"));
            }
        }
        if ident.is_empty() {
            rest = after;
        } else {
            rest = &after[ident.len()..];
        }
    }
    hits
}

#[test]
fn consumers_use_keyide_ui_api_facade() {
    let root = workspace_root();
    let mut files = Vec::new();
    for dir in [
        "products/idea/src",
        "products/minimal/src",
        "language-packs/core/src",
        "language-packs/ui/src",
        "plugins/git/src",
        "plugins/cmake/src",
        "plugins/terminal/src",
        "plugins/vcs-github/src",
        "plugins/platform/src",
        "app/src",
    ] {
        let path = root.join(dir);
        collect_source_files(&path, &mut files);
    }
    assert!(!files.is_empty(), "应扫描到 keyide-ui 外部消费源码");
    let mut failures = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).expect("读取消费方源码");
        let rel = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        for hit in scan_non_api_ui_paths(&source) {
            failures.push(format!(
                "{rel}: 应通过 keyide_ui::api 门面使用 UI，直接引用 `{hit}`"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "keyide_ui::api 门面边界违规:\n{}",
        failures.join("\n")
    );
    assert_eq!(
        scan_non_api_ui_paths("use keyide_ui::design::Theme;\n"),
        vec!["keyide_ui::design".to_string()]
    );
    assert!(scan_non_api_ui_paths("use keyide_ui::api::design::Theme;\n").is_empty());
}

#[test]
fn ui_public_surface_is_only_the_explicit_api_facade() {
    let lib_source = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs"))
        .expect("读取 keyide-ui lib.rs");
    let lib_code = production_code(&lib_source);
    let api_source = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/api.rs"))
        .expect("读取 keyide-ui api.rs");
    let api_code = production_code(&api_source);

    let mut public_modules = Vec::new();
    let mut internal_modules = Vec::new();
    for line in lib_code.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("pub mod ") {
            public_modules.push(rest.trim_end_matches(';').trim().to_string());
        } else if let Some(rest) = line.strip_prefix("pub(crate) mod ") {
            internal_modules.push(rest.trim_end_matches(';').trim().to_string());
        }
    }
    assert_eq!(
        public_modules,
        vec!["api".to_string()],
        "keyide-ui 对外只允许公开 api 门面模块"
    );
    assert!(
        !lib_code.contains("pub use gpui_kit as kit;"),
        "gpui-kit 出口必须经 keyide_ui::api::kit，不得在 crate 根公开"
    );
    assert!(
        !api_code.contains("gpui_ext"),
        "api 门面不得暴露内部 gpui_ext 例外层"
    );
    assert!(
        api_code.contains("pub use gpui_kit as kit;"),
        "api 门面必须提供 kit 出口"
    );
    for module in &internal_modules {
        if module == "gpui_ext" {
            continue;
        }
        assert!(
            api_code.contains(&format!("pub mod {module} {{")),
            "内部模块 `{module}` 缺少显式 api 门面"
        );
        assert!(
            !api_code.contains(&format!("pub use crate::{module};")),
            "api 门面不得退化为整模块转发 `{module}`"
        );
    }
    assert!(
        lib_code.contains("pub(crate) use keyide_ui_model::"),
        "模型层模块应由 keyide-ui-model 重导出"
    );
    for module in ["context", "data", "i18n", "status_bar", "welcome"] {
        assert!(
            api_code.contains(&format!("pub mod {module} {{")),
            "拆分到 keyide-ui-model 的模块 `{module}` 缺少显式 api 门面"
        );
    }
    assert!(
        !api_code.contains("pub mod gpui_ext"),
        "api 门面不得声明 gpui_ext 模块"
    );
}

#[test]
fn ui_model_crate_stays_platform_only_and_asset_free() {
    let root = workspace_root();
    let manifest = fs::read_to_string(root.join("ui/model/Cargo.toml"))
        .expect("读取 keyide-ui-model Cargo.toml");
    let deps = cargo_dependency_names(&manifest, "dependencies");
    assert!(
        deps.iter().any(|dep| dep == "keyide-platform"),
        "keyide-ui-model 必须依赖 keyide-platform"
    );
    assert!(
        deps.iter().all(|dep| dep == "keyide-platform"),
        "keyide-ui-model 只允许依赖 keyide-platform: {deps:?}"
    );
    let mut files = Vec::new();
    collect_source_files(&root.join("ui/model/src"), &mut files);
    assert!(!files.is_empty(), "应扫描到 keyide-ui-model 源码");
    let mut failures = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).expect("读取 keyide-ui-model 源码");
        let relative = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let code = production_code(&source);
        for token in [
            "gpui_kit",
            "gpui",
            "keyide_ui",
            "keyide_product",
            "keyide::",
        ] {
            if find_ident(&code, token) || (token.ends_with("::") && code.contains(token)) {
                failures.push(format!("{relative}: 禁止出现 `{token}`"));
            }
        }
        let text = production_text(&source);
        if text.contains("include_bytes!") || text.contains("include_str!") {
            failures.push(format!("{relative}: 模型层不得内嵌资产"));
        }
    }
    assert!(
        failures.is_empty(),
        "keyide-ui-model 边界违规:\n{}",
        failures.join("\n")
    );
}

fn workspace_session_entity_fields(source: &str) -> Vec<String> {
    let code = production_code(source);
    let Some(start) = code.find("pub struct WorkspaceSession {") else {
        return Vec::new();
    };
    let body = &code[start..];
    let Some(end) = body.find("\n}") else {
        return Vec::new();
    };
    let body = &body[..end];
    body.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && line.contains("Entity<"))
        .map(str::to_string)
        .collect()
}

#[test]
fn workspace_session_uses_container_instead_of_hardcoded_entity_fields() {
    let source =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/runtime/workspace.rs"))
            .expect("读取 workspace.rs");
    assert!(
        production_code(&source).contains("pub struct WorkspaceSession {"),
        "应能定位 WorkspaceSession 定义"
    );
    let hits = workspace_session_entity_fields(&source);
    assert!(
        hits.is_empty(),
        "WorkspaceSession 不得再硬编码实体字段 {hits:?}，应通过 WindowServices/ServiceContainer 解析"
    );
    let injected = "pub struct WorkspaceSession {\n    pub search: Entity<SearchRuntime>,\n    pub services: WindowServices,\n}";
    let hits = workspace_session_entity_fields(injected);
    assert_eq!(hits.len(), 1, "反向自测应识别任意命名的 Entity 字段");
    assert!(hits[0].contains("search"), "{hits:?}");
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
