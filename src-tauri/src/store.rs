//! Credentials stay outside the mail database. Access tokens are kept in memory.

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
    use std::path::Path;

    pub struct Vault;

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

    impl Vault {
        pub fn open(_dir: &Path) -> Result<Self> {
            Ok(Self)
        }

        pub async fn load(&self, id: &str, slot: Slot) -> Result<Option<String>> {
            vault(id, slot, |entry| match entry.get_password() {
                Ok(value) => Ok(Some(value)),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(error) => Err(keyring_error(error)),
            })
            .await
        }

        pub async fn save(&self, id: &str, slot: Slot, value: &str) -> Result<()> {
            let value = value.to_owned();
            vault(id, slot, move |entry| {
                entry.set_password(&value).map_err(keyring_error)
            })
            .await
        }

        pub async fn remove(&self, id: &str, slot: Slot) -> Result<()> {
            vault(id, slot, |entry| match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(error) => Err(keyring_error(error)),
            })
            .await
        }
    }
}

#[cfg(mobile)]
use self::encrypted as platform;

#[cfg(any(mobile, test))]
mod encrypted {
    use super::*;
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
    use rusqlite::{params, Connection, OptionalExtension};
    use std::io::{ErrorKind, Read, Write};
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    const NONCE_LEN: usize = 12;
    const FORMAT: u8 = 1;

    /// A native provider can unwrap the data key through Android Keystore or
    /// read it from iOS Keychain without changing the credential database.
    trait KeySource {
        fn load_or_create(&self, dir: &Path) -> Result<LessSafeKey>;
    }

    struct SandboxKey;

    impl KeySource for SandboxKey {
        fn load_or_create(&self, dir: &Path) -> Result<LessSafeKey> {
            let path = dir.join("mobile-vault.key");
            let mut bytes = [0; 32];
            match std::fs::File::open(&path) {
                Ok(mut file) => file.read_exact(&mut bytes)?,
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    getrandom::fill(&mut bytes).map_err(|_| vault_error())?;
                    let mut options = std::fs::OpenOptions::new();
                    options.write(true).create_new(true);
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::OpenOptionsExt;
                        options.mode(0o600);
                    }
                    let mut file = options.open(&path)?;
                    file.write_all(&bytes)?;
                    file.sync_all()?;
                }
                Err(error) => return Err(error.into()),
            }
            let key = UnboundKey::new(&AES_256_GCM, &bytes).map_err(|_| vault_error());
            bytes.fill(0);
            Ok(LessSafeKey::new(key?))
        }
    }

    fn vault_error() -> Error {
        Error::Credentials("无法加密或解密移动端凭据".into())
    }

    fn aad(id: &str, slot: Slot) -> Aad<Vec<u8>> {
        Aad::from(format!("MailHub mobile vault v1\0{}\0{id}", slot.service()).into_bytes())
    }

    struct EncryptedStore {
        connection: Mutex<Connection>,
        key: LessSafeKey,
    }

    pub struct Vault(Arc<EncryptedStore>);

    impl Vault {
        pub fn open(dir: &Path) -> Result<Self> {
            Self::open_with_key(dir, &SandboxKey)
        }

        fn open_with_key(dir: &Path, source: &dyn KeySource) -> Result<Self> {
            let key = source.load_or_create(dir)?;
            let connection = Connection::open(dir.join("mobile-vault.sqlite3"))?;
            connection.busy_timeout(Duration::from_secs(3))?;
            connection.execute_batch(
                "CREATE TABLE IF NOT EXISTS credentials (
                    id TEXT NOT NULL, slot TEXT NOT NULL, sealed BLOB NOT NULL,
                    PRIMARY KEY(id, slot)
                ) WITHOUT ROWID;",
            )?;
            Ok(Self(Arc::new(EncryptedStore {
                connection: Mutex::new(connection),
                key,
            })))
        }

        async fn with_store<T: Send + 'static>(
            &self,
            action: impl FnOnce(&Connection, &LessSafeKey) -> Result<T> + Send + 'static,
        ) -> Result<T> {
            let inner = self.0.clone();
            tokio::task::spawn_blocking(move || {
                let connection = inner.connection.lock().map_err(|_| vault_error())?;
                action(&connection, &inner.key)
            })
            .await
            .map_err(|_| Error::Credentials("移动端凭据操作中断".into()))?
        }

        pub async fn load(&self, id: &str, slot: Slot) -> Result<Option<String>> {
            let id = id.to_owned();
            self.with_store(move |db, key| {
                let sealed: Option<Vec<u8>> = db
                    .query_row(
                        "SELECT sealed FROM credentials WHERE id=?1 AND slot=?2",
                        params![id, slot.service()],
                        |row| row.get(0),
                    )
                    .optional()?;
                let Some(mut sealed) = sealed else {
                    return Ok(None);
                };
                let nonce = sealed
                    .get(1..=NONCE_LEN)
                    .filter(|_| sealed.first() == Some(&FORMAT))
                    .ok_or_else(vault_error)?;
                let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| vault_error())?;
                let plaintext = key
                    .open_in_place(nonce, aad(&id, slot), &mut sealed[1 + NONCE_LEN..])
                    .map_err(|_| vault_error())?;
                Ok(Some(
                    String::from_utf8(plaintext.to_vec()).map_err(|_| vault_error())?,
                ))
            })
            .await
        }

        pub async fn save(&self, id: &str, slot: Slot, value: &str) -> Result<()> {
            let id = id.to_owned();
            let value = value.to_owned();
            self.with_store(move |db, key| {
                let mut nonce = [0; NONCE_LEN];
                getrandom::fill(&mut nonce).map_err(|_| vault_error())?;
                let mut sealed = vec![FORMAT];
                sealed.extend_from_slice(&nonce);
                let mut data = value.into_bytes();
                key.seal_in_place_append_tag(
                    Nonce::assume_unique_for_key(nonce),
                    aad(&id, slot),
                    &mut data,
                )
                .map_err(|_| vault_error())?;
                sealed.extend_from_slice(&data);
                db.execute(
                    "INSERT INTO credentials VALUES (?1,?2,?3)
                     ON CONFLICT(id,slot) DO UPDATE SET sealed=excluded.sealed",
                    params![id, slot.service(), sealed],
                )?;
                Ok(())
            })
            .await
        }

        pub async fn remove(&self, id: &str, slot: Slot) -> Result<()> {
            let id = id.to_owned();
            self.with_store(move |db, _| {
                db.execute(
                    "DELETE FROM credentials WHERE id=?1 AND slot=?2",
                    params![id, slot.service()],
                )?;
                Ok(())
            })
            .await
        }
    }

    #[cfg(test)]
    #[tokio::test]
    async fn mobile_vault_persists_ciphertext_and_authenticates_slot() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("mailhub-vault-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir)?;
        let vault = Vault::open(&dir)?;
        let secret = "mobile-credential-round-trip";
        assert_eq!(vault.load("account", Slot::Password).await?, None);
        vault.save("account", Slot::Password, secret).await?;
        vault.save("account", Slot::RefreshToken, "token").await?;
        drop(vault);
        let vault = Vault::open(&dir)?;
        assert_eq!(
            vault.load("account", Slot::Password).await?.as_deref(),
            Some(secret)
        );
        vault
            .with_store(|db, _| {
                let sealed: Vec<u8> = db.query_row(
                    "SELECT sealed FROM credentials WHERE slot=?1",
                    [Slot::Password.service()],
                    |row| row.get(0),
                )?;
                assert!(!sealed
                    .windows(secret.len())
                    .any(|bytes| bytes == secret.as_bytes()));
                db.execute(
                    "UPDATE credentials SET sealed=?1 WHERE slot=?2",
                    params![sealed, Slot::RefreshToken.service()],
                )?;
                Ok(())
            })
            .await?;
        assert!(vault.load("account", Slot::RefreshToken).await.is_err());
        vault.remove("account", Slot::Password).await?;
        assert_eq!(vault.load("account", Slot::Password).await?, None);
        drop(vault);
        std::fs::remove_file(dir.join("mobile-vault.key"))?;
        std::fs::remove_file(dir.join("mobile-vault.sqlite3"))?;
        std::fs::remove_dir(&dir)?;
        Ok(())
    }
}

pub use platform::Vault;
