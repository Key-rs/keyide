# KeyIDE 更新系统

更新链路：**GitHub Releases 存安装包 + 签名清单；GitHub Pages（`gh-pages` 分支）存清单与 detached `.sig`；客户端验签、下载、校验 SHA-256，再由独立 `keyide-updater.exe` 在退出后静默运行 NSIS 升级并重启。**

## 客户端配置（构建时嵌入）

`tools/package-windows.ps1` 会把以下环境变量（也可直接传参数）编译进 `keyide.exe`：

| 参数 | 环境变量 | 说明 |
| --- | --- | --- |
| `-UpdateManifestUrl` | `KEYIDE_UPDATE_MANIFEST_URL` | 清单 URL，例如 `https://<owner>.github.io/<repo>/windows/x64/stable.json` |
| `-UpdatePublicKey` | `KEYIDE_UPDATE_PUBLIC_KEY` | Ed25519 公钥（base64）；可用逗号提供多个轮换密钥 |
| `-UpdateDownloadHosts` | `KEYIDE_UPDATE_DOWNLOAD_HOSTS` | 额外允许的安装包/CDN 主机（GitHub 主机默认已允许） |
| `-RequireAuthenticode` | `KEYIDE_UPDATE_REQUIRE_AUTHENTICODE=1` | 除清单签名与 SHA-256 外，再要求安装包通过 Windows Authenticode |

本地开发/测试构建如果没有设置这些值，设置页检查更新会提示“未配置更新源”；本地联调可在 debug 构建中设置 `KEYIDE_UPDATE_MANIFEST_URL=file:///.../stable.json`，或使用 `UpdaterService::with_feed_path`。Release 构建始终要求 `.sig` 验签。

## 密钥与 GitHub 配置

1. 生成签名密钥（本地执行，私钥不要提交）：
   ```powershell
   cargo run -p keyide-update-sign -- keygen --private-out keyide-update.key --public-out keyide-update.pub
   ```
2. 在 GitHub 仓库设置中添加 Secret：
   - `KEYIDE_UPDATE_SIGNING_KEY`：`keyide-update.key` 的单行 base64 内容。工作流会用 `keyide-update-sign public-key` 动态推导公钥并嵌入构建，无需手填公钥变量。
3. 可选 Repository variables：
   - `UPDATE_MANIFEST_BASE_URL`：自定义清单基地址（例如 `https://updates.keyide.dev`）；缺省为 `https://<owner>.github.io/<repo>`。
   - `KEYIDE_UPDATE_DOWNLOAD_HOSTS`：额外安装包镜像主机（逗号分隔）。
   - `KEYIDE_UPDATE_REQUIRE_AUTHENTICODE`：设为 `true` 时要求安装包 Authenticode 校验（需先给安装包签名）。
4. 在仓库 Settings → Pages 中把 Source 设为 **Deploy from a branch**，分支选 `gh-pages`，目录 `/ (root)`。工作流每次发布把 `<channel>.json` 与 `<channel>.json.sig` 写入 `windows/x64/`，不会覆盖其他频道。
5. 发布：把 `app/Cargo.toml` 版本升到例如 `0.2.0` 并打 tag `v0.2.0`（测试版 `v0.2.0-beta.1`，每夜版 `v0.2.0-nightly.20261229`）推送。`.github/workflows/release.yml` 会：
   - 构建 `keyide.exe`、`keyide-updater.exe` 与 NSIS 安装包；
   - 生成 `KeyIDE-<version>-windows-x64-Setup.exe`、`.sha256`；
   - 生成并签名 `<channel>.json` / `<channel>.json.sig`；
   - 创建 Release（非 stable 标记为 prerelease）；
   - 提交并推送 `gh-pages` 上的频道清单。

## 安全约束

- 客户端只接受 HTTPS 清单/安装包；主机必须在白名单中（默认 `github.com`、`objects.githubusercontent.com`、`release-assets.githubusercontent.com` 等）；每一跳重定向都检查。
- 清单原始字节用内置 Ed25519 公钥验签；安装包必须大小与 SHA-256 都匹配；可配置 Authenticode。
- 安装包必须位于 `data/cache/updates` 下；`keyide-updater.exe` 在运行前会再次校验路径、哈希与 `bin/keyide.install` 标记，校验失败不会执行。
- 安装通过 `ShellExecuteExW("runas")` 运行 NSIS `/S /D=<安装根目录>`，保留 `data/`；安装成功并校验 `bin/keyide.install` 版本后重启，失败/取消则重启旧版本并通过 `result.json` 报告原因。
- 启动时 24 小时内最多自动检查一次；`silent_updates` 表示自动下载并校验，不自动退出/安装。自动安装仅在设置页点击“安装并重启”并确认后执行。

## 本地打包示例

```powershell
pwsh tools/package-windows.ps1 `
  -UpdateManifestUrl "https://<owner>.github.io/<repo>/windows/x64/stable.json" `
  -UpdatePublicKey "<base64-public-key>"
```

改动源码后重新构建（脚本会同时构建 `keyide-updater` 并打进安装器 `bin\KeyIDE-updater.exe`）。
