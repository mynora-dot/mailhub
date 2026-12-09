//! SMTP submission and shared MIME assembly for local drafts and sent copies.

use crate::{
    db,
    error::{Error, Result},
    model::{Account, AttachmentMeta, MessageHeader, OutgoingMail, Security},
    parse::{self, Body},
    proxy::{self, Route},
    store::Secret,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use lettre::{
    message::{header::ContentType, Attachment, Mailbox, Mailboxes, MultiPart, SinglePart},
    transport::smtp::{
        authentication::{Credentials, Mechanism},
        client::{AsyncSmtpConnection, AsyncTokioStream, TlsParameters},
        extension::ClientId,
    },
    Message,
};
use std::{
    collections::HashSet,
    io,
    net::SocketAddr,
    pin::Pin,
    task::{Context, Poll},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
};
use tokio_rustls::client::TlsStream;

pub struct OutgoingFiles {
    metadata: Vec<AttachmentMeta>,
    inline_cids: Vec<String>,
    pub bytes: Vec<Vec<u8>>,
}

const MAX_ATTACHMENTS: usize = 40;
const MAX_BYTES: usize = 24 * 1024 * 1024;

pub fn prepare_files(mail: &OutgoingMail) -> Result<OutgoingFiles> {
    if mail.attachments.len() + mail.inline_attachments.len() > MAX_ATTACHMENTS {
        return Err(Error::invalid("一封邮件最多可添加 40 个附件"));
    }
    if !mail.inline_attachments.is_empty() && mail.rich_body().is_none_or(str::is_empty) {
        return Err(Error::invalid("内联图片需要 HTML 正文"));
    }
    let mut seen = HashSet::new();
    let mut inline_cids = Vec::new();
    for item in &mail.inline_attachments {
        let cid = &item.cid;
        if cid.is_empty()
            || cid.len() > 200
            || !cid
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-_+@".contains(&c))
            || !seen.insert(cid.to_ascii_lowercase())
        {
            return Err(Error::invalid("内联图片的 CID 无效或重复"));
        }
        inline_cids.push(cid.clone());
    }
    let mut metadata = Vec::new();
    let mut bytes = Vec::new();
    let mut size = 0usize;
    let files = mail
        .attachments
        .iter()
        .chain(mail.inline_attachments.iter().map(|item| &item.file));
    for (index, item) in files.enumerate() {
        let name = item.name.trim();
        if name.is_empty() || name.chars().any(char::is_control) || name.contains(['/', '\\']) {
            return Err(Error::invalid("附件文件名无效"));
        }
        if item.bytes_base64.len() > MAX_BYTES.div_ceil(3) * 4 {
            return Err(Error::invalid("附件合计不能超过 24 MiB"));
        }
        let data = STANDARD
            .decode(&item.bytes_base64)
            .map_err(|_| Error::invalid("附件内容 Base64 格式无效"))?;
        size += data.len();
        if size > MAX_BYTES {
            return Err(Error::invalid("附件合计不能超过 24 MiB"));
        }
        let mime_type = item.mime_type.clone().unwrap_or_else(|| {
            mime_guess::from_path(name)
                .first_or_octet_stream()
                .essence_str()
                .to_owned()
        });
        ContentType::parse(&mime_type).map_err(|_| Error::invalid("附件 MIME 类型无效"))?;
        if index >= mail.attachments.len()
            && !mime_type
                .split_once('/')
                .is_some_and(|(main, _)| main.trim().eq_ignore_ascii_case("image"))
        {
            return Err(Error::invalid("内联附件必须是图片"));
        }
        metadata.push(AttachmentMeta {
            index,
            name: name.into(),
            mime_type,
            size: data.len(),
        });
        bytes.push(data);
    }
    Ok(OutgoingFiles {
        metadata,
        inline_cids,
        bytes,
    })
}

fn recipients(field: &str) -> Result<Vec<Mailbox>> {
    if field.trim().is_empty() {
        return Ok(Vec::new());
    }
    if field.contains(['\r', '\n', '\0']) {
        return Err(Error::invalid("收件人地址格式无效"));
    }
    let mut quoted = false;
    let mut escaped = false;
    let mut normalized = String::with_capacity(field.len());
    for character in field.chars() {
        let separator = !quoted && matches!(character, ';' | '，' | '；');
        normalized.push(if separator { ',' } else { character });
        if escaped {
            escaped = false;
        } else if quoted && character == '\\' {
            escaped = true;
        } else if character == '"' {
            quoted = !quoted;
        }
    }
    let parsed: Mailboxes = normalized
        .parse()
        .map_err(|_| Error::invalid("收件人、抄送或密送地址格式无效"))?;
    Ok(parsed.into_iter().collect())
}

pub fn validate(mail: &OutgoingMail) -> Result<()> {
    if mail.subject.chars().any(char::is_control) {
        return Err(Error::invalid("邮件主题不能包含控制字符"));
    }
    if mail.body.len() > 8 * 1024 * 1024
        || [mail.html.as_deref(), mail.html_body.as_deref()]
            .into_iter()
            .flatten()
            .any(|value| value.len() > 8 * 1024 * 1024)
    {
        return Err(Error::invalid("邮件正文超过 8 MiB"));
    }
    if mail
        .in_reply_to
        .as_deref()
        .is_some_and(|value| parse::normalize_message_id(value).is_none())
        || mail.references.len() > 100
        || mail
            .references
            .iter()
            .any(|value| parse::normalize_message_id(value).is_none())
    {
        return Err(Error::invalid("回复或转发的邮件头无效"));
    }
    Ok(())
}

fn plain_body(mail: &OutgoingMail) -> String {
    if mail.body.trim().is_empty() {
        if let Some(html) = mail.rich_body() {
            return mail_parser::decoders::html::html_to_text(html);
        }
    }
    mail.body.clone()
}

fn attachment_part(
    files: &OutgoingFiles,
    metadata: &AttachmentMeta,
    attachment: Attachment,
) -> Result<SinglePart> {
    let content_type = ContentType::parse(&metadata.mime_type)
        .map_err(|_| Error::invalid("附件 MIME 类型无效"))?;
    Ok(attachment.body(files.bytes[metadata.index].clone(), content_type))
}

pub fn build(account: &Account, mail: &OutgoingMail, files: &OutgoingFiles) -> Result<Message> {
    validate(mail)?;
    let to = recipients(&mail.to)?;
    let cc = recipients(&mail.cc)?;
    let bcc = recipients(&mail.bcc)?;
    if to.is_empty() && cc.is_empty() && bcc.is_empty() {
        return Err(Error::invalid("请先填写收件人"));
    }
    let address = account
        .email
        .parse()
        .map_err(|_| Error::invalid("发件地址格式无效"))?;
    let (_, domain) = crate::autoconfig::split_email(&account.email)
        .ok_or_else(|| Error::invalid("发件地址格式无效"))?;
    let mut builder = Message::builder()
        .from(Mailbox::new(Some(account.name.clone()), address))
        .subject(&mail.subject)
        .message_id(Some(format!("<{}@{domain}>", uuid::Uuid::new_v4())));
    for mailbox in to {
        builder = builder.to(mailbox);
    }
    for mailbox in cc {
        builder = builder.cc(mailbox);
    }
    for mailbox in bcc {
        builder = builder.bcc(mailbox);
    }
    if let Some(id) = mail
        .in_reply_to
        .as_deref()
        .and_then(parse::normalize_message_id)
    {
        builder = builder.in_reply_to(format!("<{id}>"));
    }
    if !mail.references.is_empty() {
        let ids = mail
            .references
            .iter()
            .filter_map(|id| parse::normalize_message_id(id))
            .map(|id| format!("<{id}>"))
            .collect::<Vec<_>>();
        builder = builder.references(ids.join(" "));
    }
    let (regular, inline) = files.metadata.split_at(mail.attachments.len());
    let plain = SinglePart::plain(plain_body(mail));
    let alternative = if let Some(html) = mail.rich_body() {
        let html = SinglePart::html(html.to_owned());
        let alternative = MultiPart::alternative().singlepart(plain.clone());
        if inline.is_empty() {
            Some(alternative.singlepart(html))
        } else {
            let boundary = uuid::Uuid::new_v4();
            let content_type = ContentType::parse(&format!(
                "multipart/related; boundary=\"{boundary}\"; type=\"text/html\""
            ))
            .map_err(|_| Error::invalid("无法构建内联图片 MIME 结构"))?;
            let mut related = MultiPart::builder().header(content_type).singlepart(html);
            for (meta, cid) in inline.iter().zip(&files.inline_cids) {
                related = related.singlepart(attachment_part(
                    files,
                    meta,
                    Attachment::new_inline_with_name(cid.clone(), meta.name.clone()),
                )?);
            }
            Some(alternative.multipart(related))
        }
    } else {
        None
    };
    let result = if regular.is_empty() {
        match alternative {
            Some(alternative) => builder.multipart(alternative),
            None => builder.singlepart(plain),
        }
    } else {
        let mut mixed = match alternative {
            Some(alternative) => MultiPart::mixed().multipart(alternative),
            None => MultiPart::mixed().singlepart(plain),
        };
        for meta in regular {
            mixed = mixed.singlepart(attachment_part(
                files,
                meta,
                Attachment::new(meta.name.clone()),
            )?);
        }
        builder.multipart(mixed)
    };
    result.map_err(|error| Error::invalid(format!("无法构建待发送的邮件（{error}）")))
}

pub fn local_copy(
    account: &Account,
    mail: &OutgoingMail,
    files: &OutgoingFiles,
    wire: Option<&[u8]>,
) -> (MessageHeader, Body) {
    let header = wire
        .map(|wire| parse::parse_header(wire, db::now()))
        .unwrap_or_else(|| MessageHeader {
            sender: account.name.clone(),
            sender_email: account.email.clone(),
            subject: mail.subject.clone(),
            in_reply_to: mail.in_reply_to.clone(),
            references: mail.references.clone(),
            date: db::now(),
            ..MessageHeader::default()
        });
    let safe = mail.rich_body().map(parse::sanitize_html);
    let text = plain_body(mail);
    let body = Body {
        snippet: parse::snippet(&text),
        html_with_images: safe.as_ref().and_then(|safe| safe.opted_in.clone()),
        html: safe.map(|safe| safe.blocked),
        otp: parse::extract_otp(&mail.subject).or_else(|| parse::extract_otp(&text)),
        text,
        attachments: files.metadata.clone(),
    };
    (header, body)
}

// lettre can upgrade a tunneled TCP stream itself for STARTTLS. For implicit TLS we hand it the
// authenticated stream, so the EHLO greeting also goes through TLS.
#[derive(Debug)]
struct ImplicitTls(TlsStream<TcpStream>);

impl AsyncRead for ImplicitTls {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buffer)
    }
}

impl AsyncWrite for ImplicitTls {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, data)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

impl AsyncTokioStream for ImplicitTls {
    fn peer_addr(&self) -> io::Result<SocketAddr> {
        self.0.get_ref().0.peer_addr()
    }
}

async fn connect(
    config: &crate::model::ConnectionConfig,
    secret: &Secret,
    route: &Route,
) -> Result<AsyncSmtpConnection> {
    tokio::time::timeout(Duration::from_secs(45), async {
        let hello = ClientId::default();
        let host = &config.smtp_host;
        let tcp = route.connect(host, config.smtp_port).await?;
        let security = config.outgoing_security();
        let stream: Box<dyn AsyncTokioStream> = match security {
            Security::Tls => Box::new(ImplicitTls(proxy::tls(host, tcp).await?)),
            Security::StartTls => Box::new(tcp),
        };
        let mut connection = AsyncSmtpConnection::connect_with_transport(stream, &hello)
            .await
            .map_err(|_| Error::Network("SMTP 服务器未接受连接".into()))?;
        if security == Security::StartTls {
            let tls = TlsParameters::new_rustls(host.clone())
                .map_err(|_| Error::invalid("无效的 SMTP TLS 配置"))?;
            connection
                .starttls(tls, &hello)
                .await
                .map_err(|_| Error::Network("SMTP STARTTLS 握手失败".into()))?;
        }
        let (value, mechanisms) = match secret {
            Secret::Password(value) => (value, &[Mechanism::Plain, Mechanism::Login][..]),
            Secret::OAuth(value) => (value, &[Mechanism::Xoauth2][..]),
        };
        connection
            .auth(
                mechanisms,
                &Credentials::new(config.outgoing_user().into(), value.clone()),
            )
            .await
            .map_err(|error| {
                if error.is_response() || error.is_transient() {
                    Error::Network("SMTP 认证连接中断或服务器繁忙".into())
                } else {
                    Error::Auth(
                        "SMTP 登录失败，请检查授权码、密码或 OAuth 授权，并确认邮箱允许 SMTP 发信"
                            .into(),
                    )
                }
            })?;
        Ok(connection)
    })
    .await
    .map_err(|_| Error::Timeout("SMTP 登录"))?
}

pub async fn check(
    config: &crate::model::ConnectionConfig,
    secret: &Secret,
    route: &Route,
) -> Result<()> {
    let mut connection = connect(config, secret, route).await?;
    let _ = tokio::time::timeout(Duration::from_secs(2), connection.quit()).await;
    Ok(())
}

pub async fn send(
    config: &crate::model::ConnectionConfig,
    secret: &Secret,
    route: &Route,
    envelope: &lettre::address::Envelope,
    wire: &[u8],
) -> Result<()> {
    let mut connection = connect(config, secret, route).await?;
    // An interrupted DATA response may already have reached the server. Do not retry automatically.
    tokio::time::timeout(Duration::from_secs(90), connection.send(envelope, wire))
        .await
        .map_err(|_| Error::invalid("发送结果未知。请先检查已发送邮件，再决定是否重试"))?
        .map_err(|error| match error.status() {
            Some(status) => Error::invalid(format!("SMTP 服务器拒绝邮件（{status}）")),
            None => Error::invalid("SMTP 连接中断，发送结果未知。请先检查已发送邮件"),
        })?;
    let _ = tokio::time::timeout(Duration::from_secs(2), connection.quit()).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipients_keep_quoted_names_and_split_localized_separators() {
        let to =
            recipients("\"王, 小明\" <someone@example.com>；other@example.com，third@example.com")
                .unwrap();
        assert_eq!(to.len(), 3);
        assert_eq!(to[0].name.as_deref(), Some("王, 小明"));
        assert!(recipients("a@example.com\r\nCc: b@example.com").is_err());
    }
}
