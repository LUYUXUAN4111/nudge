# 发布新版本 & 自动更新

程序启动 8 秒后（之后每 6 小时）会去 GitHub Releases 检查有没有新版本。
有新版本时，设置页顶部出现“发现新版本”横幅，点“立即更新”才会下载、校验签名、安装并重启，不会自动替你更新。

## 一次性准备

1. **建 GitHub 仓库并推送代码**（仓库：LUYUXUAN4111/nudge，公开）。
2. **更新源**：`src-tauri/src/lib.rs` 的 `UPDATE_REPO` 已填为 `"LUYUXUAN4111/nudge"`。
   不填的话，设置页点“检查更新”会提示“更新源尚未配置”。
3. **添加签名私钥到仓库 Secrets**（Settings → Secrets and variables → Actions）：
   - `TAURI_SIGNING_PRIVATE_KEY`：私钥文件 `C:\Users\<你>\.tauri\water-reminder.key` 的**全部内容**
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`：私钥密码。当前密钥生成时没设密码，填空即可。
4. **备份私钥**（重要）：`water-reminder.key` 不在项目目录里，也不要提交到仓库。
   对应的公钥已写在 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`。
   **私钥丢了，已安装的用户就无法再收到更新**（公钥是写死在已安装程序里的），只能让用户重新安装。

## 每次发版

1. 改版本号（三处保持一致）：`src-tauri/tauri.conf.json` 的 `version`、`src-tauri/Cargo.toml` 的 `version`、`package.json` 的 `version`。
2. 提交，并打 tag 推送：
   ```powershell
   git tag v0.2.0
   git push origin v0.2.0
   ```
3. GitHub Actions 会自动构建 Windows、macOS 安装包，签名后发布到 Releases，并生成 `latest.json`。
4. 已安装的程序下次检查时就会发现新版本。

## 安全说明

- 更新包用 minisign 签名，程序内置公钥校验，签名不对不会安装。
- 已开启 `requireSignedVersion`：签名里带着版本号，防止有人拿旧版本的合法安装包冒充新版本（降级攻击）。
- 更新地址固定为 https。

## 国内访问

直连 GitHub 失败时，程序依次改用 `UPDATE_MIRRORS`（`src-tauri/src/lib.rs`）里的公共加速代理读取版本清单和下载安装包。
发版流程不用改。代理是第三方服务，偶尔要确认它们还能用；失效了就换一个并发新版本。
