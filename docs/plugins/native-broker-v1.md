# 原生沙箱能力代理协议 v1（`sandboxed_process`）

- 状态：Phase 6 实现（Windows AppContainer）
- 适用运行模型：`sandboxed_process`
- Rust 契约：`foundation/plugin-api/src/native_broker.rs`（`keyide_plugin_api::native_broker`）

宿主不会向 AppContainer 令牌添加网络或文件能力。`sandboxed_process` 只能通过本协议请求清单已授权的
工作区只读文件、HTTPS GET 和 secrets 操作；直接文件系统、网络与子进程访问仍由 Windows 沙箱和 Job Object 拒绝。

## 传输

宿主为每次启动创建两条匿名管道，并只在 `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 中继承以下句柄：

- `KEYIDE_SANDBOX_BROKER_V1_REQUEST`：子进程写入请求的句柄号（十进制）。
- `KEYIDE_SANDBOX_BROKER_V1_RESPONSE`：子进程读取响应的句柄号（十进制）。

这两个环境变量由宿主在清单 `env` 之后写入，清单不得覆盖；宿主同时传递 stdin/stdout/stderr 句柄。
句柄在子进程退出、插件停止、禁用、卸载、升级或项目根变化时回收。

帧格式（双向相同）：4 字节小端无符号整数长度 + 该长度的 UTF-8 JSON 对象。

- 请求帧最大 `128 KiB`；响应帧最大 `6 MiB + 128 B`（1 MiB UTF-8 文件经 JSON 转义后的上界）。
- 没有独立握手；帧边界即消息边界。请求按顺序逐个处理。
- 协议错误返回 `{"status":"error","code":"invalid-request"}`；帧格式损坏或管道断开时代理关闭。

## 请求与响应

请求类型（JSON `type`）：

```json
{"type":"read-file","path":"src/main.rs"}
{"type":"http-get","url":"https://api.example.com/data"}
{"type":"get-secret","key":"api-token"}
{"type":"set-secret","key":"api-token","value":"..."}
{"type":"delete-secret","key":"api-token"}
```

响应：

```json
{"status":"ok","value":"文件或 HTTP 响应文本"}
{"status":"ok","value":null}
{"status":"ok","value":true}
{"status":"error","code":"permission-denied"}
```

错误码：`permission-denied`、`invalid-request`、`unavailable`、`limit-exceeded`、`io`。响应不携带宿主
异常文本；细节仅进入宿主审计（不含 secrets 明文）。

## 权限裁决

| 权限 | 协议能力 | 约束与限制 |
| --- | --- | --- |
| `filesystem` | `read-file` | 必须 `read: true`；`write: true` 在清单校验阶段拒绝。相对工程根的 UTF-8 普通文件，规范化后必须位于 `roots` 内；单次最多 1 MiB。 |
| `network` | `http-get` | 必须提供 `hosts`；仅 `https` GET，主机精确或 `*.` 子域匹配；5 秒超时、禁止重定向、响应最多 512 KiB（UTF-8 有损解码）。 |
| `secrets` | `get-secret`/`set-secret`/`delete-secret` | 必须提供 `keys`；只允许白名单键，单值最多 16 KiB；经 `CredentialStore` 的 `keyide.plugin.secret.<id>` service 存取；成功与拒绝均写审计（仅键名）。 |

- 没有 `filesystem`/`network`/`secrets` 权限时相应请求返回 `permission-denied`。
- `filesystem` 仅拥有读取能力；协议不提供写入/删除/目录枚举接口。
- 没有项目打开或未绑定可信项目根时，`read-file` 返回 `unavailable`。
- `process` 权限仍必须匹配 `sandboxed_process` 的 `program`/`args`；AppContainer 不授予子进程能力。
- 管道句柄只存在于当前进程和宿主；其他进程无法通过命名路径访问。

## 审计事件

宿主在 `<config_dir>/plugin-manager/audit.log` 追加 JSONL 记录：

- 进程生命周期：`sandboxed_process_started` / `sandboxed_process_stopped` /
  `sandboxed_process_exited` / `sandboxed_process_failed`
- 能力拒绝与协议错误：`sandbox_permission_denied` / `sandbox_invalid_request`
- 成功能力访问：`sandbox_file_read`（`path=...`）/ `sandbox_http_get`（`host=...`）
- secrets 操作：`sandbox_secret_read` / `sandbox_secret_set` / `sandbox_secret_deleted`（只记录 `key=...`，
  不记录值）

安装确认页会列出这些权限及其约束；升级时新增权限需要重新确认。禁用、卸载或停止插件会终止进程及代理线程。
当前协议只在 Windows AppContainer 提供；其他平台启动 `sandboxed_process` 会明确失败。
