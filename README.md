# MailHub

基于 **Tauri v2 + Rust + React 19 + Tailwind CSS v4** 的跨平台、本地优先（Local-First）多账号聚合邮箱客户端，面向全球主流邮箱与中国大陆主流邮箱（QQ、网易 163/126、139、阿里云/阿里企业邮、腾讯企业邮、Gmail、Outlook 等）。

## 目录结构

```text
mailhub/
├── docs/                 # 规划文档、协议适配方案与独立交互原型
├── src/                  # React 19 + TypeScript + Tailwind v4 + Zustand 前端
│   ├── components/       # Titlebar / Sidebar / MailList / MailReader / modals
│   ├── data/             # 服务商预设（含国内/全球）与初始化演示数据
│   ├── services/         # Tauri IPC 桥接层（浏览器预览模式自动回落）
│   ├── store/            # Zustand 状态管理
│   └── types/            # TypeScript 类型定义
├── src-tauri/            # Tauri v2 + Rust 邮件引擎
│   └── src/              # 账号发现、同步、发信、本地存储和 IPC
└── reference-project/    # 本地参考仓库（已 .gitignore）
```

## 快速启动

```bash
# 安装前端依赖
pnpm install

# 仅启动前端（浏览器预览模式）
pnpm dev

# 启动 Tauri 桌面端（Rust + React 联调）
pnpm tauri dev

# 构建前端生产包
pnpm build
```

更多架构设计与国内邮箱适配细节，请查看 [docs/README.md](./docs/README.md)。

桌面端接入、Tauri Commands / Events 和 163、QQ、139、Gmail 真机操作见 [Phase 2 桌面端联调与验收](./docs/05-phase2-integration.md)。
