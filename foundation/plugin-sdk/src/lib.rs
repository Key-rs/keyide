//! KeyIDE 公共 Wasm 插件 SDK（guest 端）。
//!
//! 目标为 `wasm32-wasip2` 的插件只需实现 [`Plugin`] 并用 [`export_plugin!`] 导出：
//!
//! ```ignore
//! use keyide_plugin_sdk as sdk;
//!
//! struct Component;
//! impl sdk::Plugin for Component {
//!     fn run(command: String) -> Result<String, String> {
//!         sdk::log("info", &format!("run {command}"));
//!         Ok("done".to_string())
//!     }
//! }
//!
//! sdk::export_plugin!(Component);
//! ```
//!
//! SDK 只暴露 WIT 契约（`platform/wit/plugin.wit`）与宿主调用包装，不依赖
//! KeyIDE 平台/UI 内部类型。

/// 插件入口 trait；所有 Wasm component 实现这个 trait。
pub trait Plugin {
    fn run(command: String) -> Result<String, String>;
}

#[cfg(target_arch = "wasm32")]
pub mod bindings {
    wit_bindgen::generate!({
        path: "wit",
        world: "plugin",
        pub_export_macro: true,
        export_macro_name: "export_plugin_component",
        default_bindings_module: "keyide_plugin_sdk::bindings",
    });
}

#[cfg(target_arch = "wasm32")]
pub use bindings::export_plugin_component;
#[cfg(target_arch = "wasm32")]
pub use bindings::{Guest, keyide};

#[cfg(target_arch = "wasm32")]
mod host {
    pub fn log(level: &str, message: &str) {
        crate::keyide::plugin::host::log(level, message);
    }

    pub fn read_file(path: &str) -> Result<String, String> {
        crate::keyide::plugin::host::read_file(path)
    }

    pub fn http_get(url: &str) -> Result<String, String> {
        crate::keyide::plugin::host::http_get(url)
    }

    pub fn get_secret(key: &str) -> Result<Option<String>, String> {
        crate::keyide::plugin::host::get_secret(key)
    }

    pub fn set_secret(key: &str, value: &str) -> Result<bool, String> {
        crate::keyide::plugin::host::set_secret(key, value)
    }

    pub fn delete_secret(key: &str) -> Result<bool, String> {
        crate::keyide::plugin::host::delete_secret(key)
    }
}

#[cfg(target_arch = "wasm32")]
pub use host::{delete_secret, get_secret, http_get, log, read_file, set_secret};

#[cfg(not(target_arch = "wasm32"))]
pub fn log(_level: &str, _message: &str) {}

#[cfg(not(target_arch = "wasm32"))]
pub fn read_file(_path: &str) -> Result<String, String> {
    Err("KeyIDE plugin SDK host calls are only available in wasm32 components".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn http_get(_url: &str) -> Result<String, String> {
    Err("KeyIDE plugin SDK host calls are only available in wasm32 components".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_secret(_key: &str) -> Result<Option<String>, String> {
    Err("KeyIDE plugin SDK host calls are only available in wasm32 components".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_secret(_key: &str, _value: &str) -> Result<bool, String> {
    Err("KeyIDE plugin SDK host calls are only available in wasm32 components".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn delete_secret(_key: &str) -> Result<bool, String> {
    Err("KeyIDE plugin SDK host calls are only available in wasm32 components".to_string())
}

/// 导出插件并实现 WIT 要求的 `Guest` trait。
#[cfg(target_arch = "wasm32")]
#[macro_export]
macro_rules! export_plugin {
    ($plugin:ty) => {
        struct __KeyidePluginGuest;
        impl $crate::Guest for __KeyidePluginGuest {
            fn run(command: String) -> Result<String, String> {
                <$plugin as $crate::Plugin>::run(command)
            }
        }
        $crate::export_plugin_component!(__KeyidePluginGuest);
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Example;
    impl Plugin for Example {
        fn run(command: String) -> Result<String, String> {
            Ok(command)
        }
    }

    #[test]
    fn host_target_exposes_plugin_trait_and_stub_host_calls() {
        assert_eq!(Example::run("ping".to_string()).unwrap(), "ping");
        assert!(read_file("x").is_err());
        assert!(http_get("https://example.invalid").is_err());
    }
}
