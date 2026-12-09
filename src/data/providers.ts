import type { ProviderPreset } from "@/types/mail";

export const PROVIDER_PRESETS: ProviderPreset[] = [
  {
    id: "163",
    name: "网易 163/126",
    domains: ["163.com", "126.com", "yeah.net"],
    group: "国内常用",
    color: "#d93025",
    imapHost: "imap.163.com",
    imapPort: 993,
    smtpHost: "smtp.163.com",
    smtpPort: 465,
    authType: "auth_code",
    requiresImapId: true,
    authGuide: "请在网易邮箱网页端「设置 → POP3/SMTP/IMAP」开启服务并获取客户端授权密码。",
    defaultEmail: "demo@163.com",
  },
  {
    id: "qq",
    name: "QQ / Foxmail",
    domains: ["qq.com", "foxmail.com"],
    group: "国内常用",
    color: "#1677ff",
    imapHost: "imap.qq.com",
    imapPort: 993,
    smtpHost: "smtp.qq.com",
    smtpPort: 465,
    authType: "auth_code",
    requiresImapId: false,
    authGuide: "请在 QQ 邮箱网页端「设置 → 账户」开启 IMAP 服务并生成 16 位授权码。",
    defaultEmail: "demo@qq.com",
  },
  {
    id: "139",
    name: "139 邮箱",
    domains: ["139.com"],
    group: "国内常用",
    color: "#0085d0",
    imapHost: "imap.139.com",
    imapPort: 993,
    smtpHost: "smtp.139.com",
    smtpPort: 465,
    authType: "auth_code",
    requiresImapId: false,
    authGuide: "请在 139 邮箱网页端「设置 → 客户端设置」开启 IMAP/SMTP 并获取授权码。",
    defaultEmail: "demo@139.com",
  },
  {
    id: "aliyun",
    name: "阿里企业邮",
    domains: ["aliyun.com", "aliyun.example"],
    group: "工作企业邮",
    color: "#ff6a00",
    imapHost: "imap.qiye.aliyun.com",
    imapPort: 993,
    smtpHost: "smtp.qiye.aliyun.com",
    smtpPort: 465,
    authType: "password",
    requiresImapId: false,
    authGuide: "如已开启双因素认证，请使用三方客户端安全密码。",
    defaultEmail: "ops@aliyun.example",
  },
  {
    id: "exmail",
    name: "腾讯企业邮",
    domains: ["partner.example"],
    group: "工作企业邮",
    color: "#07c160",
    imapHost: "imap.exmail.qq.com",
    imapPort: 993,
    smtpHost: "smtp.exmail.qq.com",
    smtpPort: 465,
    authType: "auth_code",
    requiresImapId: false,
    authGuide: "开启微信绑定安全登录后，需使用腾讯企业邮客户端专用密码。",
    defaultEmail: "sample2@partner.example",
  },
  {
    id: "gmail",
    name: "Gmail",
    domains: ["gmail.com", "googlemail.com"],
    group: "海外邮箱",
    color: "#ea4335",
    imapHost: "imap.gmail.com",
    imapPort: 993,
    smtpHost: "smtp.gmail.com",
    smtpPort: 465,
    authType: "oauth2",
    requiresImapId: false,
    authGuide: "将拉起系统浏览器完成 Google OAuth 2.0 (PKCE) 安全授权，本地不保存密码。",
    defaultEmail: "demo@gmail.com",
  },
  {
    id: "outlook",
    name: "Outlook / 365",
    domains: ["outlook.com", "hotmail.com", "live.com"],
    group: "海外邮箱",
    color: "#0078d4",
    imapHost: "outlook.office365.com",
    imapPort: 993,
    smtpHost: "smtp.office365.com",
    smtpPort: 587,
    authType: "oauth2",
    requiresImapId: false,
    authGuide: "将拉起系统浏览器完成 Microsoft OAuth 2.0 (PKCE) 安全授权。",
    defaultEmail: "demo@outlook.com",
  },
  {
    id: "custom",
    name: "通用 IMAP",
    domains: [],
    group: "工作企业邮",
    color: "#6b7280",
    imapHost: "imap.example.com",
    imapPort: 993,
    smtpHost: "smtp.example.com",
    smtpPort: 465,
    authType: "password",
    requiresImapId: false,
    authGuide: "通用 IMAP/SMTP 模式，可手动调整服务器主机、端口、加密方式及 RFC 2971 ID。",
    defaultEmail: "me@example.com",
  },
];

export function detectLocalProvider(email: string): ProviderPreset {
  const domain = email.trim().toLowerCase().split("@")[1] ?? "";
  for (const preset of PROVIDER_PRESETS) {
    if (preset.domains.includes(domain)) {
      if (preset.id === "163" && (domain === "126.com" || domain === "yeah.net")) {
        return {
          ...preset,
          imapHost: `imap.${domain}`,
          smtpHost: `smtp.${domain}`,
        };
      }
      if (domain === "aliyun.com") {
        return {
          ...preset,
          imapHost: "imap.aliyun.com",
          smtpHost: "smtp.aliyun.com",
        };
      }
      return preset;
    }
  }
  const custom = PROVIDER_PRESETS.find((p) => p.id === "custom")!;
  return {
    ...custom,
    imapHost: domain ? `imap.${domain}` : custom.imapHost,
    smtpHost: domain ? `smtp.${domain}` : custom.smtpHost,
  };
}
