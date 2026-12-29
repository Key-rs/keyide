//! KeyIDE 示例 Wasm 组件：演示 SDK、宿主日志、工作区文件读取与网络权限拒绝。
//!
//! 构建（需要 wasm32-wasip2 target）：
//! `cargo build --offline --release --target wasm32-wasip2`
//! 产物复制到 `platform/tests/fixtures/plugin.wasm` 供回归测试使用。

use keyide_plugin_sdk as sdk;

struct Component;

impl sdk::Plugin for Component {
    fn run(command: String) -> Result<String, String> {
        sdk::log("info", &format!("run {command}"));
        if command.ends_with(".spin") {
            loop {
                std::hint::spin_loop();
            }
        }
        if command.ends_with(".wait") {
            loop {
                sdk::log("debug", "waiting");
            }
        }
        if command.ends_with(".crash") {
            core::arch::wasm32::unreachable();
        }
        let allowed = sdk::read_file("src/allowed.txt");
        let outside = sdk::read_file("outside.txt");
        let net = sdk::http_get("https://blocked.invalid/");
        let describe = |result: Result<String, String>| match result {
            Ok(text) => format!("ok:{text}"),
            Err(error) => format!("err:{error}"),
        };
        sdk::log("info", &format!("allowed={}", describe(allowed.clone())));
        sdk::log("info", &format!("outside={}", describe(outside.clone())));
        sdk::log("info", &format!("net={}", describe(net.clone())));
        Ok(format!(
            "allowed={}; outside={}; net={}",
            describe(allowed),
            describe(outside),
            describe(net)
        ))
    }
}

sdk::export_plugin!(Component);
