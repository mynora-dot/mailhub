use crate::{
    db::Database,
    error::{Error, Result},
    model::{Account, AuthType, ConnectionConfig},
    oauth::{self, AccessToken},
    proxy::{Route, DEFAULT_PROXY},
    store::{Secret, Slot, Vault},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub enum PreparedCredential {
    Password(String),
    OAuth(oauth::Tokens),
}

pub struct PreparedAccount {
    pub config: ConnectionConfig,
    pub credential: PreparedCredential,
    pub prepared_at: Instant,
}

pub struct Core {
    pub db: Database,
    pub vault: Vault,
    #[cfg(mobile)]
    pub mobile_sync: crate::sync::MobileSync,
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    pub identity_lock: tokio::sync::Mutex<()>,
    pub ai_lock: tokio::sync::Mutex<()>,
    access: Mutex<HashMap<String, AccessToken>>,
    prepared: Mutex<HashMap<String, PreparedAccount>>,
}

fn lock<T>(value: &Mutex<T>) -> Result<std::sync::MutexGuard<'_, T>> {
    value
        .lock()
        .map_err(|_| Error::invalid("本地邮件引擎暂不可用"))
}

impl Core {
    pub fn new(db: Database, vault: Vault) -> Self {
        Self {
            db,
            vault,
            #[cfg(mobile)]
            mobile_sync: crate::sync::MobileSync::default(),
            locks: Mutex::new(HashMap::new()),
            identity_lock: tokio::sync::Mutex::new(()),
            ai_lock: tokio::sync::Mutex::new(()),
            access: Mutex::new(HashMap::new()),
            prepared: Mutex::new(HashMap::new()),
        }
    }

    pub fn gate(&self, email: &str) -> Result<Arc<tokio::sync::Mutex<()>>> {
        let mut locks = lock(&self.locks)?;
        locks.retain(|_, gate| Arc::strong_count(gate) > 1);
        Ok(locks.entry(email.to_ascii_lowercase()).or_default().clone())
    }

    pub fn proxy_setting(&self) -> Result<String> {
        Ok(self
            .db
            .setting("proxy_url")?
            .unwrap_or_else(|| DEFAULT_PROXY.into()))
    }

    pub fn route(&self, config: &ConnectionConfig) -> Result<Route> {
        Route::from_setting(config.use_proxy, &self.proxy_setting()?)
    }

    pub fn prepare(
        self: &Arc<Self>,
        config: ConnectionConfig,
        credential: PreparedCredential,
    ) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let mut setups = lock(&self.prepared)?;
        setups.retain(|_, item| item.prepared_at.elapsed() < Duration::from_secs(180));
        if setups.len() >= 16 {
            return Err(Error::invalid("待保存的账号过多，请稍后再试"));
        }
        setups.insert(
            id.clone(),
            PreparedAccount {
                config,
                credential,
                prepared_at: Instant::now(),
            },
        );
        let core = self.clone();
        let expiry_id = id.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(180)).await;
            if let Ok(mut setups) = lock(&core.prepared) {
                setups.remove(&expiry_id);
            }
        });
        Ok(id)
    }

    pub fn take_setup(&self, id: &str) -> Result<PreparedAccount> {
        lock(&self.prepared)?
            .remove(id)
            .filter(|item| item.prepared_at.elapsed() < Duration::from_secs(180))
            .ok_or_else(|| Error::invalid("账号验证已过期，请重新测试连接"))
    }

    pub fn forget_access(&self, id: &str) -> Result<()> {
        lock(&self.access)?.remove(id);
        Ok(())
    }

    pub async fn persist_account(
        &self,
        account: &Account,
        credential: PreparedCredential,
    ) -> Result<()> {
        let slot = match &credential {
            PreparedCredential::Password(_) => Slot::Password,
            PreparedCredential::OAuth(_) => Slot::RefreshToken,
        };
        let previous = self.vault.load(&account.id, slot).await?;
        let (secret, access) = match credential {
            PreparedCredential::Password(secret) => (secret, None),
            PreparedCredential::OAuth(tokens) => (
                tokens.refresh.ok_or_else(|| {
                    Error::Auth("OAuth 服务未返回刷新令牌，请撤回旧授权后重新接入".into())
                })?,
                Some(tokens.access),
            ),
        };
        self.vault.save(&account.id, slot, &secret).await?;
        if let Err(error) = self.db.save_account(account) {
            if let Some(old) = previous {
                let _ = self.vault.save(&account.id, slot, &old).await;
            } else {
                let _ = self.vault.remove(&account.id, slot).await;
            }
            return Err(error);
        }
        self.forget_access(&account.id)?;
        if let Some(access) = access {
            lock(&self.access)?.insert(account.id.clone(), access);
        }
        Ok(())
    }

    /// Call while holding the account gate so rotating refresh tokens are not raced.
    pub async fn secret(&self, account: &Account, route: &Route) -> Result<Secret> {
        let config = &account.config;
        if config.auth_type != AuthType::Oauth2 {
            return self
                .vault
                .load(&account.id, Slot::Password)
                .await?
                .map(Secret::Password)
                .ok_or_else(|| Error::Auth("找不到此邮箱的授权码或密码，请重新接入".into()));
        }
        if let Some(token) = lock(&self.access)?
            .get(&account.id)
            .filter(|token| token.valid())
        {
            return Ok(Secret::OAuth(token.value.clone()));
        }
        let provider = config
            .oauth_provider
            .ok_or_else(|| Error::invalid("此账号未配置 OAuth 服务商"))?;
        let refresh = self
            .vault
            .load(&account.id, Slot::RefreshToken)
            .await?
            .ok_or_else(|| Error::Auth("此邮箱需要重新授权".into()))?;
        let tokens = oauth::refresh(provider, &refresh, route).await?;
        if let Some(next) = tokens.refresh.as_ref().filter(|next| **next != refresh) {
            self.vault
                .save(&account.id, Slot::RefreshToken, next)
                .await?;
        }
        let access = tokens.access.value.clone();
        lock(&self.access)?.insert(account.id.clone(), tokens.access);
        Ok(Secret::OAuth(access))
    }
}
