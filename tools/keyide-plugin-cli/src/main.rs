//! KeyIDE 第三方插件工具链：校验清单、打包 `.keyplugin`、生成最小插件工程。

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use keyide_plugin_api::{
    CommandPlace, CommandToggle, MANIFEST_FILE_NAME, MAX_MANIFEST_BYTES, ManifestError,
    PACKAGE_EXTENSION, PackageEntry, PackageLimits, PackageViolation, PermissionName,
    PluginCommandContribution, PluginContributions, PluginManifest, PluginPermission,
    PluginRuntime, PluginSettingContribution, PluginVersion, SettingKind, SettingScope,
    check_compatibility, parse_manifest, validate_manifest, validate_package_entries,
};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const USAGE: &str = "\
Usage:
  keyide-plugin validate <manifest.json | plugin-dir | package.keyplugin>...
  keyide-plugin pack <plugin-dir> [-o <output.keyplugin>]
  keyide-plugin scaffold <plugin-dir> --id <reverse.domain> --name <name>
                         [--publisher <name>] [--version <semver>] [--wasm]
  keyide-plugin <manifest.json | plugin-dir>...     (same as validate)

Validate manifest v1 / plugin API v1, pack a .keyplugin archive, or create
an example plugin project.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(first) = args.first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if matches!(first.as_str(), "-h" | "--help" | "help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let result = match first.as_str() {
        "validate" | "check" => validate_command(&args[1..]),
        "pack" => pack_command(&args[1..]),
        "scaffold" => scaffold_command(&args[1..]),
        value if value.starts_with('-') => Err(CliError::Usage(format!("Unknown option: {value}"))),
        _ => validate_command(&args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(CliError::Usage(message)) => {
            eprintln!("{message}\n\n{USAGE}");
            ExitCode::from(2)
        }
        Err(CliError::Failure(message)) => {
            if !message.is_empty() {
                eprintln!("{message}");
            }
            ExitCode::FAILURE
        }
    }
}

enum CliError {
    Usage(String),
    Failure(String),
}

impl From<String> for CliError {
    fn from(message: String) -> Self {
        Self::Failure(message)
    }
}

fn validate_command(args: &[String]) -> Result<(), CliError> {
    let mut paths = Vec::new();
    for arg in args {
        if matches!(arg.as_str(), "-h" | "--help") {
            println!("{USAGE}");
            return Ok(());
        }
        if arg.starts_with('-') {
            return Err(CliError::Usage(format!("Unknown option: {arg}")));
        }
        paths.push(PathBuf::from(arg));
    }
    if paths.is_empty() {
        return Err(CliError::Usage(
            "validate requires at least one manifest, directory or .keyplugin path".to_string(),
        ));
    }
    let mut failed = false;
    for path in paths {
        match validate_path(&path) {
            Ok(summary) => println!("{summary}"),
            Err(message) => {
                eprintln!("{message}");
                failed = true;
            }
        }
    }
    if failed {
        Err(CliError::Failure(String::new()))
    } else {
        Ok(())
    }
}

fn validate_path(path: &Path) -> Result<String, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("{}: cannot read metadata: {error}", path.display()))?;
    if metadata.is_dir() {
        return validate_manifest_file(&path.join(MANIFEST_FILE_NAME));
    }
    if path
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case(PACKAGE_EXTENSION))
    {
        return validate_package_file(path);
    }
    validate_manifest_file(path)
}

fn validate_manifest_file(path: &Path) -> Result<String, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("{}: cannot read manifest: {error}", path.display()))?;
    if metadata.len() > MAX_MANIFEST_BYTES {
        return Err(format!(
            "{}: manifest is {} bytes (limit {MAX_MANIFEST_BYTES})",
            path.display(),
            metadata.len()
        ));
    }
    let text = fs::read_to_string(path)
        .map_err(|error| format!("{}: cannot read manifest: {error}", path.display()))?;
    let manifest = parse_manifest(&text).map_err(|error| format_manifest_error(path, &error))?;
    Ok(summary(&manifest))
}

fn validate_package_file(path: &Path) -> Result<String, String> {
    let file = File::open(path)
        .map_err(|error| format!("{}: cannot open package: {error}", path.display()))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|error| format!("{}: invalid ZIP archive: {error}", path.display()))?;
    let limits = PackageLimits::default();
    if archive.len() > limits.max_entries {
        return Err(format!(
            "{}: package has {} entries (limit {})",
            path.display(),
            archive.len(),
            limits.max_entries
        ));
    }
    let mut entries = Vec::with_capacity(archive.len());
    let mut manifest_index = None;
    for index in 0..archive.len() {
        let file = archive.by_index(index).map_err(|error| {
            format!("{}: cannot read ZIP entry {index}: {error}", path.display())
        })?;
        let name = file.name().to_string();
        if !file.is_dir() && name.eq_ignore_ascii_case(MANIFEST_FILE_NAME) {
            manifest_index = Some(index);
        }
        entries.push(PackageEntry {
            path: name,
            uncompressed_size: file.size(),
            is_dir: file.is_dir(),
            is_symlink: file.is_symlink(),
        });
    }
    let manifest_index = manifest_index.ok_or_else(|| {
        format!(
            "{}: package root has no {MANIFEST_FILE_NAME}",
            path.display()
        )
    })?;
    let manifest_text = {
        let mut file = archive.by_index(manifest_index).map_err(|error| {
            format!(
                "{}: cannot read {MANIFEST_FILE_NAME}: {error}",
                path.display()
            )
        })?;
        if file.size() > limits.max_manifest_bytes {
            return Err(format!(
                "{}: manifest is {} bytes (limit {})",
                path.display(),
                file.size(),
                limits.max_manifest_bytes
            ));
        }
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(|error| {
            format!(
                "{}: {MANIFEST_FILE_NAME} is not UTF-8: {error}",
                path.display()
            )
        })?;
        text
    };
    let manifest =
        parse_manifest(&manifest_text).map_err(|error| format_manifest_error(path, &error))?;
    let violations = validate_package_entries(&manifest, &entries, &limits);
    if !violations.is_empty() {
        return Err(format_package_violations(path, &violations));
    }
    Ok(summary(&manifest))
}

fn pack_command(args: &[String]) -> Result<(), CliError> {
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "-o" | "--output" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    return Err(CliError::Usage(format!(
                        "{} requires a path",
                        args[index - 1]
                    )));
                };
                if output.replace(PathBuf::from(value)).is_some() {
                    return Err(CliError::Usage("output was specified twice".to_string()));
                }
            }
            value if value.starts_with('-') => {
                return Err(CliError::Usage(format!("Unknown option: {value}")));
            }
            value => {
                if input.replace(PathBuf::from(value)).is_some() {
                    return Err(CliError::Usage(
                        "pack accepts only one plugin directory".to_string(),
                    ));
                }
            }
        }
        index += 1;
    }
    let Some(input) = input else {
        return Err(CliError::Usage(
            "pack requires a plugin directory".to_string(),
        ));
    };
    let message = pack_plugin(&input, output.as_deref()).map_err(CliError::Failure)?;
    println!("{message}");
    Ok(())
}

fn pack_plugin(input: &Path, output: Option<&Path>) -> Result<String, String> {
    let metadata = fs::metadata(input)
        .map_err(|error| format!("{}: cannot read plugin directory: {error}", input.display()))?;
    if !metadata.is_dir() {
        return Err(format!("{}: not a directory", input.display()));
    }
    let manifest_path = input.join(MANIFEST_FILE_NAME);
    let manifest_size = fs::metadata(&manifest_path)
        .map_err(|error| format!("{}: cannot read manifest: {error}", manifest_path.display()))?
        .len();
    let limits = PackageLimits::default();
    if manifest_size > limits.max_manifest_bytes {
        return Err(format!(
            "{}: manifest is {manifest_size} bytes (limit {})",
            manifest_path.display(),
            limits.max_manifest_bytes
        ));
    }
    let manifest_text = fs::read_to_string(&manifest_path)
        .map_err(|error| format!("{}: cannot read manifest: {error}", manifest_path.display()))?;
    let manifest = parse_manifest(&manifest_text)
        .map_err(|error| format_manifest_error(&manifest_path, &error))?;

    let output_path = output.map(Path::to_path_buf).unwrap_or_else(|| {
        let name = input
            .file_name()
            .and_then(OsStr::to_str)
            .filter(|name| !name.is_empty())
            .unwrap_or("plugin");
        PathBuf::from(format!("{name}.{PACKAGE_EXTENSION}"))
    });
    let output_canonical = output_path.canonicalize().ok();
    let mut files = Vec::new();
    collect_files(
        input,
        input,
        &mut files,
        output_canonical.as_deref(),
        &limits,
    )?;
    files.sort_by(|left, right| {
        let left_manifest = left.0 == MANIFEST_FILE_NAME;
        let right_manifest = right.0 == MANIFEST_FILE_NAME;
        right_manifest
            .cmp(&left_manifest)
            .then_with(|| left.0.cmp(&right.0))
    });
    let entries: Vec<PackageEntry> = files
        .iter()
        .map(|(path, _, size)| PackageEntry::file(path.clone(), *size))
        .collect();
    let violations = validate_package_entries(&manifest, &entries, &limits);
    if !violations.is_empty() {
        return Err(format_package_violations(&manifest_path, &violations));
    }

    let output_name = output_path
        .file_name()
        .and_then(OsStr::to_str)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| format!("{}: invalid output path", output_path.display()))?;
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "{}: cannot create output directory: {error}",
                parent.display()
            )
        })?;
    }
    let temporary =
        output_path.with_file_name(format!(".{output_name}.{}.tmp", std::process::id()));
    if let Err(error) = write_package(&temporary, &files) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    if let Err(error) = fs::rename(&temporary, &output_path) {
        let _ = fs::remove_file(&temporary);
        return Err(format!(
            "{}: cannot write package: {error}",
            output_path.display()
        ));
    }
    let total: u64 = files.iter().map(|(_, _, size)| *size).sum();
    Ok(format!(
        "Packed {} {} -> {} ({} files, {} bytes)",
        manifest.id,
        manifest.version,
        output_path.display(),
        files.len(),
        total
    ))
}

fn collect_files(
    root: &Path,
    directory: &Path,
    out: &mut Vec<(String, PathBuf, u64)>,
    output_canonical: Option<&Path>,
    limits: &PackageLimits,
) -> Result<(), String> {
    let mut entries = fs::read_dir(directory)
        .map_err(|error| format!("{}: cannot read directory: {error}", directory.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("{}: cannot read directory: {error}", directory.display()))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| format!("{}: cannot read file type: {error}", path.display()))?;
        if file_type.is_symlink() {
            return Err(format!(
                "{}: symlinks are not allowed in a package",
                path.display()
            ));
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| format!("{}: file name is not UTF-8", path.display()))?;
        if file_type.is_dir() {
            if matches!(name.as_str(), ".git" | "node_modules" | "target") {
                continue;
            }
            collect_files(root, &path, out, output_canonical, limits)?;
            continue;
        }
        if !file_type.is_file() {
            return Err(format!("{}: unsupported file type", path.display()));
        }
        if let Some(output) = output_canonical
            && path.canonicalize().ok().as_deref() == Some(output)
        {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|_| format!("{}: path is outside plugin directory", path.display()))?;
        let mut components = Vec::new();
        for component in relative.components() {
            match component {
                Component::Normal(part) => components.push(
                    part.to_str()
                        .ok_or_else(|| format!("{}: path is not UTF-8", path.display()))?
                        .to_string(),
                ),
                _ => return Err(format!("{}: unsupported path component", path.display())),
            }
        }
        let relative_path = components.join("/");
        out.push((
            relative_path,
            path.clone(),
            entry
                .metadata()
                .map_err(|error| format!("{}: cannot read metadata: {error}", path.display()))?
                .len(),
        ));
        if out.len() > limits.max_entries {
            return Err(format!(
                "{}: package has more than {} files",
                root.display(),
                limits.max_entries
            ));
        }
    }
    Ok(())
}

fn write_package(output: &Path, files: &[(String, PathBuf, u64)]) -> Result<(), String> {
    let file = File::create(output)
        .map_err(|error| format!("{}: cannot create package: {error}", output.display()))?;
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (path, source, _) in files {
        writer
            .start_file(path.as_str(), options)
            .map_err(|error| format!("cannot write `{path}`: {error}"))?;
        let mut input = File::open(source)
            .map_err(|error| format!("{}: cannot open: {error}", source.display()))?;
        std::io::copy(&mut input, &mut writer)
            .map_err(|error| format!("{}: cannot read: {error}", source.display()))?;
    }
    writer
        .finish()
        .map_err(|error| format!("{}: cannot finish package: {error}", output.display()))?;
    Ok(())
}

fn scaffold_command(args: &[String]) -> Result<(), CliError> {
    let mut directory: Option<PathBuf> = None;
    let mut id: Option<String> = None;
    let mut name: Option<String> = None;
    let mut publisher = "Example".to_string();
    let mut version = "0.1.0".to_string();
    let mut wasm = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(());
            }
            "--id" | "--name" | "--publisher" | "--version" => {
                let flag = args[index].clone();
                index += 1;
                let Some(value) = args.get(index) else {
                    return Err(CliError::Usage(format!("{flag} requires a value")));
                };
                match flag.as_str() {
                    "--id" => id = Some(value.clone()),
                    "--name" => name = Some(value.clone()),
                    "--publisher" => publisher = value.clone(),
                    "--version" => version = value.clone(),
                    _ => {}
                }
            }
            "--wasm" => wasm = true,
            value if value.starts_with('-') => {
                return Err(CliError::Usage(format!("Unknown option: {value}")));
            }
            value => {
                if directory.replace(PathBuf::from(value)).is_some() {
                    return Err(CliError::Usage(
                        "scaffold accepts only one directory".to_string(),
                    ));
                }
            }
        }
        index += 1;
    }
    let directory = directory
        .ok_or_else(|| CliError::Usage("scaffold requires a target directory".to_string()))?;
    let id = id.ok_or_else(|| CliError::Usage("scaffold requires --id".to_string()))?;
    let name = name.ok_or_else(|| CliError::Usage("scaffold requires --name".to_string()))?;
    let version = PluginVersion::parse(&version)
        .map_err(|error| CliError::Failure(format!("invalid --version: {error}")))?;
    let manifest = scaffold_manifest(&id, &name, &publisher, version, wasm);
    let violations = validate_manifest(&manifest);
    if !violations.is_empty() {
        let message = violations
            .iter()
            .map(|violation| violation.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        return Err(CliError::Failure(message));
    }
    if let Err(error) = check_compatibility(&manifest, keyide_plugin_api::HOST_CONTRACT) {
        return Err(CliError::Failure(error.to_string()));
    }
    let message = write_scaffold(&directory, &manifest, wasm).map_err(CliError::Failure)?;
    println!("{message}");
    Ok(())
}

fn scaffold_manifest(
    id: &str,
    name: &str,
    publisher: &str,
    version: PluginVersion,
    wasm: bool,
) -> PluginManifest {
    let short = id.rsplit('.').next().unwrap_or("plugin");
    let (runtime, permissions, activation) = if wasm {
        (
            PluginRuntime::Wasm {
                component: "plugin.wasm".to_string(),
            },
            vec![PluginPermission::simple(PermissionName::Commands)],
            vec![keyide_plugin_api::PluginActivation::Startup],
        )
    } else {
        (
            PluginRuntime::Declarative,
            vec![
                PluginPermission::simple(PermissionName::Commands),
                PluginPermission::simple(PermissionName::Settings),
            ],
            Vec::new(),
        )
    };
    PluginManifest {
        manifest_version: keyide_plugin_api::PLUGIN_MANIFEST_VERSION,
        id: id.to_string(),
        name: name.to_string(),
        version,
        description: format!("{name} plugin for KeyIDE"),
        publisher: publisher.to_string(),
        license: None,
        api_version: keyide_plugin_api::PLUGIN_API_VERSION,
        runtime,
        permissions,
        dependencies: Vec::new(),
        contributes: PluginContributions {
            commands: vec![PluginCommandContribution {
                id: format!("{short}.hello"),
                title: format!("Hello from {name}"),
                icon: None,
                places: vec![CommandPlace::ActionSearch],
                toggle: CommandToggle::None,
            }],
            settings: if wasm {
                Vec::new()
            } else {
                vec![PluginSettingContribution {
                    key: format!("{short}.greeting"),
                    title: "Greeting".to_string(),
                    description: "Example setting generated by keyide-plugin scaffold".to_string(),
                    kind: SettingKind::String,
                    default: Some(serde_json::Value::String("Hello".to_string())),
                    scope: SettingScope::Application,
                }]
            },
            ..PluginContributions::default()
        },
        activation,
    }
}

fn write_scaffold(
    directory: &Path,
    manifest: &PluginManifest,
    wasm: bool,
) -> Result<String, String> {
    if directory.exists() {
        let mut entries = fs::read_dir(directory)
            .map_err(|error| format!("{}: cannot read directory: {error}", directory.display()))?;
        if entries.next().is_some() {
            return Err(format!("{}: directory is not empty", directory.display()));
        }
    } else {
        fs::create_dir_all(directory).map_err(|error| {
            format!("{}: cannot create directory: {error}", directory.display())
        })?;
    }
    let manifest_json = serde_json::to_string_pretty(manifest)
        .map_err(|error| format!("cannot serialize manifest: {error}"))?;
    let manifest_path = directory.join(MANIFEST_FILE_NAME);
    fs::write(&manifest_path, format!("{manifest_json}\n")).map_err(|error| {
        format!(
            "{}: cannot write manifest: {error}",
            manifest_path.display()
        )
    })?;
    let readme = if wasm {
        format!(
            "# {}\n\nBuild your WebAssembly component and place it at `plugin.wasm` next to `{MANIFEST_FILE_NAME}`.\n\nThen run:\n\n```\nkeyide-plugin validate .\nkeyide-plugin pack .\n```\n",
            manifest.name
        )
    } else {
        format!(
            "# {}\n\nThis declarative plugin has no code. Edit `{MANIFEST_FILE_NAME}` to add contributions.\n\nThen run:\n\n```\nkeyide-plugin validate .\nkeyide-plugin pack .\n```\n",
            manifest.name
        )
    };
    fs::write(directory.join("README.md"), readme)
        .map_err(|error| format!("{}: cannot write README: {error}", directory.display()))?;
    Ok(format!(
        "Created {} in {} ({})",
        manifest.id,
        directory.display(),
        if wasm {
            "wasm; add plugin.wasm before packing"
        } else {
            "declarative"
        }
    ))
}

fn summary(manifest: &PluginManifest) -> String {
    let runtime = match &manifest.runtime {
        PluginRuntime::Declarative => "declarative",
        PluginRuntime::Wasm { .. } => "wasm",
        PluginRuntime::TrustedProcess { .. } => "trusted_process",
    };
    let contributions = &manifest.contributes;
    format!(
        "OK {} {} [{}] api={} manifest={} permissions={} commands={} settings={} languages={} fileTypes={} debugAdapters={}",
        manifest.id,
        manifest.version,
        runtime,
        manifest.api_version,
        manifest.manifest_version,
        manifest.permissions.len(),
        contributions.commands.len(),
        contributions.settings.len(),
        contributions.languages.len(),
        contributions.file_types.len(),
        contributions.debug_adapters.len(),
    )
}

fn format_manifest_error(path: &Path, error: &ManifestError) -> String {
    match error {
        ManifestError::Json(message) => {
            format!("{}: invalid manifest JSON: {message}", path.display())
        }
        ManifestError::Invalid(violations) => format!(
            "{}:\n{}",
            path.display(),
            violations
                .iter()
                .map(|violation| format!("  {violation}"))
                .collect::<Vec<_>>()
                .join("\n")
        ),
        ManifestError::Incompatible(error) => format!("{}: {error}", path.display()),
    }
}

fn format_package_violations(path: &Path, violations: &[PackageViolation]) -> String {
    format!(
        "{}:\n{}",
        path.display(),
        violations
            .iter()
            .map(|violation| format!("  {violation}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}
