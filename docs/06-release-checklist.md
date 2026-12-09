# MailHub 第四轮发布验收

在仓库根目录执行以下命令。Windows 需要 Rust MSVC 工具链、Visual Studio C++ Build Tools 和 WebView2。Android 需要 JDK 17、SDK 和 NDK。可用设备或模拟器验证运行。交叉编译配置见 [移动端构建指南](05-mobile-build-guide.md)。

## 构建前检查

```powershell
pnpm.cmd install --frozen-lockfile
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
.\node_modules\.bin\tsc.cmd --noEmit
.\node_modules\.bin\vite.cmd build
```

- [ ] Vite 没有超过 500 kB 的 chunk 告警。入口可独立打开，首次点击写邮件时能加载 TipTap。
- [ ] 升级旧版时先退出 MailHub，备份应用数据目录。安装新版后确认账号、缓存、草稿及原有偏好能读取。SQLite 会在启动时自动迁移到版本 4，并建立角色索引。
- [ ] 用 [移动端构建指南](05-mobile-build-guide.md) 的 NDK 环境运行 `cargo check --manifest-path src-tauri/Cargo.toml --target aarch64-linux-android --lib`。Android 目标的 `cargo tree` 中没有 `openssl`、`openssl-sys`、`native-tls`、`keyring`、`windows-registry`、`tray-icon` 或 `tauri-plugin-notification`。

## Windows 安装包

```powershell
pnpm.cmd tauri build --bundles nsis,msi
Get-ChildItem .\src-tauri\target\release\bundle -Recurse -File -Include '*.exe','*.msi'
```

- [ ] 在干净的 Windows 用户环境安装 NSIS `.exe` 和 MSI `.msi`，检查首次启动、开始菜单和托盘图标、关闭窗口后的托盘恢复、菜单的立即同步和退出。
- [ ] 从安装后的应用验证 Windows 通知。关闭通知后确认没有系统弹窗，重新打开后用测试邮件验证单封标题和多封合并。
- [ ] 如发布流程配置了代码签名，使用 `Get-AuthenticodeSignature` 检查分发文件的签名状态，并计算 `Get-FileHash -Algorithm SHA256` 供下载验证。

## Android APK

```powershell
rustup target add aarch64-linux-android
$env:NDK_HOME = Join-Path $env:ANDROID_HOME 'ndk\28.2.13676358'
pnpm.cmd tauri android init
$generatedIcons = 'src-tauri\target\release-icons'
pnpm.cmd tauri icon src-tauri/icons/icon.png --output $generatedIcons
Copy-Item "$generatedIcons\android\*" .\src-tauri\gen\android\app\src\main\res -Recurse -Force
pnpm.cmd tauri android build --debug --apk --target aarch64
pnpm.cmd tauri android build --apk --target aarch64
Get-ChildItem .\src-tauri\gen\android\app\build\outputs\apk -Recurse -Filter '*.apk'
adb devices
adb install -r '替换为已构建的 Debug APK 路径'
```

若 `src-tauri/gen/android` 已初始化，后续通常可跳过 `android init`。把 `NDK_HOME` 改为本机已安装版本。Release APK 一般位于 `src-tauri/gen/android/app/build/outputs/apk/universal/release/`。通过 Google Play 分发时可将 `--apk` 换为 `--aab`。

使用配置好的 Gradle 签名，或对 unsigned Release APK 进行对齐和签名。使用同一发布密钥可覆盖升级旧版。以下命令让签名工具交互询问密钥密码。

```powershell
$buildTools = Join-Path $env:ANDROID_HOME 'build-tools\36.0.0'
$unsignedApk = '替换为 unsigned Release APK 路径'
$keystore = '替换为发布 keystore 路径'
& (Join-Path $buildTools 'zipalign.exe') -P 16 -f -v 4 $unsignedApk .\mailhub-aligned.apk
& (Join-Path $buildTools 'apksigner.bat') sign --ks $keystore --out .\mailhub-release.apk .\mailhub-aligned.apk
& (Join-Path $buildTools 'apksigner.bat') verify --verbose .\mailhub-release.apk
adb install -r .\mailhub-release.apk
```

- [ ] 在设备上检查窄屏布局、重启后凭据可用、收信、发信、草稿与 CID 图片。同步两个账号时在第一个账号进行中点击取消，确认第二个账号未启动。出现「稍后可继续」时等满 15 秒再继续。
- [ ] 运行 `adb shell am start -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d 'mailhub://oauth/callback?state=smoke'`。应用应被唤醒，且不能用伪造的 `state` 完成授权。Outlook 的真实测试应从应用发起，并在构建时注入 `MAILHUB_MICROSOFT_MOBILE_CLIENT_ID`。Android 的 Gmail 原生 OAuth 接入仍待实现，Gmail OAuth 发布验收在 Windows 完成。

## 真邮箱验收

使用专用测试账号及可控收件人。运行 `pnpm.cmd tauri dev` 或打开安装版。在安装版测试 Gmail / Outlook 时，从已配置 OAuth 环境变量的 PowerShell 启动对应进程，变量名见 [.env.example](../.env.example)。

| 账号 | 上线前操作 |
| --- | --- |
| 网易 163 | 在网页端启用 IMAP/SMTP，使用客户端授权码，确认 `IMAP ID` 握手后的收件箱可读。用含中文正文、主题与附件名的测试邮件验证解码和文件夹映射。 |
| QQ / Foxmail | 在网页端启用 IMAP/SMTP 并生成授权码。对比网页端配置的同步范围，验证登录、收发和撤销授权码后的重新验证。 |
| 139 | 在网页端启用 IMAP/SMTP 并生成客户端授权码。关闭账号代理后测试直连，检查收发及附件下载。 |
| 企业邮 | 使用阿里或腾讯企业域名验证 MX 自动识别。使用管理员允许的客户端凭据，检查收件箱、已发送、删除和特殊文件夹。用通用 IMAP 入口验证自建域名配置。 |
| Gmail | Windows 配置桌面 OAuth 客户端和测试用户，走浏览器 PKCE 授权。按账号开关测试代理，验证 IMAP 和 SMTP XOAUTH2、撤销授权后重新连接。 |
| Outlook / Microsoft 365 | Windows 测试 loopback，Android 测试 `mailhub://oauth/callback`。在 Entra 检查公共客户端、重定向地址和 Exchange Online 的 IMAP/SMTP 委派权限。确认租户允许 SMTP AUTH，再验证同步、发信和刷新令牌。 |

按每种可用账号跑一遍以下场景。

- [ ] 收、发并回复一封测试邮件。分开验证 To/CC/BCC、普通附件和发送后「已发送」记录。
- [ ] 粘贴一张截图，加入粗体和链接，保存草稿。关闭后从草稿箱继续编辑，确认截图、正文和 CC/BCC 恢复。发送后在收件端验证正文以 CID 引用内联图片，普通附件可下载。
- [ ] 对至少两页邮件验证翻页、切换账号和搜索。搜索一个只存在于已缓存正文中的词，确认列表和总数包含它。慢网下在翻页进行中切换文件夹，确认旧结果不追加到新视图。
- [ ] 操作单封和批量已读、标星、移动和稍后处理，观察侧栏刷新。托盘是全部缓存未读数，所以移动和稍后处理可能只改变侧栏文件夹计数。到期的稍后处理邮件应返回原有效文件夹。用命令面板的「将全部邮件标为已读」验证尚未加载的缓存邮件也会处理。
- [ ] 断网时执行已读或移动，检查错误提示。恢复网络后同步，并与网页端实际状态对比。

## 本地规则与通知

规则生效于新入库的接收邮件。首次导入也会应用规则，收件箱建立同步基线后才推送新邮件通知。已读、标星和归档动作只修改本机状态。手动同步到服务端的已读、标星设置成功后，对应的本地规则覆盖会解除。停用或删除规则后，它停止作用于后续邮件。此前应用的本地动作保留。

| Command | 参数和返回值 |
| --- | --- |
| `list_rules` | 返回保存的规则列表。 |
| `save_rule` | `{ req: { id?, name, enabled?, accountId?, senderContains?, subjectContains?, actions } }`。省略 `id` 创建规则，传入 `id` 更新规则。返回保存后的规则。 |
| `delete_rule` | `{ ruleId }`。 |
| `apply_rules_now` | `{ accountId? }`。返回 `{ matched, changed }`。静音匹配本身计入 `matched`，不会改动缓存或补发通知。 |

规则中的发件人匹配同时检查显示名和邮箱地址。填写多个条件时需全部满足。不填账号时覆盖全部账号，同一封邮件可以应用多条规则的动作。开发版可在 WebView 控制台运行以下调用。

```javascript
const invoke = window.__TAURI_INTERNALS__.invoke;
const rule = await invoke("save_rule", {
  req: {
    name: "测试静音规则",
    subjectContains: "规则验收",
    actions: { markRead: true, star: true, archive: true, muteNotification: true },
  },
});
await invoke("list_rules");
await invoke("apply_rules_now");
// 完成下面两种通知场景后删除测试规则。
// await invoke("delete_rule", { ruleId: rule.id });
```

- [ ] 先完成一次收件箱同步。向测试账号发送一封主题含「规则验收」的邮件，确认它已读、标星、出现在本地归档，并且没有系统弹窗。
- [ ] 同时发送一封匹配规则和一封普通邮件。确认两封都入库，桌面通知只包含普通邮件。`mailhub://new-mail` 仍包含静音邮件，`mailhub://messages-changed` 通知界面重新查询列表和计数。
- [ ] 手动取消测试邮件的星标，再同步确认规则不会重新处理同一条已入库记录。对存量缓存执行 `apply_rules_now` 才会再次应用规则。

发版前记录测试平台、安装包签名与 SHA256、账号类型和未通过项。验证记录中使用脱敏邮箱及测试数据。
