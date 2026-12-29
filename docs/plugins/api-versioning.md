# 插件契约与 API 版本策略

- 规范清单版本：`manifestVersion: 1`
- 当前插件 API 主版本：`apiVersion: 1`
- 实现：`foundation/plugin-api/src/error.rs`、`validate.rs`、`version.rs`

## 1. 三类版本互不混淆

| 版本 | 位置 | 规则 |
| --- | --- | --- |
| 清单格式版本 | `manifestVersion` | 整数，必须与宿主支持值完全一致；结构/字段语义变化时递增 |
| 插件 API 主版本 | `apiVersion` | 整数主版本；宿主维护 `SUPPORTED_PLUGIN_API_VERSIONS`（当前 `[1]`） |
| 插件包版本 | `version` | 严格 SemVer 2.0；用于插件升级、依赖区间与展示 |
| KeyIDE 发行版本 | 应用版本 | 日历版本（如 `2026.12.29.2`）；**不是**插件兼容判断依据 |

宿主代码不按 KeyIDE 发行版判断插件兼容；只看 `manifestVersion` 与 `apiVersion`。

## 2. 清单格式版本

- 宿主只接受完全匹配的 `manifestVersion`；当前为 `1`。
- 新增可选字段且旧插件不需要理解时，才可保持版本 1；未知字段仍会被拒绝（`deny_unknown_fields`），
  因此任何字段新增都需要同步更新 schema/校验器和宿主校验代码。
- 字段删除、重命名、权限语义收紧、默认值变化等破坏性变更必须提升 `manifestVersion`；
  旧版本由兼容转换器读取，而不是让新校验器猜测。

## 3. 插件 API 主版本

- `apiVersion` 表示插件编写时所依赖的 API 主版本。
- 在同一主版本内，宿主可以新增可选 API、贡献类型或事件；不能改变既有 API 的含义、删除 API、
  或改变默认行为。新增能力应保持旧插件继续工作。
- 只有破坏性变更才提升主版本（例如 `2`）。宿主可同时支持多个主版本时在
  `SUPPORTED_PLUGIN_API_VERSIONS` 中列出；`HostContract` 携带清单版本与 API 版本列表用于协商。
- 清单合法但版本不受支持时返回 `CompatibilityError`（CLI 以非零退出并说明声明值/支持列表），
  而不是模糊的 JSON 解析错误。

## 4. 插件包版本（SemVer 2.0）

- 格式：`MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]`，三段必须齐全，数字不能有前导零。
- 预发布标识按 SemVer 规则排序：数字标识 < 字母数字标识；有预发布标识的版本低于同核心版本正式版。
- `+BUILD` 参与展示与解析，但不参与优先级比较和相等判断。
- 版本解析失败是 JSON/契约错误；CLI 会输出具体字段。

## 5. 依赖版本区间

- `dependencies[].minVersion` / `maxVersion` 是闭区间两端，使用 SemVer；缺省表示不限。
- 同时声明时要求 `minVersion <= maxVersion`；自依赖与重复 id 无效。
- Phase 0 只校验区间形式与方向；Phase 1 的统一插件目录负责选择满足区间的已安装版本、
  报告缺失/冲突/循环依赖与可选依赖跳过。

## 6. API 演进与弃用规则（Phase 1 起生效）

1. 新 API 先在同一主版本内以可选能力加入，同步更新 `keyide-plugin-api`、schema、文档与示例。
2. 废弃 API 至少保留一个主版本周期，并在开发构建/插件诊断中显示弃用警告。
3. 删除/改变语义必须在新主版本进行；旧主版本通过适配层继续运行或明确标记不兼容。
4. 任何清单改动必须同时通过：`keyide-plugin-api` 单元测试、`keyide-plugin-cli` 集成测试、
   平台中的 schema 一致性测试（`extension_host::contract_tests`）。

## 7. 兼容性错误示例

```text
清单格式版本 2 不受支持（当前宿主支持 1）
插件 API 版本 2 不受支持（当前宿主支持 [1]）
```

`--help` 与 [manifest-v1.md](manifest-v1.md) 是 CLI 校验语义的用户文档；JSON Schema 是编辑器补全依据。
