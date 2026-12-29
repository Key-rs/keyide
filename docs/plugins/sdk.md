# KeyIDE 插件 SDK（Phase 2）

- 公开 crate：`foundation/plugin-sdk`（包名 `keyide-plugin-sdk`）
- WIT 契约：`foundation/plugin-sdk/wit/plugin.wit`，与宿主 `platform/wit/plugin.wit` 保持一致
- 目标：`wasm32-wasip2`；SDK 不依赖 `keyide-platform`、UI 或产品内部类型

## Guest API

```rust
use keyide_plugin_sdk as sdk;

struct Component;

impl sdk::Plugin for Component {
    fn run(command: String) -> Result<String, String> {
        sdk::log("info", &format!("run {command}"));
        let file = sdk::read_file("src/example.txt")?;
        Ok(file)
    }
}

sdk::export_plugin!(Component);
```

- `Plugin::run(command) -> Result<String, String>`：组件导出入口；宿主以命令 id 调用。
- `sdk::log(level, message)`：写入宿主日志（`info` / `warn` / `error` / `debug`）。
- `sdk::read_file(path)`：读取工作区相对路径文件；宿主按 `filesystem` 权限的 `workspace` /
  `workspace:<rel>` 约束、只读位、规范化符号链接与 1 MiB 上限裁决，越权返回 `permission denied`。
- `sdk::http_get(url)`：宿主 `network` 权限约束的主机白名单、5s 超时、禁重定向、512 KiB 上限。
- 非 wasm 目标上提供编译期兼容的空实现，便于宿主侧检查 API。

## 构建示例插件

```powershell
cd docs/plugins/examples/wasm-analyzer-guest
cargo build --offline --release --target wasm32-wasip2
copy target\wasm32-wasip2\release\keyide_example_analyzer_guest.wasm ..\..\..\..\platform\tests\fixtures\plugin.wasm
```

## 脚手架

```powershell
cargo run -p keyide-plugin-cli -- scaffold .\my-wasm --id com.example.demo --name "Demo" --wasm
```

`scaffold --wasm` 生成：

- `keyide-plugin.json`（manifest v1）
- `Cargo.toml`、`src/lib.rs`（使用 `keyide-plugin-sdk` 的可构建 guest）
- `sdk/`（随附的 SDK 源码 + WIT，离线构建无需先发布 crate）
- `README.md`

构建后复制 `*.wasm` 为插件根目录的 `plugin.wasm`，再执行 `keyide-plugin validate .` / `keyide-plugin pack .`。

## 宿主限额与执行模型

- 单次命令执行在独立 `keyide-plugin-worker` 子进程执行（不阻塞 UI）；同一插件同时只允许一个命令在执行，可在插件卡取消。
- fuel 1,500,000；内存 64 MiB；实例 8；已编译组件按内容哈希缓存。
- 取消通过 wasmtime epoch 中断在指令边界检查；超时/无限循环触发 trap，只标记该插件 `Failed`。
- 文件 1 MiB、HTTP 5s/512 KiB/禁重定向、单条日志 4 KiB；日志环形保留 120 条。
