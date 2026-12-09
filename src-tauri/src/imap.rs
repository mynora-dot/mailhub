//! Authenticated IMAP operations. Each caller owns its connection and enforces per-account limits.

use crate::{
    autoconfig, db,
    error::{Error, Result},
    model::{ConnectionConfig, Folder, Security},
    parse,
    proxy::{self, Route},
    store::Secret,
};
use async_imap::{
    error::Error as ImapError,
    types::{Fetch, Flag, NameAttribute},
};
use futures_util::TryStreamExt;
use std::{collections::HashSet, fmt::Debug, future::Future, time::Duration};
use tokio::io::{AsyncRead, AsyncWrite};

pub trait ImapStream: AsyncRead + AsyncWrite + Unpin + Send + Debug {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + Debug> ImapStream for T {}
pub type Session = async_imap::Session<Box<dyn ImapStream>>;

const ID_COMMAND: &str = concat!(
    r#"ID ("name" "MailHub" "version" "#,
    '"',
    env!("CARGO_PKG_VERSION"),
    r#"" "vendor" "MailHub")"#
);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(25);
const BODY_TIMEOUT: Duration = Duration::from_secs(90);
pub const MAX_MESSAGE: u32 = 100 * 1024 * 1024;

fn imap_error(stage: &'static str, error: ImapError) -> Error {
    match error {
        ImapError::Io(error) => Error::Io(error),
        ImapError::ConnectionLost => Error::Network(format!("{stage}时 IMAP 连接已关闭")),
        ImapError::No(info) if info.to_ascii_lowercase().contains("unsafe login") => {
            Error::Auth("IMAP 拒绝访问（Unsafe Login），请检查客户端授权与 RFC 2971 ID 设置".into())
        }
        _ => Error::invalid(format!("服务器拒绝或无法处理 IMAP {stage}")),
    }
}

async fn command<T>(
    stage: &'static str,
    future: impl Future<Output = std::result::Result<T, ImapError>>,
) -> Result<T> {
    tokio::time::timeout(COMMAND_TIMEOUT, future)
        .await
        .map_err(|_| Error::Timeout(stage))?
        .map_err(|error| imap_error(stage, error))
}

async fn greet_coremail<T: ImapStream>(client: &mut async_imap::Client<T>) -> Result<bool> {
    let greeting = tokio::time::timeout(COMMAND_TIMEOUT, client.read_response())
        .await
        .map_err(|_| Error::Timeout("欢迎响应"))?
        .map_err(|error| Error::Network(format!("读取 IMAP 欢迎响应失败（{error}）")))?
        .ok_or_else(|| Error::Network("IMAP 没有返回欢迎响应".into()))?;
    Ok(format!("{:?}", greeting.parsed())
        .to_ascii_lowercase()
        .contains("coremail"))
}

pub fn requires_id(config: &ConnectionConfig) -> bool {
    let netease = autoconfig::split_email(&config.email)
        .is_some_and(|(_, domain)| matches!(domain.as_str(), "163.com" | "126.com" | "yeah.net"));
    config.requires_imap_id || netease || autoconfig::coremail_host(&config.imap_host)
}

async fn identify(session: &mut Session, enabled: bool) -> Result<bool> {
    if !enabled {
        return Ok(false);
    }
    match tokio::time::timeout(
        COMMAND_TIMEOUT,
        session.run_command_and_check_ok(ID_COMMAND),
    )
    .await
    {
        Ok(Ok(())) | Ok(Err(ImapError::Bad(_))) => Ok(true),
        Ok(Err(error)) => Err(imap_error("ID", error)),
        Err(_) => Err(Error::Timeout("IMAP ID")),
    }
}

struct Xoauth2(Option<String>);
impl async_imap::Authenticator for Xoauth2 {
    type Response = String;
    fn process(&mut self, _challenge: &[u8]) -> String {
        // Gmail can send a second continuation after a rejected token. Acknowledge it with an empty response.
        self.0.take().unwrap_or_default()
    }
}

pub async fn connect(
    config: &ConnectionConfig,
    secret: &Secret,
    route: &Route,
) -> Result<(Session, bool)> {
    tokio::time::timeout(Duration::from_secs(50), async {
        let host = &config.imap_host;
        let tcp = route.connect(host, config.imap_port).await?;
        let (client, coremail) = match config.incoming_security() {
            Security::Tls => {
                let mut client = async_imap::Client::new(
                    Box::new(proxy::tls(host, tcp).await?) as Box<dyn ImapStream>
                );
                let coremail = greet_coremail(&mut client).await?;
                (client, coremail)
            }
            Security::StartTls => {
                let mut plain = async_imap::Client::new(tcp);
                let coremail = greet_coremail(&mut plain).await?;
                command("STARTTLS", plain.run_command_and_check_ok("STARTTLS", None)).await?;
                let client =
                    async_imap::Client::new(Box::new(proxy::tls(host, plain.into_inner()).await?)
                        as Box<dyn ImapStream>);
                (client, coremail)
            }
        };
        // No credentials are transmitted before the TLS handshake has authenticated the host.
        let user = config.incoming_user();
        let result = match secret {
            Secret::Password(password) => client.login(user, password).await,
            Secret::OAuth(token) => {
                client
                    .authenticate(
                        "XOAUTH2",
                        Xoauth2(Some(format!("user={user}\x01auth=Bearer {token}\x01\x01"))),
                    )
                    .await
            }
        };
        let mut session = result.map_err(|(error, _)| match error {
            ImapError::Io(_) | ImapError::ConnectionLost => imap_error("登录", error),
            _ => Error::Auth(
                "IMAP 登录失败，请验证客户端授权码、密码或 OAuth 授权，并确认邮箱已开启 IMAP"
                    .into(),
            ),
        })?;
        let sent = identify(&mut session, requires_id(config) || coremail).await?;
        Ok((session, sent))
    })
    .await
    .map_err(|_| Error::Timeout("IMAP 登录"))?
}

pub async fn check(config: &ConnectionConfig, secret: &Secret, route: &Route) -> Result<bool> {
    let (mut session, sent) = connect(config, secret, route).await?;
    command("EXAMINE", session.examine("INBOX")).await?;
    logout(&mut session).await;
    Ok(sent)
}

pub async fn logout(session: &mut Session) {
    let _ = tokio::time::timeout(Duration::from_secs(2), session.logout()).await;
}

fn preferred_role(attributes: &[NameAttribute<'_>]) -> Option<&'static str> {
    attributes.iter().find_map(|attr| match attr {
        NameAttribute::Sent => Some("sent"),
        NameAttribute::Drafts => Some("drafts"),
        NameAttribute::Trash => Some("trash"),
        NameAttribute::Junk => Some("junk"),
        NameAttribute::Archive => Some("archive"),
        _ => None,
    })
}

fn name_role(name: &str) -> &'static str {
    match name.trim().to_lowercase().as_str() {
        "inbox" | "收件箱" | "收件匣" => "inbox",
        "sent" | "sent items" | "sent mail" | "sent messages" | "sentmail" | "已发送"
        | "已发送邮件" | "已发送邮件箱" | "已傳送" | "寄件備份" | "已寄出" => {
            "sent"
        }
        "draft" | "drafts" | "draft box" | "草稿" | "草稿箱" | "草稿匣" => "drafts",
        "trash" | "deleted" | "deleted items" | "deleted messages" | "bin" | "deleted mail"
        | "已删除" | "已删除邮件" | "已刪除" | "已刪除郵件" | "废纸篓" | "垃圾桶" => {
            "trash"
        }
        "junk" | "spam" | "junk email" | "junk e-mail" | "bulk mail" | "垃圾邮件" | "垃圾郵件"
        | "垃圾箱" | "广告邮件" => "junk",
        "archive" | "archives" | "all mail" | "归档" | "歸檔" | "封存" | "存档" => {
            "archive"
        }
        _ => "custom",
    }
}

struct ListedFolder {
    path: String,
    name: String,
    explicit_role: Option<&'static str>,
}

fn classify_folders(folders: Vec<ListedFolder>) -> Vec<(String, String, String)> {
    let mut claimed: HashSet<_> = folders
        .iter()
        .filter_map(|folder| folder.explicit_role)
        .collect();
    folders
        .into_iter()
        .map(|folder| {
            let role = folder.explicit_role.unwrap_or_else(|| {
                let guess = name_role(&folder.name);
                if guess != "custom" && claimed.insert(guess) {
                    guess
                } else {
                    "custom"
                }
            });
            (folder.path, folder.name, role.into())
        })
        .collect()
}

fn folder_leaf(path: &str, delimiter: Option<&str>) -> String {
    let name = delimiter
        .filter(|d| !d.is_empty())
        .and_then(|d| path.rsplit(d).next())
        .unwrap_or(path);
    if name.contains('&') {
        utf7_imap::decode_utf7_imap(name.into())
    } else {
        name.into()
    }
}

pub async fn list_folders(session: &mut Session) -> Result<Vec<(String, String, String)>> {
    let names: Vec<_> = command("LIST", async {
        session.list(Some(""), Some("*")).await?.try_collect().await
    })
    .await?;
    let mut folders = Vec::new();
    for name in names {
        let attributes = name.attributes();
        // Gmail virtual All Mail and Starred duplicate mail in other folders.
        if attributes.iter().any(|attr| {
            matches!(
                attr,
                NameAttribute::NoSelect | NameAttribute::All | NameAttribute::Flagged
            )
        }) {
            continue;
        }
        let path = name.name().to_owned();
        let explicit_role = if path.eq_ignore_ascii_case("INBOX") {
            Some("inbox")
        } else {
            preferred_role(attributes)
        };
        folders.push(ListedFolder {
            name: folder_leaf(&path, name.delimiter()),
            path,
            explicit_role,
        });
    }
    if !folders
        .iter()
        .any(|folder| folder.explicit_role == Some("inbox"))
    {
        // INBOX is a reserved case-insensitive name even when a server omits it from LIST.
        folders.push(ListedFolder {
            path: "INBOX".into(),
            name: "收件箱".into(),
            explicit_role: Some("inbox"),
        });
    }
    Ok(classify_folders(folders))
}

pub async fn select(session: &mut Session, path: &str, read_only: bool) -> Result<u32> {
    let mailbox = if read_only {
        command("EXAMINE", session.examine(path)).await?
    } else {
        command("SELECT", session.select(path)).await?
    };
    uid_validity(&mailbox)
}

fn uid_validity(mailbox: &async_imap::types::Mailbox) -> Result<u32> {
    mailbox
        .uid_validity
        .filter(|value| *value != 0)
        .ok_or_else(|| Error::invalid("服务器未返回有效 UIDVALIDITY"))
}

#[cfg(mobile)]
pub async fn mobile_inbox(session: &mut Session, path: &str) -> Result<(u32, u32)> {
    let mailbox = command("EXAMINE", session.examine(path)).await?;
    let validity = uid_validity(&mailbox)?;
    let highest = match mailbox.uid_next {
        Some(next @ 1..) => next - 1,
        _ if mailbox.exists == 0 => 0,
        _ => {
            // Servers without UIDNEXT can report the last sequence number's UID instead.
            command("查询收件箱最新 UID", async {
                let mut stream = session.fetch("*", "(UID)").await?;
                let mut uid = None;
                while let Some(fetch) = stream.try_next().await? {
                    if fetch.message == mailbox.exists {
                        uid = fetch.uid;
                    }
                }
                Ok(uid)
            })
            .await?
            .ok_or_else(|| Error::invalid("服务器未返回收件箱最新 UID"))?
        }
    };
    Ok((validity, highest))
}

async fn select_current(session: &mut Session, folder: &Folder, readonly: bool) -> Result<()> {
    if Some(select(session, &folder.path, readonly).await?) != folder.uid_validity {
        return Err(Error::invalid("服务器已重建该文件夹，请同步后重试"));
    }
    Ok(())
}

pub async fn uids(session: &mut Session, filter: &str) -> Result<HashSet<u32>> {
    command("UID SEARCH", session.uid_search(filter)).await
}

fn uid_set(uids: &[u32]) -> String {
    uids.iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

pub async fn fetch_headers(session: &mut Session, uids: &[u32]) -> Result<Vec<db::RemoteHeader>> {
    fetch_header_fields(
        session,
        uids,
        "(UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[HEADER])",
    )
    .await
}

#[cfg(mobile)]
pub async fn fetch_mobile_headers(
    session: &mut Session,
    uids: &[u32],
) -> Result<Vec<db::RemoteHeader>> {
    fetch_header_fields(
        session,
        uids,
        "(UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[HEADER]<0.65536>)",
    )
    .await
}

async fn fetch_header_fields(
    session: &mut Session,
    uids: &[u32],
    fields: &str,
) -> Result<Vec<db::RemoteHeader>> {
    if uids.is_empty() {
        return Ok(Vec::new());
    }
    let allowed: HashSet<_> = uids.iter().copied().collect();
    let fetches: Vec<Fetch> = command("拉取邮件头", async {
        session
            .uid_fetch(uid_set(uids), fields)
            .await?
            .try_collect()
            .await
    })
    .await?;
    Ok(fetches
        .into_iter()
        .filter_map(|fetch| {
            let uid = fetch.uid.filter(|uid| allowed.contains(uid))?;
            let raw = fetch.header()?;
            let unread = !fetch.flags().any(|flag| flag == Flag::Seen);
            let starred = fetch.flags().any(|flag| flag == Flag::Flagged);
            let header = parse::parse_header(
                raw,
                fetch
                    .internal_date()
                    .map(|date| date.timestamp())
                    .unwrap_or_else(db::now),
            );
            Some(db::RemoteHeader {
                uid,
                wire_size: fetch.size.unwrap_or(0),
                unread,
                starred,
                header,
            })
        })
        .collect())
}

pub async fn fetch_raw_batch(
    session: &mut Session,
    uids: &[u32],
    max_size: u32,
) -> Result<Vec<(u32, Vec<u8>)>> {
    if uids.is_empty() {
        return Ok(Vec::new());
    }
    let allowed: HashSet<_> = uids.iter().copied().collect();
    let query = format!("(UID BODY.PEEK[]<0.{}>)", max_size + 1);
    tokio::time::timeout(BODY_TIMEOUT, async {
        let mut stream = session.uid_fetch(uid_set(uids), query).await?;
        let mut output = Vec::new();
        while let Some(fetch) = stream.try_next().await? {
            if let (Some(uid), Some(body)) =
                (fetch.uid.filter(|uid| allowed.contains(uid)), fetch.body())
            {
                if body.len() <= max_size as usize {
                    output.push((uid, body.to_vec()));
                }
            }
        }
        Ok(output)
    })
    .await
    .map_err(|_| Error::Timeout("拉取 MIME 邮件"))?
    .map_err(|error| imap_error("UID FETCH", error))
}

pub async fn read_raw(
    session: &mut Session,
    folder: &Folder,
    uid: u32,
    size: u32,
) -> Result<Vec<u8>> {
    if size > MAX_MESSAGE {
        return Err(Error::invalid("邮件超过 100 MiB，无法缓存正文与附件"));
    }
    select_current(session, folder, true).await?;
    fetch_raw_batch(session, &[uid], MAX_MESSAGE)
        .await?
        .pop()
        .map(|(_, raw)| raw)
        .ok_or_else(|| Error::invalid("邮件已不在此文件夹，或超出缓存大小上限"))
}

pub async fn set_flag(
    session: &mut Session,
    folder: &Folder,
    uid: u32,
    flag: &'static str,
    enabled: bool,
) -> Result<()> {
    let confirmed = store_flags(session, folder, &[uid], flag, enabled).await?;
    if confirmed.contains(&uid) {
        Ok(())
    } else {
        Err(Error::invalid("服务器未确认邮件标记，请同步后重试"))
    }
}

pub async fn move_message(
    session: &mut Session,
    source: &Folder,
    uid: u32,
    destination: &Folder,
) -> Result<()> {
    select_current(session, source, false).await?;
    let capabilities = command("CAPABILITY", session.capabilities()).await?;
    let in_source = format!("UID {uid} UNDELETED");
    if !uids(session, &in_source).await?.contains(&uid) {
        return Err(Error::invalid("邮件已不在原文件夹，请同步列表"));
    }
    let uncertain = |error: Error| {
        Error::invalid(format!(
            "移动结果待确认，请先同步并检查源和目标文件夹。{error}"
        ))
    };
    let original_uid = uid;
    let uid = uid.to_string();
    if capabilities.has_str("MOVE") {
        command("UID MOVE", session.uid_mv(&uid, &destination.path))
            .await
            .map_err(uncertain)?;
    } else {
        command("UID COPY", session.uid_copy(&uid, &destination.path))
            .await
            .map_err(uncertain)?;
        command("标记移动来源", async {
            session
                .uid_store(&uid, "+FLAGS.SILENT (\\Deleted)")
                .await?
                .try_collect::<Vec<_>>()
                .await
        })
        .await
        .map_err(uncertain)?;
    }
    if uids(session, &in_source)
        .await
        .map_err(uncertain)?
        .contains(&original_uid)
    {
        return Err(Error::invalid(
            "服务器仍显示原邮件，请先同步并检查目标文件夹",
        ));
    }
    // Without UIDPLUS the copied source remains flagged as deleted. Never expunge unrelated mail.
    if !capabilities.has_str("MOVE") && capabilities.has_str("UIDPLUS") {
        // The copy and deletion flag have already been confirmed. Cleanup is optional.
        let _ = command("UID EXPUNGE", async {
            session
                .uid_expunge(&uid)
                .await?
                .try_collect::<Vec<_>>()
                .await
        })
        .await;
    }
    Ok(())
}

#[cfg(desktop)]
pub async fn idle(mut session: Session) -> Result<()> {
    if !command("CAPABILITY", session.capabilities())
        .await?
        .has_str("IDLE")
    {
        logout(&mut session).await;
        tokio::time::sleep(Duration::from_secs(120)).await;
        return Ok(());
    }
    select(&mut session, "INBOX", true).await?;
    let mut idle = session.idle();
    command("IDLE", idle.init()).await?;
    let (change, interrupt) = idle.wait_with_timeout(Duration::from_secs(120));
    let result = change.await;
    drop(interrupt);
    result.map_err(|error| imap_error("IDLE", error))?;
    let mut session = command("退出 IDLE", idle.done()).await?;
    logout(&mut session).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    #[test]
    fn local_names_and_special_use_are_mapped_without_rewriting_remote_paths() {
        let path = "INBOX/&XfJT0ZAB-";
        assert_eq!(folder_leaf(path, Some("/")), "已发送");
        assert_eq!(folder_leaf("R&-D", Some("/")), "R&D");
        let folders = classify_folders(vec![
            ListedFolder {
                path: path.into(),
                name: folder_leaf(path, Some("/")),
                explicit_role: None,
            },
            ListedFolder {
                path: "XYZ".into(),
                name: "XYZ".into(),
                explicit_role: preferred_role(&[NameAttribute::Sent]),
            },
            ListedFolder {
                path: "&g0l6P3ux-".into(),
                name: "草稿箱".into(),
                explicit_role: None,
            },
        ]);
        assert_eq!(folders[0], (path.into(), "已发送".into(), "custom".into()));
        assert_eq!(folders[1].2, "sent");
        assert_eq!(folders[2].2, "drafts");
        assert_eq!(name_role("垃圾郵件"), "junk");
    }

    #[tokio::test]
    async fn login_precedes_id_and_bad_does_not_prevent_examine() {
        assert_eq!(
            ID_COMMAND,
            r#"ID ("name" "MailHub" "version" "0.1.0" "vendor" "MailHub")"#
        );
        let (wire, peer) = tokio::io::duplex(2048);
        let server = tokio::spawn(async move {
            let mut peer = BufReader::new(peer);
            peer.write_all(b"* OK test mail server\r\n").await.unwrap();
            for (expected, response) in [
                ("LOGIN", "OK login"),
                (ID_COMMAND, "BAD unknown extension"),
                ("EXAMINE", "OK [READ-ONLY] selected"),
            ] {
                let mut line = String::new();
                peer.read_line(&mut line).await.unwrap();
                let (tag, request) = line.trim_end().split_once(' ').unwrap();
                assert!(request.starts_with(expected), "{request}");
                if expected == "EXAMINE" {
                    peer.write_all(b"* 0 EXISTS\r\n* OK [UIDVALIDITY 42] valid\r\n")
                        .await
                        .unwrap();
                }
                peer.write_all(format!("{tag} {response}\r\n").as_bytes())
                    .await
                    .unwrap();
            }
        });
        let mut client = async_imap::Client::new(Box::new(wire) as Box<dyn ImapStream>);
        assert!(client.read_response().await.unwrap().is_some());
        let mut session = client
            .login("me", "synthetic")
            .await
            .map_err(|(error, _)| error)
            .unwrap();
        assert!(identify(&mut session, true).await.unwrap());
        assert_eq!(select(&mut session, "INBOX", true).await.unwrap(), 42);
        server.await.unwrap();
    }
}

pub async fn fetch_flags(session: &mut Session, uids: &[u32]) -> Result<Vec<(u32, bool, bool)>> {
    if uids.is_empty() {
        return Ok(Vec::new());
    }
    // A dense mailbox should produce 1:1024 rather than a several-kilobyte command.
    let mut ranges = Vec::new();
    let mut start = uids[0];
    let mut end = start;
    for &next in &uids[1..] {
        if next == end.saturating_add(1) {
            end = next;
        } else {
            ranges.push(if start == end {
                start.to_string()
            } else {
                format!("{start}:{end}")
            });
            start = next;
            end = next;
        }
    }
    ranges.push(if start == end {
        start.to_string()
    } else {
        format!("{start}:{end}")
    });
    let fetches: Vec<Fetch> = command("拉取邮件标记", async {
        session
            .uid_fetch(ranges.join(","), "(UID FLAGS)")
            .await?
            .try_collect()
            .await
    })
    .await?;
    Ok(fetches
        .into_iter()
        .filter_map(|fetch| {
            let uid = fetch.uid?;
            uids.binary_search(&uid).ok()?;
            Some((
                uid,
                !fetch.flags().any(|flag| flag == Flag::Seen),
                fetch.flags().any(|flag| flag == Flag::Flagged),
            ))
        })
        .collect())
}

pub async fn store_flags(
    session: &mut Session,
    folder: &Folder,
    uids: &[u32],
    flag: &str,
    enabled: bool,
) -> Result<HashSet<u32>> {
    select_current(session, folder, false).await?;
    let mut uids = uids.to_vec();
    uids.sort_unstable();
    let verb = if enabled {
        "+FLAGS.SILENT"
    } else {
        "-FLAGS.SILENT"
    };
    command("UID STORE", async {
        session
            .uid_store(uid_set(&uids), format!("{verb} ({flag})"))
            .await?
            .try_collect::<Vec<_>>()
            .await
    })
    .await?;
    // IMAP may return OK for a UID that no longer exists or ignore a flag.
    Ok(fetch_flags(session, &uids)
        .await?
        .into_iter()
        .filter_map(|(uid, unread, starred)| {
            let actual = if flag == "\\Flagged" {
                starred
            } else {
                !unread
            };
            (actual == enabled).then_some(uid)
        })
        .collect())
}
