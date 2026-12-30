//! 内置 Rust 语言包：Rust 文件类型、语言描述（`rust-analyzer` 带工程 Facet 门控）
//! 与 Cargo/Rust 工程标记识别。平台核心不认识 Rust；语言运行时只按 Facet 决定是否启动服务器。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use keyide_platform::application::Application;
use keyide_platform::file_types::FileTypeDescriptor;
use keyide_platform::language::{LanguageDescriptor, LanguageServerConfig};
use keyide_platform::plugin::PluginId;
use keyide_platform::project_model::{
    PROJECT_FACET_EP, ProjectFacet, ProjectFacetContribution, ProjectFacetDetector,
};

mod cargo;
mod run_config;
mod toolchain;

pub use cargo::CargoSystem;
pub use run_config::CARGO_CONFIGURATION_TYPE;
pub use toolchain::available_toolchains;

pub const RUST_LANGUAGE_ID: &str = "rust";
pub const RUST_FACET_KIND: &str = "rust";
pub const RUST_FACET_NAME: &str = "Rust";
pub const RUST_PACK_PLUGIN_ID: PluginId = PluginId("rust");

/// 识别 Rust/Cargo 工程的标记文件。与 rust-analyzer/oh-my-pi 的 root markers 约定保持一致。
pub const RUST_MARKERS: &[&str] = &["Cargo.toml", "rust-project.json", "rust-analyzer.toml"];

const MAX_SCAN_DEPTH: usize = 3;
const MAX_SCAN_DIRS: usize = 256;
const SKIPPED_DIRS: &[&str] = &[
    "target",
    "node_modules",
    "build",
    "dist",
    "out",
    "vendor",
    "bin",
    "obj",
    "__pycache__",
];

pub fn file_type_descriptors() -> Vec<FileTypeDescriptor> {
    vec![
        FileTypeDescriptor::new(RUST_LANGUAGE_ID, "Rust")
            .with_extension("rs")
            .with_icon("rust"),
    ]
}

pub fn language_descriptors() -> Vec<LanguageDescriptor> {
    use keyide_platform::vfs::FileType;
    vec![
        LanguageDescriptor::new(RUST_LANGUAGE_ID, "Rust", [FileType::new("rust")])
            .with_syntax("rust")
            .with_server(
                LanguageServerConfig::new("rust-analyzer").requiring_facet(RUST_FACET_KIND),
            ),
    ]
}

/// 内置 Rust 工程识别器：仅在工程根或其受限子目录发现 Cargo/Rust 标记时激活。
pub struct RustProjectFacetDetector;

impl ProjectFacetDetector for RustProjectFacetDetector {
    fn detect(&self, project_root: &Path) -> Vec<ProjectFacet> {
        let mut roots = Vec::new();
        let mut visited = 0;
        scan_marker_dirs(project_root, RUST_MARKERS, 0, &mut visited, &mut roots);
        roots
            .into_iter()
            .map(|root| ProjectFacet::new(RUST_FACET_KIND, RUST_FACET_NAME, root))
            .collect()
    }

    fn marker_names(&self) -> &'static [&'static str] {
        RUST_MARKERS
    }
}

pub fn install_project_detector(application: &Application) -> Result<(), String> {
    application
        .extensions()
        .register(
            &PROJECT_FACET_EP,
            RUST_PACK_PLUGIN_ID,
            0,
            ProjectFacetContribution::new(Arc::new(RustProjectFacetDetector)),
        )
        .map_err(|error| error.to_string())
}

/// 注册 Rust 工程识别器与 Cargo 外部系统（内置语言包装配入口）。
pub fn install(application: &Application) -> Result<(), String> {
    install_project_detector(application)?;
    application
        .extensions()
        .register(
            &keyide_platform::external_system::EXTERNAL_SYSTEM_EP,
            RUST_PACK_PLUGIN_ID,
            100,
            keyide_platform::external_system::ExternalSystemContribution::new(Arc::new(
                CargoSystem::new(),
            )),
        )
        .map_err(|error| error.to_string())?;
    run_config::register(application)
}

pub(crate) fn find_marker_dir(project_root: &Path, markers: &[&str]) -> Option<PathBuf> {
    let mut roots = Vec::new();
    let mut visited = 0;
    scan_marker_dirs(project_root, markers, 0, &mut visited, &mut roots);
    roots.into_iter().next()
}

fn scan_marker_dirs(
    dir: &Path,
    markers: &[&str],
    depth: usize,
    visited: &mut usize,
    out: &mut Vec<PathBuf>,
) {
    if depth > MAX_SCAN_DEPTH || *visited >= MAX_SCAN_DIRS {
        return;
    }
    *visited += 1;
    if markers.iter().any(|marker| dir.join(marker).is_file()) {
        out.push(dir.to_path_buf());
        return;
    }
    if depth == MAX_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries
        .flatten()
        .filter_map(|entry| {
            if !entry.file_type().ok()?.is_dir() {
                return None;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || SKIPPED_DIRS.contains(&name.as_ref()) {
                return None;
            }
            Some(entry.path())
        })
        .collect();
    children.sort();
    for child in children {
        if *visited >= MAX_SCAN_DIRS {
            break;
        }
        scan_marker_dirs(&child, markers, depth + 1, visited, out);
    }
}

// 说明：`RUST_MARKERS` 是识别器的标记集合；Cargo 外部系统单独只认 `Cargo.toml`，
// 由 `find_marker_dir` 使用同一受限扫描规则寻找嵌套 workspace。

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("keyide-rust-pack-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("建测试目录");
        root
    }

    #[test]
    fn rust_language_descriptor_requires_rust_project_facet() {
        let descriptor = language_descriptors()
            .into_iter()
            .next()
            .expect("Rust 描述");
        let server = descriptor.server.expect("rust-analyzer");
        assert_eq!(server.command, "rust-analyzer");
        assert_eq!(server.required_facets, vec![RUST_FACET_KIND.to_string()]);
        assert_eq!(
            file_type_descriptors()
                .into_iter()
                .map(|file_type| file_type.id.as_str().to_string())
                .collect::<Vec<_>>(),
            vec![RUST_LANGUAGE_ID.to_string()]
        );
    }

    #[test]
    fn detector_requires_cargo_markers_and_ignores_non_rust_directories() {
        let root = temp_root("detect");
        fs::write(root.join("main.rs"), "fn main() {}\n").expect("写 rs");
        assert!(
            RustProjectFacetDetector.detect(&root).is_empty(),
            "仅有 .rs 文件不能激活 Rust 工程"
        );

        fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n").expect("写 Cargo.toml");
        let facets = RustProjectFacetDetector.detect(&root);
        assert_eq!(facets.len(), 1);
        assert_eq!(facets[0].kind, RUST_FACET_KIND);
        assert_eq!(facets[0].root, root);

        let nested = root.join("crates").join("member");
        fs::create_dir_all(&nested).expect("建嵌套目录");
        fs::write(nested.join("Cargo.toml"), "[package]\nname = \"member\"\n")
            .expect("写嵌套 manifest");
        let skipped = root.join("target").join("debug");
        fs::create_dir_all(&skipped).expect("建 target");
        fs::write(
            skipped.join("Cargo.toml"),
            "[package]\nname = \"ignored\"\n",
        )
        .expect("写 target manifest");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn detector_finds_nested_cargo_project_when_root_has_no_marker() {
        let root = temp_root("nested");
        let nested = root.join("workspace").join("app");
        fs::create_dir_all(&nested).expect("建嵌套工程");
        fs::write(nested.join("Cargo.toml"), "[package]\nname = \"app\"\n").expect("写 manifest");
        let facets = RustProjectFacetDetector.detect(&root);
        assert_eq!(facets.len(), 1);
        assert_eq!(facets[0].root, nested);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn project_facets_activate_only_after_marker_exists() {
        let base = temp_root("project");
        let root = base.join("project");
        fs::create_dir_all(&root).expect("建工程");
        fs::write(root.join("main.rs"), "fn main() {}\n").expect("写 rs");
        let app = Application::new(base.join("config"));
        app.extensions()
            .declare(&PROJECT_FACET_EP)
            .expect("声明 Facet EP");
        install_project_detector(&app).expect("注册 Rust 检测器");
        let project = app.open_folder(&root).expect("打开文件夹");
        assert!(!project.facets().has_kind(RUST_FACET_KIND));
        assert!(!project.facets().refresh(), "没有变化不递增 revision");

        fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n").expect("写 manifest");
        assert!(project.facets().refresh());
        assert!(project.facets().has_kind(RUST_FACET_KIND));
        assert_eq!(
            project.facets().root_for_kind(RUST_FACET_KIND),
            Some(root.clone())
        );

        fs::remove_file(root.join("Cargo.toml")).expect("删 manifest");
        assert!(project.facets().refresh());
        assert!(!project.facets().has_kind(RUST_FACET_KIND));
        let _ = fs::remove_dir_all(&base);
    }
}
