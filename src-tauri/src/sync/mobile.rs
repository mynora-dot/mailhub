use super::{emit_status, messages_changed, open_imap, publish_new_mail, NewMessages, HEADERS};
use crate::{
    core::Core,
    error::{Error, Result},
    imap,
    model::Account,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::AppHandle;
use tokio::sync::Notify;

const MIN_INTERVAL: Duration = Duration::from_secs(15);
const TIME_BUDGET: Duration = Duration::from_secs(20);
const UID_WINDOW: u32 = 128;

#[derive(Default)]
pub struct MobileSync(Mutex<Jobs>);

#[derive(Default)]
struct Jobs {
    active: Option<(String, Arc<Notify>)>,
    started: HashMap<String, Instant>,
}

struct Job<'a> {
    owner: &'a MobileSync,
    cancel: Arc<Notify>,
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        if let Ok(mut jobs) = self.owner.0.lock() {
            jobs.active = None;
        }
    }
}

impl MobileSync {
    fn begin(&self, account_id: &str) -> Result<Job<'_>> {
        let mut jobs = self
            .0
            .lock()
            .map_err(|_| Error::invalid("移动同步暂不可用"))?;
        if jobs.active.is_some() {
            return Err(Error::invalid("已有移动同步任务正在运行"));
        }
        jobs.started
            .retain(|_, started| started.elapsed() < MIN_INTERVAL);
        if jobs.started.contains_key(account_id) {
            return Err(Error::invalid("此账号刚刚已同步，请稍后再试"));
        }
        let cancel = Arc::new(Notify::new());
        jobs.active = Some((account_id.to_owned(), cancel.clone()));
        jobs.started.insert(account_id.to_owned(), Instant::now());
        Ok(Job {
            owner: self,
            cancel,
        })
    }

    pub fn cancel(&self, account_id: &str) -> Result<bool> {
        let jobs = self
            .0
            .lock()
            .map_err(|_| Error::invalid("移动同步暂不可用"))?;
        if let Some((id, cancel)) = &jobs.active {
            if id == account_id {
                cancel.notify_one();
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileSyncResult {
    account_id: String,
    new_messages: usize,
    processed: usize,
    has_more: bool,
    cancelled: bool,
    error: Option<String>,
}

#[derive(Default)]
struct Progress {
    new_mail: NewMessages,
    processed: usize,
    has_more: bool,
}

pub async fn run_incremental(app: &AppHandle, core: &Core, id: &str) -> Result<MobileSyncResult> {
    let account = core.db.account(id)?;
    let gate = core.gate(&account.email)?;
    let _guard = gate
        .try_lock()
        .map_err(|_| Error::invalid("此账号正在执行另一项操作，请稍后再同步"))?;
    let job = core.mobile_sync.begin(id)?;
    let mut account = core.db.account(id)?;
    let mut progress = Progress::default();
    emit_status(app, id, "syncing", None, 0, 0, 0, None);
    let result = tokio::select! {
        biased;
        _ = job.cancel.notified() => None,
        result = tokio::time::timeout(TIME_BUDGET, fetch_inbox(core, &account, &mut progress)) =>
            Some(result.unwrap_or(Err(Error::Timeout("移动端增量同步")))),
    };
    let phase = match &result {
        Some(Err(Error::Auth(_))) => "auth_error",
        Some(Err(_)) => "error",
        Some(Ok(())) => "done",
        None => "cancelled",
    };
    let status = match &result {
        Some(Err(Error::Auth(_))) => "auth_error",
        Some(Ok(())) => "ok",
        _ => &account.status,
    };
    let cancelled = result.is_none();
    let mut error = result
        .and_then(|result| result.err())
        .map(|e| e.to_string());
    if account.status != status {
        account.status = status.into();
        if let Err(db_error) = core.db.save_account(&account) {
            error.get_or_insert_with(|| db_error.to_string());
        }
    }
    let new_messages = progress.new_mail.ids.len();
    publish_new_mail(app, core, id, progress.new_mail);
    messages_changed(app);
    emit_status(app, id, phase, None, 0, 0, new_messages, error.clone());
    Ok(MobileSyncResult {
        account_id: id.to_owned(),
        new_messages,
        processed: progress.processed,
        has_more: progress.has_more,
        cancelled,
        error,
    })
}

async fn fetch_inbox(core: &Core, account: &Account, progress: &mut Progress) -> Result<()> {
    let route = core.route(&account.config)?;
    let mut folder = core.db.ensure_inbox(&account.id)?;
    let mut session = open_imap(core, account, &route).await?;
    let (validity, highest) = imap::mobile_inbox(&mut session, &folder.path).await?;
    core.db.set_uid_validity(&mut folder, validity)?;
    let start = folder
        .last_synced_uid
        .map_or(highest.saturating_sub(UID_WINDOW - 1).max(1), |uid| {
            uid.saturating_add(1)
        });
    if start <= highest {
        let end = start.saturating_add(UID_WINDOW - 1).min(highest);
        let mut pending = imap::uids(&mut session, &format!("UNDELETED UID {start}:{end}")).await?;
        let cached = core.db.cached_uids_in_range(folder.id, start, end)?;
        pending.retain(|uid| (start..=end).contains(uid) && !cached.contains(uid));
        let mut pending: Vec<_> = pending.into_iter().collect();
        pending.sort_unstable();
        progress.has_more = true;
        for batch in pending.chunks(HEADERS) {
            let headers = imap::fetch_mobile_headers(&mut session, batch).await?;
            if headers.len() != batch.len() {
                return Err(Error::invalid("收件箱在同步期间有变动，请再次同步"));
            }
            let inserted = core.db.add_remote_headers(&folder, &headers)?;
            if folder.last_synced_uid.is_some() {
                for message in &inserted {
                    progress.new_mail.record(message);
                }
            }
            progress.processed += inserted.len();
        }
        core.db.record_synced_uid(folder.id, end)?;
        progress.has_more = end < highest;
    } else if folder.last_synced_uid.is_none() {
        core.db.record_synced_uid(folder.id, 0)?;
    }
    imap::logout(&mut session).await;
    Ok(())
}
