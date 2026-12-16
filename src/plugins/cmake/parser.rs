//! 轻量 CMakeLists.txt 解析：只覆盖目标/源码/include/依赖等声明式子集。
//!
//! 不是完整 CMake 解释器：条件分支、函数、`file(GLOB)`、generator expression 不展开；
//! 真正的编译数据库由外部 `cmake` 配置生成，解析模型只服务 Project View / 文件归属。

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use keyide_platform::project_model::{ContentRoot, Module, ModuleKind, OrderEntry, SourceRoot};
use keyide_platform::vfs::LocalFileSystem;

mod lexer;

use lexer::{Command, tokenize_commands};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ParsedCMakeProject {
    pub project_name: Option<String>,
    pub modules: Vec<Module>,
    pub warnings: Vec<String>,
}

struct TargetDraft {
    name: String,
    kind: ModuleKind,
    declared_in: PathBuf,
    sources: Vec<PathBuf>,
    include_dirs: Vec<PathBuf>,
    links: Vec<String>,
}

struct ParseState {
    root: PathBuf,
    project_name: Option<String>,
    targets: Vec<TargetDraft>,
    warnings: Vec<String>,
}

const MAX_SUBDIR_DEPTH: usize = 16;

pub(crate) fn parse_cmake_project(root: &Path) -> Result<ParsedCMakeProject, String> {
    let root = root.to_path_buf();
    let mut state = ParseState {
        root: root.clone(),
        project_name: None,
        targets: Vec::new(),
        warnings: Vec::new(),
    };
    let mut vars = HashMap::new();
    vars.insert(
        "PROJECT_SOURCE_DIR".to_string(),
        root.to_string_lossy().into_owned(),
    );
    vars.insert(
        "CMAKE_SOURCE_DIR".to_string(),
        root.to_string_lossy().into_owned(),
    );
    state.parse_dir(&root, &vars, 0)?;
    Ok(state.finish())
}

impl ParseState {
    fn parse_dir(
        &mut self,
        dir: &Path,
        inherited: &HashMap<String, String>,
        depth: usize,
    ) -> Result<(), String> {
        if depth > MAX_SUBDIR_DEPTH {
            self.warnings.push(format!(
                "add_subdirectory 嵌套过深，已跳过 {}",
                dir.display()
            ));
            return Ok(());
        }
        let path = dir.join("CMakeLists.txt");
        let text = LocalFileSystem
            .read_text(&path)
            .map_err(|err| format!("读取 {} 失败: {err}", path.display()))?;
        let mut vars = inherited.clone();
        vars.insert(
            "CMAKE_CURRENT_SOURCE_DIR".into(),
            dir.to_string_lossy().into_owned(),
        );
        vars.insert(
            "CMAKE_CURRENT_LIST_DIR".into(),
            dir.to_string_lossy().into_owned(),
        );
        vars.insert(
            "CMAKE_CURRENT_LIST_FILE".into(),
            path.to_string_lossy().into_owned(),
        );

        for command in tokenize_commands(&text) {
            let args = expand_args(&command.args, &vars);
            match command.name.as_str() {
                "project" => self.on_project(&args, &mut vars),
                "set" => self.on_set(&args, &mut vars),
                "add_subdirectory" => self.on_add_subdirectory(dir, &args, &vars, depth),
                "add_executable" => self.on_add_target(dir, &args, ModuleKind::Executable),
                "add_library" => self.on_add_target(dir, &args, ModuleKind::Library),
                "target_sources" => self.on_target_sources(dir, &args),
                "target_include_directories" => self.on_target_includes(dir, &args),
                "target_link_libraries" => self.on_target_links(&args),
                _ => {}
            }
        }
        Ok(())
    }

    fn on_project(&mut self, args: &[String], vars: &mut HashMap<String, String>) {
        let Some(name) = args
            .iter()
            .find(|arg| !arg.is_empty() && !arg.starts_with('-'))
        else {
            return;
        };
        if self.project_name.is_none() {
            self.project_name = Some(name.clone());
        }
        vars.insert("PROJECT_NAME".into(), name.clone());
        vars.insert("CMAKE_PROJECT_NAME".into(), name.clone());
    }

    fn on_set(&self, args: &[String], vars: &mut HashMap<String, String>) {
        let Some(name) = args.first() else {
            return;
        };
        let end = args
            .iter()
            .position(|arg| arg == "CACHE" || arg == "PARENT_SCOPE")
            .unwrap_or(args.len());
        let value = args.get(1..end).unwrap_or(&[]).join(";");
        vars.insert(name.clone(), value);
    }

    fn on_add_subdirectory(
        &mut self,
        dir: &Path,
        args: &[String],
        vars: &HashMap<String, String>,
        depth: usize,
    ) {
        let Some(sub) = args.first() else {
            return;
        };
        if sub.is_empty() || sub.contains("$<") {
            return;
        }
        let sub_dir = resolve_path(dir, sub);
        if let Err(err) = self.parse_dir(&sub_dir, vars, depth + 1) {
            self.warnings
                .push(format!("跳过子目录 {}：{err}", sub_dir.display()));
        }
    }

    fn on_add_target(&mut self, dir: &Path, args: &[String], kind: ModuleKind) {
        let Some(name) = args.first().filter(|name| !name.is_empty()) else {
            return;
        };
        if self.targets.iter().any(|target| &target.name == name) {
            self.warnings
                .push(format!("目标重复声明，已忽略后者：{name}"));
            return;
        }
        let mut sources = Vec::new();
        let mut skipped_alias = false;
        for arg in args.iter().skip(1) {
            if matches!(
                arg.as_str(),
                "STATIC"
                    | "SHARED"
                    | "MODULE"
                    | "OBJECT"
                    | "INTERFACE"
                    | "GLOBAL"
                    | "WIN32"
                    | "MACOSX_BUNDLE"
                    | "EXCLUDE_FROM_ALL"
            ) {
                continue;
            }
            if arg == "ALIAS" || arg == "IMPORTED" {
                skipped_alias = true;
                break;
            }
            if let Some(source) = source_path(dir, arg) {
                sources.push(source);
            }
        }
        if skipped_alias {
            return;
        }
        self.targets.push(TargetDraft {
            name: name.clone(),
            kind,
            declared_in: dir.to_path_buf(),
            sources,
            include_dirs: Vec::new(),
            links: Vec::new(),
        });
    }

    fn on_target_sources(&mut self, dir: &Path, args: &[String]) {
        let Some(target) = args.first().and_then(|name| self.target_mut(name)) else {
            return;
        };
        for arg in args.iter().skip(1) {
            if is_scope_keyword(arg) {
                continue;
            }
            if let Some(source) = source_path(dir, arg) {
                target.sources.push(source);
            }
        }
    }

    fn on_target_includes(&mut self, dir: &Path, args: &[String]) {
        let root = self.root.clone();
        let Some(target) = args.first().and_then(|name| self.target_mut(name)) else {
            return;
        };
        for arg in args.iter().skip(1) {
            if is_scope_keyword(arg) || matches!(arg.as_str(), "SYSTEM" | "BEFORE" | "AFTER") {
                continue;
            }
            if arg.contains("$<") {
                continue;
            }
            let path = resolve_path(dir, arg);
            if path.starts_with(&root) {
                target.include_dirs.push(path);
            }
        }
    }

    fn on_target_links(&mut self, args: &[String]) {
        let Some(target) = args.first().and_then(|name| self.target_mut(name)) else {
            return;
        };
        for arg in args.iter().skip(1) {
            if is_scope_keyword(arg)
                || matches!(arg.as_str(), "debug" | "optimized" | "general")
                || arg.contains("$<")
                || arg.contains('/')
                || arg.contains('\\')
                || arg.starts_with('-')
            {
                continue;
            }
            target.links.push(arg.clone());
        }
    }

    fn target_mut(&mut self, name: &str) -> Option<&mut TargetDraft> {
        self.targets.iter_mut().find(|target| target.name == name)
    }

    fn finish(self) -> ParsedCMakeProject {
        let names: HashSet<&str> = self
            .targets
            .iter()
            .map(|target| target.name.as_str())
            .collect();
        let mut modules = Vec::new();
        for target in &self.targets {
            let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
            for source in &target.sources {
                if let Some(parent) = source.parent()
                    && parent.starts_with(&self.root)
                {
                    dirs.insert(parent.to_path_buf());
                }
            }
            for include in &target.include_dirs {
                if include.starts_with(&self.root) {
                    dirs.insert(include.clone());
                }
            }
            if dirs.is_empty() {
                dirs.insert(target.declared_in.clone());
            }
            let content_roots = dirs
                .into_iter()
                .map(|dir| ContentRoot::new(dir.clone(), vec![SourceRoot::main(dir)]))
                .collect();
            let mut deps: Vec<String> = target
                .links
                .iter()
                .filter(|link| names.contains(link.as_str()) && *link != &target.name)
                .cloned()
                .collect();
            deps.sort();
            deps.dedup();
            let dependencies = deps.into_iter().map(OrderEntry::module).collect();
            modules.push(
                Module::new(&target.name, &target.name, target.kind, content_roots)
                    .with_dependencies(dependencies),
            );
        }
        ParsedCMakeProject {
            project_name: self.project_name,
            modules,
            warnings: self.warnings,
        }
    }
}

fn is_scope_keyword(arg: &str) -> bool {
    matches!(arg, "PRIVATE" | "PUBLIC" | "INTERFACE")
}

fn resolve_path(dir: &Path, value: &str) -> PathBuf {
    let path = Path::new(value);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        dir.join(path)
    }
}

fn source_path(dir: &Path, value: &str) -> Option<PathBuf> {
    if value.is_empty() || value.starts_with('-') || value.contains("$<") {
        return None;
    }
    Some(resolve_path(dir, value))
}

fn expand_args(args: &[String], vars: &HashMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    for arg in args {
        let expanded = expand_vars(arg, vars);
        for part in expanded.split(';') {
            if !part.is_empty() {
                out.push(part.to_string());
            }
        }
    }
    out
}

fn expand_vars(input: &str, vars: &HashMap<String, String>) -> String {
    let mut text = input.to_string();
    for _ in 0..8 {
        let Some(start) = text.find("${") else {
            break;
        };
        let Some(relative_end) = text[start + 2..].find('}') else {
            break;
        };
        let end = start + 2 + relative_end;
        let name = &text[start + 2..end];
        let value = vars.get(name).map(String::as_str).unwrap_or("");
        text.replace_range(start..=end, value);
    }
    text
}
