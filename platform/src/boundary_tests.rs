//! PLG-0 可执行架构边界检查：这些测试直接扫描平台生产源码与 Cargo 依赖，
//! 把“平台公共 API 不暴露 GPUI / 平台不硬编码产品与生态 / 模块单向依赖”变成门禁。

use std::fs;
use std::path::{Path, PathBuf};

const FORBIDDEN_API_TOKENS: &[&str] = &[
    "gpui",
    "gpui_kit",
    "App",
    "AsyncApp",
    "AppContext",
    "BackgroundExecutor",
    "ForegroundExecutor",
    "Window",
    "Entity",
    "Task",
];

const ECOSYSTEM_TERMS: &[&str] = &[
    "idea",
    "cmake",
    "gdb",
    "git",
    "rust",
    "cargo",
    "cpp",
    "java",
    "kotlin",
    "intellij",
    "vscode",
    "python",
    "clangd",
    "rust-analyzer",
    "xcode",
    "eclipse",
];

const FILE_TYPES_FORBIDDEN: &[&str] = &["vfs", "language", "index"];
const VFS_FORBIDDEN: &[&str] = &["language", "index"];
const LANGUAGE_FORBIDDEN: &[&str] = &["index"];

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

fn find_module_import(code: &str, target: &str) -> bool {
    let needle = format!("crate::{target}");
    let mut offset = 0;
    while let Some(pos) = code[offset..].find(&needle) {
        let end = offset + pos + needle.len();
        let after = code[end..].chars().next();
        if after.is_none_or(|ch| !is_ident_char(ch)) {
            return true;
        }
        offset = end;
    }
    false
}

fn scan_public_api(source: &str) -> Vec<String> {
    let code = production_code(source);
    FORBIDDEN_API_TOKENS
        .iter()
        .filter(|token| find_ident(&code, token))
        .map(|token| (*token).to_string())
        .collect()
}

fn scan_ecosystem_hardcoding(source: &str) -> Vec<String> {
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

fn scan_module_imports(source: &str, forbidden: &[&str]) -> Vec<String> {
    let code = production_code(source);
    forbidden
        .iter()
        .filter(|target| find_module_import(&code, target))
        .map(|target| (*target).to_string())
        .collect()
}

fn collect_platform_source_files(path: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if entry_path.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "test_support" || name == "tests" {
                continue;
            }
            collect_platform_source_files(&entry_path, out);
        } else if entry_path.extension().is_some_and(|ext| ext == "rs") {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with("_tests.rs") || name == "tests.rs" || name == "boundary_tests.rs" {
                continue;
            }
            out.push(entry_path);
        }
    }
}

fn platform_source_files() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_platform_source_files(&root, &mut files);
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

fn module_for_file(relative: &str) -> Option<&'static str> {
    if relative.starts_with("contracts/file_types.rs") {
        Some("file_types")
    } else if relative.starts_with("workspace/vfs.rs") || relative.starts_with("workspace/vfs/") {
        Some("vfs")
    } else if relative.starts_with("language/") {
        Some("language")
    } else if relative.starts_with("indexing/index/") {
        Some("index")
    } else {
        None
    }
}

fn forbidden_for_module(module: &str) -> &'static [&'static str] {
    match module {
        "file_types" => FILE_TYPES_FORBIDDEN,
        "vfs" => VFS_FORBIDDEN,
        "language" => LANGUAGE_FORBIDDEN,
        _ => &[],
    }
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

fn normal_dependency_violations(manifest: &str, allowed: &[&str]) -> Vec<String> {
    let mut violations = Vec::new();
    for name in cargo_dependency_names(manifest, "dependencies") {
        if allowed.iter().any(|dep| *dep == name) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower.contains("gpui")
            || name == "keyide"
            || name == "keyide-ui"
            || lower.contains("tree-sitter")
        {
            violations.push(name);
        }
    }
    violations
}

#[test]
fn platform_production_source_has_no_gpui_public_types_or_ecosystem_hardcoding() {
    let mut failures = Vec::new();
    for file in platform_source_files() {
        let source = fs::read_to_string(&file).expect("读取平台源码");
        let rel = relative_to_src(&file);
        for token in scan_public_api(&source) {
            failures.push(format!(
                "{rel}: public/production code uses GPUI type `{token}`"
            ));
        }
        for term in scan_ecosystem_hardcoding(&source) {
            failures.push(format!(
                "{rel}: production code hardcodes ecosystem term `{term}`"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "平台生产边界违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn platform_module_dependencies_stay_acyclic_and_one_way() {
    let mut failures = Vec::new();
    for file in platform_source_files() {
        let rel = relative_to_src(&file);
        let Some(module) = module_for_file(&rel) else {
            continue;
        };
        let source = fs::read_to_string(&file).expect("读取平台源码");
        let forbidden = forbidden_for_module(module);
        for target in scan_module_imports(&source, forbidden) {
            failures.push(format!(
                "{rel}: `{module}` 不得依赖 `{target}`（单向依赖约束）"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "平台模块依赖方向违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn cargo_dependencies_keep_platform_neutral() {
    let root = workspace_root();
    let platform_manifest =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
            .expect("读取平台 Cargo.toml");
    let violations = normal_dependency_violations(&platform_manifest, &[]);
    assert!(
        violations.is_empty(),
        "平台正式依赖出现 GPUI/产品/生态 crate: {violations:?}"
    );
    assert!(
        !cargo_dependency_names(&platform_manifest, "dependencies")
            .iter()
            .any(|dep| dep == "keyide-ui" || dep == "keyide"),
        "平台不得依赖 UI 适配层或根产品"
    );

    let ui_manifest =
        fs::read_to_string(root.join("ui/core/Cargo.toml")).expect("读取 keyide-ui Cargo.toml");
    let ui_deps = cargo_dependency_names(&ui_manifest, "dependencies");
    assert!(
        ui_deps.iter().any(|dep| dep == "keyide-platform"),
        "keyide-ui 必须依赖 keyide-platform: {ui_deps:?}"
    );
    assert!(
        !ui_deps.iter().any(|dep| dep == "keyide"),
        "keyide-ui 不得依赖根产品 crate: {ui_deps:?}"
    );

    let root_manifest =
        fs::read_to_string(root.join("app/Cargo.toml")).expect("读取组合根 Cargo.toml");
    let root_deps = cargo_dependency_names(&root_manifest, "dependencies");
    assert!(root_deps.iter().any(|dep| dep == "keyide-platform"));
    assert!(root_deps.iter().any(|dep| dep == "keyide-ui"));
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
            .expect("从 keyide-platform 源码目录向上应能找到包含 [workspace] 的根 Cargo.toml");
    }
}

fn collect_product_source_files(path: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let entry_path = entry.path();
        if entry_path.is_dir() {
            if entry_path.file_name().is_some_and(|name| name == "tests") {
                continue;
            }
            collect_product_source_files(&entry_path, out);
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

fn product_source_files() -> Vec<PathBuf> {
    let root = workspace_root().join("app/src");
    let mut files = Vec::new();
    collect_product_source_files(&root, &mut files);
    files.sort();
    files
}

fn product_relative(path: &Path) -> String {
    path.strip_prefix(workspace_root().join("app"))
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 产品静态插件单元边界（PLG-3）：返回文件所属单元名（`src/plugins/mod.rs` 是组合表，不在此列）。
fn product_plugin_unit(relative: &str) -> Option<&'static str> {
    let plugin_file = relative.strip_prefix("src/plugins/")?;
    if plugin_file == "mod.rs" {
        return None;
    }
    if plugin_file == "cmake.rs" || plugin_file.starts_with("cmake/") {
        Some("cmake")
    } else if plugin_file == "git.rs" {
        Some("git")
    } else if plugin_file == "vcs_github.rs" {
        Some("vcs-github")
    } else if plugin_file == "terminal.rs" {
        Some("terminal")
    } else if plugin_file == "platform.rs" || plugin_file.starts_with("platform/") {
        Some("platform")
    } else if plugin_file == "minimal.rs" {
        Some("minimal")
    } else {
        None
    }
}

/// 插件单元允许引用的产品共享接缝（产品约定与同属语言包单元的语法包）。
fn allowed_product_plugin_crate_imports(unit: &str, relative: &str) -> Vec<&'static str> {
    let mut allowed = vec!["crate::product_conventions"];
    if relative == "src/language_pack.rs" || unit == "language-pack" {
        allowed.push("crate::language::syntax");
        allowed.push("crate::language::psi");
    }
    allowed
}

fn scan_plugin_unit_boundaries(relative: &str, source: &str) -> Vec<String> {
    let code = production_code(source);
    let unit = if relative == "src/language_pack.rs" {
        Some("language-pack")
    } else if relative.starts_with("src/language/syntax/") {
        Some("syntax")
    } else {
        product_plugin_unit(relative)
    };
    let Some(unit) = unit else {
        return Vec::new();
    };
    let mut violations = Vec::new();
    if find_module_import(&code, "plugins") {
        // `crate::plugins::<other>` 是插件间直接引用内部；静态插件单元只能经 contract/EP。
        violations.push(format!(
            "{relative}: 插件单元 `{unit}` 不得引用 crate::plugins 内部"
        ));
    }
    for other in [
        "cmake",
        "git",
        "platform",
        "terminal",
        "vcs_github",
        "minimal",
    ] {
        if other != unit && code.contains(&format!("super::{other}")) {
            violations.push(format!(
                "{relative}: 插件单元 `{unit}` 不得通过 super 直接引用兄弟插件 `{other}`"
            ));
        }
    }
    if find_ident(&code, "gpui_kit") || find_ident(&code, "gpui") {
        violations.push(format!(
            "{relative}: 插件单元 `{unit}` 不得依赖 GPUI/UI 宿主"
        ));
    }
    // 插件单元只允许产品约定/同单元语法包作为 crate 接缝，其余应走 keyide_platform 公共契约。
    let allowed = allowed_product_plugin_crate_imports(unit, relative);
    let mut offset = 0;
    while let Some(pos) = code[offset..].find("crate::") {
        let start = offset + pos;
        let rest = &code[start..];
        let mut matched = false;
        for prefix in &allowed {
            if rest.starts_with(prefix) {
                matched = true;
                break;
            }
        }
        if matched {
            offset = start + "crate::".len();
            continue;
        }
        if rest.starts_with("crate::self") || rest.starts_with("crate::super") {
            offset = start + "crate::".len();
            continue;
        }
        let end = rest
            .find(|ch: char| !(is_ident_char(ch) || ch == ':'))
            .unwrap_or(rest.len());
        violations.push(format!(
            "{relative}: 插件单元 `{unit}` 绕过公共契约引用产品内部 `{}`",
            &rest[..end]
        ));
        offset = start + end.max(1);
    }
    violations
}

fn scan_product_ui_plugin_imports(relative: &str, source: &str) -> Vec<String> {
    if relative.starts_with("src/plugins/") || relative == "src/product.rs" {
        return Vec::new();
    }
    let code = production_code(source);
    let mut violations = Vec::new();
    let mut offset = 0;
    while let Some(pos) = code[offset..].find("crate::plugins::") {
        let start = offset + pos + "crate::plugins::".len();
        let rest = &code[start..];
        let end = rest
            .find(|ch: char| !is_ident_char(ch))
            .unwrap_or(rest.len());
        let target = &rest[..end];
        if !target.is_empty() {
            violations.push(format!(
                "{relative}: 产品核心/UI 不得直接引用具体插件模块 `crate::plugins::{target}`"
            ));
        }
        offset = start + end.max(1);
    }
    if violations.is_empty() && find_module_import(&code, "plugins") {
        violations.push(format!(
            "{relative}: 产品核心/UI 不得直接引用 `crate::plugins` 静态插件模块"
        ));
    }
    violations
}

#[test]
fn product_static_plugins_respect_contract_boundaries_and_ui_isolated_from_concrete_plugins() {
    let mut failures = Vec::new();
    let mut seen_units = Vec::new();
    for file in product_source_files() {
        let relative = product_relative(&file);
        let source = fs::read_to_string(&file).expect("读取产品源码");
        if relative == "src/language_pack.rs" || relative.starts_with("src/language/syntax/") {
            seen_units.push(relative.clone());
        } else if let Some(unit) = product_plugin_unit(&relative) {
            seen_units.push(format!("{unit}:{relative}"));
        }
        failures.extend(scan_plugin_unit_boundaries(&relative, &source));
        failures.extend(scan_product_ui_plugin_imports(&relative, &source));
    }
    for unit in [
        "cmake",
        "git",
        "vcs-github",
        "terminal",
        "platform",
        "minimal",
    ] {
        assert!(
            seen_units
                .iter()
                .any(|entry| entry == unit || entry.starts_with(&format!("{unit}:"))),
            "缺少产品静态插件单元 {unit}: {seen_units:?}"
        );
    }
    // F-10：根包语言包薄入口迁出后，语言包产品数据单元位于 keyide-product-idea，
    // 语法/PSI provider 位于独立核心语言包 crate（下方边界用例继续校验）。
    assert!(
        workspace_root()
            .join("products/idea/src/language_pack.rs")
            .exists()
            && workspace_root()
                .join("language-packs/core/src/lib.rs")
                .exists(),
        "缺少语言包静态插件单元（keyide-product-idea::language_pack + keyide-language-pack-core）: {seen_units:?}"
    );
    assert!(
        failures.is_empty(),
        "产品静态插件边界违规:\n{}",
        failures.join("\n")
    );
}

/// F-9 独立核心语言包 crate 边界：只允许平台/UI + 经评审的语法/LSP seam 依赖，
/// 不直接依赖/使用 gpui/gpui-kit（测试 dev-dep 除外）、根包或产品包；资产仅限
/// `psi/queries/` 下的 locals 查询，且通用层无资产/include_str 泄漏。
#[test]
fn language_pack_core_crate_respects_boundary_and_generic_crates_have_no_assets() {
    let root = workspace_root();
    let manifest = fs::read_to_string(root.join("language-packs/core/Cargo.toml"))
        .expect("读取 keyide-language-pack-core Cargo.toml");
    let deps = cargo_dependency_names(&manifest, "dependencies");
    let allowed = [
        "keyide-platform",
        "tree-sitter",
        "tree-sitter-rust",
        "tree-sitter-c",
        "tree-sitter-cpp",
    ];
    let unexpected: Vec<&String> = deps
        .iter()
        .filter(|dep| !allowed.contains(&dep.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "keyide-language-pack-core 依赖超出评审白名单: {unexpected:?}"
    );
    for dep in &deps {
        assert!(
            !dep.starts_with("keyide-product") && dep != "keyide",
            "语言包核心 crate 不得依赖根包/产品包: {dep}"
        );
    }
    let dev_deps = cargo_dependency_names(&manifest, "dev-dependencies");
    for dep in &dev_deps {
        assert!(
            !dep.starts_with("keyide-product") && dep != "keyide",
            "语言包核心 crate 测试不得依赖根包/产品包: {dep}"
        );
    }

    let mut files = Vec::new();
    collect_product_source_files(&root.join("language-packs/core/src"), &mut files);
    let mut failures = Vec::new();
    let include_str_hits = std::cell::Cell::new(0usize);
    for file in files {
        let source = fs::read_to_string(&file).expect("读取语言包核心源码");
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
        if text.contains("include_bytes!") {
            failures.push(format!("{relative}: 语言包核心不得内嵌二进制资产"));
        }
        for line in text.lines() {
            if line.contains("include_str!") {
                include_str_hits.set(include_str_hits.get() + 1);
                if !line.contains("psi/queries/") {
                    failures.push(format!(
                        "{relative}: include_str! 仅允许 psi/queries 查询资产"
                    ));
                }
            }
        }
    }
    assert!(
        include_str_hits.get() >= 3,
        "语言包核心应保留 psi/queries locals 查询资产 include_str!"
    );

    for removed in [
        "src/language/psi.rs",
        "src/language/markdown_psi.rs",
        "src/language/providers.rs",
        "src/language/syntax",
        "src/language/psi",
    ] {
        assert!(
            !root.join(removed).exists(),
            "根包语言包实现/资产不得回流: {removed}"
        );
    }
    for query in ["rust.locals.scm", "c.locals.scm", "cpp.locals.scm"] {
        assert!(
            root.join("language-packs/core/src/psi/queries")
                .join(query)
                .exists(),
            "语言包查询资产应位于 keyide-language-pack-core: {query}"
        );
    }
    for file in platform_source_files() {
        let source = fs::read_to_string(&file).expect("读取平台源码");
        let text = production_text(&source);
        if text.contains("include_str!") || text.contains("include_bytes!") {
            failures.push(format!(
                "{}: 通用平台生产源码不得内嵌资产",
                relative_to_src(&file)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "F-9 语言包核心/通用层边界违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn language_pack_ui_crate_keeps_ui_adapter_boundary() {
    let root = workspace_root();
    let manifest = fs::read_to_string(root.join("language-packs/ui/Cargo.toml"))
        .expect("读取 keyide-language-pack-ui Cargo.toml");
    let deps = cargo_dependency_names(&manifest, "dependencies");
    let allowed = ["keyide-platform", "keyide-ui", "lsp-types", "anyhow"];
    let unexpected: Vec<&String> = deps
        .iter()
        .filter(|dep| !allowed.contains(&dep.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "keyide-language-pack-ui 依赖超出评审白名单: {unexpected:?}"
    );
    for dep in &deps {
        assert!(
            !dep.starts_with("keyide-product")
                && dep != "keyide"
                && dep != "gpui-kit"
                && dep != "gpui",
            "语言包 UI 适配层不得依赖根包/产品包/直接 gpui: {dep}"
        );
    }
    let dev_deps = cargo_dependency_names(&manifest, "dev-dependencies");
    assert!(
        dev_deps.iter().any(|dep| dep == "gpui-kit"),
        "语言包 UI 适配层测试需要 gpui-kit test-support: {dev_deps:?}"
    );
    for dep in &dev_deps {
        assert!(
            !dep.starts_with("keyide-product") && dep != "keyide" && dep != "gpui",
            "语言包 UI 适配层测试不得依赖根包/产品包/直接 gpui: {dep}"
        );
    }

    let mut files = Vec::new();
    collect_product_source_files(&root.join("language-packs/ui/src"), &mut files);
    assert!(!files.is_empty(), "应扫描到语言包 UI 适配层源码");
    let mut failures = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).expect("读取语言包 UI 适配层源码");
        let relative = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let code = production_code(&source);
        for token in ["gpui_kit", "gpui", "keyide_product", "keyide::"] {
            if find_ident(&code, token) || (token.ends_with("::") && code.contains(token)) {
                failures.push(format!("{relative}: 禁止出现 `{token}`"));
            }
        }
        let text = production_text(&source);
        if text.contains("include_bytes!") || text.contains("include_str!") {
            failures.push(format!("{relative}: UI 适配层不得内嵌资产"));
        }
    }
    assert!(
        failures.is_empty(),
        "语言包 UI 适配层边界违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn keyide_base_crate_stays_neutral_primitives() {
    let root = workspace_root();
    let manifest = fs::read_to_string(root.join("foundation/base/Cargo.toml"))
        .expect("读取 keyide-base Cargo.toml");
    let deps = cargo_dependency_names(&manifest, "dependencies");
    let allowed = ["serde", "serde_json", "regex", "tempfile"];
    let unexpected: Vec<&String> = deps
        .iter()
        .filter(|dep| !allowed.contains(&dep.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "keyide-base 依赖超出基础原语白名单: {unexpected:?}"
    );
    for dep in &deps {
        assert!(
            !dep.starts_with("keyide-") && dep != "gpui" && dep != "gpui-kit",
            "keyide-base 不得依赖平台/UI/产品/gpui: {dep}"
        );
    }
    let mut files = Vec::new();
    collect_product_source_files(&root.join("foundation/base/src"), &mut files);
    assert!(!files.is_empty(), "应扫描到 keyide-base 源码");
    let mut failures = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).expect("读取 keyide-base 源码");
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
            failures.push(format!("{relative}: keyide-base 不得内嵌资产"));
        }
    }
    assert!(
        failures.is_empty(),
        "keyide-base 边界违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn keyide_tasks_crate_depends_only_on_base_and_futures() {
    let root = workspace_root();
    let manifest = fs::read_to_string(root.join("foundation/tasks/Cargo.toml"))
        .expect("读取 keyide-tasks Cargo.toml");
    let deps = cargo_dependency_names(&manifest, "dependencies");
    let allowed = ["keyide-base", "futures"];
    let unexpected: Vec<&String> = deps
        .iter()
        .filter(|dep| !allowed.contains(&dep.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "keyide-tasks 依赖超出任务层白名单: {unexpected:?}"
    );
    assert!(
        deps.iter().any(|dep| dep == "keyide-base"),
        "keyide-tasks 必须依赖 keyide-base: {deps:?}"
    );
    let dev_deps = cargo_dependency_names(&manifest, "dev-dependencies");
    for dep in &dev_deps {
        assert!(
            !dep.starts_with("keyide-product")
                && dep != "keyide"
                && dep != "keyide-platform"
                && dep != "gpui",
            "keyide-tasks 测试不得依赖平台/产品/根包/直接 gpui: {dep}"
        );
    }
    let mut files = Vec::new();
    collect_product_source_files(&root.join("foundation/tasks/src"), &mut files);
    assert!(!files.is_empty(), "应扫描到 keyide-tasks 源码");
    let mut failures = Vec::new();
    for file in files {
        if file.file_name().and_then(|name| name.to_str()) == Some("test_runtime.rs") {
            // 仅 cfg(test) 使用的 GPUI 运行时夹具（对应平台 test_support::gpui_runtime）。
            continue;
        }
        let source = fs::read_to_string(&file).expect("读取 keyide-tasks 源码");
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
            failures.push(format!("{relative}: 任务层不得内嵌资产"));
        }
    }
    assert!(
        failures.is_empty(),
        "keyide-tasks 边界违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn keyide_settings_crate_stays_settings_core_only() {
    let root = workspace_root();
    let manifest = fs::read_to_string(root.join("foundation/settings/Cargo.toml"))
        .expect("读取 keyide-settings Cargo.toml");
    let deps = cargo_dependency_names(&manifest, "dependencies");
    let allowed = ["keyide-base", "serde", "serde_json"];
    let unexpected: Vec<&String> = deps
        .iter()
        .filter(|dep| !allowed.contains(&dep.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "keyide-settings 依赖超出设置核心白名单: {unexpected:?}"
    );
    for dep in &deps {
        assert!(
            !dep.starts_with("keyide-") || dep == "keyide-base",
            "keyide-settings 不得依赖平台业务/UI/产品 crate: {dep}"
        );
    }
    let mut files = Vec::new();
    collect_product_source_files(&root.join("foundation/settings/src"), &mut files);
    assert!(!files.is_empty(), "应扫描到 keyide-settings 源码");
    let mut failures = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).expect("读取 keyide-settings 源码");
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
            failures.push(format!("{relative}: 设置核心层不得内嵌资产"));
        }
    }
    assert!(
        failures.is_empty(),
        "keyide-settings 边界违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn workspace_crate_dependency_layers_stay_one_way() {
    let root = workspace_root();
    let allowed: &[(&str, &[&str])] = &[
        ("keyide-base", &[]),
        ("keyide-tasks", &["keyide-base"]),
        ("keyide-settings", &["keyide-base"]),
        ("keyide-plugin-api", &[]),
        ("keyide-plugin-signing", &["keyide-plugin-api"]),
        ("keyide-plugin-migrate", &["keyide-plugin-api"]),
        ("keyide-plugin-sdk", &[]),
        (
            "keyide-platform",
            &[
                "keyide-base",
                "keyide-tasks",
                "keyide-settings",
                "keyide-plugin-api",
                "keyide-plugin-signing",
                "keyide-plugin-migrate",
            ],
        ),
        ("keyide-ui-model", &["keyide-platform"]),
        ("keyide-ui", &["keyide-platform", "keyide-ui-model"]),
        ("keyide-language-pack-core", &["keyide-platform"]),
        ("keyide-language-pack-ui", &["keyide-platform", "keyide-ui"]),
        ("keyide-product-idea", &["keyide-platform", "keyide-ui"]),
        ("keyide-product-minimal", &["keyide-platform", "keyide-ui"]),
        ("keyide-plugin-git", &["keyide-platform", "keyide-ui"]),
        ("keyide-plugin-cmake", &["keyide-platform", "keyide-ui"]),
        (
            "keyide-plugin-vcs-github",
            &["keyide-platform", "keyide-ui"],
        ),
        ("keyide-plugin-terminal", &["keyide-platform", "keyide-ui"]),
        ("keyide-plugin-platform", &["keyide-platform"]),
        ("keyide-language-pack-rust", &["keyide-platform"]),
        (
            "keyide",
            &[
                "keyide-platform",
                "keyide-ui",
                "keyide-product-idea",
                "keyide-product-minimal",
                "keyide-plugin-git",
                "keyide-plugin-cmake",
                "keyide-plugin-terminal",
                "keyide-plugin-vcs-github",
                "keyide-plugin-vcs",
                "keyide-plugin-platform",
                "keyide-language-pack-core",
                "keyide-language-pack-ui",
                "keyide-language-pack-rust",
            ],
        ),
    ];
    for (crate_name, allowed_deps) in allowed {
        let crate_dir = match *crate_name {
            "keyide" => root.join("app"),
            "keyide-base" => root.join("foundation/base"),
            "keyide-tasks" => root.join("foundation/tasks"),
            "keyide-settings" => root.join("foundation/settings"),
            "keyide-plugin-api" => root.join("foundation/plugin-api"),
            "keyide-plugin-signing" => root.join("foundation/plugin-signing"),
            "keyide-plugin-migrate" => root.join("foundation/plugin-migrate"),
            "keyide-plugin-sdk" => root.join("foundation/plugin-sdk"),
            "keyide-platform" => root.join("platform"),
            "keyide-ui-model" => root.join("ui/model"),
            "keyide-ui" => root.join("ui/core"),
            "keyide-language-pack-core" => root.join("language-packs/core"),
            "keyide-language-pack-ui" => root.join("language-packs/ui"),
            "keyide-language-pack-rust" => root.join("language-packs/rust"),
            "keyide-product-idea" => root.join("products/idea"),
            "keyide-product-minimal" => root.join("products/minimal"),
            "keyide-plugin-git" => root.join("plugins/git"),
            "keyide-plugin-cmake" => root.join("plugins/cmake"),
            "keyide-plugin-vcs-github" => root.join("plugins/vcs-github"),
            "keyide-plugin-vcs" => root.join("plugins/vcs"),
            "keyide-plugin-terminal" => root.join("plugins/terminal"),
            "keyide-plugin-platform" => root.join("plugins/platform"),
            other => panic!("未登记 crate 目录映射: {other}"),
        };
        let manifest_path = crate_dir.join("Cargo.toml");
        let manifest = fs::read_to_string(&manifest_path)
            .unwrap_or_else(|error| panic!("读取 {} 失败: {error}", manifest_path.display()));
        let deps = cargo_dependency_names(&manifest, "dependencies");
        for dep in deps.iter().filter(|dep| dep.starts_with("keyide")) {
            assert!(
                allowed_deps.contains(&dep.as_str()),
                "crate `{crate_name}` 不得依赖 `{dep}`；允许的 keyide 依赖: {allowed_deps:?}"
            );
        }
    }
}

#[test]
fn workspace_layout_stays_layered_without_legacy_crates_dir() {
    let root = workspace_root();

    assert!(
        !root.join("crates").exists(),
        "仓库根不得重新出现旧 crates/ 目录；crate 应归入 app/foundation/platform/ui/language-packs/plugins/products 分层目录"
    );

    let required_dirs = [
        "app",
        "foundation",
        "platform",
        "ui",
        "language-packs",
        "plugins",
        "products",
        "docs",
        "tools",
        "packaging",
    ];
    for dir in required_dirs {
        assert!(root.join(dir).is_dir(), "缺少分层目录 `{dir}/`");
    }
    let mut unexpected_dirs = Vec::new();
    for entry in fs::read_dir(&root).expect("读取仓库根目录") {
        let entry = entry.expect("读取仓库根目录条目");
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "target" {
            continue;
        }
        if !required_dirs.contains(&name.as_str()) && name != "dist" {
            unexpected_dirs.push(name);
        }
    }
    unexpected_dirs.sort();
    assert!(
        unexpected_dirs.is_empty(),
        "仓库根出现未登记顶层目录 {unexpected_dirs:?}；允许目录: {required_dirs:?}"
    );

    let root_manifest = fs::read_to_string(root.join("Cargo.toml")).expect("读取根 Cargo.toml");
    assert!(
        root_manifest.contains("[workspace]"),
        "根 Cargo.toml 必须声明 [workspace]"
    );
    assert!(
        !root_manifest.contains("[package]"),
        "根 Cargo.toml 应为虚拟 workspace，组合根包位于 app/"
    );

    let mut platform_src_entries: Vec<String> = fs::read_dir(root.join("platform/src"))
        .expect("读取 platform/src")
        .map(|entry| {
            entry
                .expect("读取 platform/src 条目")
                .file_name()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    platform_src_entries.sort();
    let expected_platform_src = [
        "bin",
        "boundary_tests.rs",
        "contracts",
        "core",
        "execution",
        "extension_host",
        "indexing",
        "language",
        "lib.rs",
        "vcs",
        "workspace",
    ];
    assert_eq!(
        platform_src_entries,
        expected_platform_src.map(str::to_string),
        "platform/src 顶层只允许 lib.rs/boundary_tests.rs/bin 与 8 个领域桶"
    );

    let mut platform_files = platform_source_files();
    collect_platform_source_files(&root.join("platform/tests"), &mut platform_files);
    platform_files.sort();
    for file in platform_files {
        let source = fs::read_to_string(&file).expect("读取平台源码/测试");
        let relative = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        assert!(
            !source.contains("crates/"),
            "{relative}: 平台源码/测试不得硬编码旧 `crates/` 根路径"
        );
    }

    for relative in [
        "platform/src/boundary_tests.rs",
        "ui/core/src/boundary_tests.rs",
    ] {
        let source = fs::read_to_string(root.join(relative)).expect("读取 boundary_tests.rs");
        assert!(
            !source.contains(".join(\"..\")") && !source.contains(".join(\"../..\")"),
            "{relative}: 边界测试必须通过 workspace_root() 向上查找，不得依赖 ../ 深度假设"
        );
    }
}

#[test]
fn product_boundary_checks_catch_injected_plugin_and_ui_violations() {
    let bad_plugin = r#"
        use crate::plugins::git::GitVcs;
        use crate::debug::default_debug_adapter_config;
        use gpui_kit::App;
    "#;
    let hits = scan_plugin_unit_boundaries("src/plugins/cmake.rs", bad_plugin);
    assert!(
        hits.iter().any(|hit| hit.contains("crate::plugins")),
        "{hits:?}"
    );
    assert!(
        hits.iter().any(|hit| hit.contains("crate::debug")),
        "{hits:?}"
    );
    assert!(hits.iter().any(|hit| hit.contains("GPUI")), "{hits:?}");

    let bad_ui = "use crate::plugins::cmake::CMakePlugin;\n";
    let hits = scan_product_ui_plugin_imports("src/dock/panels.rs", bad_ui);
    assert!(
        hits.iter().any(|hit| hit.contains("crate::plugins::cmake")),
        "{hits:?}"
    );
    assert!(
        scan_product_ui_plugin_imports("src/product.rs", bad_ui).is_empty(),
        "组合根 product.rs 允许引用插件单元"
    );
}

#[test]
fn psi_core_module_has_no_grammar_lsp_or_gpui_dependencies() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/language/psi");
    let mut files = Vec::new();
    collect_platform_source_files(&root, &mut files);
    assert!(!files.is_empty(), "应扫描到 platform language/psi 生产源码");
    let mut failures = Vec::new();
    for file in files {
        let source = fs::read_to_string(&file).expect("读取 PSI 源码");
        let code = production_code(&source);
        let relative = file
            .strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR")))
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        for token in ["tree_sitter", "lsp_types", "gpui_kit", "gpui"] {
            if find_ident(&code, token) {
                failures.push(format!("{relative}: PSI 核心不得依赖 `{token}`"));
            }
        }
        // 平台 PSI 模块只通过 crate::language::types 等中性类型衔接，不得引用产品 crate。
        if find_ident(&code, "keyide_ui") || code.contains("tree-sitter") {
            failures.push(format!("{relative}: PSI 核心引用 UI 或 grammar"));
        }
    }
    assert!(
        failures.is_empty(),
        "PSI 核心边界违规:\n{}",
        failures.join("\n")
    );
}

fn project_inner_domain_service_fields(source: &str) -> Vec<&'static str> {
    let code = production_code(source);
    let Some(start) = code.find("struct ProjectInner {") else {
        return Vec::new();
    };
    let body = &code[start..];
    let Some(end) = body.find("\n}") else {
        return Vec::new();
    };
    let body = &body[..end];
    const DOMAIN_FIELDS: &[&str] = &[
        "vfs",
        "documents",
        "psi",
        "index",
        "search",
        "run_manager",
        "external_sync",
        "build_service",
    ];
    DOMAIN_FIELDS
        .iter()
        .copied()
        .filter(|field| {
            body.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
                .any(|token| token == *field)
        })
        .collect()
}

#[test]
fn project_inner_keeps_no_domain_service_fields() {
    let source =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/core/application.rs"))
            .expect("读取 application.rs");
    assert!(
        production_code(&source).contains("struct ProjectInner {"),
        "应能定位 ProjectInner 定义"
    );
    let hits = project_inner_domain_service_fields(&source);
    assert!(
        hits.is_empty(),
        "ProjectInner 不得再持有领域服务字段 {hits:?}，应只通过 ServiceContainer 解析"
    );
    let injected = "struct ProjectInner {\n    vfs: VfsService,\n    pub index: IndexService,\n}";
    let hits = project_inner_domain_service_fields(injected);
    assert_eq!(hits, vec!["vfs", "index"], "反向自测应识别注入的领域字段");
}

#[test]
fn product_packages_do_not_own_settings_catalog_contracts_or_page_implementations() {
    let root = workspace_root();
    let mut files = Vec::new();
    for dir in ["products/idea/src", "products/minimal/src"] {
        collect_product_source_files(&root.join(dir), &mut files);
    }
    files.sort();
    assert!(!files.is_empty(), "应扫描到产品包源码");
    let forbidden_idents = [
        "SettingsPagesHost",
        "SettingsPageModule",
        "SettingsTreeNode",
        "SettingsCatalogProvider",
        "SettingsPagesProvider",
        "SettingsSnapshot",
        "ConfigurableEP",
        "ConfigurableGroupDescriptor",
        "assemble_settings_snapshot",
        "settings_builtin",
        "settings_pages",
    ];
    let mut failures = Vec::new();
    for file in files {
        let relative = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let source = fs::read_to_string(&file).expect("读取产品包源码");
        let code = production_code(&source);
        for ident in forbidden_idents {
            if find_ident(&code, ident) {
                failures.push(format!("{relative}: 产品包不得持有 {ident}"));
            }
        }
        if code.contains("fn build_tree") {
            failures.push(format!("{relative}: 产品包不得实现设置目录构建器"));
        }
    }
    assert!(
        failures.is_empty(),
        "产品包设置归属边界违规:\n{}",
        failures.join("\n")
    );
}

#[test]
fn boundary_checks_catch_injected_violations() {
    let bad_api = "pub fn leak(cx: &gpui_kit::App, window: &gpui_kit::Window) {}\n";
    let api_hits = scan_public_api(bad_api);
    assert!(api_hits.iter().any(|hit| hit == "gpui_kit"));
    assert!(api_hits.iter().any(|hit| hit == "App"));

    let bad_eco = "pub const DEFAULT_BUILD_SYSTEM: &str = \"CMake\";\nconst GDB: &str = \"gdb\";\n";
    let eco_hits = scan_ecosystem_hardcoding(bad_eco);
    assert!(eco_hits.iter().any(|hit| hit == "cmake"));
    assert!(eco_hits.iter().any(|hit| hit == "gdb"));

    let bad_module = "use crate::language::LanguageRegistry;\nuse crate::index::IndexService;\n";
    let module_hits = scan_module_imports(bad_module, VFS_FORBIDDEN);
    assert!(module_hits.iter().any(|hit| hit == "language"));
    assert!(module_hits.iter().any(|hit| hit == "index"));

    let bad_cargo =
        "[dependencies]\ngpui-kit = { path = \"x\" }\nkeyide-ui = { path = \"../ui\" }\n";
    let cargo_hits = normal_dependency_violations(bad_cargo, &[]);
    assert!(cargo_hits.iter().any(|hit| hit == "gpui-kit"));
    assert!(cargo_hits.iter().any(|hit| hit == "keyide-ui"));

    let bad_ui_cargo = "[dependencies]\nkeyide = { path = \"..\" }\n";
    assert_eq!(
        normal_dependency_violations(bad_ui_cargo, &[]),
        vec!["keyide".to_string()]
    );
}
