# 01. 架构设计与参考项目复用策略

## 1. 总体技术选型

| 层级 | 技术栈 | 说明 |
| :--- | :--- | :--- |
| 桌面容器 | **Tauri v2** | 原生系统 WebView，安装包小、常驻内存远低于 Electron |
| 后端引擎 | **Rust** (`tokio`, `async-imap`, `lettre`, `mail-parser`, `rusqlite`, `keyring`, `ammonia`) | 负责协议同步、MIME 解析、中文编码、HTML 消毒、本地加密存储与全文检索 |
| 前端 UI | **React 19 + TypeScript + Vite + Tailwind CSS v4** | 现代前端生态，极易深度定制 UI 与主题 |
| 状态管理 | **Zustand** | 轻量、无样板代码，适合多账号与邮件列表状态管理 |
| 富文本编辑 | **TipTap** | 写信/回复编辑器，插件化、易于定制样式与快捷指令 |

## 2. 参考项目分析（`reference-project/`）

当前已拉取的 4 个参考项目各自定位清晰，**不要盲目合并，而是按职责借鉴/复用**：

| 项目 | 协议 | 架构特点 | 在 MailHub 中的角色 |
| :--- | :--- | :--- | :--- |
| **`openwren`** | Apache-2.0 | **重 Rust 引擎 + 薄 React UI**：`db.rs` (SQLCipher 加密 SQLite)、`sync.rs`、`imap.rs`、`smtp.rs`、`oauth.rs`、`parse.rs`（`mail-parser` 已开启 `full_encoding`）、`search.rs`、`store.rs`（系统 `keyring`）、`ammonia` Rust 侧 HTML 消毒、`network.rs` 休眠/断网感知。 | **首选底层引擎底座**。最符合“底层少造轮子、前端专注改 UI”的目标。 |
| **`velo`** | Apache-2.0 | **薄 Rust 桥接 + 重 React 前端**：前端集成键盘流、AI 摘要/回复（OpenAI/Anthropic/Gemini SDK）、拖拽、CalDAV (`tsdav`)、`utf7-imap`。 | **前端交互与进阶特性参考**（快捷键、命令面板、AI 集成、`utf7-imap` 处理）。 |
| **`zero`** | MIT | Next.js + Tailwind 现代 AI 邮箱前端。 | **UI 视觉、布局排版、多账号切换与 AI 交互设计参考**。 |
| **`thunderbird-autoconfig`** | MPL-2.0 | Thunderbird 官方 ISPDB 邮箱自动配置 XML 数据库（含 `qq.com`、`163.com`、`126.com`、`yeah.net` 等）。 | **邮箱预设与自动发现数据源**，构建阶段或脚本转换为本地 JSON 预设表。 |

## 3. 推荐的“少造轮子”落地策略

建议采用 **“OpenWren 底层架构思路 + 自定 React UI”** 的组合方案：

1. **直接复用/裁剪 OpenWren 的 Rust 后端结构**（位于 `reference-project/openwren/src-tauri/src/`）：
   - **存储与安全**：复用 `rusqlite`（SQLite/SQLCipher）+ `keyring` 系统凭据存储 + `ammonia` 邮件正文安全消毒。
   - **协议与解析**：复用 `async-imap` + `lettre` + `mail-parser`（保留 `full_encoding` 以原生解码 GBK/GB18030/Big5）。
   - **同步与检索**：复用 `sync.rs` / `search.rs` / `network.rs`，保证离线可用、本地毫秒级搜索与休眠恢复重连。
2. **在 Rust 底层补齐国内邮箱关键能力**（见 `02-providers-adaptation.md`）：
   - 增加 **RFC 2971 `IMAP ID`** 发送支持（网易 163/126 必需）。
   - 增加 **Modified UTF-7** 文件夹名编解码（可参考 `velo` 使用 `utf7-imap`）。
   - 内置 **国内 + 全球邮箱自动发现配置表**（从 `thunderbird-autoconfig/ispdb` 提取并补充国内企业邮）。
3. **前端 UI 彻底解耦**：
   - 将 Rust 暴露给前端的接口收敛为干净的 **Tauri Commands（读写操作）+ Tauri Events（新邮件/同步进度推送）**。
   - React 前端只关心视图展示、主题系统、快捷键与交互，不直接处理 IMAP 协议细节或原始 MIME 解析。

## 4. 建议的模块分层图

```mermaid
flowchart TB
    subgraph UI["React 前端层（重点定制）"]
        Layout["三栏/多栏布局 & 主题系统"]
        Unified["统一收件箱 & 多账号侧边栏"]
        Reader["安全邮件阅读器（沙箱/防追踪）"]
        Composer["TipTap 写信/回复编辑器"]
        Onboarding["邮箱账号智能添加向导（含授权码引导）"]
    end

    subgraph IPC["Tauri v2 IPC 边界"]
        Cmd["Commands: 账号管理 / 同步 / 发信 / 搜索 / 标记"]
        Evt["Events: 新邮件到达 / 同步状态 / 错误提示"]
    end

    subgraph Core["Rust 底层引擎（复用为主）"]
        AutoConfig["Provider Autoconfig (ISPDB + 国内预设)"]
        Auth["Auth: OAuth2 PKCE / XOAUTH2 / 授权码 + Keyring"]
        Sync["Sync Engine: IMAP (含 RFC2971 ID / IDLE) + Gmail/Graph API"]
        SMTP["SMTP Sender (lettre)"]
        Parser["MIME Parser (mail-parser full_encoding) + HTML 消毒 (ammonia)"]
        DB["Local DB: SQLite / SQLCipher + FTS 全文检索"]
    end

    UI <--> IPC
    IPC <--> Core
    Sync --> Parser --> DB
    Auth --> Sync
    Auth --> SMTP
    AutoConfig --> Auth
```
