//! KeyIDE 示例 Wasm 组件：演示宿主日志、工作区文件读取与网络权限拒绝。
//!
//! 构建（需要 wasm32-wasip2 target）：
//! `cargo build --release --target wasm32-wasip2`
//! 产物复制到 `platform/tests/fixtures/plugin.wasm` 供回归测试使用。

wit_bindgen::generate!({ path: "wit", world: "plugin" });

use keyide::plugin::host;

struct Component;

impl Guest for Component {
    fn run(command: String) -> Result<String, String> {
        host::log("info", &format!("run {command}"));
        if command.ends_with(".spin") {
            loop {
                std::hint::spin_loop();
            }
        }
        if command.ends_with(".crash") {
            core::arch::wasm32::unreachable();
        }
        let allowed = host::read_file("src/allowed.txt");
        let outside = host::read_file("outside.txt");
        let net = host::http_get("https://blocked.invalid/");
        let describe = |result: Result<String, String>| match result {
            Ok(text) => format!("ok:{text}"),
            Err(error) => format!("err:{error}"),
        };
        host::log("info", &format!("allowed={}", describe(allowed.clone())));
        host::log("info", &format!("outside={}", describe(outside.clone())));
        host::log("info", &format!("net={}", describe(net.clone())));
        Ok(format!(
            "allowed={}; outside={}; net={}",
            describe(allowed),
            describe(outside),
            describe(net)
        ))
    }
}

export!(Component);
