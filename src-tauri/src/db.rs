//! SQLite owns metadata and the offline cache. The credential store is independent.

use crate::error::{Error, Result};
use crate::model::{
    Account, AppPreferences, AppPreferencesUpdate, AttachmentMeta, Folder, FolderCount,
    InlineAttachment, MessageBody, MessageHeader, MessageSummary, OutgoingAttachment, OutgoingMail,
    PagedMessages, SidebarCounts,
};
use crate::parse::{self, Body};
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::types::{Type, Value};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct Database(Mutex<Connection>);

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

const EFFECTIVE_FOLDER: &str = "CASE WHEN m.snoozed_until > unixepoch() THEN 'snoozed'
    WHEN m.local_archive THEN 'archive' ELSE coalesce(m.local_role, f.role, 'custom') END";
const STARRED: &str = "m.starred AND coalesce(m.local_role,f.role,'custom') <> 'trash'";
const MESSAGE_SOURCE: &str = " FROM messages m LEFT JOIN folders f ON f.id=m.folder_id";
const SIDEBAR_ROLES: &[&str] = &[
    "inbox", "starred", "snoozed", "sent", "drafts", "archive", "trash", "junk", "custom",
];
const SUMMARY_FIELDS: &str =
    "m.thread_key, m.message_id, m.in_reply_to, m.refs, m.sender, m.sender_email, m.reply_to,
    m.subject, m.sent_at, m.snippet, m.unread, m.starred, m.otp, m.snoozed_until,
    m.has_attachments, m.body_cached, m.html_with_images IS NOT NULL";
const SELECT_FOLDER: &str =
    "SELECT id,account_id,path,name,role,uid_validity,last_synced_uid FROM folders";

#[derive(Debug, Clone)]
pub struct Location {
    pub account_id: String,
    pub folder: Option<Folder>,
    pub uid: Option<u32>,
    pub wire_size: u32,
}

#[derive(Debug, Clone)]
pub struct RemoteHeader {
    pub uid: u32,
    pub wire_size: u32,
    pub unread: bool,
    pub starred: bool,
    pub header: MessageHeader,
}

#[derive(Debug, Clone)]
pub struct CachedRemote {
    pub uid: u32,
    pub id: i64,
    pub wire_size: u32,
    pub body_cached: bool,
}

fn decode_json<T: serde::de::DeserializeOwned>(value: &str, i: usize) -> rusqlite::Result<T> {
    serde_json::from_str(value)
        .map_err(|error| rusqlite::Error::FromSqlConversionFailure(i, Type::Text, Box::new(error)))
}

fn summary(row: &Row<'_>) -> rusqlite::Result<MessageSummary> {
    Ok(MessageSummary {
        id: row.get(0)?,
        account_id: row.get(1)?,
        folder: row.get(2)?,
        thread_key: row.get(3)?,
        message_id: row.get(4)?,
        in_reply_to: row.get(5)?,
        references: decode_json(row.get_ref(6)?.as_str()?, 6)?,
        sender: row.get(7)?,
        sender_email: row.get(8)?,
        reply_to: row.get(9)?,
        subject: row.get(10)?,
        date: row.get(11)?,
        snippet: row.get(12)?,
        unread: row.get(13)?,
        starred: row.get(14)?,
        otp: row.get(15)?,
        snoozed_until: row.get(16)?,
        has_attachments: row.get(17)?,
        body_cached: row.get(18)?,
        has_remote_images: row.get(19)?,
    })
}

fn folder_row(row: &Row<'_>) -> rusqlite::Result<Folder> {
    Ok(Folder {
        id: row.get(0)?,
        account_id: row.get(1)?,
        path: row.get(2)?,
        name: row.get(3)?,
        role: row.get(4)?,
        uid_validity: row.get(5)?,
        last_synced_uid: row.get(6)?,
    })
}

fn attachment_row(row: &Row<'_>) -> rusqlite::Result<AttachmentMeta> {
    Ok(AttachmentMeta {
        index: row.get(0)?,
        name: row.get(1)?,
        mime_type: row.get(2)?,
        size: row.get(3)?,
    })
}

fn read_preferences(connection: &Connection) -> Result<AppPreferences> {
    Ok(connection
        .query_row(
            "SELECT value FROM app_settings WHERE key='preferences'",
            [],
            |row| decode_json(row.get_ref(0)?.as_str()?, 0),
        )
        .optional()?
        .unwrap_or_default())
}

fn message_filter(
    account_id: Option<&str>,
    folder: Option<&str>,
    query: &str,
) -> (String, Vec<Value>) {
    let mut sql = format!("{MESSAGE_SOURCE} WHERE 1=1");
    let mut args = Vec::<Value>::new();
    if let Some(account_id) = account_id {
        sql.push_str(" AND m.account_id=?");
        args.push(account_id.to_owned().into());
    }
    if let Some(folder) = folder {
        if folder == "starred" {
            sql.push_str(&format!(" AND ({STARRED})"));
        } else {
            sql.push_str(&format!(" AND ({EFFECTIVE_FOLDER})=?"));
            args.push(folder.to_owned().into());
        }
    }
    let query: String = query.trim().chars().take(256).collect();
    if !query.is_empty() {
        if query.chars().count() >= 3 {
            sql.push_str(" AND m.id IN (SELECT rowid FROM message_fts WHERE message_fts MATCH ?)");
            args.push(format!("\"{}\"", query.replace('"', "\"\"")).into());
        } else {
            // Trigram FTS cannot index a one or two character phrase.
            sql.push_str(" AND instr(lower(m.sender||' '||m.sender_email||' '||m.subject||' '||m.text_body||' '||coalesce(m.otp,'')||' '||m.attachment_names),lower(?))>0");
            args.push(query.into());
        }
    }
    (sql, args)
}

fn message_items(
    connection: &Connection,
    filter: &str,
    mut args: Vec<Value>,
    limit: u32,
    offset: u32,
) -> Result<Vec<MessageSummary>> {
    let sql = format!(
        "SELECT m.id,m.account_id,{EFFECTIVE_FOLDER},{SUMMARY_FIELDS}{filter}
         ORDER BY m.sent_at DESC,m.id DESC LIMIT ? OFFSET ?"
    );
    args.extend([
        i64::from(limit.clamp(1, 1000)).into(),
        i64::from(offset).into(),
    ]);
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(params_from_iter(args), summary)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        Self::initialize(Connection::open(path)?)
    }

    fn initialize(mut connection: Connection) -> Result<Self> {
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;",
        )?;
        let tx = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 => tx.execute_batch(include_str!("schema.sql"))?,
            1 | 2 => {
                if version == 1 {
                    tx.execute_batch("ALTER TABLE folders ADD COLUMN last_synced_uid INTEGER;")?;
                }
                tx.execute_batch(
                    "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                     ALTER TABLE attachments ADD COLUMN content_id TEXT;
                     CREATE INDEX unread_messages ON messages(unread) WHERE unread = 1;
                     PRAGMA user_version = 3;",
                )?;
            }
            3 => (),
            _ => return Err(Error::invalid("邮件数据库来自较新版本，请升级 MailHub")),
        }
        tx.commit()?;
        Ok(Self(Mutex::new(connection)))
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.0
            .lock()
            .map_err(|_| Error::invalid("本地数据库暂不可用"))
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .lock()?
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.lock()?.execute("INSERT INTO settings VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])?;
        Ok(())
    }

    pub fn app_preferences(&self) -> Result<AppPreferences> {
        let connection = self.lock()?;
        read_preferences(&connection)
    }

    pub fn save_app_preferences(&self, update: AppPreferencesUpdate) -> Result<AppPreferences> {
        let mut connection = self.lock()?;
        let tx = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut preferences = read_preferences(&tx)?;
        if let Some(enabled) = update.close_to_tray {
            preferences.close_to_tray = enabled;
        }
        if let Some(enabled) = update.notifications_enabled {
            preferences.notifications_enabled = enabled;
        }
        tx.execute(
            "INSERT INTO app_settings VALUES ('preferences', ?1)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [serde_json::to_string(&preferences)?],
        )?;
        tx.commit()?;
        Ok(preferences)
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        let connection = self.lock()?;
        let mut statement =
            connection.prepare("SELECT account_json FROM accounts ORDER BY rowid")?;
        let rows = statement.query_map([], |row| decode_json(row.get_ref(0)?.as_str()?, 0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn find_account(&self, field: &str, value: &str) -> Result<Option<Account>> {
        let query = format!("SELECT account_json FROM accounts WHERE {field}=?1");
        Ok(self
            .lock()?
            .query_row(&query, [value], |row| {
                decode_json(row.get_ref(0)?.as_str()?, 0)
            })
            .optional()?)
    }

    pub fn account(&self, id: &str) -> Result<Account> {
        self.find_account("id", id)?
            .ok_or_else(|| Error::invalid("找不到此邮箱账号"))
    }

    pub fn account_by_email(&self, email: &str) -> Result<Option<Account>> {
        self.find_account("email", email)
    }

    pub fn save_account(&self, account: &Account) -> Result<()> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let old: Option<Account> = tx
            .query_row(
                "SELECT account_json FROM accounts WHERE id=?1",
                [&account.id],
                |row| decode_json(row.get_ref(0)?.as_str()?, 0),
            )
            .optional()?;
        if old.is_some_and(|old| {
            old.config.imap_host != account.config.imap_host
                || old.config.imap_port != account.config.imap_port
                || old.config.incoming_user() != account.config.incoming_user()
        }) {
            tx.execute("DELETE FROM folders WHERE account_id=?1", [&account.id])?;
        }
        tx.execute("INSERT INTO accounts(id,email,account_json) VALUES (?1,?2,?3)
                    ON CONFLICT(id) DO UPDATE SET email=excluded.email, account_json=excluded.account_json",
                   params![account.id, account.email, serde_json::to_string(account)?])?;
        tx.commit()?;
        Ok(())
    }

    pub fn remove_account(&self, id: &str) -> Result<()> {
        if self
            .lock()?
            .execute("DELETE FROM accounts WHERE id=?1", [id])?
            == 0
        {
            return Err(Error::invalid("找不到此邮箱账号"));
        }
        Ok(())
    }

    pub fn folders(&self, account_id: &str) -> Result<Vec<Folder>> {
        let connection = self.lock()?;
        let mut query = connection.prepare(&format!("{SELECT_FOLDER} WHERE account_id=?1 ORDER BY CASE role WHEN 'inbox' THEN 0 ELSE 1 END, path"))?;
        let rows = query.query_map([account_id], folder_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    #[cfg(mobile)]
    pub fn ensure_inbox(&self, account_id: &str) -> Result<Folder> {
        let connection = self.lock()?;
        let sql =
            format!("{SELECT_FOLDER} WHERE account_id=?1 AND role='inbox' ORDER BY id LIMIT 1");
        if let Some(folder) = connection
            .query_row(&sql, [account_id], folder_row)
            .optional()?
        {
            return Ok(folder);
        }
        connection.execute(
            "INSERT INTO folders(account_id,path,name,role) VALUES (?1,'INBOX','收件箱','inbox')
             ON CONFLICT(account_id,path) DO UPDATE SET role='inbox'",
            [account_id],
        )?;
        Ok(connection.query_row(&sql, [account_id], folder_row)?)
    }

    #[cfg(mobile)]
    pub fn cached_uids_in_range(
        &self,
        folder_id: i64,
        start: u32,
        end: u32,
    ) -> Result<HashSet<u32>> {
        let connection = self.lock()?;
        let mut statement = connection
            .prepare("SELECT uid FROM messages WHERE folder_id=?1 AND uid BETWEEN ?2 AND ?3")?;
        let rows = statement.query_map(params![folder_id, start, end], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn reconcile_folders(
        &self,
        account_id: &str,
        folders: &[(String, String, String)],
    ) -> Result<Vec<Folder>> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let paths: HashSet<_> = folders.iter().map(|(path, _, _)| path.as_str()).collect();
        let existing: Vec<String> = {
            let mut query = tx.prepare("SELECT path FROM folders WHERE account_id=?1")?;
            let rows = query.query_map([account_id], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for path in existing.into_iter().filter(|p| !paths.contains(p.as_str())) {
            tx.execute(
                "DELETE FROM folders WHERE account_id=?1 AND path=?2",
                params![account_id, path],
            )?;
        }
        for (path, name, role) in folders {
            tx.execute("INSERT INTO folders(account_id,path,name,role) VALUES (?1,?2,?3,?4)
                        ON CONFLICT(account_id,path) DO UPDATE SET name=excluded.name,role=excluded.role",
                       params![account_id, path, name, role])?;
        }
        tx.commit()?;
        drop(connection);
        self.folders(account_id)
    }

    pub fn set_uid_validity(&self, folder: &mut Folder, value: u32) -> Result<()> {
        if folder.uid_validity == Some(value) {
            return Ok(());
        }
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        if folder.uid_validity.is_some() {
            tx.execute(
                "DELETE FROM messages WHERE folder_id=?1 AND uid IS NOT NULL",
                [folder.id],
            )?;
        }
        tx.execute(
            "UPDATE folders SET uid_validity=?2,last_synced_uid=NULL WHERE id=?1",
            params![folder.id, value],
        )?;
        tx.commit()?;
        folder.uid_validity = Some(value);
        folder.last_synced_uid = None;
        Ok(())
    }

    pub fn record_synced_uid(&self, folder_id: i64, max_uid: u32) -> Result<()> {
        self.lock()?.execute(
            "UPDATE folders SET last_synced_uid=max(coalesce(last_synced_uid,0),?2) WHERE id=?1",
            params![folder_id, max_uid],
        )?;
        Ok(())
    }

    pub fn reconcile_uids(
        &self,
        folder_id: i64,
        present: &HashSet<u32>,
    ) -> Result<HashMap<u32, CachedRemote>> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let cached: Vec<_> = {
            let mut query = tx.prepare("SELECT uid,id,wire_size,body_cached FROM messages WHERE folder_id=?1 AND uid IS NOT NULL")?;
            let results = query.query_map([folder_id], |r| {
                Ok(CachedRemote {
                    uid: r.get(0)?,
                    id: r.get(1)?,
                    wire_size: r.get(2)?,
                    body_cached: r.get(3)?,
                })
            })?;
            results.collect::<rusqlite::Result<_>>()?
        };
        let mut kept = HashMap::new();
        for row in cached {
            if present.contains(&row.uid) {
                kept.insert(row.uid, row);
            } else {
                tx.execute("DELETE FROM messages WHERE id=?1", [row.id])?;
            }
        }
        tx.commit()?;
        Ok(kept)
    }

    pub fn update_remote_flags(&self, folder_id: i64, flags: &[(u32, bool, bool)]) -> Result<()> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        {
            let mut query = tx.prepare("UPDATE messages SET unread=?3,starred=?4 WHERE folder_id=?1 AND uid=?2 AND (unread<>?3 OR starred<>?4)")?;
            for (uid, unread, starred) in flags {
                query.execute(params![folder_id, uid, unread, starred])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn add_remote_headers(
        &self,
        folder: &Folder,
        rows: &[RemoteHeader],
    ) -> Result<Vec<CachedRemote>> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let mut inserted = Vec::new();
        for row in rows {
            let header = &row.header;
            let pending_id: Option<i64> = if header.message_id.is_some() {
                tx.query_row("SELECT id FROM messages WHERE account_id=?1 AND uid IS NULL AND message_id=?2
                              AND (folder_id=?3 OR (folder_id IS NULL AND local_role='sent' AND ?4='sent')) ORDER BY id LIMIT 1",
                    params![folder.account_id, header.message_id, folder.id, folder.role], |r| r.get(0)).optional()?
            } else {
                None
            };
            let id = if let Some(id) = pending_id {
                tx.execute("UPDATE messages SET folder_id=?2,local_role=NULL,uid=?3,wire_size=?4,unread=?5,starred=?6 WHERE id=?1",
                    params![id, folder.id, row.uid, row.wire_size, row.unread, row.starred])?;
                id
            } else {
                let thread_key = thread_key(&tx, &folder.account_id, header)?;
                tx.execute("INSERT INTO messages(account_id,folder_id,uid,wire_size,unread,starred,message_id,in_reply_to,refs,
                                 thread_key,sender,sender_email,reply_to,subject,sent_at,has_attachments,raw_headers,otp)
                             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)",
                    params![folder.account_id, folder.id, row.uid, row.wire_size, row.unread, row.starred, header.message_id,
                            header.in_reply_to, serde_json::to_string(&header.references)?, thread_key, header.sender,
                            header.sender_email, header.reply_to, header.subject, header.date, header.has_attachments,
                            header.raw_headers, parse::extract_otp(&header.subject)])?;
                let id = tx.last_insert_rowid();
                merge_descendants(&tx, &folder.account_id, header, &thread_key)?;
                id
            };
            let body_cached =
                tx.query_row("SELECT body_cached FROM messages WHERE id=?1", [id], |r| {
                    r.get(0)
                })?;
            inserted.push(CachedRemote {
                uid: row.uid,
                id,
                wire_size: row.wire_size,
                body_cached,
            });
        }
        tx.commit()?;
        Ok(inserted)
    }

    pub fn list(
        &self,
        account_id: Option<&str>,
        folder: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<MessageSummary>> {
        self.search("", account_id, folder, limit, offset)
    }

    pub fn search(
        &self,
        query: &str,
        account_id: Option<&str>,
        folder: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<MessageSummary>> {
        let (filter, args) = message_filter(account_id, folder, query);
        let connection = self.lock()?;
        message_items(&connection, &filter, args, limit, offset)
    }

    pub fn message_page(
        &self,
        account_id: Option<&str>,
        folder: Option<&str>,
        query: &str,
        limit: u32,
        offset: u32,
    ) -> Result<PagedMessages> {
        let (filter, args) = message_filter(account_id, folder, query);
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let total = tx.query_row(
            &format!("SELECT count(*){filter}"),
            params_from_iter(&args),
            |row| row.get::<_, u64>(0),
        )?;
        let items = message_items(&tx, &filter, args, limit, offset)?;
        tx.commit()?;
        Ok(PagedMessages {
            has_more: u64::from(offset) + (items.len() as u64) < total,
            total,
            items,
        })
    }

    pub fn sidebar_counts(&self) -> Result<SidebarCounts> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(&format!(
            "SELECT a.id, counts.role, counts.total, counts.unread, counts.starred, counts.unread_starred
             FROM accounts a LEFT JOIN (
                SELECT m.account_id, {EFFECTIVE_FOLDER} AS role, count(*) AS total,
                       sum(m.unread) AS unread, sum({STARRED}) AS starred,
                       sum(m.unread AND ({STARRED})) AS unread_starred
                       {MESSAGE_SOURCE} GROUP BY m.account_id, 2
             ) counts ON counts.account_id=a.id"
        ))?;
        let mut counts = SidebarCounts {
            folders: SIDEBAR_ROLES
                .iter()
                .map(|&role| (role.to_owned(), FolderCount::default()))
                .collect(),
            account_unread: Default::default(),
            unread_total: 0,
        };
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let inbox_unread = counts.account_unread.entry(row.get(0)?).or_default();
            if let Some(role) = row.get::<_, Option<String>>(1)? {
                let unread = row.get::<_, u64>(3)?;
                counts.unread_total += unread;
                if role == "inbox" {
                    *inbox_unread += unread;
                }
                let bucket = counts.folders.entry(role).or_default();
                bucket.total += row.get::<_, u64>(2)?;
                bucket.unread += unread;
                let starred = counts.folders.entry("starred".into()).or_default();
                starred.total += row.get::<_, u64>(4)?;
                starred.unread += row.get::<_, u64>(5)?;
            }
        }
        Ok(counts)
    }

    #[cfg(desktop)]
    pub fn unread_count(&self) -> Result<u64> {
        Ok(self
            .lock()?
            .query_row("SELECT count(*) FROM messages WHERE unread=1", [], |row| {
                row.get(0)
            })?)
    }

    #[cfg(desktop)]
    pub fn notification_details(&self, id: i64) -> Result<Option<(String, String)>> {
        Ok(self
            .lock()?
            .query_row(
                "SELECT sender,subject FROM messages WHERE id=?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }

    pub fn related(&self, message: &MessageSummary) -> Result<Vec<MessageSummary>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(&format!("SELECT m.id,m.account_id,{EFFECTIVE_FOLDER},{SUMMARY_FIELDS} FROM messages m LEFT JOIN folders f ON f.id=m.folder_id
            WHERE m.account_id=?1 AND m.thread_key=?2 AND m.id<>?3 AND coalesce(m.local_role,f.role,'custom') NOT IN ('trash','drafts','junk')
            AND (m.message_id IS NULL OR m.message_id IS NOT ?4)
            ORDER BY m.sent_at DESC,m.id DESC LIMIT 30"))?;
        let rows = statement.query_map(
            params![
                message.account_id,
                message.thread_key,
                message.id,
                message.message_id
            ],
            summary,
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn location(&self, id: i64) -> Result<Location> {
        let connection = self.lock()?;
        let (account_id, folder_id, uid, wire_size): (String, Option<i64>, _, _) = connection
            .query_row(
                "SELECT account_id,folder_id,uid,wire_size FROM messages WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| Error::invalid("找不到此邮件，请刷新列表"))?;
        let folder = folder_id
            .map(|id| {
                connection.query_row(&format!("{SELECT_FOLDER} WHERE id=?1"), [id], folder_row)
            })
            .transpose()?;
        Ok(Location {
            account_id,
            folder,
            uid,
            wire_size,
        })
    }

    pub fn body(&self, id: i64, allow_remote_images: bool) -> Result<MessageBody> {
        let connection = self.lock()?;
        let query = format!("SELECT m.id,m.account_id,{EFFECTIVE_FOLDER},{SUMMARY_FIELDS},m.text_body,m.raw_headers,
                            CASE WHEN ?2 THEN coalesce(m.html_with_images,m.html_body) ELSE m.html_body END
                            FROM messages m LEFT JOIN folders f ON f.id=m.folder_id WHERE m.id=?1");
        let (summary, text, raw_headers, html) = connection
            .query_row(&query, params![id, allow_remote_images], |row| {
                Ok((summary(row)?, row.get(20)?, row.get(21)?, row.get(22)?))
            })
            .optional()?
            .ok_or_else(|| Error::invalid("找不到此邮件，请刷新列表"))?;
        let mut statement = connection.prepare("SELECT part_index,name,mime_type,size FROM attachments WHERE message_id=?1 ORDER BY part_index")?;
        let rows = statement.query_map([id], attachment_row)?;
        Ok(MessageBody {
            summary,
            text,
            raw_headers,
            html,
            attachments: rows.collect::<rusqlite::Result<_>>()?,
        })
    }

    pub fn store_body(&self, id: i64, body: &Body) -> Result<()> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        write_body(&tx, id, body, &[])?;
        tx.commit()?;
        Ok(())
    }

    pub fn attachment(
        &self,
        id: i64,
        index: usize,
    ) -> Result<Option<(AttachmentMeta, Option<Vec<u8>>)>> {
        Ok(self.lock()?.query_row("SELECT part_index,name,mime_type,size,bytes FROM attachments WHERE message_id=?1 AND part_index=?2",
            params![id,index], |r| Ok((attachment_row(r)?, r.get(4)?))).optional()?)
    }

    pub fn store_attachment(&self, id: i64, index: usize, bytes: &[u8]) -> Result<()> {
        self.lock()?.execute(
            "UPDATE attachments SET bytes=?3 WHERE message_id=?1 AND part_index=?2",
            params![id, index, bytes],
        )?;
        Ok(())
    }

    pub fn set_flag(&self, id: i64, unread: Option<bool>, starred: Option<bool>) -> Result<()> {
        if self.lock()?.execute("UPDATE messages SET unread=coalesce(?2,unread),starred=coalesce(?3,starred) WHERE id=?1", params![id, unread, starred])? == 0 {
            return Err(Error::invalid("找不到此邮件，请刷新列表"));
        }
        Ok(())
    }

    pub fn snooze(&self, id: i64, until: Option<i64>) -> Result<()> {
        self.location(id)?;
        self.lock()?.execute(
            "UPDATE messages SET snoozed_until=?2 WHERE id=?1",
            params![id, until],
        )?;
        Ok(())
    }

    pub fn archive(&self, id: i64, enabled: bool) -> Result<()> {
        self.location(id)?;
        self.lock()?.execute(
            "UPDATE messages SET local_archive=?2,snoozed_until=NULL WHERE id=?1",
            params![id, enabled],
        )?;
        Ok(())
    }

    pub fn register_move(&self, id: i64, target: &Folder) -> Result<()> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        // Retain the local cache until the destination assigns a new UID.
        tx.execute("UPDATE messages SET folder_id=?2,uid=NULL,local_archive=0,snoozed_until=NULL WHERE id=?1 AND message_id IS NOT NULL",
                           params![id, target.id])?;
        tx.execute(
            "DELETE FROM messages WHERE id=?1 AND message_id IS NULL",
            [id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn move_local(&self, id: i64, folder: &str) -> Result<()> {
        if self.lock()?.execute("UPDATE messages SET local_role=?2,local_archive=0,snoozed_until=NULL WHERE id=?1 AND folder_id IS NULL", params![id, folder])? == 0 {
            return Err(Error::invalid("找不到本地邮件"));
        }
        Ok(())
    }

    pub fn draft(&self, id: i64) -> Result<OutgoingMail> {
        let connection = self.lock()?;
        let mut draft: OutgoingMail = connection
            .query_row(
                "SELECT draft_json FROM messages WHERE id=?1 AND draft_json IS NOT NULL",
                [id],
                |r| decode_json(r.get_ref(0)?.as_str()?, 0),
            )
            .optional()?
            .ok_or_else(|| Error::invalid("找不到本地草稿"))?;
        let mut statement = connection.prepare(
            "SELECT name,mime_type,bytes,content_id FROM attachments WHERE message_id=?1 ORDER BY part_index",
        )?;
        let mut rows = statement.query([id])?;
        while let Some(r) = rows.next()? {
            let file = OutgoingAttachment {
                name: r.get(0)?,
                mime_type: r.get(1)?,
                bytes_base64: STANDARD.encode(r.get::<_, Vec<u8>>(2)?),
            };
            if let Some(cid) = r.get(3)? {
                draft
                    .inline_attachments
                    .push(InlineAttachment { cid, file });
            } else {
                draft.attachments.push(file);
            }
        }
        draft.draft_id = Some(id);
        Ok(draft)
    }

    pub fn remove_draft(&self, id: i64) -> Result<()> {
        if self.lock()?.execute(
            "DELETE FROM messages WHERE id=?1 AND draft_json IS NOT NULL",
            [id],
        )? == 0
        {
            return Err(Error::invalid("找不到本地草稿"));
        }
        Ok(())
    }

    pub fn save_outgoing(
        &self,
        outgoing: &OutgoingMail,
        header: &MessageHeader,
        body: &Body,
        bytes: &[Vec<u8>],
        draft: bool,
    ) -> Result<i64> {
        let mut connection = self.lock()?;
        let tx = connection.transaction()?;
        let payload = if draft {
            let mut payload = outgoing.clone();
            payload.attachments.clear();
            payload.inline_attachments.clear();
            Some(serde_json::to_string(&payload)?)
        } else {
            None
        };
        let role = if draft { "drafts" } else { "sent" };
        let key = thread_key(&tx, &outgoing.account_id, header)?;
        let current = if let Some(id) = outgoing.draft_id {
            tx.query_row(
                "SELECT id FROM messages WHERE id=?1 AND draft_json IS NOT NULL",
                [id],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
        } else {
            None
        };
        let id = if let Some(id) = current {
            tx.execute("UPDATE messages SET account_id=?2,local_role=?3,draft_json=?4,message_id=?5,in_reply_to=?6,refs=?7,thread_key=?8,
                       sender=?9,sender_email=?10,subject=?11,sent_at=?12,raw_headers=?13,snoozed_until=NULL,local_archive=0 WHERE id=?1",
                       params![id,outgoing.account_id,role,payload,header.message_id,header.in_reply_to,serde_json::to_string(&header.references)?,
                               key,header.sender,header.sender_email,header.subject,header.date,header.raw_headers])?;
            id
        } else {
            tx.execute("INSERT INTO messages(account_id,local_role,draft_json,message_id,in_reply_to,refs,thread_key,sender,sender_email,subject,sent_at,raw_headers)
                           VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                       params![outgoing.account_id,role,payload,header.message_id,header.in_reply_to,serde_json::to_string(&header.references)?,
                               key,header.sender,header.sender_email,header.subject,header.date,header.raw_headers])?;
            tx.last_insert_rowid()
        };
        write_body(&tx, id, body, bytes)?;
        for (i, attachment) in outgoing.inline_attachments.iter().enumerate() {
            tx.execute(
                "UPDATE attachments SET content_id=?3 WHERE message_id=?1 AND part_index=?2",
                params![id, outgoing.attachments.len() + i, &attachment.cid],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }
}

fn thread_key(connection: &Connection, account: &str, header: &MessageHeader) -> Result<String> {
    let root = header
        .references
        .first()
        .or(header.in_reply_to.as_ref())
        .or(header.message_id.as_ref());
    if let Some(root) = root {
        let existing: Option<String> = connection.query_row("SELECT thread_key FROM messages WHERE account_id=?1 AND message_id=?2 ORDER BY id LIMIT 1",
            params![account, root], |r| r.get(0)).optional()?;
        return Ok(existing.unwrap_or_else(|| format!("mid:{root}")));
    }
    Ok(format!("local:{}", uuid::Uuid::new_v4()))
}

fn merge_descendants(
    connection: &Connection,
    account: &str,
    header: &MessageHeader,
    key: &str,
) -> Result<()> {
    if let Some(id) = &header.message_id {
        let provisional = format!("mid:{id}");
        if key != provisional {
            connection.execute(
                "UPDATE messages SET thread_key=?3 WHERE account_id=?1 AND thread_key=?2",
                params![account, provisional, key],
            )?;
        }
    }
    Ok(())
}

fn write_body(connection: &Connection, id: i64, body: &Body, bytes: &[Vec<u8>]) -> Result<()> {
    let names = body
        .attachments
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    if connection.execute("UPDATE messages SET text_body=?2,html_body=?3,html_with_images=?4,snippet=?5,otp=coalesce(?6,otp),
                          body_cached=1,has_attachments=?7,attachment_names=?8 WHERE id=?1",
        params![id,body.text,body.html,body.html_with_images,body.snippet,body.otp,!body.attachments.is_empty(),names])? == 0 {
        return Err(Error::invalid("找不到此邮件，请刷新列表"));
    }
    if !bytes.is_empty() || body.attachments.is_empty() {
        connection.execute("DELETE FROM attachments WHERE message_id=?1", [id])?;
    }
    for metadata in &body.attachments {
        connection.execute("INSERT INTO attachments(message_id,part_index,name,mime_type,size,bytes) VALUES (?1,?2,?3,?4,?5,?6)
                            ON CONFLICT(message_id,part_index) DO UPDATE SET name=excluded.name,mime_type=excluded.mime_type,size=excluded.size,
                            bytes=coalesce(excluded.bytes,attachments.bytes)",
                           params![id,metadata.index,metadata.name,metadata.mime_type,metadata.size,bytes.get(metadata.index)])?;
    }
    connection.execute(
        "DELETE FROM attachments WHERE message_id=?1 AND part_index>=?2",
        params![id, body.attachments.len()],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AuthType, ConnectionConfig, OutgoingAttachment};

    fn account() -> Account {
        Account {
            id: "account".into(),
            name: "测试".into(),
            email: "user@163.com".into(),
            color: "#ffffff".into(),
            group: "国内常用".into(),
            protocol: "IMAP".into(),
            status: "ok".into(),
            use_proxy: false,
            config: ConnectionConfig {
                email: "user@163.com".into(),
                imap_host: "imap.163.com".into(),
                imap_port: 993,
                smtp_host: "smtp.163.com".into(),
                smtp_port: 465,
                imap_security: None,
                smtp_security: None,
                imap_username: None,
                smtp_username: None,
                auth_type: AuthType::AuthCode,
                oauth_provider: None,
                requires_imap_id: true,
                use_proxy: false,
            },
        }
    }

    #[test]
    fn sqlite_persistence_flags_and_fts() {
        let path =
            std::env::temp_dir().join(format!("mailhub-test-{}.sqlite", uuid::Uuid::new_v4()));
        let db = Database::open(&path).unwrap();
        db.save_account(&account()).unwrap();
        db.set_setting("proxy", "socks5://127.0.0.1:1080").unwrap();
        let mut folder = db
            .reconcile_folders(
                "account",
                &[("INBOX".into(), "收件箱".into(), "inbox".into())],
            )
            .unwrap()
            .remove(0);
        db.set_uid_validity(&mut folder, 12).unwrap();
        let child = b"From: Sender <a@example.test>\r\nSubject: Reply\r\nMessage-ID: <child@test>\r\nIn-Reply-To: <parent@test>\r\n\r\n";
        let parent = b"From: Sender <a@example.test>\r\nSubject: Report\r\nMessage-ID: <parent@test>\r\nReferences: <root@test>\r\n\r\n";
        let rows = db
            .add_remote_headers(
                &folder,
                &[child.as_slice(), parent.as_slice()]
                    .into_iter()
                    .enumerate()
                    .map(|(index, bytes)| RemoteHeader {
                        uid: index as u32 + 5,
                        wire_size: 42,
                        unread: true,
                        starred: false,
                        header: parse::parse_header(bytes, 20),
                    })
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        let id = rows[0].id;
        db.store_body(
            id,
            &Body {
                text: "登录验证码 314159 项目预算已审批".into(),
                otp: Some("314159".into()),
                attachments: vec![AttachmentMeta {
                    index: 0,
                    name: "验收清单.pdf".into(),
                    size: 3,
                    mime_type: "application/pdf".into(),
                }],
                ..Body::default()
            },
        )
        .unwrap();
        assert_eq!(
            db.related(&db.body(id, false).unwrap().summary).unwrap()[0].id,
            rows[1].id
        );
        assert_eq!(
            db.search("项目预算", Some("account"), Some("inbox"), 50, 0)
                .unwrap()[0]
                .id,
            id
        );
        assert_eq!(db.search("登录", None, None, 50, 0).unwrap()[0].id, id);
        assert_eq!(
            db.search("验收清单.pdf", None, None, 50, 0).unwrap()[0].id,
            id
        );
        assert!(db.search("\" OR *", None, None, 50, 0).unwrap().is_empty());
        db.set_flag(id, Some(false), Some(true)).unwrap();
        db.snooze(id, Some(now() + 120)).unwrap();
        assert_eq!(db.list(None, Some("snoozed"), 50, 0).unwrap()[0].id, id);
        db.archive(id, true).unwrap();
        assert_eq!(db.list(None, Some("archive"), 50, 0).unwrap()[0].id, id);
        drop(db);
        let db = Database::open(&path).unwrap();
        assert_eq!(db.account("account").unwrap().email, "user@163.com");
        assert!(db.setting("proxy").unwrap().is_some());
        let saved = db.body(id, false).unwrap();
        assert!(!saved.summary.unread && saved.summary.starred);
        assert_eq!(saved.summary.otp.as_deref(), Some("314159"));
        assert_eq!(saved.attachments[0].size, 3);
        db.set_uid_validity(&mut folder, 13).unwrap();
        assert!(db.search("项目预算", None, None, 50, 0).unwrap().is_empty());
        db.remove_account("account").unwrap();
        assert!(db.folders("account").unwrap().is_empty());
        drop(db);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn round_trip_draft_and_sent_mime() {
        let db = Database::initialize(Connection::open_in_memory().unwrap()).unwrap();
        let account = account();
        db.save_account(&account).unwrap();
        let mut mail = OutgoingMail {
            account_id: account.id.clone(),
            to: "to@example.test".into(),
            cc: "cc@example.test".into(),
            bcc: "bcc@example.test".into(),
            subject: "项目交接".into(),
            body: "附件请查收".into(),
            html: None,
            html_body: None,
            inline_attachments: vec![],
            draft_id: None,
            reply_to_id: None,
            in_reply_to: Some("parent@example.test".into()),
            references: vec!["root@example.test".into(), "parent@example.test".into()],
            attachments: vec![OutgoingAttachment {
                name: "交接.txt".into(),
                mime_type: Some("text/plain".into()),
                bytes_base64: "YWJj".into(),
            }],
        };
        let files = crate::smtp::prepare_files(&mail).unwrap();
        let (header, body) = crate::smtp::local_copy(&account, &mail, &files, None);
        let id = db
            .save_outgoing(&mail, &header, &body, &files.bytes, true)
            .unwrap();
        let draft = db.draft(id).unwrap();
        assert_eq!(draft.bcc, "bcc@example.test");
        assert_eq!(draft.attachments[0].bytes_base64, "YWJj");
        let message = crate::smtp::build(&account, &mail, &files).unwrap();
        assert_eq!(message.envelope().to().len(), 3);
        let wire = message.formatted();
        assert!(!String::from_utf8_lossy(&wire).contains("bcc@example.test"));
        let (header, body) = crate::smtp::local_copy(&account, &mail, &files, Some(&wire));
        assert_eq!(header.in_reply_to.as_deref(), Some("parent@example.test"));
        assert_eq!(header.references.len(), 2);
        assert_eq!(parse::attachment(&wire, 0).unwrap(), b"abc");
        mail.draft_id = Some(id);
        assert_eq!(
            db.save_outgoing(&mail, &header, &body, &files.bytes, false)
                .unwrap(),
            id
        );
        assert!(db.draft(id).is_err());
        assert_eq!(db.list(None, Some("sent"), 20, 0).unwrap()[0].id, id);
        mail.draft_id = None;
        let id = db
            .save_outgoing(&mail, &header, &body, &files.bytes, true)
            .unwrap();
        db.remove_draft(id).unwrap();
        assert!(db.body(id, false).is_err());
    }

    #[test]
    fn rich_draft_round_trip_and_related_mime() {
        use mail_parser::{MessageParser, MimeHeaders, PartType};
        let db = Database::initialize(Connection::open_in_memory().unwrap()).unwrap();
        let account = account();
        db.save_account(&account).unwrap();
        let html = "<p>截图在此：</p><img src=\"cid:screenshot@mailhub.test\">";
        let mut mail: OutgoingMail = serde_json::from_value(serde_json::json!({
            "accountId": "account",
            "to": "to@example.test",
            "html": "<p>旧字段</p>",
            "htmlBody": html,
            "inlineAttachments": [{
                "cid": "screenshot@mailhub.test",
                "name": "截图.png",
                "mimeType": "image/png",
                "bytesBase64": "YWJj"
            }]
        }))
        .unwrap();
        let files = crate::smtp::prepare_files(&mail).unwrap();
        let (header, body) = crate::smtp::local_copy(&account, &mail, &files, None);
        let id = db
            .save_outgoing(&mail, &header, &body, &files.bytes, true)
            .unwrap();
        let draft = db.draft(id).unwrap();
        assert_eq!(draft.html_body.as_deref(), Some(html));
        assert_eq!(draft.html, mail.html);
        assert!(draft.attachments.is_empty());
        let inline = &draft.inline_attachments[0];
        assert_eq!(inline.cid, "screenshot@mailhub.test");
        assert_eq!(inline.file.mime_type.as_deref(), Some("image/png"));
        assert_eq!(inline.file.name, "截图.png");
        assert_eq!(inline.file.bytes_base64, "YWJj");
        let wire = crate::smtp::build(&account, &draft, &files)
            .unwrap()
            .formatted();
        let wire = MessageParser::default().parse(&wire).unwrap();
        let PartType::Multipart(alternative) = &wire.parts[0].body else {
            panic!("expected multipart/alternative");
        };
        assert!(wire.parts[0].is_content_type("multipart", "alternative"));
        let [plain, related] = alternative.as_slice() else {
            panic!("expected two alternatives")
        };
        assert!(
            matches!(&wire.parts[*plain as usize].body, PartType::Text(text) if text.contains("截图在此"))
        );
        let part = &wire.parts[*related as usize];
        assert!(part.is_content_type("multipart", "related"));
        assert_eq!(
            part.content_type().unwrap().attribute("type"),
            Some("text/html")
        );
        let PartType::Multipart(related) = &part.body else {
            panic!("expected HTML with related parts")
        };
        let [html_part, image_part] = related.as_slice() else {
            panic!("expected HTML and image")
        };
        assert!(
            matches!(&wire.parts[*html_part as usize].body, PartType::Html(text) if text.trim() == html)
        );
        let image = &wire.parts[*image_part as usize];
        assert!(image.is_content_type("image", "png"));
        assert_eq!(image.content_id(), Some("screenshot@mailhub.test"));
        assert_eq!(image.contents(), b"abc");

        mail.inline_attachments
            .push(mail.inline_attachments[0].clone());
        assert!(crate::smtp::prepare_files(&mail).is_err());
        mail.inline_attachments.clear();
        mail.draft_id = Some(id);
        let files = crate::smtp::prepare_files(&mail).unwrap();
        let (header, body) = crate::smtp::local_copy(&account, &mail, &files, None);
        db.save_outgoing(&mail, &header, &body, &files.bytes, true)
            .unwrap();
        assert!(db.draft(id).unwrap().inline_attachments.is_empty());
    }

    #[test]
    fn pages_and_sidebar_counts_follow_effective_folders() {
        let db = Database::initialize(Connection::open_in_memory().unwrap()).unwrap();
        let mut account = account();
        db.save_account(&account).unwrap();
        account.id = "empty".into();
        account.email = "empty@example.test".into();
        db.save_account(&account).unwrap();
        db.lock()
            .unwrap()
            .execute_batch(
                "INSERT INTO messages(account_id, local_role, thread_key, sender, sender_email,
                                  subject, sent_at, unread, starred, snoozed_until, local_archive)
             VALUES
                ('account','inbox','t','A','a@example.com','预算报告',20,1,1,NULL,0),
                ('account','inbox','t','A','a@example.com','预算报告',20,0,0,NULL,0),
                ('account','inbox','t','A','a@example.com','预算报告',10,1,0,unixepoch()+120,0),
                ('account','inbox','t','A','a@example.com','归档邮件',5,1,1,NULL,1),
                ('account','trash','t','A','a@example.com','删除邮件',5,1,1,NULL,0);",
            )
            .unwrap();
        let first = db
            .message_page(None, Some("inbox"), "预算报告", 1, 0)
            .unwrap();
        let second = db
            .message_page(None, Some("inbox"), "预算报告", 1, 1)
            .unwrap();
        let empty = db
            .message_page(None, Some("inbox"), "预算报告", 1, 20)
            .unwrap();
        assert_eq!(first.total, 2);
        assert!(first.has_more);
        assert_eq!(second.total, 2);
        assert!(!second.has_more && !empty.has_more);
        assert!(empty.items.is_empty());
        assert_eq!(empty.total, 2);
        assert!(first.items[0].id > second.items[0].id);
        assert!(db
            .message_page(Some("empty"), None, "", 20, 0)
            .unwrap()
            .items
            .is_empty());
        let counts = db.sidebar_counts().unwrap();
        assert_eq!(counts.account_unread["account"], 1);
        assert_eq!(counts.account_unread["empty"], 0);
        assert_eq!(counts.unread_total, 4);
        for role in SIDEBAR_ROLES {
            assert_eq!(
                counts.folders[*role].total as usize,
                db.list(None, Some(role), 50, 0).unwrap().len()
            );
        }
        assert_eq!(
            counts.folders["starred"],
            FolderCount {
                total: 2,
                unread: 2
            }
        );
        assert_eq!(counts.folders["snoozed"].unread, 1);
        assert_eq!(counts.folders["archive"].unread, 1);
    }

    #[test]
    fn existing_database_keeps_settings_and_gets_partial_preferences() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO settings VALUES ('proxy_url', 'system');
             CREATE TABLE attachments (id INTEGER);
             CREATE TABLE messages (unread INTEGER);
             PRAGMA user_version=2;",
            )
            .unwrap();
        let db = Database::initialize(connection).unwrap();
        assert_eq!(db.setting("proxy_url").unwrap().as_deref(), Some("system"));
        assert_eq!(db.app_preferences().unwrap(), AppPreferences::default());
        db.save_app_preferences(AppPreferencesUpdate {
            close_to_tray: Some(true),
            ..Default::default()
        })
        .unwrap();
        let updated = db
            .save_app_preferences(AppPreferencesUpdate {
                notifications_enabled: Some(false),
                ..Default::default()
            })
            .unwrap();
        assert!(updated.close_to_tray);
        assert!(!updated.notifications_enabled);
        assert_eq!(db.app_preferences().unwrap(), updated);
    }
}
