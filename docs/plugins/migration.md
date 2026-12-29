# 旧 Extension Host 迁移指南（Phase 2 / P3）

> **弃用窗口**：旧 Extension Host 自 P3 起处于弃用状态，计划 **2027-06-30** 后移除兼容加载链路。
> 设置 → 插件 →「签名与仓库」会列出 `config/plugins` 与 `config/extensions` 下扫描到的旧清单及
> `待迁移 / 已生成迁移包 / 已安装规范插件` 状态，并提供「生成迁移包」向导（底层与 CLI 共用
> `keyide-plugin-migrate` crate）。动态 JSON-RPC/UI API 无法自动迁移，必须在生成后人工改写。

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

## 设置页迁移向导与自动转换 CLI

设置页「旧 Extension Host」列表可直接为每个旧清单生成迁移包到
`<config_dir>/plugin-manager/migrations/<id>/`；生成后使用目录安装流程确认权限并验证贡献，
再删除旧清单。CLI 仍可用于脚本化迁移：

```powershell
keyide-plugin migrate ./config/extensions/<id>.json -o ./migrated-plugin
keyide-plugin validate ./migrated-plugin
keyide-plugin pack ./migrated-plugin
```

`migrate` 会：

- 生成 `keyide-plugin.json`（`runtime.type = "trusted_process"`、`publisher` 缺省为 `Unknown Publisher` 并给出警告）
- 将 `entry`、`./` 相对语言服务器/调试适配器入口复制到输出目录
- 映射旧权限（`command`/`settings`/`language`/`debugAdapter`/`processSpawn`/`fileSystem`/`network.http`）并补齐贡献所需的简单权限与匹配的 `process` 约束
- 生成 `MIGRATION_NOTES.md`，列出 trusted_process 非沙箱提醒、被收窄的旧 process 权限与需人工复核项
- 遇到无法安全映射的约束（例如没有 `hosts` 的网络权限、工作区外文件系统根）直接失败

动态 JSON-RPC 握手、工具窗/任意动态 UI API 不在清单 v1 表达范围内，必须人工改写为静态贡献、命令或 Wasm 插件。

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

旧 JSON-RPC 协议不会获得新能力或长期扩展；自动转换后仍需人工核对权限、发布者与动态逻辑。
