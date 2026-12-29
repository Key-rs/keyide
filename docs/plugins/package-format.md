# 插件包格式与工具链（Phase 1）

- 包扩展名：`.keyplugin`
- 包容器：ZIP（支持 deflate；`keyide-plugin` 使用 Rust zlib-rs 后端）
- 根目录固定清单：`keyide-plugin.json`（格式见 [manifest-v1.md](manifest-v1.md)）
- 校验实现：`foundation/plugin-api/src/package.rs`（`validate_package_entries`）
- CLI：`tools/keyide-plugin-cli`（二进制 `keyide-plugin`）

## 包布局

```text
todo.keyplugin
├── keyide-plugin.json
├── plugin.wasm              # 仅 runtime.type = "wasm" 需要
├── bin/helper.exe           # trusted_process 的 ./ 相对程序
└── ...                      # 其他包内资源
```

- 所有路径为 `/` 分隔的 UTF-8 相对路径；不接受盘符、绝对路径、`\\`、`.`、`..`、空路径段。
- 不允许符号链接；不允许同一路径既是文件又是目录；不允许文件作为其他文件的父路径。
- 路径重复按 ASCII 大小写不敏感判定（防止 Windows 解压覆盖）。
- 目录项可以存在，但 `keyide-plugin pack` 只写文件条目；必需资源必须作为文件出现。
- 清单声明的必需资源：
  - `runtime.type = "wasm"`：`runtime.component` 必须存在于包内。
  - `runtime.type = "trusted_process"`：`runtime.program` 若以 `./` 开头，必须存在于包内。
  - `contributes.languages[].server.command`、`contributes.debugAdapters[].command` 若以 `./` 开头，必须存在于包内。

## 限额（默认）

| 项目 | 上限 |
| --- | --- |
| 条目数（含目录项） | 2048 |
| 解压总大小 | 64 MiB |
| 单文件解压大小 | 32 MiB |
| 清单大小 | 256 KiB |
| 单路径 UTF-8 字节 | 255 |

`validate_package_entries` 只看 ZIP 元数据（大小、路径、类型），不解压不可信文件内容；
清单内容单独按 256 KiB 上限读取并解析。

## CLI 用法

### 校验

```powershell
cargo run -p keyide-plugin-cli -- validate docs/plugins/examples/declarative-todo.json
cargo run -p keyide-plugin-cli -- validate <plugin-dir>
cargo run -p keyide-plugin-cli -- validate <package.keyplugin>
```

`validate` 自动识别：

- 目录 → `<dir>/keyide-plugin.json`
- 文件扩展名 `.keyplugin`（不区分大小写）→ 打开 ZIP、读取根目录清单、校验包条目与资源
- 其他文件 → 当作 JSON 清单校验

为兼容 Phase 0 的调用方式，直接传路径而不写 `validate` 等价于 `validate <路径>...`。

### 打包

```powershell
cargo run -p keyide-plugin-cli -- pack <plugin-dir> -o <output.keyplugin>
```

- 若省略 `-o`，输出到当前目录的 `<目录名>.keyplugin`。
- 递归收集 `<plugin-dir>` 下的普通文件（跳过 `.git`、`node_modules`、`target` 目录；拒绝符号链接）。
- 打包前重新读取并校验清单，再按包规则校验；任何错误都不会留下半成品：先写同目录临时文件，成功后原子重命名。
- 清单条目排在最前，其余文件按路径字典序写入。
- **不会过滤密钥/凭证文件**：不要把私钥、token 或本机临时文件放进插件目录。
- **当前 pack 不生成签名**；签名与发布者验证属于后续安装/发布阶段。

### 脚手架

```powershell
cargo run -p keyide-plugin-cli -- scaffold ./my-plugin --id com.example.demo --name "Demo Plugin"
cargo run -p keyide-plugin-cli -- scaffold ./my-plugin --id com.example.demo --name "Demo Plugin" --wasm
```

- 默认生成声明式插件：`keyide-plugin.json` 包含一个命令、一个设置项；生成后可直接 `pack`。
- `--wasm` 生成 Wasm 清单（`runtime.component = plugin.wasm`）；需要自行放入真实的 `plugin.wasm` 后再 `pack`。
- `scaffold` 只在目标目录不存在或为空时写入，不覆盖已有项目。

## 安装器集成（Phase 1 已实现）

- 来源：`CanonicalPluginManager::prepare_install` 支持插件目录与 `.keyplugin`；目录安装跳过 `.git`、`node_modules`、`target`。
- 两阶段安装：先校验并生成 `InstallPlan`（权限、可执行声明、依赖、升级差异），用户确认后 `install_confirmed` 重新检查来源并写入；
  拒绝/取消不产生安装目录、状态记录或贡献。
- 解压写盘防护：`.keyplugin` 先在临时 staging 目录解压，然后再次校验条目路径、重复项、符号链接与大小上限，
  通过后才重命名到 `<config_dir>/plugin-manager/packages/<id>`；`..`/绝对路径/符号链接不会写出。
- 升级：先校验新包并备份旧包；确认后替换包并应用新贡献，应用失败回滚到旧包与旧记录；旧包在新包确认前保持可用。
- 卸载：删除 `packages/<id>` 与 `cache/<id>`，保留 `data/<id>` 与用户设置；撤回贡献。
- 状态文件：`<config_dir>/plugin-manager/state.json`（`schema_version: 1`，记录清单与已授权权限）。
  加载时重新校验清单与权限；不符合的记录不激活，避免绕过安装确认。

## 尚未包含（后续阶段）

- 包签名、发布者身份验证、包哈希锁定、市场分发/远程更新。
- 规范插件与旧 Extension Host 运行时之间的互操作（两者并行兼容，共享贡献管线）。
