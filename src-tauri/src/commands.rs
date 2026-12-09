use crate::{
    ai, autoconfig,
    core::{Core, PreparedCredential},
    db,
    error::{Error, Result},
    imap,
    model::*,
    oauth, proxy, rules, smtp,
    store::{Secret, Slot},
    sync,
};
use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tauri::{AppHandle, Manager, State};
use tokio::io::AsyncWriteExt;

type AppCore<'a> = State<'a, Arc<Core>>;
type Ipc<T> = std::result::Result<T, String>;

fn ipc<T>(result: Result<T>) -> Ipc<T> {
    result.map_err(|error| error.to_string())
}

#[tauri::command]
pub fn health_check() -> &'static str {
    "mailhub-core-ready"
}

#[tauri::command]
pub fn list_provider_presets() -> Vec<ProviderPreset> {
    autoconfig::builtin_presets()
}

#[tauri::command]
pub async fn detect_provider(email: String) -> ProviderPreset {
    autoconfig::discover(&email).await
}

fn validate_config(config: &mut ConnectionConfig) -> Result<()> {
    let (user, domain) = autoconfig::split_email(&config.email)
        .ok_or_else(|| Error::invalid("请输入有效的邮箱地址"))?;
    config.email = format!("{user}@{domain}");
    if config.email.parse::<lettre::Address>().is_err()
        || config.imap_port == 0
        || config.smtp_port == 0
    {
        return Err(Error::invalid("邮箱地址或服务器端口无效"));
    }
    config.imap_host = proxy::validated_host(&config.imap_host)?;
    config.smtp_host = proxy::validated_host(&config.smtp_host)?;
    for name in [&config.imap_username, &config.smtp_username]
        .into_iter()
        .flatten()
    {
        if name.trim().is_empty() || name.chars().any(char::is_control) || name.len() > 320 {
            return Err(Error::invalid("邮箱登录用户名无效"));
        }
    }
    config.requires_imap_id = imap::requires_id(config);
    if config.auth_type == AuthType::Oauth2 {
        let provider = config
            .oauth_provider
            .or_else(|| match config.imap_host.as_str() {
                "imap.gmail.com" => Some(OAuthProvider::Gmail),
                "outlook.office365.com" => Some(OAuthProvider::Outlook),
                _ => None,
            })
            .ok_or_else(|| Error::invalid("请选择受支持的 OAuth 服务商"))?;
        let trusted = match provider {
            OAuthProvider::Gmail => {
                config.imap_host == "imap.gmail.com" && config.smtp_host == "smtp.gmail.com"
            }
            OAuthProvider::Outlook => {
                config.imap_host == "outlook.office365.com"
                    && matches!(
                        config.smtp_host.as_str(),
                        "smtp.office365.com" | "smtp-mail.outlook.com"
                    )
            }
        };
        if !trusted {
            return Err(Error::invalid(
                "OAuth 凭据只能发送到对应服务商的官方 IMAP/SMTP 服务器",
            ));
        }
        config.oauth_provider = Some(provider);
    } else {
        config.oauth_provider = None;
    }
    Ok(())
}

async fn verify_connection(
    app: &AppHandle,
    config: &ConnectionConfig,
    password: Option<String>,
    route: &proxy::Route,
) -> Result<(PreparedCredential, bool)> {
    let (credential, secret) = match config.oauth_provider {
        Some(provider) => {
            let tokens = oauth::authorize(app, provider, &config.email, route).await?;
            let secret = Secret::OAuth(tokens.access.value.clone());
            (PreparedCredential::OAuth(tokens), secret)
        }
        None => {
            let password = password
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| Error::invalid("请输入邮箱授权码或密码"))?;
            if password.chars().any(char::is_control) {
                return Err(Error::invalid("邮箱凭据不能包含控制字符"));
            }
            let secret = Secret::Password(password.clone());
            (PreparedCredential::Password(password), secret)
        }
    };
    let sent = imap::check(config, &secret, route).await?;
    smtp::check(config, &secret, route).await?;
    Ok((credential, sent))
}

#[tauri::command]
pub async fn test_account_connection(
    app: AppHandle,
    core: AppCore<'_>,
    req: ConnectionTestRequest,
) -> Ipc<ConnectionTestResult> {
    ipc(async {
        let mut config = req.config;
        validate_config(&mut config)?;
        let gate = core.gate(&config.email)?;
        let _guard = gate.lock().await;
        let route = core.route(&config)?;
        let (credential, sent) = verify_connection(&app, &config, req.password, &route).await?;
        let message = format!("已验证 {} 的 IMAP 与 SMTP 登录", config.email);
        let setup_id = if req.prepare_add {
            Some(core.inner().prepare(config, credential)?)
        } else {
            None
        };
        Ok(ConnectionTestResult {
            ok: true,
            message,
            rfc2971_id_sent: sent,
            setup_id,
        })
    }
    .await)
}

fn account_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) || name.chars().count() > 160 {
        return Err(Error::invalid("邮箱备注名称无效"));
    }
    Ok(name.into())
}

fn account_group(group: String) -> Result<String> {
    if !matches!(group.as_str(), "国内常用" | "工作企业邮" | "海外邮箱") {
        return Err(Error::invalid("邮箱分组无效"));
    }
    Ok(group)
}

fn account_color(color: String) -> Result<String> {
    if color.len() != 7
        || !color.starts_with('#')
        || !color[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Error::invalid("邮箱色标须使用六位十六进制颜色"));
    }
    Ok(color)
}

#[tauri::command]
pub async fn add_account(core: AppCore<'_>, req: NewAccount) -> Ipc<Account> {
    ipc(async {
        let setup = core.take_setup(&req.setup_id)?;
        let config = setup.config;
        let name = account_name(&req.name)?;
        let group = account_group(req.group)?;
        let color = account_color(req.color)?;
        let _identity = core.identity_lock.lock().await;
        let gate = core.gate(&config.email)?;
        let _guard = gate.lock().await;
        let previous = core.db.account_by_email(&config.email)?;
        let protocol = if config.auth_type == AuthType::Oauth2 {
            "OAuth2 PKCE"
        } else if config.requires_imap_id {
            "IMAP (RFC2971 ID)"
        } else if config.auth_type == AuthType::AuthCode {
            "IMAP + 授权码"
        } else {
            "IMAP + TLS"
        };
        let account = Account {
            id: previous
                .as_ref()
                .map(|value| value.id.clone())
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            name,
            email: config.email.clone(),
            color,
            group,
            protocol: protocol.into(),
            status: "ok".into(),
            use_proxy: config.use_proxy,
            config,
        };
        core.persist_account(&account, setup.credential).await?;
        if let Some(previous) = previous {
            if previous.config.auth_type != account.config.auth_type {
                let obsolete = if account.config.auth_type == AuthType::Oauth2 {
                    Slot::Password
                } else {
                    Slot::RefreshToken
                };
                core.vault.remove(&account.id, obsolete).await?;
            }
        }
        Ok(account)
    }
    .await)
}

async fn renew_account<Verify, Persist>(
    core: &Core,
    account_id: &str,
    verify: impl FnOnce(ConnectionConfig, proxy::Route) -> Verify,
    persist: impl FnOnce(Account, PreparedCredential) -> Persist,
) -> Result<Account>
where
    Verify: Future<Output = Result<PreparedCredential>>,
    Persist: Future<Output = Result<()>>,
{
    let gate = core.gate(&core.db.account(account_id)?.email)?;
    let _guard = gate.lock().await;
    let mut account = core.db.account(account_id)?;
    validate_config(&mut account.config)?;
    let route = core.route(&account.config)?;
    let credential = verify(account.config.clone(), route).await?;
    account.status = "ok".into();
    persist(account.clone(), credential).await?;
    Ok(account)
}

#[tauri::command]
pub async fn reauth_account(
    app: AppHandle,
    core: AppCore<'_>,
    account_id: String,
    password: Option<String>,
) -> Ipc<Account> {
    ipc(async {
        let engine = core.inner();
        let account = renew_account(
            engine,
            &account_id,
            |config, route| {
                let app = &app;
                async move {
                    verify_connection(app, &config, password, &route)
                        .await
                        .map(|(credential, _)| credential)
                }
            },
            |account, credential| async move { engine.persist_account(&account, credential).await },
        )
        .await?;
        let engine = engine.clone();
        tauri::async_runtime::spawn(async move {
            sync::run(&app, &engine, &account_id).await;
        });
        Ok(account)
    }
    .await)
}

async fn change_account(core: &Core, id: &str, req: AccountUpdate) -> Result<Account> {
    let gate = core.gate(&core.db.account(id)?.email)?;
    let _guard = gate.lock().await;
    let mut account = core.db.account(id)?;
    if let Some(name) = req.name {
        account.name = account_name(&name)?;
    }
    if let Some(color) = req.color {
        account.color = account_color(color)?;
    }
    if let Some(group) = req.group {
        account.group = account_group(group)?;
    }
    if let Some(enabled) = req.use_proxy {
        account.use_proxy = enabled;
        account.config.use_proxy = enabled;
        core.route(&account.config)?;
    }
    core.db.save_account(&account)?;
    Ok(account)
}

#[tauri::command]
pub async fn update_account(
    core: AppCore<'_>,
    account_id: String,
    req: AccountUpdate,
) -> Ipc<Account> {
    ipc(change_account(&core, &account_id, req).await)
}

#[tauri::command]
pub fn list_accounts(core: AppCore<'_>) -> Ipc<Vec<Account>> {
    ipc(core.db.accounts())
}

#[tauri::command]
pub async fn remove_account(app: AppHandle, core: AppCore<'_>, account_id: String) -> Ipc<()> {
    let result = ipc(async {
        let _identity = core.identity_lock.lock().await;
        let gate = core.gate(&core.db.account(&account_id)?.email)?;
        let _guard = gate.lock().await;
        core.vault.remove(&account_id, Slot::Password).await?;
        core.vault.remove(&account_id, Slot::RefreshToken).await?;
        core.forget_access(&account_id)?;
        core.db.remove_account(&account_id)
    }
    .await);
    sync::messages_changed(&app);
    result
}

#[tauri::command]
pub fn get_proxy_url(core: AppCore<'_>) -> Ipc<String> {
    ipc(core.proxy_setting())
}

#[tauri::command]
pub fn set_proxy_url(core: AppCore<'_>, url: String) -> Ipc<()> {
    ipc((|| {
        let url = url.trim();
        proxy::validate_setting(url)?;
        core.db.set_setting("proxy_url", url)
    })())
}

#[tauri::command]
pub async fn set_account_proxy(
    core: AppCore<'_>,
    account_id: String,
    enabled: bool,
) -> Ipc<Account> {
    ipc(change_account(
        &core,
        &account_id,
        AccountUpdate {
            use_proxy: Some(enabled),
            ..AccountUpdate::default()
        },
    )
    .await)
}

#[tauri::command]
pub fn list_folders(core: AppCore<'_>, account_id: String) -> Ipc<Vec<Folder>> {
    ipc(core.db.folders(&account_id))
}

#[tauri::command]
pub fn list_messages(
    core: AppCore<'_>,
    account_id: Option<String>,
    folder: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> Ipc<Vec<MessageSummary>> {
    ipc(core.db.list(
        account_id.as_deref(),
        folder.as_deref(),
        limit.unwrap_or(250),
        offset.unwrap_or(0),
    ))
}

#[tauri::command]
pub fn search_emails(
    core: AppCore<'_>,
    query: String,
    account_id: Option<String>,
    folder: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> Ipc<Vec<MessageSummary>> {
    ipc(core.db.search(
        &query,
        account_id.as_deref(),
        folder.as_deref(),
        limit.unwrap_or(250),
        offset.unwrap_or(0),
    ))
}

#[tauri::command]
pub fn list_messages_paged(
    core: AppCore<'_>,
    account_id: Option<String>,
    folder: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> Ipc<PagedMessages> {
    search_emails_paged(core, String::new(), account_id, folder, limit, offset)
}

#[tauri::command]
pub fn search_emails_paged(
    core: AppCore<'_>,
    query: String,
    account_id: Option<String>,
    folder: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
) -> Ipc<PagedMessages> {
    ipc(core.db.message_page(
        account_id.as_deref(),
        folder.as_deref(),
        &query,
        limit.unwrap_or(250),
        offset.unwrap_or(0),
    ))
}

#[tauri::command]
pub fn get_sidebar_counts(core: AppCore<'_>) -> Ipc<SidebarCounts> {
    ipc(core.db.sidebar_counts())
}

#[tauri::command]
pub fn list_rules(core: AppCore<'_>) -> Ipc<Vec<rules::MailRule>> {
    ipc(core.db.list_rules())
}

#[tauri::command]
pub fn save_rule(core: AppCore<'_>, req: rules::SaveRule) -> Ipc<rules::MailRule> {
    ipc(core.db.save_rule(req))
}

#[tauri::command]
pub fn delete_rule(core: AppCore<'_>, rule_id: i64) -> Ipc<()> {
    ipc(core.db.delete_rule(rule_id))
}

#[tauri::command]
pub async fn apply_rules_now(
    app: AppHandle,
    core: AppCore<'_>,
    account_id: Option<String>,
) -> Ipc<rules::ApplyResult> {
    let core = core.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        ipc(core.db.apply_rules_now(account_id.as_deref()))
    })
    .await
    .map_err(|_| "应用邮件规则的任务已中断".to_owned())??;
    if result.changed > 0 {
        sync::messages_changed(&app);
    }
    Ok(result)
}

#[tauri::command]
pub fn get_app_preferences(core: AppCore<'_>) -> Ipc<AppPreferences> {
    ipc(core.db.app_preferences())
}

#[tauri::command]
pub fn save_app_preferences(core: AppCore<'_>, req: AppPreferencesUpdate) -> Ipc<AppPreferences> {
    ipc(core.db.save_app_preferences(req))
}

#[tauri::command]
pub async fn sync_account(
    app: AppHandle,
    core: AppCore<'_>,
    account_id: String,
) -> Ipc<SyncResult> {
    Ok(sync::run(&app, &core, &account_id).await)
}

#[tauri::command]
pub async fn sync_all_accounts(app: AppHandle, core: AppCore<'_>) -> Ipc<Vec<SyncResult>> {
    ipc(sync::run_all(&app, &core).await)
}

#[cfg(mobile)]
#[tauri::command]
pub async fn complete_mobile_oauth(app: AppHandle, callback_url: String) -> Ipc<()> {
    ipc(oauth::complete_mobile(&app, &callback_url).await)
}

#[cfg(mobile)]
#[tauri::command]
pub async fn sync_mobile_incremental(
    app: AppHandle,
    core: AppCore<'_>,
    account_id: String,
) -> Ipc<sync::MobileSyncResult> {
    ipc(sync::run_incremental(&app, &core, &account_id).await)
}

#[cfg(mobile)]
#[tauri::command]
pub fn cancel_mobile_sync(core: AppCore<'_>, account_id: String) -> Ipc<bool> {
    ipc(core.mobile_sync.cancel(&account_id))
}

#[tauri::command]
pub async fn fetch_message_body(
    core: AppCore<'_>,
    message_id: i64,
    allow_remote_images: Option<bool>,
) -> Ipc<MessageThread> {
    ipc(sync::thread(&core, message_id, allow_remote_images.unwrap_or(false)).await)
}

#[tauri::command]
pub fn get_message_headers(core: AppCore<'_>, message_id: i64) -> Ipc<String> {
    ipc(core.db.body(message_id, false).map(|body| body.raw_headers))
}

async fn set_flag(core: &Core, id: i64, starred: bool, value: bool) -> Result<()> {
    let old = core.db.location(id)?;
    let gate = core.gate(&core.db.account(&old.account_id)?.email)?;
    let _guard = gate.lock().await;
    let location = core.db.location(id)?;
    match (location.folder, location.uid) {
        (Some(folder), Some(uid)) => {
            let account = core.db.account(&location.account_id)?;
            let route = core.route(&account.config)?;
            let flag = if starred { "\\Flagged" } else { "\\Seen" };
            let attempt = || async {
                let mut session = sync::open_imap(core, &account, &route).await?;
                let result = imap::set_flag(&mut session, &folder, uid, flag, value).await;
                if result.is_ok() || result.as_ref().is_err_and(|error| !error.retryable()) {
                    imap::logout(&mut session).await;
                }
                result
            };
            let mut result = attempt().await;
            // Setting a flag to a known value is safe to retry after a dropped reply.
            if result.as_ref().is_err_and(|error| error.retryable()) {
                tokio::time::sleep(Duration::from_millis(400)).await;
                result = attempt().await;
            }
            result.map_err(|error| {
                if error.retryable() {
                    Error::invalid(format!("邮件标记未得到服务器确认，请同步后再试。{error}"))
                } else {
                    error
                }
            })?;
        }
        (Some(_), None) => return Err(Error::invalid("邮件尚未同步到目标文件夹，请同步后重试")),
        _ => (),
    }
    if starred {
        core.db.set_flag(id, None, Some(value))
    } else {
        core.db.set_flag(id, Some(!value), None)
    }
}

#[tauri::command]
pub async fn mark_read(app: AppHandle, core: AppCore<'_>, message_id: i64, read: bool) -> Ipc<()> {
    let result = ipc(set_flag(&core, message_id, false, read).await);
    if result.is_ok() {
        sync::messages_changed(&app);
    }
    result
}

#[tauri::command]
pub async fn toggle_star(
    app: AppHandle,
    core: AppCore<'_>,
    message_id: i64,
    starred: bool,
) -> Ipc<()> {
    ipc(set_flag(&core, message_id, true, starred).await)?;
    sync::messages_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn snooze_message(
    app: AppHandle,
    core: AppCore<'_>,
    message_id: i64,
    until: Option<i64>,
) -> Ipc<()> {
    if until.is_some_and(|value| value <= db::now()) {
        return Err("稍后处理时间必须在将来".into());
    }
    ipc(core.db.snooze(message_id, until))?;
    sync::messages_changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn move_message(
    app: AppHandle,
    core: AppCore<'_>,
    message_id: i64,
    target: String,
    folder_id: Option<i64>,
) -> Ipc<()> {
    let result = ipc(async {
        let initial = core.db.location(message_id)?;
        let gate = core.gate(&core.db.account(&initial.account_id)?.email)?;
        let _guard = gate.lock().await;
        let location = core.db.location(message_id)?;
        if target == "archive" && folder_id.is_none() {
            return core.db.archive(message_id, true);
        }
        if target == "inbox"
            && folder_id.is_none()
            && location
                .folder
                .as_ref()
                .is_some_and(|folder| folder.role == "inbox")
        {
            return core.db.archive(message_id, false);
        }
        let Some(source) = location.folder else {
            return if folder_id.is_none() && matches!(target.as_str(), "trash" | "sent" | "drafts")
            {
                core.db.move_local(message_id, &target)
            } else {
                Err(Error::invalid("此本地邮件没有可移动的服务器位置"))
            };
        };
        let uid = location
            .uid
            .ok_or_else(|| Error::invalid("邮件尚未分配服务器位置，请同步后重试"))?;
        let destination = core
            .db
            .folders(&location.account_id)?
            .into_iter()
            .find(|folder| folder_id.map_or_else(|| folder.role == target, |id| folder.id == id))
            .ok_or_else(|| Error::invalid("服务器没有可用的目标文件夹，请先同步账号"))?;
        if source.id == destination.id {
            return core.db.archive(message_id, false);
        }
        let account = core.db.account(&location.account_id)?;
        let mut session = sync::open_imap(&core, &account, &core.route(&account.config)?).await?;
        imap::move_message(&mut session, &source, uid, &destination).await?;
        imap::logout(&mut session).await;
        core.db
            .register_move(message_id, &destination)
            .map_err(|error| {
                Error::invalid(format!(
                    "服务器已移动邮件，本地记录未更新，请先同步。{error}"
                ))
            })
    }
    .await);
    // Re-read mailbox state even if a remote move succeeded but the local write failed.
    sync::messages_changed(&app);
    result
}

fn safe_filename(input: &str) -> String {
    let name: String = input.rsplit(['/', '\\']).next().unwrap_or_default().chars().take(140)
        .map(|character| if character.is_control() || matches!(character, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { '_' } else { character }).collect();
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() {
        return "attachment".into();
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((stem.starts_with("COM") || stem.starts_with("LPT"))
        && matches!(
            &stem[3..],
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        ))
    {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

async fn write_download(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    let path = Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(name);
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| format!(".{ext}"))
        .unwrap_or_default();
    for count in 0..1000 {
        let candidate = if count == 0 {
            dir.join(name)
        } else {
            dir.join(format!("{stem} ({count}){ext}"))
        };
        match tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
            .await
        {
            Ok(mut file) => {
                if let Err(error) = async {
                    file.write_all(bytes).await?;
                    file.flush().await
                }
                .await
                {
                    drop(file);
                    let _ = tokio::fs::remove_file(&candidate).await;
                    return Err(error.into());
                }
                return Ok(candidate);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err(Error::invalid("下载目录中有太多同名文件"))
}

#[tauri::command]
pub async fn download_attachment(
    app: AppHandle,
    core: AppCore<'_>,
    message_id: i64,
    attachment_index: usize,
) -> Ipc<DownloadedAttachment> {
    ipc(async {
        let (meta, bytes) = sync::attachment(&core, message_id, attachment_index).await?;
        let dir = app
            .path()
            .download_dir()
            .map_err(|_| Error::invalid("找不到系统下载目录"))?;
        tokio::fs::create_dir_all(&dir).await?;
        let path = write_download(&dir, &safe_filename(&meta.name), &bytes).await?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&meta.name)
            .to_owned();
        Ok(DownloadedAttachment {
            name,
            path: path.to_string_lossy().into_owned(),
        })
    }
    .await)
}

fn reply_headers(core: &Core, outgoing: &mut OutgoingMail) -> Result<()> {
    if let Some(id) = outgoing.reply_to_id {
        let parent = core.db.body(id, false)?.summary;
        if outgoing.in_reply_to.is_none() {
            outgoing.in_reply_to = parent.message_id.clone();
        }
        if outgoing.references.is_empty() {
            outgoing.references = parent.references;
            if outgoing.references.is_empty() {
                outgoing.references.extend(parent.in_reply_to);
            }
            if let Some(message_id) = parent.message_id {
                if !outgoing.references.contains(&message_id) {
                    outgoing.references.push(message_id);
                }
            }
            if outgoing.references.len() > 100 {
                outgoing.references.drain(1..outgoing.references.len() - 99);
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn save_draft(core: AppCore<'_>, mut req: OutgoingMail) -> Ipc<i64> {
    ipc(async {
        let account = core.db.account(&req.account_id)?;
        let gate = core.gate(&account.email)?;
        let _guard = gate.lock().await;
        reply_headers(&core, &mut req)?;
        smtp::validate(&req)?;
        let files = smtp::prepare_files(&req)?;
        let (header, body) = smtp::local_copy(&account, &req, &files, None);
        core.db
            .save_outgoing(&req, &header, &body, &files.bytes, true)
    }
    .await)
}

#[tauri::command]
pub fn get_draft(core: AppCore<'_>, draft_id: i64) -> Ipc<OutgoingMail> {
    ipc(core.db.draft(draft_id))
}

#[tauri::command]
pub fn delete_draft(core: AppCore<'_>, draft_id: i64) -> Ipc<()> {
    ipc(core.db.remove_draft(draft_id))
}

#[tauri::command]
pub async fn send_mail(core: AppCore<'_>, mut req: OutgoingMail) -> Ipc<i64> {
    ipc(async {
        let email = core.db.account(&req.account_id)?.email;
        let gate = core.gate(&email)?;
        let _guard = gate.lock().await;
        let account = core.db.account(&req.account_id)?;
        reply_headers(&core, &mut req)?;
        let files = smtp::prepare_files(&req)?;
        let message = smtp::build(&account, &req, &files)?;
        let wire = message.formatted();
        let route = core.route(&account.config)?;
        let secret = core.secret(&account, &route).await?;
        match smtp::send(&account.config, &secret, &route, message.envelope(), &wire).await {
            Err(Error::Auth(_)) if matches!(secret, Secret::OAuth(_)) => {
                core.forget_access(&account.id)?;
                let secret = core.secret(&account, &route).await?;
                smtp::send(&account.config, &secret, &route, message.envelope(), &wire).await?;
            }
            result => result?,
        }
        let (header, body) = smtp::local_copy(&account, &req, &files, Some(&wire));
        core.db
            .save_outgoing(&req, &header, &body, &files.bytes, false)
            .map_err(|_| Error::invalid("邮件已成功发送，但未能保存本地副本。请勿重复发送"))
    }
    .await)
}

#[tauri::command]
pub async fn preview_remote_images(core: AppCore<'_>, message_id: i64) -> Ipc<Option<String>> {
    ipc(async {
        let message = sync::body(&core, message_id, true).await?;
        Ok(message.html.filter(|_| message.summary.has_remote_images))
    }
    .await)
}

#[tauri::command]
pub async fn get_ai_config(core: AppCore<'_>) -> Ipc<ai::ConfigView> {
    ipc(ai::get_config(&core).await)
}

#[tauri::command]
pub async fn save_ai_config(core: AppCore<'_>, req: ai::SaveConfig) -> Ipc<ai::ConfigView> {
    ipc(ai::save_config(&core, req).await)
}

#[tauri::command]
pub async fn ai_summarize(core: AppCore<'_>, message_id: i64) -> Ipc<String> {
    ipc(ai::run_message(&core, ai::Task::Summarize, message_id).await)
}

#[tauri::command]
pub async fn ai_translate(core: AppCore<'_>, message_id: i64) -> Ipc<String> {
    ipc(ai::run_message(&core, ai::Task::Translate, message_id).await)
}

#[tauri::command]
pub async fn ai_draft_reply(core: AppCore<'_>, message_id: i64) -> Ipc<String> {
    ipc(ai::run_message(&core, ai::Task::DraftReply, message_id).await)
}

#[tauri::command]
pub async fn ai_polish(core: AppCore<'_>, body: String) -> Ipc<String> {
    ipc(ai::run_polish(&core, &body).await)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkFailure {
    message_id: i64,
    error: String,
}

#[tauri::command]
pub async fn mark_messages_read(
    app: AppHandle,
    core: AppCore<'_>,
    message_ids: Vec<i64>,
    read: bool,
    all_unread: Option<bool>,
) -> Ipc<Vec<MarkFailure>> {
    use std::collections::{BTreeMap, BTreeSet};
    let result = ipc(async {
        let all_unread = all_unread.unwrap_or_default();
        if all_unread && (!read || !message_ids.is_empty()) {
            return Err(Error::invalid(
                "标记全部未读邮件时请传入空 ID 列表并设为已读",
            ));
        }
        if message_ids.len() > 2000 {
            return Err(Error::invalid("一次最多批量标记 2000 封邮件"));
        }
        let mut by_account = if all_unread {
            core.db.unread_ids_by_account()?
        } else {
            BTreeMap::new()
        };
        let mut failures = Vec::new();
        let fail = |id, error: &Error| MarkFailure {
            message_id: id,
            error: error.to_string(),
        };
        for id in message_ids.into_iter().collect::<BTreeSet<_>>() {
            match core.db.location(id) {
                Ok(location) => by_account.entry(location.account_id).or_default().push(id),
                Err(error) => failures.push(fail(id, &error)),
            }
        }
        for (account_id, ids) in by_account {
            let account = match core.db.account(&account_id) {
                Ok(account) => account,
                Err(error) => {
                    failures.extend(ids.into_iter().map(|id| fail(id, &error)));
                    continue;
                }
            };
            let gate = core.gate(&account.email)?;
            let _guard = gate.lock().await;
            let mut by_folder = BTreeMap::<i64, (Folder, Vec<(i64, u32)>)>::new();
            for id in ids {
                let location = match core.db.location(id) {
                    Ok(location) => location,
                    Err(error) => {
                        failures.push(fail(id, &error));
                        continue;
                    }
                };
                match (location.folder, location.uid) {
                    (Some(folder), Some(uid)) => by_folder
                        .entry(folder.id)
                        .or_insert_with(|| (folder, Vec::new()))
                        .1
                        .push((id, uid)),
                    (None, _) => {
                        if let Err(error) = core.db.set_flag(id, Some(!read), None) {
                            failures.push(fail(id, &error));
                        }
                    }
                    (Some(_), None) => {
                        failures.push(fail(id, &Error::invalid("邮件已移动，请同步后重试")))
                    }
                }
            }
            if by_folder.is_empty() {
                continue;
            }
            let connection = async {
                let account = core.db.account(&account_id)?;
                sync::open_imap(&core, &account, &core.route(&account.config)?).await
            }
            .await;
            let mut session = match connection {
                Ok(session) => session,
                Err(error) => {
                    failures.extend(
                        by_folder
                            .into_values()
                            .flat_map(|(_, rows)| rows)
                            .map(|(id, _)| fail(id, &error)),
                    );
                    continue;
                }
            };
            let mut connection_failed = None;
            for (folder, messages) in by_folder.into_values() {
                if let Some(error) = &connection_failed {
                    failures.extend(messages.into_iter().map(|(id, _)| fail(id, error)));
                    continue;
                }
                // Apply database state only for a batch acknowledged by IMAP.
                for batch in messages.chunks(120) {
                    let uids = batch.iter().map(|(_, uid)| *uid).collect::<Vec<_>>();
                    if let Some(error) = &connection_failed {
                        failures.extend(batch.iter().map(|(id, _)| fail(*id, error)));
                    } else {
                        match imap::store_flags(&mut session, &folder, &uids, "\\Seen", read).await
                        {
                            Err(error) => {
                                failures.extend(batch.iter().map(|(id, _)| fail(*id, &error)));
                                if error.retryable() {
                                    connection_failed = Some(error);
                                }
                            }
                            Ok(confirmed) => {
                                for (id, uid) in batch {
                                    let result = if confirmed.contains(uid) {
                                        core.db.set_flag(*id, Some(!read), None)
                                    } else {
                                        Err(Error::invalid("服务器未确认邮件标记，请同步后重试"))
                                    };
                                    if let Err(error) = result {
                                        failures.push(fail(*id, &error));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if connection_failed.is_none() {
                imap::logout(&mut session).await;
            }
        }
        Ok(failures)
    }
    .await);
    sync::messages_changed(&app);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::ready;

    fn custom_config() -> ConnectionConfig {
        ConnectionConfig {
            email: "user@EXAMPLE.test".into(),
            imap_host: " MX.Example.test. ".into(),
            imap_port: 143,
            imap_security: None,
            imap_username: None,
            smtp_host: "relay.example.test".into(),
            smtp_port: 587,
            smtp_security: None,
            smtp_username: None,
            auth_type: AuthType::Password,
            oauth_provider: None,
            requires_imap_id: true,
            use_proxy: false,
        }
    }

    #[test]
    fn custom_servers_keep_user_values_and_require_tls() {
        let mut config = custom_config();
        validate_config(&mut config).unwrap();
        assert_eq!(config.email, "user@example.test");
        assert_eq!(config.imap_host, "mx.example.test");
        assert_eq!(config.smtp_host, "relay.example.test");
        assert_eq!(config.incoming_security(), Security::StartTls);
        assert_eq!(config.outgoing_security(), Security::StartTls);
        assert!(config.requires_imap_id);
        assert!(serde_json::from_str::<ConnectionConfig>(
            &serde_json::to_string(&config)
                .unwrap()
                .replace("587", "65536")
        )
        .is_err());
        let mut invalid = config.clone();
        invalid.imap_port = 0;
        assert!(validate_config(&mut invalid).is_err());
        for host in [
            "https://imap.example.test",
            "imap.example.test:993",
            "smtp.example.test\r\nbad",
        ] {
            let mut invalid = config.clone();
            invalid.smtp_host = host.into();
            assert!(validate_config(&mut invalid).is_err());
        }
        config.auth_type = AuthType::Oauth2;
        config.oauth_provider = Some(OAuthProvider::Gmail);
        assert!(validate_config(&mut config).is_err());
    }

    #[tokio::test]
    async fn reauth_only_updates_original_account_after_verification() {
        let core = Core::new(
            db::Database::open(Path::new(":memory:")).unwrap(),
            crate::store::Vault::open(&std::env::temp_dir()).unwrap(),
        );
        let mut config = custom_config();
        validate_config(&mut config).unwrap();
        let account = Account {
            id: "original-id".into(),
            name: "工作邮箱".into(),
            email: config.email.clone(),
            color: "#123456".into(),
            group: "工作企业邮".into(),
            protocol: "IMAP + TLS".into(),
            status: "auth_error".into(),
            use_proxy: false,
            config,
        };
        core.db.save_account(&account).unwrap();
        let result = renew_account(
            &core,
            &account.id,
            |_, _| ready(Err(Error::Auth("rejected".into()))),
            |_, _| -> std::future::Ready<Result<()>> {
                panic!("failed verification must not write the new credential");
            },
        )
        .await;
        assert!(matches!(result, Err(Error::Auth(_))));
        assert_eq!(core.db.account(&account.id).unwrap().status, "auth_error");

        let renewed = renew_account(
            &core,
            &account.id,
            |config, _| {
                assert_eq!(config.imap_host, "mx.example.test");
                ready(Ok(PreparedCredential::Password("verified-secret".into())))
            },
            |updated, credential| {
                assert_eq!(updated.id, account.id);
                assert_eq!(updated.status, "ok");
                assert!(matches!(credential, PreparedCredential::Password(value) if value == "verified-secret"));
                ready(core.db.save_account(&updated))
            },
        ).await.unwrap();
        assert_eq!(core.db.accounts().unwrap().len(), 1);
        assert_eq!(core.db.account(&account.id).unwrap().status, "ok");
        assert_eq!(renewed.name, account.name);
        assert_eq!(renewed.group, account.group);
        assert_eq!(renewed.email, account.email);
    }
}
