# 旧 Extension Host 迁移指南（Phase 2）

Phase 2 起 `ExtensionHostService::unified_catalog` 把规范插件（`CanonicalPluginManager`）与遗留
`config/extensions/*.json` Extension Host 描述符合并到同一目录；同 id 时规范插件优先，插件页、
依赖解析与必需插件页消费同一结果。旧 JSON-RPC 链路仍保留兼容，但不再是第三方插件的公开入口。

## 对照表

| 旧 Extension Host | 规范插件 |
| --- | --- |
| `config/extensions/*.json` v1/v2 JSON-RPC | 插件目录/`.keyplugin` 内 `keyide-plugin.json`（manifest v1） |
| `{"id","name","version","entry":{"program","args"}}` | `runtime.type = "trusted_process"` + 匹配的 `process` 权限，或重写为 Wasm component |
| `permissions`: `processSpawn` / `fileSystem` / `network.http` / `debugAdapter` | 规范权限：`process` / `filesystem` / `network` / `debug_adapter`（约束必须重新按 manifest v1 声明） |
| 进程启动动态握手 | 声明式清单贡献（命令/设置/语言/文件类型/调试适配器）或 Wasm 宿主 import |
| 自定义 `schema.form` | `contributes.settings` schema，由设置页统一投影 |
| 工具窗/任意动态 UI API | 当前规范 v1 不支持；需等待后续公开 UI API 契约 |

## 迁移步骤

1. 为插件建立目录并写 `keyide-plugin.json`；按 `docs/plugins/manifest-v1.md` 校验字段、权限与约束。
2. 把可执行文件/资源放入插件目录，入口与语言服务器/调试适配器使用 `./` 相对路径；为每个宿主启动的
   可执行声明匹配的 `process` 权限（未匹配会清单校验失败）。
3. 若逻辑可迁移到 Wasm，改用 `keyide-plugin-sdk`（见 `sdk.md`）并放到 `plugin.wasm`；否则保留
   `trusted_process`，安装时会显示非沙箱警告并要求用户确认。
4. 用 `keyide-plugin validate .`、`pack .`、`scaffold` 校验与打包；发布时用 `keyide-plugin sign` 生成
   `.keyplugin.sig`，或构建签名仓库索引。
5. 在插件页通过目录/`.keyplugin` 安装；确认权限后在动作搜索、设置页、语言与文件类型中验证贡献，
   再删除旧的 `config/extensions/<id>.json` 与进程文件。

自动迁移器尚未提供；旧 JSON-RPC 协议不会获得新能力或长期扩展。
