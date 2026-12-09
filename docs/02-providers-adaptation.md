# 02. 全球及中国大陆邮箱适配方案

要做到“一个客户端稳定接入全球 + 中国大陆几乎所有主流邮箱”，关键不在协议本身，而在于**认证方式差异**、**国内服务商的非标风控策略**与**新手友好的配置引导**。

## 1. 主流邮箱协议与认证矩阵

### 1.1 中国大陆主流邮箱

| 邮箱服务商 | 常见域名 | 收信协议 | 发信协议 | 认证方式 | 特殊注意事项 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **QQ 邮箱 / Foxmail** | `qq.com`, `foxmail.com` | IMAP (`imap.qq.com:993` SSL) | SMTP (`smtp.qq.com:465` SSL) | **IMAP/SMTP 授权码** | 默认关闭 IMAP，需引导用户在网页端开启并生成 16 位授权码；默认只同步近 30 天邮件（需在网页端改“全部”）。 |
| **网易邮箱** | `163.com`, `126.com`, `yeah.net` | IMAP (`imap.<域名>:993` SSL，如 `imap.163.com`) | SMTP (`smtp.<域名>:465` SSL) | **客户端授权密码** | **强制要求发送 RFC 2971 `IMAP ID` 命令**，否则报 `SELECT Unsafe Login`；基于 Coremail，限制自定义特殊子文件夹。 |
| **阿里云邮箱** | `aliyun.com` | IMAP (`imap.aliyun.com:993` SSL) | SMTP (`smtp.aliyun.com:465` SSL) | 账号密码 / 三方客户端安全密码 | 开启双因素后需使用安全密码。 |
| **阿里企业邮箱** | 自定义企业域名 | IMAP (`imap.qiye.aliyun.com:993` SSL) | SMTP (`smtp.qiye.aliyun.com:465` SSL) | 密码 / 三方客户端安全密码 | 需支持“自动识别 MX 记录”或手动选择“阿里企业邮”模板。 |
| **腾讯企业邮箱** | 自定义企业域名 | IMAP (`imap.exmail.qq.com:993` SSL) | SMTP (`smtp.exmail.qq.com:465` SSL) | 客户端专用密码 | 开启微信绑定安全登录后必须使用专用密码。 |
| **新浪邮箱** | `sina.com`, `sina.cn` | IMAP (`imap.sina.com:993` SSL) | SMTP (`smtp.sina.com:465` SSL) | 授权码 | 需在网页端设置中开启 IMAP 服务。 |
| **139 邮箱（中国移动）** | `139.com` | IMAP (`imap.139.com:993` SSL) | SMTP (`smtp.139.com:465` SSL) | **客户端授权码** | 需在 139 邮箱网页端「设置 → 客户端设置」开启 IMAP/SMTP 并生成授权码。 |
| **189 邮箱（中国电信）** | `189.cn` | IMAP (`imap.189.cn:993` SSL) | SMTP (`smtp.189.cn:465` SSL) | **客户端授权码** | 需在 189 邮箱网页端开启 POP3/IMAP 客户端授权。 |
| **Coremail 系政企/高校邮箱** | `*.edu.cn` 等 | 标准 IMAP/SMTP | 标准 SMTP | 密码 / 授权码 | 与网易类似，建议默认发送 `IMAP ID` 并兼容其文件夹层级限制。 |

### 1.2 全球主流邮箱

| 邮箱服务商 | 常见域名 | 推荐接入方式 | 认证方式 | 特殊注意事项 |
| :--- | :--- | :--- | :--- | :--- |
| **Gmail / Google Workspace** | `gmail.com` 等 | IMAP (`XOAUTH2`) 或 Gmail REST API | **OAuth2 (PKCE)** | 个人应用密码仅在开启 2FA 时可用，优先支持 OAuth2 登录；注意 Label 与文件夹映射差异。 |
| **Outlook / Hotmail / Microsoft 365** | `outlook.com`, `hotmail.com`, `live.com` | IMAP (`XOAUTH2`) 或 Microsoft Graph API | **OAuth2 (PKCE)** | 微软已全面禁用基础密码认证（Basic Auth），**必须走 OAuth2**。 |
| **iCloud Mail** | `icloud.com`, `me.com` | IMAP (`imap.mail.me.com:993`) + SMTP (`smtp.mail.me.com:587` STARTTLS) | **App-Specific Password** | 需引导用户在 Apple ID 页面生成应用专用密码。 |
| **Yahoo / AOL** | `yahoo.com` | IMAP (`993`) + SMTP (`465`) | OAuth2 / App Password | 同样禁用了主密码直连。 |
| **Fastmail / Zoho / Yandex** | `fastmail.com` 等 | 标准 IMAP/SMTP（Fastmail 另支持 JMAP） | 应用密码 / OAuth2 | 标准兼容性好。 |
| **通用自建邮箱** | 任意域名 | IMAP + SMTP | 密码 / STARTTLS / SSL | 支持手动填写服务器地址、端口、加密方式及自签名证书选项。 |

---

## 2. 中国大陆邮箱核心“避坑”技术清单（Rust 底层必做）

### 2.1 强制发送 RFC 2971 `IMAP ID`（解决 163/126 `Unsafe Login`）
* **触发时机**：IMAP `LOGIN` 认证成功后、执行任何 `SELECT` / `EXAMINE` 之前。
* **实现方式**：在 Rust 的 `async-imap` 会话建立后，统一（或检测到 `163.com` / `126.com` / `yeah.net` / Coremail 时）发送：
  ```text
  ID ("name" "MailHub" "version" "0.1.0" "vendor" "MailHub")
  ```
* **容错处理**：部分不支持 `ID` 扩展的服务器会返回 `BAD` 或忽略，捕获并忽略该错误即可，不影响正常连接。

### 2.2 中文老旧字符集解码（GBK / GB18030 / Big5）
* 确保 `Cargo.toml` 中的 `mail-parser` 开启 `full_encoding` 特性：
  ```toml
  mail-parser = { version = "0.11", features = ["full_encoding"] }
  ```
* 避免邮件主题（Subject）、发件人昵称（Display Name）、附件文件名和纯文本正文出现中文乱码。

### 2.3 Modified UTF-7 文件夹名与特殊文件夹映射
* 国内邮箱大量使用中文文件夹名（如“已发送”、“草稿箱”、“垃圾邮件”、“已删除”），在 IMAP 协议中以 Modified UTF-7 传输（如 `&XfJT0ZAB-`）。
* 必须优先读取 IMAP `SPECIAL-USE` 属性（`\Sent`, `\Drafts`, `\Trash`, `\Junk`, `\Archive`），缺失时再按中英文常见名称做兜底映射，避免在 UI 侧出现重复的“已发送 / Sent”文件夹。

### 2.4 Coremail 文件夹创建与同步限流兼容
* 不要默认强行在服务端创建自定义私有文件夹（如 `Snooze`、`Later`），此类状态（稍后处理、本地标签、置顶）建议保存在本地 SQLite，避免触发网易/Coremail 报错。
* QQ 邮箱与网易邮箱对并发 IMAP 连接数和短时间高频 `FETCH` 有严格限流，同步引擎需控制**单账号并发连接数（建议 1~2 个）**，并做好批量分页拉取与指数退避重试。

### 2.5 网络代理支持（国内访问海外邮箱刚需）
* 在中国大陆网络环境下，接入 **Gmail / Outlook / iCloud** 等海外邮箱的 OAuth2 授权与 IMAP/SMTP 连接经常需要走代理。
* Rust 底层需支持 **跟随系统代理** 或 **手动配置 HTTP / SOCKS5 代理**，并支持**按账号维度开关代理**（国内 QQ/163/139 直连，海外 Gmail/Outlook 走代理，互不干扰）。

---

## 3. 智能账号添加与自动发现（Autoconfig）

为了降低用户配置门槛，账号添加流程按以下优先级自动识别：

1. **内置高频预设表**（覆盖 95% 用户）：直接从 `reference-project/thunderbird-autoconfig/ispdb/` 提取主流全球 + 国内配置，并手工补全**阿里企业邮、腾讯企业邮、新浪、139、189** 等预设。
2. **域名 MX 记录探测**（针对企业邮箱）：当用户输入 `sample@example.com` 时，查询 MX 记录，若指向 `mxn.mxhichina.com` 自动匹配阿里企业邮，指向 `mxbiz1.qq.com` 自动匹配腾讯企业邮。
3. **标准 Autoconfig / Autodiscover**：探测 `autoconfig.<domain>` 与 Mozilla ISPDB。
4. **国内邮箱专属授权码引导 UI**：当识别到 QQ / 163 / 126 / 139 / 189 / 新浪等邮箱时，密码框自动切换为**“授权码”**文案，并在旁边提供一步到位的图文/直达链接指引，避免用户误填登录密码导致报错。
