# 03. 开发路线图（Roadmap）

按照“**先跑通稳定底座 → 打通国内/全球主流邮箱 → 深度定制 UI → 扩展高级能力**”的节奏分阶段推进。

## Phase 1：工程初始化与底层底座搭建（MVP）
- [ ] 在仓库根目录初始化 Tauri v2 + Rust + React 19 + TypeScript + Tailwind v4 项目骨架（将 `reference-project/` 加入 `.gitignore`）。
- [ ] 参考 `openwren` 搭建 Rust 核心引擎模块：
  - `db`：本地 SQLite 存储（账号、文件夹、邮件头、正文缓存、附件索引、FTS5 全文搜索）。
  - `store`：基于 `keyring` 的系统凭据加密存储。
  - `imap` / `smtp`：基于 `async-imap` + `lettre` 实现基础连接、拉取、发信。
  - `parse`：基于 `mail-parser` (`full_encoding`) + `ammonia` 实现邮件解析与 HTML 安全消毒。
- [ ] 定义前后端 Tauri IPC 接口契约（Commands + Events）。

## Phase 2：全球 + 中国大陆主流邮箱全量适配
- [ ] 实现 **RFC 2971 `IMAP ID`** 握手支持，真机实测验证 **163 / 126 / yeah.net** 稳定收发。
- [ ] 实现 **Modified UTF-7** 解码与 `SPECIAL-USE` + 中英文文件夹映射。
- [ ] 真机实测验证 **QQ 邮箱 / Foxmail / 139 邮箱 / 阿里云邮箱 / 腾讯企业邮 / 阿里企业邮 / 新浪邮箱**。
- [ ] 支持 **系统代理 / HTTP / SOCKS5 代理** 与按账号分流（国内直连、海外 Gmail/Outlook 可选走代理）。
- [ ] 接入 **Gmail & Outlook / Microsoft 365 OAuth2 (PKCE)** 认证流程（参考 `openwren/src-tauri/src/oauth.rs` 与 `velo/src-tauri/src/oauth.rs`）。
- [ ] 从 `thunderbird-autoconfig` 生成内置预设配置 JSON，并补齐国内邮箱授权码引导 UI 与 MX 记录识别。
- [ ] 实现多账号**统一收件箱（Unified Inbox）**、后台增量同步、IMAP IDLE 实时推送与断网重连。

## Phase 3：现代化 UI/UX 深度定制（核心投入）
- [ ] 参考 `zero` 与 `velo` 设计并实现 MailHub 专属视觉体系（亮色/暗色主题、自定义强调色、紧凑/舒适密度切换）。
- [ ] 打造流畅的三栏布局：多账号侧边栏（支持分组/未读角标）+ 虚拟滚动邮件列表 + 沙箱化邮件阅读器。
- [ ] 集成 **TipTap** 富文本写信器（支持图片粘贴、附件管理、多发件人别名切换、签名模板、草稿自动保存）。
- [ ] 实现全键盘快捷键导航与全局命令面板（`Ctrl+K` / `Cmd+K`）。
- [ ] 跨账号毫秒级本地全文检索（发件人、主题、正文、附件过滤）。

## Phase 4：进阶能力与体验打磨（可选演进）
- [ ] 隐私保护：默认拦截远程追踪像素、可信发件人白名单、钓鱼链接提示。
- [ ] 本地优先 AI 助手（BYOK 模式，支持 OpenAI / DeepSeek / Claude / 本地 Ollama）：长邮件线程摘要、智能起草与翻译。
- [ ] 邮件规则与自动分类（验证码自动高亮/提取、账单/通知归类）。
- [ ] 多端打包发布（Windows NSIS/MSI、macOS DMG、Linux AppImage）与自动更新（`tauri-plugin-updater`）。
