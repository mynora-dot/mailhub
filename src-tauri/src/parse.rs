//! MIME decoding stays on the Rust side. Only sanitized HTML leaves this module.

use crate::error::{Error, Result};
use crate::model::{AttachmentMeta, MessageHeader};
use mail_parser::{HeaderValue, Message, MessageParser, MimeHeaders};
use regex::Regex;
use std::borrow::Cow;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, LazyLock,
};

pub struct SafeHtml {
    pub blocked: String,
    pub opted_in: Option<String>,
}

#[derive(Default)]
pub struct Body {
    pub text: String,
    pub html: Option<String>,
    pub html_with_images: Option<String>,
    pub snippet: String,
    pub otp: Option<String>,
    pub attachments: Vec<AttachmentMeta>,
}

fn remote_image_url(value: &str) -> Option<String> {
    // The URL parser handles whitespace, character escapes and case as a browser does.
    let value = value.trim();
    let url = if value.starts_with("//") {
        url::Url::parse(&format!("https:{value}"))
    } else {
        url::Url::parse(value)
    }
    .ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.into())
}

pub fn sanitize_html(html: &str) -> SafeHtml {
    let has_remote = Arc::new(AtomicBool::new(false));
    let (blocked, opted_in) = {
        let clean = |allow: bool| {
            let found = Arc::clone(&has_remote);
            ammonia::Builder::default()
                .url_schemes(["http", "https", "mailto"].into_iter().collect())
                .url_relative(ammonia::UrlRelative::PassThrough)
                .link_rel(Some("noopener noreferrer"))
                .rm_tags(&[
                    "picture", "source", "video", "audio", "svg", "math", "form", "iframe",
                    "object", "embed", "link", "base", "input",
                ])
                .attribute_filter(move |element, attr, value| match (element, attr) {
                    ("img", "src") => {
                        let url = remote_image_url(value)?;
                        found.store(true, Ordering::Relaxed);
                        allow.then_some(Cow::Owned(url))
                    }
                    ("a", "href") => {
                        let url = url::Url::parse(value).ok()?;
                        matches!(url.scheme(), "http" | "https" | "mailto")
                            .then(|| Cow::Owned(url.into()))
                    }
                    (
                        _,
                        "style" | "src" | "srcset" | "poster" | "background" | "bgcolor" | "color"
                        | "href" | "ping" | "action" | "formaction",
                    ) => None,
                    _ => Some(Cow::Borrowed(value)),
                })
                .clean(html)
                .to_string()
        };
        let blocked = clean(false);
        let opted_in = has_remote.load(Ordering::Relaxed).then(|| clean(true));
        (blocked, opted_in)
    };
    SafeHtml { blocked, opted_in }
}

pub fn normalize_message_id(value: &str) -> Option<String> {
    let value = value
        .trim()
        .strip_prefix('<')
        .and_then(|id| id.strip_suffix('>'))
        .unwrap_or(value.trim());
    (!value.is_empty()
        && value.len() <= 998
        && !value.contains(['<', '>'])
        && !value.chars().any(|c| c.is_whitespace() || c.is_control()))
    .then(|| value.to_owned())
}

fn ids(value: &HeaderValue<'_>) -> Vec<String> {
    if let Some(values) = value.as_text_list() {
        values
            .iter()
            .take(100)
            .filter_map(|id| normalize_message_id(id))
            .collect()
    } else {
        value
            .as_text()
            .and_then(normalize_message_id)
            .into_iter()
            .collect()
    }
}

fn header(message: &Message<'_>, raw: &[u8], fallback_date: i64) -> MessageHeader {
    let from = message.from().and_then(|a| a.first());
    let sender_email = from
        .and_then(|addr| addr.address())
        .unwrap_or_default()
        .to_owned();
    let sender = from
        .and_then(|addr| addr.name())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(&sender_email)
        .to_owned();
    let header_len = message
        .parts
        .first()
        .map(|p| p.raw_body_offset() as usize)
        .unwrap_or(raw.len());
    MessageHeader {
        message_id: message.message_id().and_then(normalize_message_id),
        in_reply_to: ids(message.in_reply_to()).into_iter().next(),
        references: ids(message.references()),
        sender,
        sender_email,
        reply_to: message
            .reply_to()
            .and_then(|a| a.first())
            .and_then(|a| a.address())
            .map(str::to_owned),
        subject: message.subject().unwrap_or("（无主题）").to_owned(),
        date: message
            .date()
            .map(|date| date.to_timestamp())
            .unwrap_or(fallback_date),
        has_attachments: message
            .content_type()
            .is_some_and(|ct| ct.ctype() == "multipart" && ct.subtype() == Some("mixed"))
            || message
                .content_disposition()
                .is_some_and(|ct| ct.is_attachment()),
        raw_headers: String::from_utf8_lossy(&raw[..header_len.min(raw.len()).min(256 * 1024)])
            .into_owned(),
    }
}

pub fn parse_header(raw: &[u8], fallback_date: i64) -> MessageHeader {
    MessageParser::default()
        .parse_headers(raw)
        .map(|m| header(&m, raw, fallback_date))
        .unwrap_or_else(|| MessageHeader {
            subject: "（无主题）".into(),
            date: fallback_date,
            ..MessageHeader::default()
        })
}

pub fn extract_otp(text: &str) -> Option<String> {
    static AFTER_LABEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)(?:验证码|驗證碼|校验码|一次性(?:密码|口令|代码)|動態密碼|动态密码|\b(?:verification|security|confirmation|authentication|login|one[ -]time)\s+(?:code|passcode|password)\b|\b(?:OTP|2FA)\b)[^\d\r\n]{0,28}?([0-9]{4,8})(?:[^\d]|$)"
    ).expect("valid OTP regex")
    });
    static BEFORE_LABEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"(?i)(?:^|[^\d])([0-9]{4,8})[^\d\r\n]{0,16}?(?:为您的?验证码|是您的?验证码|為您的?驗證碼|is your (?:verification|security|confirmation|login|one[ -]time) (?:code|passcode|password)\b)"
    ).expect("valid reverse OTP regex")
    });
    AFTER_LABEL
        .captures(text)
        .or_else(|| BEFORE_LABEL.captures(text))
        .map(|c| c[1].to_owned())
}

pub fn snippet(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(240)
        .collect()
}

pub fn parse_body(raw: &[u8]) -> Result<Body> {
    let message = MessageParser::default()
        .parse(raw)
        .ok_or_else(|| Error::invalid("无法解析 MIME 邮件"))?;
    let html = message
        .html_bodies()
        .filter_map(|p| p.text_contents())
        .collect::<Vec<_>>()
        .join("\n");
    let safe = (!html.is_empty()).then(|| sanitize_html(&html));
    let mut text = message
        .text_bodies()
        .filter_map(|p| p.text_contents())
        .collect::<Vec<_>>()
        .join("\n\n");
    if text.trim().is_empty() {
        if let Some(html) = &safe {
            text = mail_parser::decoders::html::html_to_text(&html.blocked);
        }
    }
    let mut attachments = Vec::new();
    for (index, part) in message.attachments().enumerate() {
        let name = part
            .attachment_name()
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("attachment-{}", index + 1));
        let mime_type = part
            .content_type()
            .and_then(|ct| ct.subtype().map(|sub| format!("{}/{sub}", ct.ctype())))
            .unwrap_or_else(|| "application/octet-stream".into());
        attachments.push(AttachmentMeta {
            index,
            name,
            mime_type,
            size: part.contents().len(),
        });
    }
    Ok(Body {
        snippet: snippet(&text),
        otp: message
            .subject()
            .and_then(extract_otp)
            .or_else(|| extract_otp(&text)),
        text,
        html_with_images: safe.as_ref().and_then(|safe| safe.opted_in.clone()),
        html: safe.map(|safe| safe.blocked),
        attachments,
    })
}

pub fn attachment(raw: &[u8], index: usize) -> Result<Vec<u8>> {
    let message = MessageParser::default()
        .parse(raw)
        .ok_or_else(|| Error::invalid("无法解析 MIME 邮件"))?;
    let part = message
        .attachments()
        .nth(index)
        .ok_or_else(|| Error::invalid("找不到该附件"))?;
    Ok(part.contents().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_chinese_encodings_in_headers_and_parts() {
        // Independent fixtures for 中文, and U+20000 in GB18030 (four-byte sequence).
        for (charset, encoded, subject) in [
            ("GBK", "1tDOxA==", "中文"),
            ("Big5", "pKSk5Q==", "中文"),
            ("GB18030", "lTKCNg==", "𠀀"),
        ] {
            let raw = format!("From: =?{charset}?B?{encoded}?= <sender@example.test>\r\nSubject: =?{charset}?B?{encoded}?=\r\nMessage-ID: <id@example.test>\r\nReferences: <root@example.test> <parent@example.test>\r\nContent-Type: multipart/mixed; boundary=mail\r\n\r\n--mail\r\nContent-Type: text/plain; charset={charset}\r\nContent-Transfer-Encoding: base64\r\n\r\n{encoded}\r\n--mail\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"=?{charset}?B?{encoded}?=.txt\"\r\n\r\n123\r\n--mail--\r\n");
            let header = parse_header(raw.as_bytes(), 1);
            assert_eq!(header.subject, subject, "{charset} subject");
            assert_eq!(header.sender, subject, "{charset} sender");
            assert_eq!(
                header.references,
                ["root@example.test", "parent@example.test"]
            );
            let body = parse_body(raw.as_bytes()).unwrap();
            assert_eq!(body.text.trim(), subject, "{charset} body");
            assert_eq!(body.attachments[0].name, format!("{subject}.txt"));
        }
    }

    #[test]
    fn blocks_tracking_and_script_with_explicit_image_opt_in() {
        let safe = sanitize_html(
            r#"<script>alert(1)</script><IMG oNeRrOr='x' src='//tracking.test/p?user=5' srcset='https://tracking.test/p 2x'><div style='background:url(https://tracking.test)'>OK</div><img src='javascript:alert(2)'><img src='/local.png'><iframe src='https://tracking.test'></iframe>"#,
        );
        assert!(!safe.blocked.contains("tracking.test") && !safe.blocked.contains("local.png"));
        let opt = safe.opted_in.unwrap();
        assert!(opt.contains("https://tracking.test/p?user=5"));
        for word in [
            "script",
            "iframe",
            "onerror",
            "style",
            "srcset",
            "local.png",
        ] {
            assert!(!opt.contains(word), "{word} in {opt}");
        }
        assert!(sanitize_html("<p>hello</p>").opted_in.is_none());
    }

    #[test]
    fn extracts_contextual_codes_only() {
        for (text, code) in [
            ("您的登录验证码：492815，有效期5分钟", "492815"),
            ("7140 is your verification code.", "7140"),
            ("Your one-time passcode is 005332", "005332"),
            ("動態密碼：3213", "3213"),
        ] {
            assert_eq!(extract_otp(text).as_deref(), Some(code));
        }
        assert!(extract_otp("Order 1234567. Code: 123456789").is_none());
        assert!(extract_otp("验证码：123456789").is_none());
    }
}
