use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::*;
use crate::plugin::{Plugin, PluginDescriptor};
use crate::project_model::{Module, ModuleKind, ProjectModelSnapshot};

struct FakeSystem {
    id: &'static str,
    marker: &'static str,
}

impl ExternalProjectSystem for FakeSystem {
    fn id(&self) -> &'static str {
        self.id
    }

    fn display_name(&self) -> &'static str {
        match self.id {
            "cmake-fake" => "CMake Fake",
            _ => "Fake External System",
        }
    }

    fn can_import(&self, project_root: &Path) -> bool {
        project_root.join(self.marker).is_file()
    }

    fn import(
        &self,
        request: &ImportRequest,
        cancel: &CancelToken,
    ) -> Result<ImportResult, ImportError> {
        if cancel.is_cancelled() {
            return Err(ImportError::Cancelled);
        }
        let root = request.project_root.clone();
        let module = Module::new(
            self.id,
            self.display_name(),
            ModuleKind::Library,
            vec![crate::project_model::ContentRoot::new(
                root.join("src"),
                vec![crate::project_model::SourceRoot::main(root.join("src"))],
            )],
        );
        Ok(ImportResult {
            system_id: self.id.into(),
            model: ProjectModelSnapshot {
                modules: vec![module],
                ..Default::default()
            },
            compile_commands: Some(request.build_dir().join("compile_commands.json")),
            warnings: Vec::new(),
        })
    }
}

struct FakePlugin(Arc<dyn ExternalProjectSystem>);

impl Plugin for FakePlugin {
    fn descriptor(&self) -> PluginDescriptor {
        PluginDescriptor::new("example.fake-external", "Fake External", "0.1.0")
    }

    fn contribute(&self, host: &mut PluginHost<'_>) {
        contribute(host, 0, self.0.clone());
    }
}

#[test]
fn import_options_resolve_relative_and_default_build_dirs_and_round_trip_json() {
    let root = PathBuf::from("D:/demo");
    let default = ImportOptions::default();
    assert_eq!(default.build_dir_for(&root), root.join("build"));

    let relative = ImportOptions {
        build_dir: Some(PathBuf::from("out/debug")),
        extra_args: vec!["-G".into(), "Ninja".into()],
        env: vec![("CC".into(), "clang".into())],
    };
    assert_eq!(relative.build_dir_for(&root), root.join("out/debug"));
    let json = serde_json::to_string(&relative).expect("序列化 ImportOptions");
    let parsed: ImportOptions = serde_json::from_str(&json).expect("反序列化 ImportOptions");
    assert_eq!(parsed, relative);

    let absolute = ImportOptions {
        build_dir: Some(PathBuf::from("D:/builds/demo")),
        ..Default::default()
    };
    assert_eq!(
        absolute.build_dir_for(&root),
        PathBuf::from("D:/builds/demo")
    );
}

#[test]
fn plugin_contributed_external_system_is_detected_and_imports_in_background_shape() {
    let root = std::env::temp_dir().join(format!("keyide-external-{}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).ok();
    }
    std::fs::create_dir_all(&root).expect("建临时工程");
    std::fs::write(root.join("CMakeLists.txt"), "project(demo)\n").expect("写标记文件");

    let app = Application::new(root.join("config"));
    app.extensions()
        .declare(&EXTERNAL_SYSTEM_EP)
        .expect("声明外部系统扩展点");
    let system: Arc<dyn ExternalProjectSystem> = Arc::new(FakeSystem {
        id: "cmake-fake",
        marker: "CMakeLists.txt",
    });
    let plugin = FakePlugin(system);
    let report = app.load_plugins(&[&plugin]);
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    let detected = detect(&app, &root).expect("声明可导入的系统应被检出");
    assert_eq!(detected.id(), "cmake-fake");
    assert_eq!(detected.display_name(), "CMake Fake");

    let request = ImportRequest::new(&root, ImportOptions::default());
    let cancel = CancelToken::new();
    let result = detected.import(&request, &cancel).expect("fake 导入成功");
    assert_eq!(result.system_id, "cmake-fake");
    assert_eq!(result.model.modules.len(), 1);
    assert_eq!(result.model.modules[0].id, "cmake-fake");
    assert_eq!(
        result.compile_commands,
        Some(root.join("build").join("compile_commands.json"))
    );

    cancel.cancel();
    assert_eq!(
        detected.import(&request, &cancel),
        Err(ImportError::Cancelled)
    );

    let other = root.join("other");
    std::fs::create_dir_all(&other).expect("建其它目录");
    assert!(detect(&app, &other).is_none());
    assert_eq!(
        ImportError::ToolMissing("cmake".into()).to_string(),
        "构建工具不可用: cmake"
    );
    std::fs::remove_dir_all(&root).ok();
}
