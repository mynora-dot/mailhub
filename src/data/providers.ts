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

export interface AuthCodeGuide {
  url: string;
  buttonLabel: string;
  steps: string[];
}

export function getAuthCodeGuide(email: string, presetId: string): AuthCodeGuide | null {
  const domain = email.trim().toLowerCase().split("@")[1] ?? "";

  if (domain === "126.com") {
    return {
      url: "https://mail.126.com/",
      buttonLabel: "打开网易 126 网页端",
      steps: [
        "登录 126 邮箱网页版 → 点击顶部「设置 → POP3/SMTP/IMAP」",
        "开启「IMAP/SMTP 服务」并完成短信/扫码验证",
        "复制生成的 16 位「客户端授权密码」粘贴到下方",
      ],
    };
  }
  if (domain === "yeah.net") {
    return {
      url: "https://mail.yeah.net/",
      buttonLabel: "打开网易 Yeah 网页端",
      steps: [
        "登录 Yeah 邮箱网页版 → 点击「设置 → POP3/SMTP/IMAP」",
        "开启「IMAP/SMTP 服务」并完成安全验证",
        "复制生成的「客户端授权密码」粘贴到下方",
      ],
    };
  }
  if (presetId === "163" || domain === "163.com") {
    return {
      url: "https://mail.163.com/",
      buttonLabel: "打开网易 163 网页端",
      steps: [
        "登录 163 邮箱网页版 → 点击顶部「设置 → POP3/SMTP/IMAP」",
        "开启「IMAP/SMTP 服务」并完成短信/扫码验证",
        "复制生成的 16 位「客户端授权密码」粘贴到下方",
      ],
    };
  }
  if (presetId === "qq" || domain === "qq.com" || domain === "foxmail.com") {
    return {
      url: "https://mail.qq.com/",
      buttonLabel: "打开 QQ 邮箱网页端",
      steps: [
        "登录 QQ 邮箱网页版 → 进入「设置 → 账户」",
        "向下找到「POP3/IMAP/SMTP/Exchange」并开启 IMAP/SMTP 服务",
        "按提示发送短信获取 16 位「授权码」，粘贴到下方（非 QQ 密码）",
      ],
    };
  }
  if (presetId === "139" || domain === "139.com") {
    return {
      url: "https://mail.10086.cn/",
      buttonLabel: "打开 139 邮箱网页端",
      steps: [
        "登录 139 邮箱网页版 → 点击「设置 → 账户与安全 → 邮箱协议设置」",
        "开启 IMAP/SMTP 服务并完成绑定手机验证码校验",
        "生成或设置「客户端授权码」，粘贴到下方",
      ],
    };
  }
  if (presetId === "aliyun" || domain === "aliyun.com") {
    return {
      url: domain === "aliyun.com" ? "https://mail.aliyun.com/" : "https://qiye.aliyun.com/",
      buttonLabel: domain === "aliyun.com" ? "打开阿里云邮箱网页端" : "打开阿里企业邮网页端",
      steps: [
        "登录阿里邮箱网页版 → 进入「设置 → 账户与安全 → 账户安全」",
        "如已开启双因素认证，点击生成「三方客户端安全密码」",
        "企业邮若提示禁止三方客户端，请联系管理员在域管后台放行",
      ],
    };
  }
  if (presetId === "exmail") {
    return {
      url: "https://exmail.qq.com/",
      buttonLabel: "打开腾讯企业邮网页端",
      steps: [
        "登录腾讯企业邮网页版 → 进入「设置 → 微信绑定 / 邮箱绑定」",
        "开启安全登录后点击生成 16 位「客户端专用密码」",
        "将专用密码粘贴到下方（不要填网页登录密码）",
      ],
    };
  }
  if (domain === "sina.com" || domain === "sina.cn") {
    return {
      url: "https://mail.sina.com.cn/",
      buttonLabel: "打开新浪邮箱网页端",
      steps: [
        "登录新浪邮箱网页版 → 进入「设置 → 账户 → POP/IMAP/SMTP 设置」",
        "开启 IMAP/SMTP 服务并完成安全验证",
        "复制生成的客户端授权码粘贴到下方",
      ],
    };
  }
  if (domain === "189.cn") {
    return {
      url: "https://webmail30.189.cn/",
      buttonLabel: "打开 189 邮箱网页端",
      steps: [
        "登录 189 邮箱网页版 → 进入「设置 → 安全设置 → 客户端授权」",
        "开启 POP3/IMAP 客户端授权并验证手机号",
        "复制授权码粘贴到下方",
      ],
    };
  }
  if (domain === "icloud.com" || domain === "me.com") {
    return {
      url: "https://account.apple.com/",
      buttonLabel: "前往 Apple ID 生成专用密码",
      steps: [
        "登录 Apple ID 账户管理页 → 进入「登录和安全性」",
        "点击「App 专用密码」并新建一个给 MailHub 使用的密码",
        "将生成的专用密码粘贴到下方",
      ],
    };
  }
  return null;
}
