//! Per-account sync, cached message access, and one optional IDLE connection per account.

use crate::{
    core::Core,
    db::{CachedRemote, IngestedHeader},
    error::{Error, Result},
    imap,
    model::{Account, MessageBody, MessageThread, NewMailEvent, SyncResult, SyncStatus},
    parse,
    proxy::Route,
    store::Secret,
};
use std::time::Duration;
#[cfg(desktop)]
use std::{collections::HashMap, sync::Arc, time::Instant};
use tauri::{AppHandle, Emitter};
#[cfg(desktop)]
use tokio::task::JoinHandle;

#[cfg(mobile)]
mod mobile;
#[cfg(mobile)]
pub use mobile::{run_incremental, MobileSync, MobileSyncResult};

pub const STATUS_EVENT: &str = "mailhub://sync-status";
pub const NEW_MAIL_EVENT: &str = "mailhub://new-mail";
pub const MESSAGES_CHANGED_EVENT: &str = "mailhub://messages-changed";
const HEADERS: usize = 60;
const WARM_BODY_BYTES: u32 = 768 * 1024;
const BODY_CACHE_PER_SYNC: usize = 60;

pub fn messages_changed(app: &AppHandle) {
    #[cfg(desktop)]
    crate::tray::refresh(app);
    let _ = app.emit(MESSAGES_CHANGED_EVENT, ());
}

#[derive(Default)]
struct NewMessages {
    ids: Vec<i64>,
    #[cfg(any(desktop, test))]
    audible_ids: Vec<i64>,
}

impl NewMessages {
    fn record(&mut self, header: &IngestedHeader) {
        if header.is_new {
            self.ids.push(header.cached.id);
            #[cfg(any(desktop, test))]
            if !header.mute_notification {
                self.audible_ids.push(header.cached.id);
            }
        }
    }
}

fn publish_new_mail(app: &AppHandle, _core: &Core, account_id: &str, messages: NewMessages) {
    if messages.ids.is_empty() {
        return;
    }
    #[cfg(desktop)]
    crate::tray::notify_new_mail(app, _core, &messages.audible_ids);
    let _ = app.emit(
        NEW_MAIL_EVENT,
        NewMailEvent {
            account_id: account_id.to_owned(),
            message_ids: messages.ids,
        },
    );
}

fn emit_status(
    app: &AppHandle,
    account_id: &str,
    phase: &'static str,
    folder: Option<&str>,
    processed: usize,
    total: usize,
    new_messages: usize,
    error: Option<String>,
) {
    let _ = app.emit(
        STATUS_EVENT,
        SyncStatus {
            account_id: account_id.into(),
            phase,
            folder: folder.map(str::to_owned),
            processed,
            total,
            new_messages,
            error,
        },
    );
}

pub async fn open_imap(core: &Core, account: &Account, route: &Route) -> Result<imap::Session> {
    let secret = core.secret(account, route).await?;
    match imap::connect(&account.config, &secret, route).await {
        Ok((session, _)) => Ok(session),
        Err(Error::Auth(_)) if matches!(secret, Secret::OAuth(_)) => {
            core.forget_access(&account.id)?;
            let secret = core.secret(account, route).await?;
            Ok(imap::connect(&account.config, &secret, route).await?.0)
        }
        Err(error) => Err(error),
    }
}

async fn warm_bodies(
    core: &Core,
    session: &mut imap::Session,
    candidates: impl IntoIterator<Item = CachedRemote>,
    budget: &mut usize,
) -> Result<()> {
    let mut warm: Vec<_> = candidates
        .into_iter()
        .filter(|row| !row.body_cached && (1..=WARM_BODY_BYTES).contains(&row.wire_size))
        .collect();
    warm.sort_unstable_by_key(|row| std::cmp::Reverse(row.uid));
    warm.truncate(*budget);
    // Bound each response by both count and size, even when a server reports incorrect sizes.
    for batch in warm.chunks(8) {
        let uids = batch.iter().map(|row| row.uid).collect::<Vec<_>>();
        let responses = imap::fetch_raw_batch(session, &uids, WARM_BODY_BYTES).await?;
        let parsed = tokio::task::spawn_blocking(move || {
            responses
                .into_iter()
                .filter_map(|(uid, raw)| {
                    // If parsing fails entirely, leave the row available by header and allow explicit retries.
                    parse::parse_body(&raw).ok().map(|body| (uid, body))
                })
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|_| Error::invalid("邮件解析中断"))?;
        for (uid, body) in parsed {
            if let Some(row) = batch.iter().find(|row| row.uid == uid) {
                core.db.store_body(row.id, &body)?;
            }
        }
        *budget -= batch.len();
    }
    Ok(())
}

async fn sync_connection(
    app: &AppHandle,
    core: &Core,
    account: &Account,
    new_mail: &mut NewMessages,
    full: bool,
) -> Result<()> {
    let route = core.route(&account.config)?;
    let mut session = open_imap(core, account, &route).await?;
    let folders = if full {
        let remote = imap::list_folders(&mut session).await?;
        core.db.reconcile_folders(&account.id, &remote)?
    } else {
        core.db
            .folders(&account.id)?
            .into_iter()
            .filter(|folder| folder.role == "inbox")
            .collect()
    };
    let mut body_budget = BODY_CACHE_PER_SYNC;
    let mut first_error = None;
    for mut folder in folders {
        let result = imap::select(&mut session, &folder.path, true).await;
        let validity = match result {
            Ok(value) => value,
            Err(error) if folder.role != "inbox" && matches!(error, Error::Invalid(_)) => {
                first_error.get_or_insert(error);
                continue;
            }
            Err(error) => return Err(error),
        };
        core.db.set_uid_validity(&mut folder, validity)?;
        let current = imap::uids(&mut session, "UNDELETED").await?;
        let max_uid = current.iter().max().copied().unwrap_or(0);
        let mut cached = core.db.reconcile_uids(folder.id, &current)?;
        let mut pending: Vec<_> = current
            .iter()
            .copied()
            .filter(|uid| !cached.contains_key(uid))
            .collect();
        pending.sort_unstable_by(|a, b| b.cmp(a));
        let total = pending.len();
        let mut processed = 0;
        emit_status(
            app,
            &account.id,
            "syncing",
            Some(&folder.name),
            0,
            total,
            new_mail.ids.len(),
            None,
        );
        // Existing headers do not need to be re-downloaded to pick up server-side read/star changes.
        let mut known: Vec<_> = cached.keys().copied().collect();
        known.sort_unstable();
        for batch in known.chunks(1024) {
            core.db
                .update_remote_flags(folder.id, &imap::fetch_flags(&mut session, batch).await?)?;
        }
        for batch in pending.chunks(HEADERS) {
            let headers = imap::fetch_headers(&mut session, batch).await?;
            for row in core.db.add_remote_headers(&folder, &headers)? {
                if folder.role == "inbox"
                    && folder
                        .last_synced_uid
                        .is_some_and(|uid| row.cached.uid > uid)
                {
                    new_mail.record(&row);
                }
                cached.insert(row.cached.uid, row.cached);
            }
            processed += batch.len();
            emit_status(
                app,
                &account.id,
                "syncing",
                Some(&folder.name),
                processed,
                total,
                new_mail.ids.len(),
                None,
            );
            // Do not burst hundreds of FETCH requests into rate limited providers.
            tokio::time::sleep(Duration::from_millis(75)).await;
        }
        warm_bodies(core, &mut session, cached.into_values(), &mut body_budget).await?;
        core.db.record_synced_uid(folder.id, max_uid)?;
    }
    imap::logout(&mut session).await;
    first_error.map_or(Ok(()), Err)
}

pub async fn run(app: &AppHandle, core: &Core, id: &str) -> SyncResult {
    run_mode(app, core, id, true).await
}

async fn run_mode(app: &AppHandle, core: &Core, id: &str, full: bool) -> SyncResult {
    let mut new_mail = NewMessages::default();
    let result = async {
        let email = core.db.account(id)?.email;
        let gate = core.gate(&email)?;
        let _guard = gate.lock().await;
        let mut account = core.db.account(id)?;
        emit_status(app, id, "syncing", None, 0, 0, 0, None);
        let result = async {
            for delay in [1, 3, 0] {
                match sync_connection(app, core, &account, &mut new_mail, full).await {
                    Err(error) if delay > 0 && error.retryable() => {
                        emit_status(
                            app,
                            id,
                            "retrying",
                            None,
                            0,
                            0,
                            new_mail.ids.len(),
                            Some(error.to_string()),
                        );
                        tokio::time::sleep(Duration::from_secs(delay)).await;
                    }
                    result => return result,
                }
            }
            unreachable!("the final attempt always returns")
        }
        .await;
        let status = match &result {
            Ok(_) => "ok",
            Err(Error::Auth(_)) => "auth_error",
            Err(_) => &account.status,
        };
        if account.status != status {
            account.status = status.into();
            core.db.save_account(&account)?;
        }
        result
    }
    .await;
    let new_messages = new_mail.ids.len();
    publish_new_mail(app, core, id, new_mail);
    messages_changed(app);
    let phase = match &result {
        Ok(_) => "done",
        Err(Error::Auth(_)) => "auth_error",
        Err(_) => "error",
    };
    let error = result.err().map(|error| error.to_string());
    emit_status(app, id, phase, None, 0, 0, new_messages, error.clone());
    SyncResult {
        account_id: id.to_owned(),
        new_messages,
        error,
    }
}

pub async fn run_all(app: &AppHandle, core: &Core) -> Result<Vec<SyncResult>> {
    use futures_util::{stream, StreamExt};
    let accounts = core.db.accounts()?;
    Ok(stream::iter(accounts)
        .map(|account| async move { run(app, core, &account.id).await })
        .buffer_unordered(4)
        .collect()
        .await)
}

async fn get_raw(core: &Core, id: i64) -> Result<Vec<u8>> {
    let initial = core.db.location(id)?;
    let gate = core.gate(&core.db.account(&initial.account_id)?.email)?;
    let _guard = gate.lock().await;
    let location = core.db.location(id)?;
    let (folder, uid) = location
        .folder
        .zip(location.uid)
        .ok_or_else(|| Error::invalid("邮件尚未分配服务器位置，请同步后重试"))?;
    let account = core.db.account(&location.account_id)?;
    let route = core.route(&account.config)?;
    let mut session = open_imap(core, &account, &route).await?;
    let result = imap::read_raw(&mut session, &folder, uid, location.wire_size).await;
    imap::logout(&mut session).await;
    result
}

pub async fn body(core: &Core, id: i64, allow_remote_images: bool) -> Result<MessageBody> {
    let cached = core.db.body(id, allow_remote_images)?;
    if cached.summary.body_cached {
        return Ok(cached);
    }
    let raw = get_raw(core, id).await?;
    let parsed = tokio::task::spawn_blocking(move || parse::parse_body(&raw))
        .await
        .map_err(|_| Error::invalid("邮件解析中断"))??;
    core.db.store_body(id, &parsed)?;
    core.db.body(id, allow_remote_images)
}

pub async fn thread(core: &Core, id: i64, allow_remote_images: bool) -> Result<MessageThread> {
    let selected = body(core, id, allow_remote_images).await?;
    let mut related = Vec::new();
    for summary in core.db.related(&selected.summary)? {
        // Read the selected message immediately. Previously uncached siblings retain the header until explicitly opened.
        related.push(core.db.body(summary.id, allow_remote_images)?);
    }
    Ok(MessageThread { selected, related })
}

pub async fn attachment(
    core: &Core,
    id: i64,
    index: usize,
) -> Result<(crate::model::AttachmentMeta, Vec<u8>)> {
    if let Some((meta, Some(bytes))) = core.db.attachment(id, index)? {
        return Ok((meta, bytes));
    }
    let raw = get_raw(core, id).await?;
    let (parsed, bytes) = tokio::task::spawn_blocking(move || {
        Ok::<_, Error>((parse::parse_body(&raw)?, parse::attachment(&raw, index)?))
    })
    .await
    .map_err(|_| Error::invalid("附件解析中断"))??;
    let meta = parsed
        .attachments
        .get(index)
        .ok_or_else(|| Error::invalid("找不到此附件"))?
        .clone();
    core.db.store_body(id, &parsed)?;
    core.db.store_attachment(id, index, &bytes)?;
    Ok((meta, bytes))
}

#[cfg(desktop)]
async fn idle_once(core: &Core, id: &str) -> Result<()> {
    let account = core.db.account(id)?;
    let gate = core.gate(&account.email)?;
    let session = {
        let _guard = gate.lock().await;
        let account = core.db.account(id)?;
        open_imap(core, &account, &core.route(&account.config)?).await?
    };
    // The single background IDLE socket is separate from the serialized foreground socket.
    imap::idle(session).await
}

#[cfg(desktop)]
async fn supervise_account(app: AppHandle, core: Arc<Core>, id: String) {
    let mut last_full: Option<Instant> = None;
    loop {
        if core.db.account(&id).is_err() {
            return;
        }
        let full = last_full.is_none_or(|time| time.elapsed() >= Duration::from_secs(15 * 60));
        let result = run_mode(&app, &core, &id, full).await;
        if result.error.is_some() {
            tokio::time::sleep(Duration::from_secs(180)).await;
        } else {
            if full {
                last_full = Some(Instant::now());
            }
            if idle_once(&core, &id).await.is_err() {
                tokio::time::sleep(Duration::from_secs(90)).await;
            }
        }
    }
}

#[cfg(desktop)]
pub async fn background(app: AppHandle, core: Arc<Core>) {
    let mut workers: HashMap<String, JoinHandle<()>> = HashMap::new();
    loop {
        if let Ok(accounts) = core.db.accounts() {
            workers.retain(|id, worker| {
                if accounts.iter().any(|account| account.id == *id) && !worker.is_finished() {
                    return true;
                }
                worker.abort();
                false
            });
            for account in accounts {
                workers.entry(account.id.clone()).or_insert_with(|| {
                    tokio::spawn(supervise_account(app.clone(), core.clone(), account.id))
                });
            }
        }
        tokio::time::sleep(Duration::from_secs(12)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_mail_remains_in_the_event_but_not_in_the_system_notification() {
        let header = |id, is_new, mute_notification| IngestedHeader {
            cached: CachedRemote {
                uid: id as u32,
                id,
                wire_size: 42,
                body_cached: false,
            },
            is_new,
            mute_notification,
        };
        let mut batch = NewMessages::default();
        batch.record(&header(1, true, true));
        assert_eq!(batch.ids, [1]);
        assert!(batch.audible_ids.is_empty());
        batch.record(&header(2, true, false));
        batch.record(&header(3, false, false));
        batch.record(&header(4, true, false));
        assert_eq!(batch.ids, [1, 2, 4]);
        assert_eq!(batch.audible_ids, [2, 4]);
    }
}
