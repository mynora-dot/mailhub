//! Built-in endpoints (checked against the local ISPDB where available) and MX discovery.

use crate::model::{AuthType, OAuthProvider, ProviderPreset, Security};
use std::time::Duration;

const DOMESTIC: &str = "国内常用";
const BUSINESS: &str = "工作企业邮";
const OVERSEAS: &str = "海外邮箱";

struct Provider {
    id: &'static str,
    name: &'static str,
    domains: &'static [&'static str],
    group: &'static str,
    color: &'static str,
    imap: &'static str,
    smtp: &'static str,
    smtp_port: u16,
    auth: AuthType,
    guide: &'static str,
}

const PROVIDERS: &[Provider] = &[
    Provider { id: "163", name: "网易 163 / 126 / Yeah", domains: &["163.com", "126.com", "yeah.net"], group: DOMESTIC, color: "#d93025", imap: "imap.163.com", smtp: "smtp.163.com", smtp_port: 465, auth: AuthType::AuthCode, guide: "请在网易邮箱网页端「设置 → POP3/SMTP/IMAP」开启 IMAP 并获取客户端授权密码。" },
    Provider { id: "qq", name: "QQ / Foxmail", domains: &["qq.com", "foxmail.com"], group: DOMESTIC, color: "#1677ff", imap: "imap.qq.com", smtp: "smtp.qq.com", smtp_port: 465, auth: AuthType::AuthCode, guide: "请在 QQ 邮箱网页端开启 IMAP/SMTP 并生成客户端授权码。若只看到近期邮件，请检查网页端的同步范围。" },
    Provider { id: "139", name: "139 邮箱", domains: &["139.com"], group: DOMESTIC, color: "#0085d0", imap: "imap.139.com", smtp: "smtp.139.com", smtp_port: 465, auth: AuthType::AuthCode, guide: "请在 139 邮箱网页端「设置 → 客户端设置」开启 IMAP/SMTP 并获取授权码。" },
    Provider { id: "189", name: "189 邮箱", domains: &["189.cn"], group: DOMESTIC, color: "#007acc", imap: "imap.189.cn", smtp: "smtp.189.cn", smtp_port: 465, auth: AuthType::AuthCode, guide: "请在 189 邮箱网页端开启 IMAP 客户端服务并获取授权码。" },
    Provider { id: "aliyun", name: "阿里云邮箱", domains: &["aliyun.com"], group: DOMESTIC, color: "#ff6a00", imap: "imap.aliyun.com", smtp: "smtp.aliyun.com", smtp_port: 465, auth: AuthType::Password, guide: "如果开启了双重验证，请使用第三方客户端安全密码。" },
    Provider { id: "aliyun-enterprise", name: "阿里企业邮", domains: &["qiye.aliyun.com"], group: BUSINESS, color: "#ff6a00", imap: "imap.qiye.aliyun.com", smtp: "smtp.qiye.aliyun.com", smtp_port: 465, auth: AuthType::Password, guide: "请确认管理员允许 IMAP/SMTP，并按企业设置使用第三方客户端安全密码。" },
    Provider { id: "exmail", name: "腾讯企业邮", domains: &["exmail.qq.com"], group: BUSINESS, color: "#07c160", imap: "imap.exmail.qq.com", smtp: "smtp.exmail.qq.com", smtp_port: 465, auth: AuthType::AuthCode, guide: "需使用企业邮箱设置中的客户端专用密码。" },
    Provider { id: "sina", name: "新浪邮箱", domains: &["sina.com", "sina.cn", "vip.sina.com"], group: DOMESTIC, color: "#ce1919", imap: "imap.sina.com", smtp: "smtp.sina.com", smtp_port: 465, auth: AuthType::AuthCode, guide: "请在新浪邮箱网页端开启 IMAP/SMTP 并获取客户端授权码。" },
    Provider { id: "gmail", name: "Gmail / Google Workspace", domains: &["gmail.com", "googlemail.com"], group: OVERSEAS, color: "#ea4335", imap: "imap.gmail.com", smtp: "smtp.gmail.com", smtp_port: 465, auth: AuthType::Oauth2, guide: "通过系统浏览器完成 Google 授权，可为此账号单独启用代理。" },
    Provider { id: "outlook", name: "Outlook / Hotmail", domains: &["outlook.com", "hotmail.com", "live.com", "msn.com", "windowslive.com", "live.cn", "hotmail.co.uk", "outlook.de", "outlook.fr"], group: OVERSEAS, color: "#0078d4", imap: "outlook.office365.com", smtp: "smtp-mail.outlook.com", smtp_port: 587, auth: AuthType::Oauth2, guide: "通过系统浏览器完成 Microsoft 授权。请在 Outlook 网页端启用 IMAP。" },
    Provider { id: "m365", name: "Microsoft 365", domains: &[], group: OVERSEAS, color: "#0078d4", imap: "outlook.office365.com", smtp: "smtp.office365.com", smtp_port: 587, auth: AuthType::Oauth2, guide: "请确认 Microsoft 365 租户为此邮箱启用了 IMAP 和经过认证的 SMTP。" },
    Provider { id: "icloud", name: "iCloud Mail", domains: &["icloud.com", "me.com", "mac.com"], group: OVERSEAS, color: "#2486e9", imap: "imap.mail.me.com", smtp: "smtp.mail.me.com", smtp_port: 587, auth: AuthType::AuthCode, guide: "请使用 Apple 账户生成的应用专用密码。" },
    Provider { id: "yahoo", name: "Yahoo Mail", domains: &["yahoo.com", "ymail.com", "rocketmail.com"], group: OVERSEAS, color: "#6001d2", imap: "imap.mail.yahoo.com", smtp: "smtp.mail.yahoo.com", smtp_port: 465, auth: AuthType::AuthCode, guide: "请使用 Yahoo 账户设置中的第三方应用密码。" },
    Provider { id: "aol", name: "AOL Mail", domains: &["aol.com", "aim.com"], group: OVERSEAS, color: "#2461b8", imap: "imap.aol.com", smtp: "smtp.aol.com", smtp_port: 465, auth: AuthType::AuthCode, guide: "请使用 AOL 账户设置中的第三方应用密码。" },
    Provider { id: "fastmail", name: "Fastmail", domains: &["fastmail.com", "fastmail.fm"], group: OVERSEAS, color: "#2156bf", imap: "imap.fastmail.com", smtp: "smtp.fastmail.com", smtp_port: 465, auth: AuthType::AuthCode, guide: "请生成允许邮件访问的应用密码。" },
];

impl Provider {
    fn preset(&self, email: Option<(&str, &str)>) -> ProviderPreset {
        let domain = email.map(|(_, domain)| domain);
        let (imap_host, smtp_host) = if let ("163", Some(domain)) = (self.id, domain) {
            (format!("imap.{domain}"), format!("smtp.{domain}"))
        } else {
            (self.imap.into(), self.smtp.into())
        };
        ProviderPreset {
            id: self.id.into(),
            name: self.name.into(),
            domains: self.domains.iter().map(|domain| (*domain).into()).collect(),
            group: self.group.into(),
            color: self.color.into(),
            imap_host,
            imap_port: 993,
            imap_security: Security::Tls,
            imap_username: email.and_then(|(user, _)| (self.id == "icloud").then(|| user.into())),
            smtp_host,
            smtp_port: self.smtp_port,
            smtp_security: if self.smtp_port == 587 {
                Security::StartTls
            } else {
                Security::Tls
            },
            auth_type: self.auth,
            oauth_provider: match self.id {
                "gmail" => Some(OAuthProvider::Gmail),
                "outlook" | "m365" => Some(OAuthProvider::Outlook),
                _ => None,
            },
            requires_imap_id: self.id == "163",
            auth_guide: self.guide.into(),
        }
    }
}

pub fn builtin_presets() -> Vec<ProviderPreset> {
    PROVIDERS
        .iter()
        .map(|provider| provider.preset(None))
        .collect()
}

pub fn split_email(email: &str) -> Option<(&str, String)> {
    let (user, domain) = email.trim().rsplit_once('@')?;
    if user.is_empty()
        || user.contains('@')
        || user.contains(char::is_whitespace)
        || !domain.contains('.')
    {
        return None;
    }
    let domain = url::Host::parse(domain).ok()?;
    let url::Host::Domain(domain) = domain else {
        return None;
    };
    if domain.len() > 253
        || !domain.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return None;
    }
    Some((user, domain))
}

fn suffix(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

pub fn coremail_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host.split('.').any(|label| label == "coremail")
        || ["coremail.cn", "coremail.com.cn", "coremail.net"]
            .iter()
            .any(|domain| suffix(&host, domain))
}

fn by_domain(user: &str, domain: &str) -> Option<ProviderPreset> {
    PROVIDERS
        .iter()
        .find(|provider| {
            provider.domains.contains(&domain)
                || (provider.id == "m365" && suffix(domain, "onmicrosoft.com"))
        })
        .map(|provider| provider.preset(Some((user, domain))))
}

fn custom(domain: &str, coremail: bool) -> ProviderPreset {
    ProviderPreset {
        id: "custom".into(),
        name: if coremail {
            "Coremail / 通用 IMAP"
        } else {
            "通用 IMAP / SMTP"
        }
        .into(),
        domains: vec![],
        group: BUSINESS.into(),
        color: "#6b7280".into(),
        imap_host: format!("imap.{domain}"),
        imap_port: 993,
        imap_security: Security::Tls,
        imap_username: None,
        smtp_host: format!("smtp.{domain}"),
        smtp_port: 465,
        smtp_security: Security::Tls,
        auth_type: AuthType::Password,
        oauth_provider: None,
        requires_imap_id: coremail,
        auth_guide: "主机按域名推测，请确认邮箱服务商的服务器和客户端凭据。".into(),
    }
}

fn by_mx(domain: &str, host: &str) -> Option<ProviderPreset> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let id = if ["mxhichina.com", "qiye.aliyun.com", "alimail.com"]
        .iter()
        .any(|domain| suffix(&host, domain))
    {
        "aliyun-enterprise"
    } else if [
        "mxbiz1.qq.com",
        "mxbiz2.qq.com",
        "exmail.qq.com",
        "mx.wecom.work",
    ]
    .iter()
    .any(|domain| suffix(&host, domain))
    {
        "exmail"
    } else if ["mail.protection.outlook.com", "mail.eo.outlook.com"]
        .iter()
        .any(|domain| suffix(&host, domain))
    {
        "m365"
    } else if [
        "aspmx.l.google.com",
        "aspmx2.googlemail.com",
        "aspmx3.googlemail.com",
        "smtp.google.com",
    ]
    .contains(&host.as_str())
        || (host.starts_with("alt") && host.ends_with(".aspmx.l.google.com"))
    {
        "gmail"
    } else if coremail_host(&host) {
        return Some(custom(domain, true));
    } else {
        return None;
    };
    PROVIDERS
        .iter()
        .find(|provider| provider.id == id)
        .map(|provider| provider.preset(None))
}

pub fn detect_by_email(email: &str) -> ProviderPreset {
    let Some((user, domain)) = split_email(email) else {
        return custom("example.com", false);
    };
    by_domain(user, &domain).unwrap_or_else(|| custom(&domain, coremail_host(&domain)))
}

pub async fn discover(email: &str) -> ProviderPreset {
    let Some((user, domain)) = split_email(email) else {
        return detect_by_email(email);
    };
    if let Some(preset) = by_domain(user, &domain) {
        return preset;
    }
    if let Ok(resolver) = hickory_resolver::TokioAsyncResolver::tokio_from_system_conf() {
        let fqdn = format!("{domain}.");
        if let Ok(Ok(mx)) =
            tokio::time::timeout(Duration::from_secs(3), resolver.mx_lookup(fqdn)).await
        {
            let mut entries: Vec<_> = mx.iter().collect();
            entries.sort_by_key(|record| record.preference());
            if let Some(preset) = entries
                .into_iter()
                .find_map(|record| by_mx(&domain, &record.exchange().to_utf8()))
            {
                return preset;
            }
        }
    }
    custom(&domain, coremail_host(&domain))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domestic_and_overseas_endpoints() {
        for (domain, host) in [
            ("163.com", "imap.163.com"),
            ("126.com", "imap.126.com"),
            ("yeah.net", "imap.yeah.net"),
        ] {
            let preset = detect_by_email(&format!(" Alice@{} ", domain.to_uppercase()));
            assert_eq!(preset.imap_host, host);
            assert!(preset.requires_imap_id);
        }
        assert_eq!(detect_by_email("a@foxmail.com").smtp_host, "smtp.qq.com");
        assert_eq!(detect_by_email("a@189.cn").smtp_host, "smtp.189.cn");
        assert_eq!(detect_by_email("a@aliyun.com").imap_host, "imap.aliyun.com");
        assert_eq!(detect_by_email("a@yahoo.com").id, "yahoo");
        assert_eq!(
            detect_by_email("a@icloud.com").imap_username.as_deref(),
            Some("a")
        );
        assert_eq!(detect_by_email("a@gmail.com").auth_type, AuthType::Oauth2);
        assert_eq!(
            detect_by_email("a@live.com").smtp_host,
            "smtp-mail.outlook.com"
        );
        assert_eq!(
            detect_by_email("a@me.onmicrosoft.com").smtp_host,
            "smtp.office365.com"
        );
    }

    #[test]
    fn enterprise_mx_respects_dns_labels() {
        assert_eq!(
            by_mx("example.org", "MXN.MXHICHINA.COM.").unwrap().id,
            "aliyun-enterprise"
        );
        assert_eq!(by_mx("example.org", "mxbiz1.qq.com.").unwrap().id, "exmail");
        assert_eq!(
            by_mx("example.org", "company.mail.protection.outlook.com.")
                .unwrap()
                .id,
            "m365"
        );
        assert_eq!(
            by_mx("example.org", "aspmx.l.google.com.").unwrap().id,
            "gmail"
        );
        assert!(
            by_mx("example.org", "mx.coremail.cn.")
                .unwrap()
                .requires_imap_id
        );
        assert!(by_mx("example.org", "notmxhichina.com.").is_none());
        assert!(split_email("a@@qq.com").is_none());
        assert!(split_email("a@site.com:443").is_none());
    }
}
