# 插件清单规范 v1（`keyide-plugin.json`）

- 规范版本：`manifestVersion: 1`
- 插件 API 主版本：`apiVersion: 1`
- 机器可读 schema：`foundation/plugin-api/schema/keyide-plugin-v1.schema.json`
- 实现与测试：`foundation/plugin-api`、`tools/keyide-plugin-cli`（`keyide-plugin`）
- 打包与包校验：[package-format.md](package-format.md)
- 运行模型决策：[ADR-001](adr-001-runtime-and-trust.md)

清单必须是 UTF-8 JSON 对象，所有字段使用 **camelCase**；未知字段会被拒绝，避免拼写错误被静默忽略。
文件名固定为 `keyide-plugin.json`；规划中的 `.keyplugin` 包将它放在 ZIP 根目录。

## 示例

完整示例见 [examples/](examples/)：

- [declarative-todo.json](examples/declarative-todo.json)：无代码声明式插件
- [wasm-analyzer.json](examples/wasm-analyzer.json)：Wasm 组件 + 权限约束
- [trusted-process.json](examples/trusted-process.json)：受信任进程
- [sandboxed-process.json](examples/sandboxed-process.json)：Windows AppContainer 沙箱进程
- [sandboxed-process-capabilities.json](examples/sandboxed-process-capabilities.json)：沙箱进程的只读文件/HTTPS/secrets 宿主代理示例

## 顶层字段

| 字段 | 类型 | 必填 | 约束 |
| --- | --- | --- | --- |
| `manifestVersion` | integer | 是 | 必须为 `1`；不匹配由兼容性检查报错 |
| `id` | string | 是 | 反向域名，≥2 段，小写 ASCII 字母/数字/`-`/`_`，每段以字母或数字开头；≤128 字符 |
| `name` | string | 是 | 显示名，非空，≤128 字符 |
| `version` | string | 是 | 严格 SemVer 2.0（`MAJOR.MINOR.PATCH[-pre][+build]`）；构建元数据不参与比较 |
| `description` | string | 否 | ≤4096 字符 |
| `publisher` | string | 是 | 发布者/组织显示名，非空，≤128 字符 |
| `license` | string | 否 | 如声明则非空（建议 SPDX 标识） |
| `apiVersion` | integer | 是 | 插件 API 主版本；当前宿主支持 `[1]` |
| `runtime` | object | 是 | 见“运行模型” |
| `permissions` | array | 否 | 默认 `[]`；见“权限” |
| `dependencies` | array | 否 | 默认 `[]`；见“依赖” |
| `contributes` | object | 否 | 静态贡献；声明式插件必须非空 |
| `activation` | string[] | 否 | 代码插件必须非空；声明式插件必须为空 |

## 运行模型 `runtime`

使用 `type` 区分四种：

```json
{"type": "declarative"}
```

- 无代码；只能通过 `contributes` 提供静态贡献。
- 必须至少有一条静态贡献；不允许 `activation`。

```json
{"type": "wasm", "component": "plugin.wasm"}
```

- `component` 是包内相对路径；禁止绝对路径、盘符、`..`。
- 不可信代码；必须至少声明一条激活规则；能力访问必须通过宿主代理并由权限约束裁决。

```json
{
  "type": "trusted_process",
  "program": "./bin/helper.exe",
  "args": ["--stdio"],
  "env": {"LOG_LEVEL": "info"},
  "workingDirectory": "."
}
```

- `program` 是 PATH 中的裸命令名（如 `git`）或包内 `./` 相对路径；禁止绝对路径、盘符和 `..`。
- `workingDirectory` 是包内相对路径。
- 运行在独立进程，但**不受沙箱保护**；安装时必须显式告知信任风险。
- 必须至少声明一条激活规则；只能作为受控/迁移场景使用。

```json
{
  "type": "sandboxed_process",
  "program": "./host.exe",
  "args": ["--stdio"],
  "env": {"LOG_LEVEL": "info"},
  "workingDirectory": "."
}
```

- `program` **必须**是包内 `./`（或 `.\`）相对路径；禁止 PATH 裸命令名、绝对路径、盘符和 `..`。
- `args`、`env`、`workingDirectory` 字段语义与 `trusted_process` 相同；`workingDirectory` 是包内相对路径。
- 运行在 Windows AppContainer 零能力沙箱中：包目录只读/执行、无网络、包外文件默认拒绝、Job Object 禁止子进程；
  非 Windows 平台在实现对应沙箱前明确拒绝启动。详见 [adr-002-trusted-process-sandbox.md](adr-002-trusted-process-sandbox.md) 与
  [security-model.md](security-model.md)。
- 必须声明与 `program`（以及声明的 `args`）精确匹配的 `process` 权限；可声明只读 `filesystem`（`write: true`
  会被拒绝）、`network` 与 `secrets`，这些能力只通过宿主 native broker 代理提供，直接系统访问仍被沙箱拒绝。
  协议见 [native-broker-v1.md](native-broker-v1.md)。
- `runtime.env` 不能覆盖宿主保留的 `KEYIDE_SANDBOX_BROKER_V1_REQUEST` / `KEYIDE_SANDBOX_BROKER_V1_RESPONSE`。
- 必须至少声明一条激活规则。Windows 上建议静态链接 MSVC CRT 或在包内携带运行库 DLL。

## 权限 `permissions`

权限数组元素可以是简单字符串或带约束的对象：

```json
"commands"
```

```json
{
  "name": "filesystem",
  "constraints": {"roots": ["workspace:src"], "read": true}
}
```

### 规范权限名

| `name` | 约束 | 说明 |
| --- | --- | --- |
| `commands` | 可选 `ids` | 允许贡献/执行命令；`ids` 非空时仅允许列出 id |
| `settings` | 不允许 | 允许贡献设置项 |
| `language` | 可选 `ids` | 允许贡献语言/文件类型；`ids` 仅限制语言 id |
| `debug_adapter` | 不允许 | 允许贡献调试适配器声明 |
| `filesystem` | **必须** | `roots` + `read`/`write`；无约束形式无效 |
| `network` | **必须** | `hosts`；无约束形式无效 |
| `process` | **必须** | `program` + 可选 `args`；无约束形式无效 |
| `secrets` | **必须** | `keys`（非空、无重复）；仅允许读写列出的凭据键名，无约束形式无效 |

### 约束规则

- `filesystem`
  - `roots` 非空；每项是 `"workspace"`（整个工作区）或 `"workspace:<相对路径>"`（例如 `workspace:src`、`workspace:build/out`）。
  - 相对路径不得以 `/`/`\` 开头、不得含 `:` 或 `..`；不允许绝对路径。
  - `read` 或 `write` 至少一个为 `true`；字段只能出现 `roots`/`read`/`write`。
- `network`
  - `hosts` 非空；每项是精确主机名（如 `api.example.com`）或子域通配（如 `*.cdn.example.com`）。
  - 禁止单独 `*`、端口、协议、路径、空标签或含空格的字符串。
- `process`
  - `program` 非空；规则同 `runtime.program`（PATH 裸命令或 `./` 包内相对路径）。
  - `args` 如声明则不得包含空参数。
- `secrets`
  - `keys` 非空、无重复；每项长度 1–128，仅允许 ASCII 字母、数字、`.`、`_`、`-`。
  - 宿主通过凭据库按 `keyide.plugin.secret.<plugin-id>` service 与键名存取，值上限 16 KiB，读写/删除写入审计日志。
- `sandboxed_process` 可声明 `commands`、`settings`、`language`、`debug_adapter`、匹配的 `process`，以及只读
  `filesystem`（`write` 必须为 `false` 或省略）、`network` 与 `secrets`；直接文件写入、HTTP 与任意子进程仍被拒绝。
- `commands` / `language` 的 `ids` 如声明必须非空、无重复，且只允许对应类型的 id。
- `settings` / `debug_adapter` 不需要也不能带约束。

### 权限与贡献的交叉约束

- 声明 `commands` 贡献 → 必须声明 `commands` 权限；如权限带 `ids`，每个命令 id 必须在允许列表中。
- 声明 `settings` 贡献 → 必须声明 `settings` 权限。
- 声明 `languages` 或 `fileTypes` 贡献 → 必须声明 `language` 权限；语言的 `id` 必须在权限 `ids` 内（如声明）。
- 声明 `debugAdapters` 贡献 → 必须声明 `debug_adapter` 权限。
- 语言 `server` 或调试适配器的 `command` 由宿主启动 → 必须存在匹配 `program`（以及如声明的 `args`）的 `process` 权限。
- `sandboxed_process` 的运行程序同样需要匹配 `process` 权限；`program` 使用 `.\` 时权限约束也需使用相同写法。
- `sandboxed_process` 的 `filesystem` 仅支持工作区只读，`network` 运行时仅允许 HTTPS GET，`secrets` 经宿主凭据库按白名单键操作；详见 [native-broker-v1.md](native-broker-v1.md)。

## 依赖 `dependencies`

```json
{
  "id": "com.example.todo",
  "optional": false,
  "minVersion": "0.1.0",
  "maxVersion": "1.0.0"
}
```

- `id` 使用与插件相同的反向域名规则；不能依赖自身；同一清单内不能重复。
- `minVersion` / `maxVersion` 是闭区间两端，均为可选；同时存在时 `minVersion <= maxVersion`。
- Phase 0 只做清单合法性校验；依赖解析、安装顺序和版本冲突诊断在 Phase 1 接入统一插件目录。

## 激活 `activation`

字符串规则（与现有运行期语法兼容）：

- `onStartup`
- `onCommand:<command-id>`
- `onLanguage:<language-id>`
- `onWorkspaceContains:<glob>`

规则重复视为无效；`wasm` / `trusted_process` / `sandboxed_process` 至少一条，`declarative` 不允许任何规则。

## 静态贡献 `contributes`

所有子数组均可缺省。贡献 id 规则：非空、≤128 字符、以 ASCII 字母或数字开头，只含字母/数字/`.`/`_`/`-`。

### `commands`

```json
{"id": "todo.scan", "title": "Scan Todo Markers", "icon": "search", "places": ["actionSearch", "mainMenu"], "toggle": "none"}
```

- `id`、`title` 必填；`title` 非空。
- `places` 可取 `mainMenu`、`mainToolbar`、`actionSearch`、`editorPopup`、`toolwindowPopup`。
- `toggle` 取 `none`（默认）、`checkbox`、`radio`。

### `settings`

```json
{
  "key": "todo.scope",
  "title": "Scan scope",
  "description": "Where markers are scanned",
  "kind": {"type": "choice", "values": ["project", "openFiles"]},
  "default": "project",
  "scope": "project"
}
```

- `key`、`title`、`kind` 必填；`key` 不能重复。
- `kind`：`{"type":"string"}`、`{"type":"boolean"}`、`{"type":"integer"}`、`{"type":"choice","values":[...]}`。
- `choice.values` 必须非空且无重复。
- `default` 如声明必须符合 `kind`；未声明时使用类型默认值（字符串 `""`、布尔 `false`、整数 `0`、choice 第一项）。
- `scope` 取 `application`（默认）或 `project`。

### `languages`

```json
{
  "id": "todo-notes",
  "name": "Todo Notes",
  "extensions": ["todo"],
  "fileTypeIds": ["todo.notes"],
  "syntaxLanguage": "todo",
  "server": {"command": "todo-lsp", "args": ["--stdio"], "enabled": true}
}
```

- `id`、`name` 必填；`id` 唯一。
- `extensions` 项是不带点号的 ASCII 标识（字母/数字/`_`/`-`/`+`），例如 `todo`，不是 `.todo`。
- `server.command` 非空且必须是 PATH 命令名或 `./` 包内相对路径；需要匹配的 `process` 权限。

### `fileTypes`

```json
{"id": "todo.notes", "name": "Todo Notes", "extensions": ["todo"], "fileNames": ["TODO"], "patterns": ["*.todo"], "priority": 5, "icon": "file"}
```

- `id`、`name` 必填；`id` 唯一。
- `extensions` 规则同上；`extensions`、`fileNames`、`patterns` 至少一项非空。
- `priority` 默认 0。

### `debugAdapters`

```json
{"id": "todo-debug", "displayName": "Todo Debug", "command": "todo-dap", "args": ["--stdio"], "env": {}}
```

- `id`、`displayName`、`command` 必填；`id` 唯一。
- `command` 规则同 `process` 权限的 `program`；需要匹配的 `process` 权限。

## 与旧 Extension Host 清单的迁移映射

旧格式（`config/extensions/*.json`，`schema_version`/`api_version` 1/2，snake_case，`entry`）仅为内部迁移输入。
Phase 1 转换器按下表映射：

| 旧字段 | 新字段 | 说明 |
| --- | --- | --- |
| `schema_version: 2` | `manifestVersion: 1` | 新契约版本独立于旧内部 schema |
| `api_version` | `apiVersion` | 运行期对接旧宿主时映射回受支持的内部版本 |
| `entry.program/args/env/working_directory` | `runtime.type = "trusted_process"` + 对应字段 | 仅迁移为受信任进程 |
| `permissions`（旧名） | `permissions`（规范名） | 旧 `processSpawn`/`fileSystem`/`network.http`/`debugAdapter` 映射为规范名，约束需重新校验 |
| `contributes`（旧的 `text`/`file_types` 等） | 规范 `contributes` | 命令标题写 `title`，语言扩展写 `extensions`；字段语义见上 |
| `activation` | `activation` | 字符串规则保持兼容 |
| `description` / `name` / `version` | 同名字段 | `version` 需满足 SemVer 2.0 |
| 旧 `enabled` 顶层字段 | 不进入公开清单 | 启用状态归用户配置，不属于插件包契约 |
| v1 旧清单的隐式 `onStartup` | 必须显式写 `activation: ["onStartup"]` | 新契约不允许隐式自动启动 |

旧清单不会自动变成公开 SDK；第三方开发者只写规范清单。
