//! Resolve one Cargo/Rust toolchain for import, build, tests and run configurations.
//! An explicit `RUSTUP_TOOLCHAIN` in import options wins over the project override file.

use std::path::Path;
use std::process::Command;

use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CargoToolchain {
    pub name: Option<String>,
    pub cargo: String,
    pub rustc: Option<String>,
    pub env: Vec<(String, String)>,
}

impl CargoToolchain {
    pub fn sdk(&self) -> keyide_platform::project_model::Sdk {
        let name = self.name.clone().unwrap_or_else(|| "default".into());
        let mut sdk =
            keyide_platform::project_model::Sdk::new(format!("Rust ({name})")).with_version(name);
        if let Some(parent) = Path::new(&self.cargo)
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
        {
            sdk = sdk.with_path(parent);
        }
        sdk
    }
}

/// `options_env` contains project import options (including explicit `RUSTUP_TOOLCHAIN`).
/// `manifest_dir` is the Cargo workspace manifest directory, where rustup would find overrides.
pub fn resolve(
    manifest_dir: &Path,
    options_env: &[(String, String)],
    fallback_tool: &str,
) -> Result<CargoToolchain, String> {
    let explicit = options_env
        .iter()
        .rev()
        .find(|(key, value)| key == "RUSTUP_TOOLCHAIN" && !value.trim().is_empty())
        .map(|(_, value)| value.trim().to_string());
    let from_file = if explicit.is_none() {
        toolchain_file(manifest_dir)?
    } else {
        None
    };
    let selected = explicit.or(from_file);
    let Some(name) = selected else {
        return Ok(CargoToolchain {
            name: None,
            cargo: fallback_tool.to_string(),
            rustc: None,
            env: options_env.to_vec(),
        });
    };
    let cargo = rustup_which("cargo", &name)?;
    let rustc = rustup_which("rustc", &name).ok();
    let mut env = options_env.to_vec();
    env.retain(|(key, _)| key != "RUSTUP_TOOLCHAIN");
    env.push(("RUSTUP_TOOLCHAIN".into(), name.clone()));
    Ok(CargoToolchain {
        name: Some(name),
        cargo,
        rustc,
        env,
    })
}

/// Toolchain names from `rustup toolchain list` (used by editor pickers / diagnostics).
pub fn available_toolchains() -> Vec<String> {
    let rustup = std::env::var("RUSTUP").unwrap_or_else(|_| "rustup".into());
    let Ok(output) = Command::new(&rustup).args(["toolchain", "list"]).output() else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

fn rustup_which(binary: &str, toolchain: &str) -> Result<String, String> {
    let rustup = std::env::var("RUSTUP").unwrap_or_else(|_| "rustup".into());
    let output = Command::new(&rustup)
        .args(["which", binary, "--toolchain", toolchain])
        .output()
        .map_err(|error| format!("无法执行 {rustup} 解析 Rust 工具链 `{toolchain}`：{error}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(format!(
            "无法解析 Rust 工具链 `{toolchain}` 的 {binary}：{}",
            if detail.is_empty() {
                "rustup 返回失败"
            } else {
                &detail
            }
        ));
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        return Err(format!(
            "rustup 未返回工具链 `{toolchain}` 的 {binary} 路径"
        ));
    }
    Ok(path)
}

#[derive(Deserialize)]
struct ToolchainToml {
    toolchain: Option<ToolchainSection>,
}

#[derive(Deserialize)]
struct ToolchainSection {
    channel: Option<String>,
}

fn toolchain_file(manifest_dir: &Path) -> Result<Option<String>, String> {
    for dir in manifest_dir.ancestors() {
        let toml_path = dir.join("rust-toolchain.toml");
        if toml_path.is_file() {
            let text = std::fs::read_to_string(&toml_path)
                .map_err(|error| format!("无法读取 {}：{error}", toml_path.display()))?;
            let parsed: ToolchainToml = toml::from_str(&text)
                .map_err(|error| format!("无法解析 {}：{error}", toml_path.display()))?;
            if let Some(channel) = parsed
                .toolchain
                .and_then(|toolchain| toolchain.channel)
                .map(|channel| channel.trim().to_string())
                .filter(|channel| !channel.is_empty())
            {
                return Ok(Some(channel));
            }
            continue;
        }
        let plain_path = dir.join("rust-toolchain");
        if plain_path.is_file() {
            let text = std::fs::read_to_string(&plain_path)
                .map_err(|error| format!("无法读取 {}：{error}", plain_path.display()))?;
            if let Ok(parsed) = toml::from_str::<ToolchainToml>(&text)
                && let Some(channel) = parsed
                    .toolchain
                    .and_then(|toolchain| toolchain.channel)
                    .map(|channel| channel.trim().to_string())
                    .filter(|channel| !channel.is_empty())
            {
                return Ok(Some(channel));
            }
            return Ok(text
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty() && !line.starts_with('#'))
                .map(str::to_string));
        }
    }
    Ok(None)
}

/// Merge project options env with additional defaults without overriding user values.
pub fn merge_env(
    base: &[(String, String)],
    defaults: impl IntoIterator<Item = (String, String)>,
) -> Vec<(String, String)> {
    let mut out = base.to_vec();
    for (key, value) in defaults {
        if !out.iter().any(|(existing, _)| existing == &key) {
            out.push((key, value));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "keyide-rust-toolchain-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn resolves_toml_legacy_and_plain_overrides_and_walks_workspace_ancestors() {
        let root = fixture("files");
        let member = root.join("crates/member");
        std::fs::create_dir_all(&member).unwrap();
        assert_eq!(toolchain_file(&member).unwrap(), None);

        std::fs::write(
            root.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"stable\"\n",
        )
        .unwrap();
        assert_eq!(toolchain_file(&member).unwrap().as_deref(), Some("stable"));

        std::fs::remove_file(root.join("rust-toolchain.toml")).unwrap();
        std::fs::write(root.join("rust-toolchain"), "# override\n1.85.0\n").unwrap();
        assert_eq!(toolchain_file(&member).unwrap().as_deref(), Some("1.85.0"));

        std::fs::write(
            root.join("rust-toolchain"),
            "[toolchain]\nchannel = \"1.88.0\"\ncomponents = [\"rustfmt\"]\n",
        )
        .unwrap();
        assert_eq!(toolchain_file(&member).unwrap().as_deref(), Some("1.88.0"));
        let _ = std::fs::remove_dir_all(root);
    }
}
