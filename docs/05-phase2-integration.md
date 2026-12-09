# Phase 2 桌面端联调与验收

从仓库根目录启动桌面端。Vite 浏览器预览保留演示账号与数据，真实邮箱在 Tauri 桌面端接入。

```powershell
pnpm.cmd tauri dev
```

## 163、QQ、139、Gmail 真机操作步骤

| 账号 | 网页端准备 | 在 MailHub 中接入 |
| --- | --- | --- |
| 网易 163 | 在网页端设置中启用 IMAP/SMTP，生成客户端授权密码。 | 点「添加」，填写完整邮箱地址和授权密码，关闭此账号的代理，点「测试并接入邮箱」。预设为 `imap.163.com:993` 和 `smtp.163.com:465`。MailHub 会在登录后发送 IMAP ID，再打开收件箱。 |
| QQ 邮箱 | 在网页端账户设置中启用 IMAP/SMTP 服务，生成客户端授权码。若服务端只开放近期邮件，按需修改邮件同步范围。 | 填写完整地址和授权码，关闭此账号的代理。预设为 `imap.qq.com:993` 和 `smtp.qq.com:465`。 |
| 139 邮箱 | 在网页端「设置 → 客户端设置」中启用 IMAP/SMTP，生成客户端授权码。 | 填写完整地址和授权码，关闭此账号的代理。预设为 `imap.139.com:993` 和 `smtp.139.com:465`。 |
| Gmail | 准备 Google OAuth 桌面应用。如果应用处于测试状态，将用于验收的 Gmail 地址加入测试用户。使用 Gmail 的 `https://mail.google.com/` 权限，并按组织设置允许 IMAP/SMTP。 | 按下文设置 OAuth 环境变量并重启桌面端。填写 Gmail 地址，按网络环境选择代理，点「前往浏览器 OAuth2 授权」，选中同一个邮箱账号并同意。浏览器回调后，回到 MailHub 等待服务器校验和首次同步。 |

Google OAuth 客户端信息由应用运行环境提供。变量说明见根目录 `.env.example`。将下列占位值替换为自己 Google 项目中的桌面客户端信息。如果下载的客户端配置包含 `client_secret`，也设置第二个变量。

```powershell
$env:MAILHUB_GOOGLE_CLIENT_ID = '<Google Desktop Client ID>'
$env:MAILHUB_GOOGLE_CLIENT_SECRET = '<Google Desktop Client Secret>'
pnpm.cmd tauri dev
```

Microsoft 接入使用 `MAILHUB_MICROSOFT_CLIENT_ID`。在 Entra 应用注册中启用桌面公共客户端，允许需要支持的个人或组织账户，登记 `http://localhost/`，配置 Exchange Online 委派权限 `IMAP.AccessAsUser.All` 和 `SMTP.Send`。Microsoft 365 租户和邮箱须允许 IMAP 与经过认证的 SMTP。应用使用 `common` 授权端点及 `offline_access`，不需要 Microsoft 客户端密钥。

在「设置 → 隐私」中可填写 `http://127.0.0.1:7890` 或 `socks5://127.0.0.1:1080` 一类代理地址，按账号勾选是否使用。值为 `system` 时，MailHub 会读取代理环境变量，Windows 上也会读取系统的手动代理设置。OAuth 回调只监听本机，OAuth 登录页由系统浏览器打开，浏览器使用自己的网络配置。走代理的账号通过该代理完成 Token 交换和刷新，以及 IMAP、SMTP 连接。

1. 首次接入后在「全部收件箱」确认对应账号出现。用另一个测试邮箱发送一封带唯一主题、中文正文、附件和测试验证码的邮件，等候新邮件通知，或点击顶部同步按钮。
2. 打开测试邮件验证正文、已读和星标，回到邮箱网页端确认这两个标记。使用搜索框查找主题和已缓存的正文。在阅读器点击附件下载，再核对系统下载目录中的文件。用带远程图片的测试信验证默认拦截、显式加载和重新拦截。点「源码」查看真实邮件头。
3. 在桌面端撰写一封测试邮件，填写 To、CC、BCC，通过「添加附件」的系统选择器选一个文件，随后发送。在「已发送」中确认本地副本。分别用测试收件箱检查送达、附件内容及密送地址不出现在邮件头。回复或转发时，可在收件方查看 `In-Reply-To` 和 `References`。
4. 保存带 CC、BCC 和附件的草稿，重启后在「草稿箱」继续编辑。验证稍后处理和归档留在本地。把一封测试邮件移到「已删除」，检验服务商现有废纸篓中的对应邮件。网络断开时写操作应提示失败或结果待确认，恢复网络后先同步再核对服务端状态。
5. 对 Gmail 重启桌面端后重新同步，验证 Keyring 中的刷新令牌可以续期。用测试账号作废一个客户端授权，待账号显示授权失败后点「重新验证」。国内邮箱录入新授权码，Gmail 再走一次浏览器授权。确认账号在原有分组，历史缓存仍可读，且同步恢复。
6. 打开「设置 → 账号与同步」，编辑一个账号的备注、分组和色标，切换代理，再重启确认持久化。对于自建域，选择「通用 IMAP」填写实际 IMAP 和 SMTP 地址、端口和 IMAP ID 开关，验证手填值。

## BYOK AI 联调

1. 在「设置 → AI 助手」选 DeepSeek、OpenAI、Anthropic 或 Ollama，填写对应端点和已开通的模型名称。远程服务需要 API Key 和 HTTPS。可以填写 API 基址或完整的 `/chat/completions`、`/messages` 地址。本地 Ollama 可填写 `http://127.0.0.1:11434/v1`，使用已下载的模型，例如 `qwen2.5`，Key 可留空。
2. 如需代理，在「隐私与代理」填写全局代理地址，在 AI 页勾选「AI 使用全局代理」，点击「完成」。本机模型直接连接。
3. 对一封验证用邮件分别点击「AI 摘要」「AI 翻译」「AI 拟回复」。确认结果对应当前邮件且拟回复留在可编辑输入框。另开草稿点击「AI 润色」，确认正文更新。省略远程 Key 时应提示配置，输入错误的 Key 时应显示鉴权失败。

## IPC 合约

参数和响应字段使用 `camelCase`。邮件 ID 是 SQLite 记录 ID，IMAP UID 不作为前端的邮件 ID。可在 `commands.rs` 查到完整参数，`lib.rs` 包含注册表。

| 用途 | Commands |
| --- | --- |
| 运行状态与服务商 | `health_check`、`list_provider_presets`、`detect_provider` |
| 账号与连接 | `test_account_connection`、`add_account`、`list_accounts`、`reauth_account`、`update_account`、`remove_account` |
| 代理设置 | `get_proxy_url`、`set_proxy_url`、`set_account_proxy` |
| 文件夹与同步 | `list_folders`、`list_messages`、`sync_account`、`sync_all_accounts` |
| 阅读与搜索 | `fetch_message_body`、`get_message_headers`、`preview_remote_images`、`download_attachment`、`search_emails` |
| 邮件状态 | `mark_read`、`mark_messages_read`、`toggle_star`、`move_message`、`snooze_message` |
| 发信与草稿 | `send_mail`、`save_draft`、`get_draft`、`delete_draft` |
| AI 配置和操作 | `get_ai_config`、`save_ai_config`、`ai_summarize`、`ai_translate`、`ai_draft_reply`、`ai_polish` |

`test_account_connection` 接收组件提交的服务器和认证参数，在 `req.prepareAdd` 为真时返回一次性 `setupId`。`add_account` 用它提交显示名、颜色及分组。`reauth_account({ accountId, password? })` 使用已保存的服务器设置验证新凭据，成功后保留原账号 ID 并重新同步。`update_account({ accountId, req })` 支持部分更新 `name`、`group`、`color`、`useProxy`。

`send_mail` 与 `save_draft` 可在 `req` 中传 `cc`、`bcc`、`attachments`（含 `bytesBase64`）、`replyToId` 或明确的 `inReplyTo` 与 `references`。`move_message` 可用同账号的 `folderId` 指定已有目标文件夹，默认的 `archive` 使用本地归档。`fetch_message_body` 默认返回阻断远程图片的 HTML。`preview_remote_images({ messageId })` 返回允许图片的消毒 HTML 或 `null`。

`save_ai_config({ req })` 的 `req` 包含 `config: { provider, baseUrl, model, useProxy }`，可选 `apiKey` 和 `clearApiKey`。配置接口返回非秘密设置与 `hasApiKey`。三条阅读器 AI 命令接收 `messageId`，`ai_polish` 接收 `body`。它们返回模型生成的文本。

| Event | 数据与用途 |
| --- | --- |
| `mailhub://sync-status` | `accountId`、`phase`、`folder`、`processed`、`total`、`newMessages`、`error`。`phase` 为 `syncing`、`retrying`、`done`、`auth_error` 或 `error`。 |
| `mailhub://new-mail` | `accountId`、`messageIds`。已建立同步基线的收件箱收到新邮件时发送。 |

## 缓存与前端兼容行为

应用数据目录中的 `mailhub.sqlite3` 使用 bundled SQLite 与 FTS5。密码、授权码、刷新令牌和 AI Key 由系统凭据库保管，短时访问令牌留在内存。同步先缓存邮件头，分批补齐小邮件正文，其余在打开邮件时读取。搜索覆盖本地已有的标题、地址、正文、验证码和附件名称。附件的内容按需下载并缓存。

桌面阅读器在无脚本权限的沙箱中显示 Rust 消毒后的 HTML。「加载远程图片」只对当前邮件生效。浏览器预览使用演示邮件和 AI 回退。移动端编译分支保留显式 HTTP 和 SOCKS5 代理。[移动端构建指南](./05-mobile-build-guide.md) 说明了第三轮的深链和凭据适配。

```powershell
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
.\node_modules\.bin\tsc.cmd --noEmit
.\node_modules\.bin\vite.cmd build
```
