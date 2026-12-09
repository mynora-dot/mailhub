# MailHub 项目规划文档

> **定位**：基于 **Tauri v2 + Rust + React** 的跨平台、本地优先（Local-First）多账号聚合邮箱客户端。
> **核心原则**：**底层尽量不重复造轮子**（充分复用开源 Rust 邮件引擎与邮箱自动发现配置），把主要精力聚焦在 **现代化 UI/UX 定制** 与 **全球 + 中国大陆主流邮箱的无缝适配**。

## 核心目标

1. **多账号统一聚合**：支持同时接入几十个邮箱账号，提供统一收件箱（Unified Inbox）、按账号/标签/分组快速切换、跨账号本地全文搜索。
2. **全球 + 中国大陆主流邮箱全覆盖**：
   - **全球主流**：Gmail、Outlook / Hotmail / Microsoft 365、iCloud Mail、Yahoo Mail、Fastmail、Proton Mail（via Bridge）、自建标准 IMAP/SMTP 邮箱。
   - **中国大陆主流**：QQ 邮箱、Foxmail、网易邮箱（163 / 126 / yeah.net）、阿里云邮箱 / 阿里企业邮、腾讯企业邮、新浪邮箱、搜狐邮箱、139 / 189 邮箱、Coremail 系政企/高校邮箱。
3. **高可定制现代化 UI**：前端采用 React + TypeScript + Tailwind CSS + TipTap，前后端通过清晰的 Tauri Command / Event 边界解耦，便于独立重构与换肤。
4. **安全与轻量**：数据本地存储（SQLite/SQLCipher）、系统级凭据保管（Windows Credential Manager / macOS Keychain / Linux Secret Service）、轻量低内存占用。
5. **商用友好协议**：参考与复用的核心底座均优先选择 **Apache-2.0 / MIT** 协议项目。

## 文档目录

- [01-架构设计与参考项目复用策略](./01-architecture.md) — Tauri + Rust + React 分层架构、参考项目对比（OpenWren / Velo / Zero / Thunderbird Autoconfig）及模块复用方案。
- [02-全球及中国大陆邮箱适配方案](./02-providers-adaptation.md) — 各大邮箱协议矩阵、中国大陆邮箱常见“非标坑”（如 163 强制 `IMAP ID`、GBK 编码、授权码引导、Coremail 文件夹限制）及自动发现配置设计。
- [03-开发路线图](./03-roadmap.md) — 从底座搭建、国内/全球邮箱联调、UI 定制到进阶功能的分阶段实施计划。
- [04-UI 原型与交互说明](./04-ui-prototype.md) — 桌面端与移动端布局线框、核心交互说明，以及可直接浏览器打开的高保真交互原型：[桌面端 prototype.html](./prototype.html) / [移动端 prototype-mobile.html](./prototype-mobile.html)。
- [05-移动端构建与第三轮联调](./05-mobile-build-guide.md) — Android / iOS 初始化、OAuth 深链、移动增量同步及第三轮 IPC 合约。
