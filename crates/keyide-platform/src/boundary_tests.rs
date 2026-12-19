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
    "clion", "cmake", "gdb", "git", "rust", "cargo", "cpp", "java", "kotlin", "intellij", "vscode",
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
    if relative.starts_with("file_types.rs") {
        Some("file_types")
    } else if relative.starts_with("vfs.rs") || relative.starts_with("vfs/") {
        Some("vfs")
    } else if relative.starts_with("language/") {
        Some("language")
    } else if relative.starts_with("index/") {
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
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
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

    let ui_manifest = fs::read_to_string(root.join("crates/keyide-ui/Cargo.toml"))
        .expect("读取 keyide-ui Cargo.toml");
    let ui_deps = cargo_dependency_names(&ui_manifest, "dependencies");
    assert!(
        ui_deps.iter().any(|dep| dep == "keyide-platform"),
        "keyide-ui 必须依赖 keyide-platform: {ui_deps:?}"
    );
    assert!(
        !ui_deps.iter().any(|dep| dep == "keyide"),
        "keyide-ui 不得依赖根产品 crate: {ui_deps:?}"
    );

    let root_manifest = fs::read_to_string(root.join("Cargo.toml")).expect("读取根 Cargo.toml");
    let root_deps = cargo_dependency_names(&root_manifest, "dependencies");
    assert!(root_deps.iter().any(|dep| dep == "keyide-platform"));
    assert!(root_deps.iter().any(|dep| dep == "keyide-ui"));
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
