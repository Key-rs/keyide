//! 将旧 `config/extensions/*.json`（v1/v2 Extension Host 清单）转换为规范 `keyide-plugin.json`。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use keyide_plugin_api::{
    MANIFEST_FILE_NAME, PluginManifest, PluginVersion, check_compatibility, parse_manifest,
    validate_manifest,
};
use serde_json::{Map, Value, json};

pub fn run(args: &[String]) -> Result<(), String> {
    let mut source: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                println!("Usage:\n  keyide-plugin migrate <legacy-extension.json> -o <plugin-dir>");
                return Ok(());
            }
            "-o" | "--output" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    return Err("-o requires a directory".to_string());
                };
                if output.replace(PathBuf::from(value)).is_some() {
                    return Err("output was specified twice".to_string());
                }
            }
            value if value.starts_with('-') => {
                return Err(format!("Unknown option: {value}"));
            }
            value => {
                if source.replace(PathBuf::from(value)).is_some() {
                    return Err("migrate accepts only one legacy manifest path".to_string());
                }
            }
        }
        index += 1;
    }
    let source = source.ok_or_else(|| "migrate requires a legacy manifest path".to_string())?;
    let output = output.ok_or_else(|| "migrate requires -o <plugin-dir>".to_string())?;
    let summary = migrate_manifest(&source, &output)?;
    println!(
        "Migrated {} {} -> {} (trusted_process; {} warnings)",
        summary.id,
        summary.version,
        summary.manifest_path.display(),
        summary.warnings
    );
    Ok(())
}

/// 迁移结果摘要（供 CLI 输出与 GUI 向导使用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationSummary {
    pub id: String,
    pub version: String,
    pub warnings: usize,
    pub manifest_path: PathBuf,
}

/// 将旧 Extension Host 清单转换为规范 `keyide-plugin.json`，并复制所需资产。
pub fn migrate_manifest(source: &Path, output: &Path) -> Result<MigrationSummary, String> {
    let text = fs::read_to_string(source)
        .map_err(|error| format!("{}: cannot read legacy manifest: {error}", source.display()))?;
    let legacy: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{}: invalid legacy JSON: {error}", source.display()))?;
    let root = legacy.as_object().ok_or_else(|| {
        format!(
            "{}: legacy manifest must be a JSON object",
            source.display()
        )
    })?;
    let legacy_dir = source.parent().unwrap_or_else(|| Path::new("."));
    if output.exists() {
        let mut entries = fs::read_dir(output)
            .map_err(|error| format!("{}: cannot read directory: {error}", output.display()))?;
        if entries.next().is_some() {
            return Err(format!("{}: directory is not empty", output.display()));
        }
    } else {
        fs::create_dir_all(output)
            .map_err(|error| format!("{}: cannot create directory: {error}", output.display()))?;
    }
    let mut warnings = Vec::new();
    let mut assets = Vec::new();
    let manifest = convert_manifest(root, legacy_dir, output, &mut assets, &mut warnings)?;
    let violations = validate_manifest(&manifest);
    if !violations.is_empty() {
        return Err(format!(
            "migrated manifest is invalid:\n{}",
            violations
                .iter()
                .map(|violation| format!("  {violation}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    check_compatibility(&manifest, keyide_plugin_api::HOST_CONTRACT)
        .map_err(|error| error.to_string())?;
    for (from, relative) in &assets {
        let to = output.join(relative);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("{}: cannot create directory: {error}", parent.display())
            })?;
        }
        fs::copy(from, &to).map_err(|error| {
            format!(
                "{}: cannot copy asset to {}: {error}",
                from.display(),
                to.display()
            )
        })?;
    }
    let json_text = serde_json::to_string_pretty(&manifest)
        .map_err(|error| format!("cannot serialize migrated manifest: {error}"))?;
    let manifest_path = output.join(MANIFEST_FILE_NAME);
    fs::write(&manifest_path, format!("{json_text}\n")).map_err(|error| {
        format!(
            "{}: cannot write manifest: {error}",
            manifest_path.display()
        )
    })?;
    let notes = migration_notes(&manifest, &warnings);
    fs::write(output.join("MIGRATION_NOTES.md"), notes).map_err(|error| {
        format!(
            "{}: cannot write migration notes: {error}",
            output.display()
        )
    })?;

    let mut check_text = fs::read_to_string(&manifest_path).map_err(|error| error.to_string())?;
    // 重新走公开解析器，确保迁移产物与 CLI validate 一致。
    check_text.push('\n');
    let _reparsed: PluginManifest = parse_manifest(&check_text)
        .map_err(|error| format!("migrated manifest does not parse: {error}"))?;
    Ok(MigrationSummary {
        id: manifest.id.clone(),
        version: manifest.version.to_string(),
        warnings: warnings.len(),
        manifest_path,
    })
}

fn convert_manifest(
    root: &Map<String, Value>,
    legacy_dir: &Path,
    output: &Path,
    assets: &mut Vec<(PathBuf, PathBuf)>,
    warnings: &mut Vec<String>,
) -> Result<PluginManifest, String> {
    let id = required_str(root, "id")?;
    let name = required_str(root, "name")?;
    let version_text = required_str(root, "version")?;
    let version = PluginVersion::parse(&version_text).map_err(|error| error.to_string())?;
    let publisher = root
        .get("publisher")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .unwrap_or("Unknown Publisher")
        .to_string();
    if publisher == "Unknown Publisher" {
        warnings
            .push("legacy manifest had no publisher; set a real publisher before signing".into());
    }
    let description = root
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let license = root
        .get("license")
        .and_then(Value::as_str)
        .map(str::to_string);
    let schema_version = root
        .get("schema_version")
        .or_else(|| root.get("schemaVersion"))
        .and_then(Value::as_u64)
        .unwrap_or(1);
    let api_version = root
        .get("api_version")
        .or_else(|| root.get("apiVersion"))
        .and_then(Value::as_u64)
        .unwrap_or(1);
    if schema_version > 2 || api_version > 2 {
        return Err(format!(
            "legacy schema/api version {schema_version}/{api_version} is newer than supported"
        ));
    }
    let entry = root
        .get("entry")
        .and_then(Value::as_object)
        .ok_or_else(|| "legacy manifest requires entry object".to_string())?;
    let raw_program = required_str(entry, "program")?;
    let program =
        normalize_asset_command(&raw_program, legacy_dir, output, assets, "entry.program")?;
    let args = string_array(entry.get("args"), "entry.args")?;
    let env = string_map(entry.get("env"), "entry.env")?;
    let working_directory = entry
        .get("working_directory")
        .or_else(|| entry.get("workingDirectory"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let mut permissions = Vec::<Value>::new();
    let mut add_permission = |permission: Value| {
        if !permissions.contains(&permission) {
            permissions.push(permission);
        }
    };
    if let Some(raw_permissions) = root.get("permissions") {
        let Some(items) = raw_permissions.as_array() else {
            return Err("permissions must be an array".to_string());
        };
        for (index, item) in items.iter().enumerate() {
            if let Some(permission) = map_permission(item, &program, &args, legacy_dir, warnings)
                .map_err(|error| format!("permissions[{index}]: {error}"))?
            {
                add_permission(permission);
            }
        }
    }
    // Any legacy process grant that was unconstrained or narrower is at least matched to entry.
    add_permission(json!({
        "name": "process",
        "constraints": {"program": program, "args": args}
    }));

    let contributes_raw = root
        .get("contributes")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut contributions = Map::new();
    if let Some(commands) = contributes_raw.get("commands") {
        let commands = convert_commands(commands)?;
        if !commands.is_empty() {
            add_permission(json!("commands"));
        }
        contributions.insert("commands".to_string(), Value::Array(commands));
    }
    if let Some(settings) = contributes_raw.get("settings") {
        let settings = settings
            .as_array()
            .ok_or_else(|| "contributes.settings must be an array".to_string())?
            .clone();
        if !settings.is_empty() {
            add_permission(json!("settings"));
        }
        contributions.insert("settings".to_string(), Value::Array(settings));
    }
    if let Some(languages) = contributes_raw.get("languages") {
        let languages =
            convert_languages(languages, legacy_dir, output, assets, &mut add_permission)?;
        if !languages.is_empty() {
            add_permission(json!("language"));
        }
        contributions.insert("languages".to_string(), Value::Array(languages));
    }
    if let Some(file_types) = contributes_raw
        .get("fileTypes")
        .or_else(|| contributes_raw.get("file_types"))
    {
        let file_types = convert_file_types(file_types)?;
        contributions.insert("fileTypes".to_string(), Value::Array(file_types));
    }
    if let Some(adapters) = contributes_raw
        .get("debugAdapters")
        .or_else(|| contributes_raw.get("debug_adapters"))
    {
        let adapters =
            convert_debug_adapters(adapters, legacy_dir, output, assets, &mut add_permission)?;
        if !adapters.is_empty() {
            add_permission(json!("debug_adapter"));
        }
        contributions.insert("debugAdapters".to_string(), Value::Array(adapters));
    }

    let mut activation = root
        .get("activation")
        .map(|value| string_array(Some(value), "activation"))
        .transpose()?
        .unwrap_or_default();
    if activation.is_empty() {
        activation.push("onStartup".to_string());
        warnings.push("activation was missing/empty; migrated as onStartup".into());
    }
    let dependencies = convert_dependencies(root.get("dependencies"))?;
    let mut runtime = Map::new();
    runtime.insert("type".to_string(), json!("trusted_process"));
    runtime.insert("program".to_string(), json!(program));
    if !args.is_empty() {
        runtime.insert("args".to_string(), json!(args));
    }
    if !env.is_empty() {
        runtime.insert("env".to_string(), json!(env));
    }
    if let Some(working_directory) = working_directory {
        runtime.insert("workingDirectory".to_string(), json!(working_directory));
    }
    let mut manifest = Map::new();
    manifest.insert("manifestVersion".to_string(), json!(1));
    manifest.insert("id".to_string(), json!(id));
    manifest.insert("name".to_string(), json!(name));
    manifest.insert("version".to_string(), json!(version.to_string()));
    manifest.insert("description".to_string(), json!(description));
    manifest.insert("publisher".to_string(), json!(publisher));
    if let Some(license) = license {
        manifest.insert("license".to_string(), json!(license));
    }
    manifest.insert("apiVersion".to_string(), json!(1));
    manifest.insert("runtime".to_string(), Value::Object(runtime));
    manifest.insert("permissions".to_string(), Value::Array(permissions));
    if !dependencies.is_empty() {
        manifest.insert("dependencies".to_string(), Value::Array(dependencies));
    }
    manifest.insert("contributes".to_string(), Value::Object(contributions));
    manifest.insert(
        "activation".to_string(),
        Value::Array(activation.into_iter().map(Value::String).collect()),
    );
    serde_json::from_value(Value::Object(manifest))
        .map_err(|error| format!("cannot build canonical manifest: {error}"))
}

fn map_permission(
    item: &Value,
    entry_program: &str,
    entry_args: &[String],
    legacy_dir: &Path,
    warnings: &mut Vec<String>,
) -> Result<Option<Value>, String> {
    let (raw_name, constraints) = match item {
        Value::String(name) => (name.clone(), None),
        Value::Object(object) => {
            let name = object
                .get("permission")
                .or_else(|| object.get("name"))
                .or_else(|| object.get("kind"))
                .and_then(Value::as_str)
                .ok_or_else(|| "permission object requires permission/name".to_string())?
                .to_string();
            let constraints = object
                .get("constraints")
                .and_then(Value::as_object)
                .cloned();
            (name, constraints)
        }
        _ => return Err("permission must be a string or object".to_string()),
    };
    let normalized = raw_name
        .trim()
        .to_ascii_lowercase()
        .replace(['_', '-', '.'], "");
    let constraint = |key: &str| constraints.as_ref().and_then(|map| map.get(key));
    match normalized.as_str() {
        "command" | "commands" => {
            if let Some(ids) = constraint("ids") {
                let mut value = Map::new();
                value.insert("name".to_string(), json!("commands"));
                let mut c = Map::new();
                c.insert("ids".to_string(), ids.clone());
                value.insert("constraints".to_string(), Value::Object(c));
                Ok(Some(Value::Object(value)))
            } else {
                Ok(Some(json!("commands")))
            }
        }
        "settings" => Ok(Some(json!("settings"))),
        "language" | "languages" => {
            if let Some(ids) = constraint("ids") {
                let mut value = Map::new();
                value.insert("name".to_string(), json!("language"));
                let mut c = Map::new();
                c.insert("ids".to_string(), ids.clone());
                value.insert("constraints".to_string(), Value::Object(c));
                Ok(Some(Value::Object(value)))
            } else {
                Ok(Some(json!("language")))
            }
        }
        "debugadapter" | "debugadapters" => Ok(Some(json!("debug_adapter"))),
        "processspawn" | "process" | "processexec" | "processexecute" => {
            let program = constraint("program")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    warnings.push(
                        "legacy unconstrained process permission narrowed to entry program".into(),
                    );
                    entry_program.to_string()
                });
            let args = constraint("args")
                .cloned()
                .unwrap_or_else(|| json!(entry_args));
            let mut c = Map::new();
            c.insert("program".to_string(), json!(program));
            c.insert("args".to_string(), args);
            let mut value = Map::new();
            value.insert("name".to_string(), json!("process"));
            value.insert("constraints".to_string(), Value::Object(c));
            Ok(Some(Value::Object(value)))
        }
        "network" | "networkhttp" | "http" => {
            let hosts = constraint("hosts").or_else(|| constraint("host")).cloned();
            let Some(hosts) = hosts else {
                return Err(
                    "legacy network permission has no hosts constraint; canonical network requires hosts"
                        .to_string(),
                );
            };
            let mut c = Map::new();
            c.insert("hosts".to_string(), hosts);
            let mut value = Map::new();
            value.insert("name".to_string(), json!("network"));
            value.insert("constraints".to_string(), Value::Object(c));
            Ok(Some(Value::Object(value)))
        }
        "filesystem" | "fs" => {
            let raw_roots = constraint("roots")
                .and_then(Value::as_array)
                .ok_or_else(|| "legacy filesystem permission requires roots".to_string())?;
            let mut roots = Vec::new();
            for value in raw_roots {
                let Some(text) = value.as_str() else {
                    return Err("filesystem roots must be strings".to_string());
                };
                roots.push(map_legacy_root(text, Some(legacy_dir))?);
            }
            let read = constraint("read").and_then(Value::as_bool);
            let write = constraint("write").and_then(Value::as_bool);
            if read != Some(true) && write != Some(true) {
                return Err("filesystem permission must allow read or write".to_string());
            }
            let mut c = Map::new();
            c.insert("roots".to_string(), json!(roots));
            c.insert("read".to_string(), json!(read.unwrap_or(false)));
            c.insert("write".to_string(), json!(write.unwrap_or(false)));
            let mut value = Map::new();
            value.insert("name".to_string(), json!("filesystem"));
            value.insert("constraints".to_string(), Value::Object(c));
            Ok(Some(Value::Object(value)))
        }
        other => Err(format!("unknown legacy permission `{other}`")),
    }
}

fn map_legacy_root(root: &str, legacy_dir: Option<&Path>) -> Result<String, String> {
    let normalized = root.trim().replace('\\', "/");
    if normalized == "workspace" || normalized == "/workspace" {
        return Ok("workspace".to_string());
    }
    if let Some(relative) = normalized.strip_prefix("/workspace/") {
        return Ok(format!("workspace:{relative}"));
    }
    if normalized.starts_with('/') || normalized.contains(':') {
        if let Some(legacy_dir) = legacy_dir
            && let Ok(stripped) = Path::new(root).strip_prefix(legacy_dir)
        {
            let rel = stripped
                .to_string_lossy()
                .replace('\\', "/")
                .trim_start_matches('/')
                .to_string();
            if rel.is_empty() {
                return Ok("workspace".to_string());
            }
            return Ok(format!("workspace:{rel}"));
        }
        return Err(format!(
            "filesystem root `{root}` is outside workspace; map it manually"
        ));
    }
    let trimmed = normalized.trim_start_matches("./").trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok("workspace".to_string());
    }
    if trimmed.split('/').any(|segment| segment == "..") {
        return Err(format!("filesystem root `{root}` contains `..`"));
    }
    Ok(format!("workspace:{trimmed}"))
}

fn convert_commands(value: &Value) -> Result<Vec<Value>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| "contributes.commands must be an array".to_string())?;
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let object = item
            .as_object()
            .ok_or_else(|| format!("contributes.commands[{index}] must be an object"))?;
        let id = required_str(object, "id")?;
        let title = object
            .get("text")
            .or_else(|| object.get("title"))
            .and_then(Value::as_str)
            .filter(|text| !text.trim().is_empty())
            .ok_or_else(|| format!("contributes.commands[{index}] requires text/title"))?
            .to_string();
        let mut command = Map::new();
        command.insert("id".to_string(), json!(id));
        command.insert("title".to_string(), json!(title));
        if let Some(icon) = object.get("icon") {
            command.insert("icon".to_string(), icon.clone());
        }
        let mut places = Vec::new();
        if let Some(raw_places) = object.get("places").and_then(Value::as_array) {
            for place in raw_places {
                if let Some(text) = place.as_str() {
                    places.push(json!(normalize_place(text)?));
                }
            }
        }
        command.insert("places".to_string(), Value::Array(places));
        if let Some(toggle) = object.get("toggle").and_then(Value::as_str) {
            let normalized = toggle.trim().to_ascii_lowercase();
            command.insert(
                "toggle".to_string(),
                json!(match normalized.as_str() {
                    "checkbox" => "checkbox",
                    "radio" => "radio",
                    _ => "none",
                }),
            );
        }
        out.push(Value::Object(command));
    }
    Ok(out)
}

fn normalize_place(text: &str) -> Result<&'static str, String> {
    let normalized = text
        .trim()
        .to_ascii_lowercase()
        .replace(['_', '-', '.'], "");
    match normalized.as_str() {
        "mainmenu" => Ok("mainMenu"),
        "maintoolbar" => Ok("mainToolbar"),
        "actionsearch" => Ok("actionSearch"),
        "editorpopup" => Ok("editorPopup"),
        "toolwindowpopup" => Ok("toolwindowPopup"),
        other => Err(format!("unknown command place `{other}`")),
    }
}

fn convert_languages(
    value: &Value,
    legacy_dir: &Path,
    output: &Path,
    assets: &mut Vec<(PathBuf, PathBuf)>,
    add_permission: &mut impl FnMut(Value),
) -> Result<Vec<Value>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| "contributes.languages must be an array".to_string())?;
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let object = item
            .as_object()
            .ok_or_else(|| format!("contributes.languages[{index}] must be an object"))?;
        let id = required_str(object, "id")?;
        let name = required_str(object, "name")?;
        let mut language = Map::new();
        language.insert("id".to_string(), json!(id));
        language.insert("name".to_string(), json!(name));
        let extensions = object
            .get("extensions")
            .or_else(|| object.get("file_types"))
            .map(|value| string_array(Some(value), "language.extensions"))
            .transpose()?
            .unwrap_or_default();
        language.insert("extensions".to_string(), json!(extensions));
        let file_type_ids = object
            .get("fileTypeIds")
            .or_else(|| object.get("file_type_ids"))
            .map(|value| string_array(Some(value), "language.fileTypeIds"))
            .transpose()?
            .unwrap_or_default();
        if !file_type_ids.is_empty() {
            language.insert("fileTypeIds".to_string(), json!(file_type_ids));
        }
        if let Some(syntax) = object
            .get("syntaxLanguage")
            .or_else(|| object.get("syntax_language"))
            .and_then(Value::as_str)
        {
            language.insert("syntaxLanguage".to_string(), json!(syntax));
        }
        if let Some(server) = object.get("server").and_then(Value::as_object) {
            let command = normalize_asset_command(
                &required_str(server, "command")?,
                legacy_dir,
                output,
                assets,
                "language.server.command",
            )?;
            let args = string_array(server.get("args"), "language.server.args")?;
            let env = string_map(server.get("env"), "language.server.env")?;
            let enabled = server
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(true);
            add_permission(json!({
                "name": "process",
                "constraints": {"program": command, "args": args}
            }));
            let mut canonical_server = Map::new();
            canonical_server.insert("command".to_string(), json!(command));
            canonical_server.insert("args".to_string(), json!(args));
            canonical_server.insert("env".to_string(), json!(env));
            canonical_server.insert("enabled".to_string(), json!(enabled));
            language.insert("server".to_string(), Value::Object(canonical_server));
        }
        out.push(Value::Object(language));
    }
    Ok(out)
}

fn convert_file_types(value: &Value) -> Result<Vec<Value>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| "contributes.fileTypes must be an array".to_string())?;
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let object = item
            .as_object()
            .ok_or_else(|| format!("contributes.fileTypes[{index}] must be an object"))?;
        let mut file_type = Map::new();
        file_type.insert("id".to_string(), json!(required_str(object, "id")?));
        file_type.insert("name".to_string(), json!(required_str(object, "name")?));
        for (canonical, aliases) in [
            ("extensions", &["extensions"][..]),
            ("fileNames", &["fileNames", "file_names", "fileName"][..]),
            ("patterns", &["patterns", "globPatterns"][..]),
        ] {
            if let Some(field) = aliases.iter().find_map(|key| object.get(*key)) {
                let values = match canonical {
                    "fileName" | "fileNames" => normalize_string_list(field, canonical, true)?,
                    _ => string_array(Some(field), canonical)?,
                };
                file_type.insert(canonical.to_string(), json!(values));
            }
        }
        if let Some(priority) = object.get("priority") {
            file_type.insert("priority".to_string(), priority.clone());
        }
        if let Some(icon) = object.get("icon") {
            file_type.insert("icon".to_string(), icon.clone());
        }
        out.push(Value::Object(file_type));
    }
    Ok(out)
}

fn convert_debug_adapters(
    value: &Value,
    legacy_dir: &Path,
    output: &Path,
    assets: &mut Vec<(PathBuf, PathBuf)>,
    add_permission: &mut impl FnMut(Value),
) -> Result<Vec<Value>, String> {
    let items = value
        .as_array()
        .ok_or_else(|| "contributes.debugAdapters must be an array".to_string())?;
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let object = item
            .as_object()
            .ok_or_else(|| format!("contributes.debugAdapters[{index}] must be an object"))?;
        let id = required_str(object, "id")?;
        let display_name = object
            .get("displayName")
            .or_else(|| object.get("display_name"))
            .and_then(Value::as_str)
            .ok_or_else(|| format!("contributes.debugAdapters[{index}] requires displayName"))?
            .to_string();
        let command = normalize_asset_command(
            &required_str(object, "command")?,
            legacy_dir,
            output,
            assets,
            "debugAdapters.command",
        )?;
        let args = string_array(object.get("args"), "debugAdapters.args")?;
        let env = string_map(object.get("env"), "debugAdapters.env")?;
        add_permission(json!({
            "name": "process",
            "constraints": {"program": command, "args": args}
        }));
        let mut adapter = Map::new();
        adapter.insert("id".to_string(), json!(id));
        adapter.insert("displayName".to_string(), json!(display_name));
        adapter.insert("command".to_string(), json!(command));
        adapter.insert("args".to_string(), json!(args));
        adapter.insert("env".to_string(), json!(env));
        out.push(Value::Object(adapter));
    }
    Ok(out)
}

fn convert_dependencies(value: Option<&Value>) -> Result<Vec<Value>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let items = value
        .as_array()
        .ok_or_else(|| "dependencies must be an array".to_string())?;
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let object = item
            .as_object()
            .ok_or_else(|| format!("dependencies[{index}] must be an object"))?;
        let mut dependency = Map::new();
        dependency.insert("id".to_string(), json!(required_str(object, "id")?));
        if let Some(optional) = object.get("optional").and_then(Value::as_bool) {
            dependency.insert("optional".to_string(), json!(optional));
        }
        for (canonical, aliases) in [
            ("minVersion", &["minVersion", "min_version"][..]),
            ("maxVersion", &["maxVersion", "max_version"][..]),
        ] {
            if let Some(version) = aliases.iter().find_map(|key| object.get(*key)) {
                dependency.insert(canonical.to_string(), version.clone());
            }
        }
        out.push(Value::Object(dependency));
    }
    Ok(out)
}

fn normalize_asset_command(
    raw: &str,
    legacy_dir: &Path,
    output: &Path,
    assets: &mut Vec<(PathBuf, PathBuf)>,
    field: &str,
) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(format!("{field} cannot be empty"));
    }
    let candidate =
        if let Some(relative) = raw.strip_prefix("./").or_else(|| raw.strip_prefix(".\\")) {
            Some(PathBuf::from(relative))
        } else if Path::new(raw).is_absolute() || raw.contains('/') || raw.contains('\\') {
            Some(PathBuf::from(raw))
        } else {
            None
        };
    let Some(candidate) = candidate else {
        return Ok(raw.to_string());
    };
    let source = if candidate.is_absolute() {
        candidate
    } else {
        legacy_dir.join(&candidate)
    };
    if !source.is_file() {
        return Err(format!(
            "{field} `{raw}` does not exist at {}",
            source.display()
        ));
    }
    let canonical_source = fs::canonicalize(&source)
        .map_err(|error| format!("{field} `{raw}` cannot be resolved: {error}"))?;
    let canonical_dir = fs::canonicalize(legacy_dir).map_err(|error| {
        format!(
            "{}: cannot resolve legacy plugin directory: {error}",
            legacy_dir.display()
        )
    })?;
    let relative = canonical_source
        .strip_prefix(&canonical_dir)
        .map_err(|_| format!("{field} `{raw}` is outside the legacy plugin directory"))?;
    let mut clean = PathBuf::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            _ => return Err(format!("{field} `{raw}` has unsupported path components")),
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(format!(
            "{field} `{raw}` resolves to the legacy plugin directory"
        ));
    }
    let relative_text = clean.to_string_lossy().replace('\\', "/");
    if assets.iter().all(|(_, existing)| existing != &clean) {
        assets.push((source, clean));
    }
    let _ = output;
    Ok(format!("./{relative_text}"))
}

fn required_str(object: &Map<String, Value>, key: &str) -> Result<String, String> {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("missing required string field `{key}`"))
}

fn string_array(value: Option<&Value>, field: &str) -> Result<Vec<String>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    value
        .as_array()
        .ok_or_else(|| format!("{field} must be an array"))?
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("{field} entries must be strings"))
        })
        .collect()
}

fn normalize_string_list(
    value: &Value,
    field: &str,
    allow_single: bool,
) -> Result<Vec<String>, String> {
    if allow_single && let Some(text) = value.as_str() {
        return Ok(vec![text.to_string()]);
    }
    string_array(Some(value), field)
}

fn string_map(value: Option<&Value>, field: &str) -> Result<BTreeMap<String, String>, String> {
    let Some(value) = value else {
        return Ok(BTreeMap::new());
    };
    let object = value
        .as_object()
        .ok_or_else(|| format!("{field} must be an object"))?;
    object
        .iter()
        .map(|(key, value)| {
            value
                .as_str()
                .map(|text| (key.clone(), text.to_string()))
                .ok_or_else(|| format!("{field}.{key} must be a string"))
        })
        .collect()
}

fn migration_notes(manifest: &PluginManifest, warnings: &[String]) -> String {
    let mut notes = String::new();
    notes.push_str(&format!("# Migration notes for {}\n\n", manifest.id));
    notes.push_str(
        "- Legacy Extension Host plugins are migrated as `trusted_process` (not sandboxed).\n",
    );
    notes.push_str("- Review the generated permissions and process grants before installing.\n");
    notes.push_str("- Legacy dynamic JSON-RPC commands/tool-window APIs are not part of manifest v1; rewrite those parts using supported contributions/commands or Wasm.\n");
    if !warnings.is_empty() {
        notes.push_str("\n## Warnings\n\n");
        for warning in warnings {
            notes.push_str(&format!("- {warning}\n"));
        }
    }
    notes
}
