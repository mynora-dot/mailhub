//! OAuth 2.0 for installed apps: authorization code, PKCE S256, and a loopback redirect.

use crate::error::{Error, Result};
use crate::model::OAuthProvider;
use crate::proxy::Route;
#[cfg(desktop)]
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Deserialize;
#[cfg(desktop)]
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use tauri::AppHandle;
#[cfg(desktop)]
use tauri_plugin_opener::OpenerExt;
#[cfg(desktop)]
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};
#[cfg(desktop)]
use url::Url;

struct Config {
    client_id: String,
    client_secret: Option<String>,
    #[cfg(desktop)]
    provider: OAuthProvider,
    #[cfg(desktop)]
    authorization: &'static str,
    token: &'static str,
    scope: &'static str,
    #[cfg(desktop)]
    loopback_host: &'static str,
}

impl Config {
    fn for_provider(provider: OAuthProvider) -> Result<Self> {
        let read_env = |name: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        let required = |name: &str| {
            read_env(name)
                .ok_or_else(|| Error::invalid(format!("请先设置 {name}，然后重启 MailHub")))
        };
        Ok(match provider {
            OAuthProvider::Gmail => Self {
                client_id: required("MAILHUB_GOOGLE_CLIENT_ID")?,
                client_secret: read_env("MAILHUB_GOOGLE_CLIENT_SECRET"),
                #[cfg(desktop)]
                provider,
                #[cfg(desktop)]
                authorization: "https://accounts.google.com/o/oauth2/v2/auth",
                token: "https://oauth2.googleapis.com/token", scope: "https://mail.google.com/",
                #[cfg(desktop)]
                loopback_host: "127.0.0.1",
            },
            OAuthProvider::Outlook => Self {
                client_id: required("MAILHUB_MICROSOFT_CLIENT_ID")?, client_secret: None,
                #[cfg(desktop)]
                provider,
                #[cfg(desktop)]
                authorization: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
                token: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
                scope: "https://outlook.office.com/IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send offline_access",
                #[cfg(desktop)]
                loopback_host: "localhost",
            },
        })
    }

    #[cfg(desktop)]
    fn authorization_url(
        &self,
        redirect: &str,
        email: &str,
        state: &str,
        verifier: &str,
    ) -> Result<Url> {
        let challenge = pkce_challenge(verifier);
        let mut url =
            Url::parse(self.authorization).map_err(|_| Error::invalid("无效的 OAuth 授权端点"))?;
        let mut query = url.query_pairs_mut();
        query.extend_pairs([
            ("client_id", &*self.client_id),
            ("redirect_uri", redirect),
            ("response_type", "code"),
            ("scope", self.scope),
            ("state", state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("login_hint", email),
        ]);
        if self.provider == OAuthProvider::Gmail {
            query.extend_pairs([("access_type", "offline"), ("prompt", "consent")]);
        } else {
            query.append_pair("prompt", "select_account");
        }
        drop(query);
        Ok(url)
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    #[serde(default = "default_expiration")]
    expires_in: u64,
}

fn default_expiration() -> u64 {
    3600
}

pub struct AccessToken {
    pub value: String,
    expires_at: Instant,
}

impl AccessToken {
    pub fn valid(&self) -> bool {
        self.expires_at > Instant::now() + Duration::from_secs(60)
    }
}

pub struct Tokens {
    pub access: AccessToken,
    pub refresh: Option<String>,
}

#[cfg(desktop)]
fn nonce() -> Result<String> {
    let mut random = [0u8; 32];
    getrandom::fill(&mut random).map_err(|_| Error::invalid("无法生成 OAuth 随机数"))?;
    Ok(URL_SAFE_NO_PAD.encode(random))
}

#[cfg(desktop)]
fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[cfg(desktop)]
fn callback(line: &[u8], expected_state: &str) -> Option<Result<String>> {
    let mut fields = std::str::from_utf8(line).ok()?.split_whitespace();
    if fields.next()? != "GET" {
        return None;
    }
    let path = fields.next()?;
    if !path.starts_with("/?") || !matches!(fields.next(), Some("HTTP/1.1" | "HTTP/1.0")) {
        return None;
    }
    let url = Url::parse(&format!("http://127.0.0.1{path}")).ok()?;
    let mut query = url.query_pairs();
    if query.find(|(key, _)| key == "state")?.1 != expected_state {
        return None;
    }
    // Denial callbacks are only accepted after checking state, too.
    if url.query_pairs().any(|(key, _)| key == "error") {
        return Some(Err(Error::Auth("浏览器中的 OAuth 授权未完成".into())));
    }
    url.query_pairs()
        .find(|(key, value)| key == "code" && !value.is_empty())
        .map(|(_, value)| Ok(value.into_owned()))
}

#[cfg(desktop)]
async fn read_callback(stream: TcpStream, state: &str) -> Option<Result<String>> {
    let mut stream = BufReader::new(stream);
    let mut line = Vec::new();
    (&mut stream)
        .take(8192)
        .read_until(b'\n', &mut line)
        .await
        .ok()?;
    let result = callback(&line, state);
    let (status, body) = match result {
        Some(Ok(_)) => (
            "200 OK",
            "已收到授权结果。请返回 MailHub，等待邮箱服务器验证。",
        ),
        Some(Err(_)) => ("400 Bad Request", "未完成授权。请返回 MailHub。"),
        None => ("400 Bad Request", "无效的 MailHub 授权回调。"),
    };
    let response = format!("HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    let _ = stream.get_mut().write_all(response.as_bytes()).await;
    result
}

#[cfg(desktop)]
async fn await_code(ipv4: TcpListener, ipv6: Option<TcpListener>, state: &str) -> Result<String> {
    let wait = async {
        loop {
            let (stream, _) = if let Some(ipv6) = &ipv6 {
                tokio::select! { incoming = ipv4.accept() => incoming?, incoming = ipv6.accept() => incoming? }
            } else {
                ipv4.accept().await?
            };
            if let Ok(Some(result)) =
                tokio::time::timeout(Duration::from_secs(2), read_callback(stream, state)).await
            {
                return result;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(240), wait)
        .await
        .map_err(|_| Error::Timeout("浏览器 OAuth 授权"))?
}

async fn exchange(config: &Config, route: &Route, mut form: Vec<(&str, &str)>) -> Result<Tokens> {
    form.push(("client_id", &config.client_id));
    if let Some(secret) = &config.client_secret {
        form.push(("client_secret", secret));
    }
    let client = route.http_client()?;
    let response = client
        .post(config.token)
        .form(&form)
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                Error::Timeout("OAuth Token 请求")
            } else {
                Error::Network("无法连接 OAuth Token 服务器，请检查代理和网络".into())
            }
        })?;
    let status = response.status();
    if !status.is_success() {
        if status.is_client_error() && status.as_u16() != 429 {
            // Provider errors can echo secrets and must not be forwarded to logs or IPC.
            return Err(Error::Auth(format!(
                "OAuth 服务器拒绝授权（HTTP {status}），请检查应用配置或重新授权"
            )));
        }
        return Err(Error::Network(format!(
            "OAuth Token 服务暂不可用（HTTP {status}）"
        )));
    }
    let token: TokenResponse = response
        .json()
        .await
        .map_err(|_| Error::Auth("OAuth Token 响应无效".into()))?;
    if token.access_token.is_empty() || token.access_token.chars().any(char::is_control) {
        return Err(Error::Auth("OAuth 未返回有效访问令牌".into()));
    }
    Ok(Tokens {
        access: AccessToken {
            value: token.access_token,
            expires_at: Instant::now() + Duration::from_secs(token.expires_in.min(86_400)),
        },
        refresh: token.refresh_token.filter(|v| !v.is_empty()),
    })
}

#[cfg(desktop)]
pub async fn authorize(
    app: &AppHandle,
    provider: OAuthProvider,
    email: &str,
    route: &Route,
) -> Result<Tokens> {
    let config = Config::for_provider(provider)?;
    let ipv4 = TcpListener::bind("127.0.0.1:0").await?;
    let port = ipv4.local_addr()?.port();
    let ipv6 = if config.loopback_host == "localhost" {
        TcpListener::bind(("::1", port)).await.ok()
    } else {
        None
    };
    let redirect = format!("http://{}:{port}/", config.loopback_host);
    let state = nonce()?;
    let verifier = nonce()?;
    let url = config.authorization_url(&redirect, email, &state, &verifier)?;
    app.opener()
        .open_url(url.to_string(), None::<&str>)
        .map_err(|_| Error::invalid("无法打开系统浏览器进行授权"))?;
    let code = await_code(ipv4, ipv6, &state).await?;
    exchange(
        &config,
        route,
        vec![
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("code_verifier", &verifier),
            ("redirect_uri", &redirect),
        ],
    )
    .await
}

#[cfg(mobile)]
pub async fn authorize(
    _app: &AppHandle,
    _provider: OAuthProvider,
    _email: &str,
    _route: &Route,
) -> Result<Tokens> {
    Err(Error::invalid("移动端 OAuth 回调尚未接入，请在桌面端授权"))
}

pub async fn refresh(
    provider: OAuthProvider,
    refresh_token: &str,
    route: &Route,
) -> Result<Tokens> {
    let config = Config::for_provider(provider)?;
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
    ];
    if provider == OAuthProvider::Outlook {
        form.push(("scope", config.scope));
    }
    exchange(&config, route, form).await
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    #[test]
    fn pkce_and_callback_match_rfc_vector_and_state() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(
            callback(b"GET /?state=correct&code=a%2Bb HTTP/1.1\r\n", "correct")
                .unwrap()
                .unwrap(),
            "a+b"
        );
        assert!(callback(b"GET /?state=bad&code=x HTTP/1.1\r\n", "correct").is_none());
        assert!(callback(
            b"GET /?state=bad&error=access_denied HTTP/1.1\r\n",
            "correct"
        )
        .is_none());
        assert!(callback(
            b"GET /?state=correct&error=access_denied HTTP/1.1\r\n",
            "correct"
        )
        .unwrap()
        .is_err());
    }
}
