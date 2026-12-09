//! Secrets stored exclusively in the platform vault. Access tokens are kept in memory.

use crate::error::{Error, Result};

pub enum Secret {
    Password(String),
    OAuth(String),
}

#[derive(Clone, Copy)]
pub enum Slot {
    Password,
    RefreshToken,
    AiApiKey,
}

#[cfg(desktop)]
impl Slot {
    fn service(self) -> &'static str {
        match self {
            Self::Password => "com.mailhub.desktop.password",
            Self::RefreshToken => "com.mailhub.desktop.oauth-refresh",
            Self::AiApiKey => "com.mailhub.desktop.ai-api-key",
        }
    }
}

#[cfg(desktop)]
mod platform {
    use super::*;

    fn keyring_error(error: keyring::Error) -> Error {
        use keyring::Error as KeyringError;
        match error {
            KeyringError::NoEntry => {
                Error::Auth("系统凭据中没有此账号的登录信息，请重新授权".into())
            }
            KeyringError::NoStorageAccess(_) => {
                Error::Credentials("系统凭据库无法访问，请先解锁或启用凭据管理器".into())
            }
            KeyringError::TooLong(_, _) => {
                Error::Credentials("系统凭据库拒绝了超过长度限制的凭据".into())
            }
            _ => Error::Credentials("系统凭据操作失败".into()),
        }
    }

    async fn vault<T: Send + 'static>(
        id: &str,
        slot: Slot,
        action: impl FnOnce(keyring::Entry) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let id = id.to_owned();
        tokio::task::spawn_blocking(move || {
            action(keyring::Entry::new(slot.service(), &id).map_err(keyring_error)?)
        })
        .await
        .map_err(|_| Error::Credentials("系统凭据操作中断".into()))?
    }

    pub async fn load(id: &str, slot: Slot) -> Result<Option<String>> {
        vault(id, slot, |entry| match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(keyring_error(error)),
        })
        .await
    }

    pub async fn save(id: &str, slot: Slot, value: &str) -> Result<()> {
        let value = value.to_owned();
        vault(id, slot, move |entry| {
            entry.set_password(&value).map_err(keyring_error)
        })
        .await
    }

    pub async fn remove(id: &str, slot: Slot) -> Result<()> {
        vault(id, slot, |entry| match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(keyring_error(error)),
        })
        .await
    }
}

#[cfg(mobile)]
mod platform {
    use super::*;

    pub async fn load(_id: &str, _slot: Slot) -> Result<Option<String>> {
        Ok(None)
    }

    pub async fn save(_id: &str, _slot: Slot, _value: &str) -> Result<()> {
        Err(Error::Credentials(
            "移动端系统凭据库尚未接入，请在桌面端保存凭据".into(),
        ))
    }

    pub async fn remove(_id: &str, _slot: Slot) -> Result<()> {
        Ok(())
    }
}

pub use platform::{load, remove, save};
