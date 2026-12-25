//! Application-wide external tool definitions and argv-based diff launches.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use super::{
    DiffContentRequest, DiffError, DiffRequest, DiffService, EMPTY_CONTENT_SOURCE,
    WORKSPACE_CONTENT_SOURCE,
};
use crate::application::Application;
use crate::file_types::FileTypeRegistry;
use crate::settings::{SettingKey, SettingScope, SettingsService};
use crate::tasks::CancelToken;

pub const EXTERNAL_DIFF_TOOLS_PREFIX: &str =
    crate::product_settings_key_prefix!("tools.external-diff-tools");
pub const EXTERNAL_DIFF_TOOLS_KEY: &str =
    crate::product_settings_key_prefix!("tools.external-diff-tools.configuration");

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalToolKind {
    Diff,
    Merge,
}

impl ExternalToolKind {
    pub const ALL: [Self; 2] = [Self::Diff, Self::Merge];

    pub fn default_arguments(self) -> &'static str {
        match self {
            Self::Diff => "%1 %2 %3",
            Self::Merge => "%1 %2 %3 %4",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalTool {
    pub kind: ExternalToolKind,
    pub name: String,
    pub program: String,
    pub arguments: String,
    #[serde(default)]
    pub trust_exit_code: bool,
}

impl ExternalTool {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("外部工具名称不能为空".into());
        }
        if self.name == "Built-in" {
            return Err("Built-in 是保留的工具名称".into());
        }
        if self.trust_exit_code && self.kind != ExternalToolKind::Merge {
            return Err("仅合并工具可以信任进程退出代码".into());
        }
        self.validate_command()?;
        parse_arguments(&self.arguments)?;
        Ok(())
    }

    fn validate_command(&self) -> Result<(), String> {
        if self.program.trim().is_empty() || self.program.contains('\0') {
            return Err("请指定有效的程序路径".into());
        }
        #[cfg(windows)]
        if Path::new(self.program.trim_end_matches([' ', '.']))
            .extension()
            .and_then(OsStr::to_str)
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
        {
            return Err("请选择可直接执行的程序，而不是批处理文件".into());
        }
        if self.arguments.contains('\0') {
            return Err("参数模式不能包含空字符".into());
        }
        Ok(())
    }

    pub fn command(&self, files: ExternalToolFiles<'_>) -> Result<Command, String> {
        self.validate_command()?;
        let (kind, substitutions) = match files {
            ExternalToolFiles::Diff { left, right, base } => (
                ExternalToolKind::Diff,
                [Some(left), Some(right), base, None],
            ),
            ExternalToolFiles::Merge {
                left,
                right,
                base,
                output,
            } => (
                ExternalToolKind::Merge,
                [Some(left), Some(right), Some(base), Some(output)],
            ),
        };
        if self.kind != kind {
            return Err("工具组与请求类型不匹配".into());
        }
        let mut command = Command::new(&self.program);
        for token in parse_arguments(&self.arguments)? {
            let mut argument = OsString::new();
            let mut start = 0;
            let bytes = token.as_bytes();
            for (index, pair) in bytes.windows(2).enumerate() {
                let [b'%', digit] = pair else { continue };
                if !(b'1'..=if kind == ExternalToolKind::Merge {
                    b'4'
                } else {
                    b'3'
                })
                    .contains(digit)
                {
                    continue;
                }
                argument.push(&token[start..index]);
                if let Some(path) = substitutions[usize::from(digit - b'1')] {
                    argument.push(path);
                }
                start = index + 2;
            }
            argument.push(&token[start..]);
            if !argument
                .to_str()
                .is_some_and(|value| value.trim().is_empty())
            {
                command.arg(argument);
            }
        }
        Ok(command)
    }
}

/// Patterns are parsed before substituting any path. Quotes group arguments; backslashes
/// are literal (including in Windows paths) except when escaping a double quote.
fn parse_arguments(pattern: &str) -> Result<Vec<String>, String> {
    let mut arguments = Vec::new();
    let mut argument = String::new();
    let mut quoted = false;
    let mut chars = pattern.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => quoted = !quoted,
            '\\' if chars.peek() == Some(&'"') => {
                chars.next();
                argument.push('"');
            }
            ch if ch.is_whitespace() && !quoted => {
                if !argument.is_empty() {
                    arguments.push(std::mem::take(&mut argument));
                }
            }
            ch => argument.push(ch),
        }
    }
    if quoted {
        return Err("参数模式中的双引号未闭合".into());
    }
    if !argument.is_empty() {
        arguments.push(argument);
    }
    Ok(arguments)
}

pub enum ExternalToolFiles<'a> {
    Diff {
        left: &'a Path,
        right: &'a Path,
        base: Option<&'a Path>,
    },
    Merge {
        left: &'a Path,
        right: &'a Path,
        base: &'a Path,
        output: &'a Path,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ExternalToolSelection {
    /// `None` is the built-in viewer, not inheritance from the default row.
    pub diff: Option<String>,
    pub merge: Option<String>,
}

impl ExternalToolSelection {
    pub fn get(&self, kind: ExternalToolKind) -> Option<&str> {
        self.slot(kind).as_deref()
    }

    pub fn set(&mut self, kind: ExternalToolKind, tool_name: Option<String>) {
        match kind {
            ExternalToolKind::Diff => self.diff = tool_name,
            ExternalToolKind::Merge => self.merge = tool_name,
        }
    }

    fn slot(&self, kind: ExternalToolKind) -> &Option<String> {
        match kind {
            ExternalToolKind::Diff => &self.diff,
            ExternalToolKind::Merge => &self.merge,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalToolAssociation {
    pub file_type: String,
    pub tools: ExternalToolSelection,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ExternalDiffSettings {
    pub enabled: bool,
    pub tools: Vec<ExternalTool>,
    pub default_tools: ExternalToolSelection,
    pub associations: Vec<ExternalToolAssociation>,
}

impl ExternalDiffSettings {
    pub fn load(settings: &SettingsService) -> Self {
        settings
            .get_in(&external_diff_tools_key(), SettingScope::Application)
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    pub fn validate(&self) -> Result<(), String> {
        let mut names = HashSet::new();
        for tool in &self.tools {
            tool.validate()?;
            if !names.insert((tool.kind, tool.name.as_str())) {
                return Err(format!("工具组中已存在名为“{}”的工具", tool.name));
            }
        }
        let mut file_types = HashSet::new();
        for association in &self.associations {
            if association.file_type.trim().is_empty() || !file_types.insert(&association.file_type)
            {
                return Err(format!("文件类型无效或已存在：{}", association.file_type));
            }
        }
        for selection in self.selections() {
            for kind in ExternalToolKind::ALL {
                if let Some(name) = selection.get(kind)
                    && !names.contains(&(kind, name))
                {
                    return Err(format!("配置引用了未定义的工具：{name}"));
                }
            }
        }
        Ok(())
    }

    pub fn selections(&self) -> impl Iterator<Item = &ExternalToolSelection> {
        std::iter::once(&self.default_tools).chain(self.associations.iter().map(|row| &row.tools))
    }

    pub fn selections_mut(&mut self) -> impl Iterator<Item = &mut ExternalToolSelection> {
        std::iter::once(&mut self.default_tools)
            .chain(self.associations.iter_mut().map(|row| &mut row.tools))
    }

    pub fn tool_for(
        &self,
        kind: ExternalToolKind,
        path: &Path,
        file_types: &FileTypeRegistry,
    ) -> Option<&ExternalTool> {
        if !self.enabled {
            return None;
        }
        let file_type = file_types.classify(path);
        let name = self
            .associations
            .iter()
            .find(|row| row.file_type == file_type.as_str())
            .map_or(&self.default_tools, |row| &row.tools)
            .get(kind)?;
        self.tools
            .iter()
            .find(|tool| tool.kind == kind && tool.name == name)
    }
}

pub fn external_diff_tools_key() -> SettingKey<ExternalDiffSettings> {
    SettingKey::new(
        EXTERNAL_DIFF_TOOLS_KEY,
        "core",
        SettingScope::Application,
        ExternalDiffSettings::default(),
    )
    .with_validator(ExternalDiffSettings::validate)
}

/// Retains staged revisions through the IDE session: GUI launchers can exit before
/// their actual viewer opens the files. Failed launches and completed tests clean up immediately.
#[derive(Clone, Default)]
pub struct ExternalDiffSession(Arc<Mutex<Option<TempDir>>>);

impl ExternalDiffSession {
    fn directory(&self) -> io::Result<TempDir> {
        let mut root = self.0.lock().expect("external diff session lock poisoned");
        if root.is_none() {
            *root = Some(
                tempfile::Builder::new()
                    .prefix("keyide-external-diff-")
                    .tempdir()?,
            );
        }
        tempfile::tempdir_in(
            root.as_ref()
                .expect("external diff session directory")
                .path(),
        )
    }

    pub fn prepare_diff(
        &self,
        tool: &ExternalTool,
        service: &DiffService,
        request: &DiffRequest,
        base: Option<&DiffContentRequest>,
        cancel: &CancelToken,
    ) -> Result<ExternalDiffInvocation, DiffError> {
        let directory = self.directory().map_err(io_error)?;
        let left = stage_input(directory.path(), "before", service, &request.left, cancel)?;
        let right = stage_input(directory.path(), "after", service, &request.right, cancel)?;
        let base = base
            .map(|content| stage_input(directory.path(), "base", service, content, cancel))
            .transpose()?;
        let command = tool
            .command(ExternalToolFiles::Diff {
                left: &left,
                right: &right,
                base: base.as_deref(),
            })
            .map_err(DiffError::Failed)?;
        Ok(ExternalDiffInvocation {
            command,
            directory,
            _session: self.clone(),
        })
    }
}

fn stage_input(
    directory: &Path,
    label: &str,
    service: &DiffService,
    request: &DiffContentRequest,
    cancel: &CancelToken,
) -> Result<PathBuf, DiffError> {
    if cancel.is_cancelled() {
        return Err(DiffError::Cancelled);
    }
    match request.source.as_str() {
        WORKSPACE_CONTENT_SOURCE => {
            let path = if request.path.is_absolute() {
                request.path.clone()
            } else {
                request.root.join(&request.path)
            };
            if !std::fs::metadata(&path).map_err(io_error)?.is_file() {
                return Err(DiffError::ContentNotFound(path.display().to_string()));
            }
            Ok(path)
        }
        EMPTY_CONTENT_SOURCE => {
            write_input(directory, label, OsStr::new("no_content.tmp"), &[]).map_err(io_error)
        }
        _ => {
            let name = request
                .path
                .file_name()
                .unwrap_or_else(|| OsStr::new("content.tmp"));
            let bytes = service.read_bytes(request, cancel)?;
            write_input(directory, label, name, &bytes).map_err(io_error)
        }
    }
}

fn write_input(directory: &Path, label: &str, name: &OsStr, content: &[u8]) -> io::Result<PathBuf> {
    let mut filename = OsString::from(label);
    filename.push("_");
    filename.push(name);
    let path = directory.join(filename);
    std::fs::write(&path, content)?;
    Ok(path)
}

fn io_error(error: io::Error) -> DiffError {
    DiffError::Failed(error.to_string())
}

pub struct ExternalDiffInvocation {
    command: Command,
    directory: TempDir,
    _session: ExternalDiffSession,
}

impl ExternalDiffInvocation {
    pub fn command(&self) -> &Command {
        &self.command
    }

    pub fn launch(mut self, cancel: &CancelToken) -> Result<(), DiffError> {
        if cancel.is_cancelled() {
            return Err(DiffError::Cancelled);
        }
        let child = self
            .command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(io_error)?;
        // The enclosing application session owns this directory after launch.
        let _ = self.directory.keep();
        #[cfg(unix)]
        std::thread::spawn(move || {
            let mut child = child;
            let _ = child.wait();
        });
        #[cfg(not(unix))]
        drop(child);
        Ok(())
    }
}

pub enum ExternalToolTest {
    Diff,
    ThreeSideDiff,
    Merge,
}

pub struct ExternalToolTestResult {
    pub command: String,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: ExitStatus,
    /// A private sample output. The settings test never writes project files.
    pub merge_output: Option<Vec<u8>>,
}

impl ExternalToolTest {
    pub fn run(self, tool: &ExternalTool) -> Result<ExternalToolTestResult, DiffError> {
        let directory = tempfile::tempdir().map_err(io_error)?;
        let path = directory.path();
        let name = OsStr::new("sample.txt");
        let left = write_input(path, "left", name, b"Left file content\n").map_err(io_error)?;
        let right = write_input(path, "right", name, b"Right file content\n").map_err(io_error)?;
        let base = (!matches!(self, Self::Diff))
            .then(|| write_input(path, "base", name, b"Base file content\n"))
            .transpose()
            .map_err(io_error)?;
        let output = matches!(self, Self::Merge)
            .then(|| {
                write_input(
                    path,
                    "merge_result",
                    name,
                    b"Original output file content\n",
                )
            })
            .transpose()
            .map_err(io_error)?;
        let files = match (&base, &output) {
            (Some(base), Some(output)) => ExternalToolFiles::Merge {
                left: &left,
                right: &right,
                base,
                output,
            },
            _ => ExternalToolFiles::Diff {
                left: &left,
                right: &right,
                base: base.as_deref(),
            },
        };
        let mut command = tool.command(files).map_err(DiffError::Failed)?;
        let command_text = format!("{command:?}");
        let result = command.output().map_err(io_error)?;
        let merge_output = output
            .filter(|_| !tool.trust_exit_code || result.status.success())
            .map(std::fs::read)
            .transpose()
            .map_err(io_error)?;
        Ok(ExternalToolTestResult {
            command: command_text,
            stdout: result.stdout,
            stderr: result.stderr,
            status: result.status,
            merge_output,
        })
    }
}

pub(crate) fn install_application_services(application: &Application) {
    application
        .settings_service()
        .register(&external_diff_tools_key())
        .expect("register external diff tools setting");
    application
        .services()
        .register(ExternalDiffSession::default());
}
