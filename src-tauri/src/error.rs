#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Auth(String),
    #[error("邮箱网络连接失败：{0}")]
    Network(String),
    #[error("{0}超时")]
    Timeout(&'static str),
    #[error("本地数据库错误：{0}")]
    Database(#[from] rusqlite::Error),
    #[error("本地文件或连接错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("本地数据格式错误：{0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Credentials(String),
}

impl Error {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    pub fn retryable(&self) -> bool {
        matches!(self, Self::Io(_) | Self::Network(_) | Self::Timeout(_))
    }
}

pub type Result<T> = std::result::Result<T, Error>;
