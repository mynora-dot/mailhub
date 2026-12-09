# MailHub 移动端构建与第三轮联调

移动端首次启动会创建自己的 SQLite 邮件缓存。Android 和 iOS 都使用 rustls 连接邮箱及 HTTP 服务。启动后由调用方按需触发同步。

## Android

在有 Rust、Node.js、pnpm、JDK 17、Android SDK 和 NDK 的 Windows 主机上运行。`JAVA_HOME` 指向 JDK，`ANDROID_HOME` 指向 SDK，`NDK_HOME` 指向已安装的 NDK 版本目录。Rust 目标按要运行的设备选择。

```powershell
pnpm.cmd install
rustup target add aarch64-linux-android x86_64-linux-android
pnpm.cmd tauri android init
pnpm.cmd tauri android dev
pnpm.cmd tauri android build --target aarch64
```

`aarch64` 对应多数实体设备。要检查 x86_64 模拟器构建时，可将最后一条命令的目标改为 `x86_64`。用 `adb devices` 确认设备或模拟器已连接。实体设备调试时让设备能访问主机的 Vite 地址。环境安装细节见 [Tauri Prerequisites](https://v2.tauri.app/start/prerequisites/)。

只检查 Rust 层时，可在已配置 NDK 的环境中运行以下命令。将示例版本替换为实际安装的版本。

```powershell
$ndkBin = Join-Path $env:ANDROID_HOME 'ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/bin'
$env:CC_aarch64_linux_android = Join-Path $ndkBin 'clang.exe'
$env:CFLAGS_aarch64_linux_android = '--target=aarch64-linux-android24'
$env:AR_aarch64_linux_android = Join-Path $ndkBin 'llvm-ar.exe'
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = Join-Path $ndkBin 'aarch64-linux-android24-clang.cmd'
cargo check --manifest-path src-tauri/Cargo.toml --target aarch64-linux-android --lib
```

## iOS

在 macOS 安装 Xcode 并选中其 Command Line Tools。在 Xcode 选择团队、配置设备签名。Apple Silicon 上使用以下目标，Intel 主机上的模拟器目标为 `x86_64-apple-ios`。

```sh
pnpm install
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
pnpm tauri ios init
pnpm tauri ios dev
pnpm tauri ios build
cargo check --manifest-path src-tauri/Cargo.toml --target aarch64-apple-ios-sim --lib
```

## OAuth 深链

`tauri.conf.json` 中的 `plugins.deep-link.mobile` 为项目登记了 `mailhub://oauth/callback`。Android 生成项目的 `MainActivity` 应带上对应的 `VIEW`、`DEFAULT`、`BROWSABLE` intent filter。iOS 生成项目的 `Info.plist` 应含 `mailhub` 的 `CFBundleURLSchemes`。配置由深链插件在移动端构建时写入。修改配置后重新构建并安装。参见 [Tauri Deep Linking](https://v2.tauri.app/plugin/deep-linking/)。

- Outlook / Microsoft 365 在 Entra 的「移动和桌面应用程序」平台登记 `mailhub://oauth/callback`，配置 Exchange Online 委派权限 `IMAP.AccessAsUser.All` 和 `SMTP.Send`。构建时设置 `MAILHUB_MICROSOFT_MOBILE_CLIENT_ID`。Microsoft 公共客户端使用 PKCE 和 `offline_access`。参见 [Microsoft Entra 重定向 URI 文档](https://learn.microsoft.com/en-us/entra/identity-platform/reply-url)。
- Gmail 在 iOS 使用与应用 bundle ID 匹配的 Google iOS 客户端。构建时设置 `MAILHUB_GOOGLE_IOS_CLIENT_ID`，在 `plugins.deep-link.mobile` 数组追加 `{"scheme":["com.googleusercontent.apps.<反转后的客户端 ID 前缀>"]}`。例如客户端 ID 是 `123-abc.apps.googleusercontent.com` 时，登记 `com.googleusercontent.apps.123-abc`，回调为 `com.googleusercontent.apps.123-abc:/oauth2redirect`。Android Gmail OAuth 仍需接入 Google 支持的原生授权方案。参见 [Google OAuth for installed apps](https://developers.google.com/identity/protocols/oauth2/native-app)。

`test_account_connection` 和 `reauth_account` 会打开系统浏览器并等待回调。原生深链监听器自动提交回调，也可由桥接代码调用 `complete_mobile_oauth({ callbackUrl })`。回调必须匹配正在等待的重定向地址和一次性 `state`，并在四分钟内到达。Rust 使用 PKCE verifier 换取令牌，再交给原账号验证流程。应用进程被系统回收后，需要重新发起授权。

可用下列命令检查安装包能否接收深链。示例中的回调会唤醒应用，随后因缺少匹配的授权会话被拒绝。

```powershell
adb shell am start -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d 'mailhub://oauth/callback?state=smoke'
```

```sh
xcrun simctl openurl booted 'mailhub://oauth/callback?state=smoke'
```

## 前台与系统后台同步

`sync_mobile_incremental({ accountId })` 使用账号锁，整台设备同时只跑一个增量任务，同账号两次启动至少间隔 15 秒。每次最多检查连续 128 个 UID，限时 20 秒，仅缓存收件箱邮件头。首次调用从最近的 UID 区间建立基线。`hasMore` 为真时，调用方可在下次有时间预算时继续。返回 `processed`、`newMessages`、`hasMore`、`cancelled` 和 `error`。可调用 `cancel_mobile_sync({ accountId })` 取消活动任务，已提交的邮件头保留。原有 `sync_account` 和 `sync_all_accounts` 可显式执行完整同步，补齐历史邮件和其他文件夹。

后续可从 Android WorkManager 或 iOS BGTaskScheduler 的原生任务触发增量同步，在系统结束任务前发出取消信号。当前应用启动不注册系统调度任务。

## 凭据桥接清单

移动端降级凭据库以 AES-256-GCM 保存密码、刷新令牌和 BYOK Key。数据库仅存密文，随机数据密钥保存在应用私有目录的另一个文件中。这一实现依赖应用沙箱隔离，能同时读取密文和密钥文件的主体可以解密凭据。

1. Android 通过 Keystore 生成不可导出的密钥，用它包装凭据库的数据密钥。将包装后的数据放到 `noBackupFilesDir` 并配置备份排除规则。
2. iOS 把数据密钥放到 Keychain，按是否需要锁屏后台同步选择适当的设备专用可访问性策略。配置凭据文件及备份策略。
3. 在 `store.rs` 替换 `KeySource` 实现，首次升级时将旧数据密钥移入系统保护后删除旧密钥文件。为受保护的密钥暂时不可用和密钥失效分别提供处理路径。

## 第三轮 IPC 合约

| Command | 参数和返回值 |
| --- | --- |
| `get_app_preferences` | 返回 `closeToTray` 和 `notificationsEnabled`，默认分别为 `false` 和 `true`。 |
| `save_app_preferences` | `{ req: { closeToTray?, notificationsEnabled? } }`，返回保存后的偏好。 |
| `list_messages_paged`、`search_emails_paged` | 可传 `accountId`、`folder`、`limit` 和 `offset`，搜索另传 `query`。默认 `limit` 为 250、`offset` 为 0，单页上限 1000，返回 `{ items, total, hasMore }`。 |
| `get_sidebar_counts` | `folders` 按文件夹角色返回 `{ total, unread }`，`accountUnread` 为各账号的有效收件箱未读数，`unreadTotal` 为所有缓存邮件的未读总数。 |
| `send_mail`、`save_draft`、`get_draft` | 支持 `htmlBody` 和 `inlineAttachments: [{ cid, name, mimeType?, bytesBase64 }]`。`html` 继续作为旧版 HTML 字段。正文使用 `cid:<cid>` 引用图片。草稿恢复完整富文本和附件内容。 |
| `complete_mobile_oauth`、`sync_mobile_incremental`、`cancel_mobile_sync` | 仅在移动端注册。 |

`list_messages` 和 `search_emails` 继续返回数组。`search_emails` 也接受可选的 `offset`。现有事件 `mailhub://sync-status` 和 `mailhub://new-mail` 保留原字段。插件的 `deep-link://new-url` 在移动端提供原生 URL 给 Rust 回调处理。

Windows 可从系统托盘右键菜单显示主窗口、同步和退出。开发构建中可用 WebView 开发工具调用 `save_app_preferences` 开启关闭到托盘，再验证关闭按钮与托盘恢复动作。建立收件箱同步基线后，用测试邮箱发送一封邮件验证发件人和主题通知，再同时发送多封验证合并通知。Windows 通知的应用身份与显示效果以安装包测试为准。Linux 上可通过托盘菜单查看未读数和恢复主窗口。参见 [Tauri System Tray](https://v2.tauri.app/learn/system-tray/) 与 [Tauri Notification](https://v2.tauri.app/plugin/notification/)。
