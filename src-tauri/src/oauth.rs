//! OAuth authorization code with PKCE S256 for desktop and mobile.

use crate::error::{Error, Result};
use crate::model::OAuthProvider;
use crate::proxy::Route;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use tauri::AppHandle;
#[cfg(mobile)]
use tauri::Manager;
use tauri_plugin_opener::OpenerExt;
#[cfg(desktop)]
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};
#[cfg(any(mobile, test))]
use url::Position;
use url::Url;

#[cfg(any(mobile, test))]
const MOBILE_REDIRECT: &str = "mailhub://oauth/callback";
const AUTH_TIMEOUT: Duration = Duration::from_secs(240);

struct Config {
    client_id: String,
    client_secret: Option<String>,
    provider: OAuthProvider,
    authorization: &'static str,
    token: &'static str,
    scope: &'static str,
    #[cfg(desktop)]
    loopback_host: &'static str,
}

impl Config {
    fn for_provider(provider: OAuthProvider) -> Result<Self> {
        #[cfg(desktop)]
        let read_env = |name: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        #[cfg(desktop)]
        let (name, secret) = match provider {
            OAuthProvider::Gmail => (
                "MAILHUB_GOOGLE_CLIENT_ID",
                read_env("MAILHUB_GOOGLE_CLIENT_SECRET"),
            ),
            OAuthProvider::Outlook => ("MAILHUB_MICROSOFT_CLIENT_ID", None),
        };
        #[cfg(desktop)]
        let client_id = read_env(name)
            .ok_or_else(|| Error::invalid(format!("请先设置 {name}，然后重启 MailHub")))?;
        #[cfg(mobile)]
        let (client_id, secret) = {
            let (name, id) = match provider {
                #[cfg(target_os = "ios")]
                OAuthProvider::Gmail => (
                    "MAILHUB_GOOGLE_IOS_CLIENT_ID",
                    option_env!("MAILHUB_GOOGLE_IOS_CLIENT_ID"),
                ),
                #[cfg(target_os = "android")]
                OAuthProvider::Gmail => return Err(Error::invalid(
                    "Android 上的 Gmail 需要 Google 原生授权接入。可使用支持的应用专用密码或在桌面端授权。",
                )),
                OAuthProvider::Outlook => (
                    "MAILHUB_MICROSOFT_MOBILE_CLIENT_ID",
                    option_env!("MAILHUB_MICROSOFT_MOBILE_CLIENT_ID"),
                ),
            };
            let id = id
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| Error::invalid(format!("构建移动端时请设置 {name}")))?;
            (id.to_owned(), None)
        };
        Ok(match provider {
            OAuthProvider::Gmail => Self {
                client_id,
                client_secret: secret,
                provider,
                authorization: "https://accounts.google.com/o/oauth2/v2/auth",
                token: "https://oauth2.googleapis.com/token", scope: "https://mail.google.com/",
                #[cfg(desktop)]
                loopback_host: "127.0.0.1",
            },
            OAuthProvider::Outlook => Self {
                client_id,
                client_secret: secret,
                provider,
                authorization: "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
                token: "https://login.microsoftonline.com/common/oauth2/v2.0/token",
                scope: "https://outlook.office.com/IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send offline_access",
                #[cfg(desktop)]
                loopback_host: "localhost",
            },
        })
    }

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

fn nonce() -> Result<String> {
    let mut random = [0u8; 32];
    getrandom::fill(&mut random).map_err(|_| Error::invalid("无法生成 OAuth 随机数"))?;
    Ok(URL_SAFE_NO_PAD.encode(random))
}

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
    tokio::time::timeout(AUTH_TIMEOUT, wait)
        .await
        .map_err(|_| Error::Timeout("浏览器 OAuth 授权"))?
}

async fn redeem_code(
    config: &Config,
    route: &Route,
    code: &str,
    verifier: &str,
    redirect: &str,
) -> Result<Tokens> {
    exchange(
        config,
        route,
        vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect),
        ],
    )
    .await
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
    redeem_code(&config, route, &code, &verifier, &redirect).await
}

#[cfg(any(mobile, test))]
fn mobile_callback(url: &Url, redirect: &str, expected_state: &str) -> Result<Option<String>> {
    let invalid = || Error::invalid("移动端 OAuth 回调地址或 state 无效");
    if url.fragment().is_some() || &url[..Position::AfterPath] != redirect {
        return Err(invalid());
    }
    let mut state = None;
    let mut code = None;
    let mut error = None;
    for (key, value) in url.query_pairs() {
        let field = match key.as_ref() {
            "state" => &mut state,
            "code" => &mut code,
            "error" => &mut error,
            _ => continue,
        };
        if value.is_empty() || field.replace(value).is_some() {
            return Err(invalid());
        }
    }
    if state.as_deref() != Some(expected_state) || code.is_some() == error.is_some() {
        return Err(invalid());
    }
    Ok(code.map(|code| code.into_owned()))
}

#[cfg(mobile)]
mod mobile_platform {
    use super::*;
    use std::sync::Mutex;
    use tauri::App;
    use tauri_plugin_deep_link::DeepLinkExt;
    use tokio::sync::{oneshot, watch};

    struct Pending {
        config: Config,
        redirect: String,
        route: Route,
        state: String,
        verifier: String,
        expiry: Instant,
        result: oneshot::Sender<Result<Tokens>>,
    }

    type Receipt = Option<std::result::Result<(), String>>;

    struct Completion {
        fingerprint: [u8; 32],
        expiry: Instant,
        receipt: watch::Receiver<Receipt>,
    }

    #[derive(Default)]
    struct CallbackState {
        pending: Option<Pending>,
        completion: Option<Completion>,
    }

    #[derive(Default)]
    struct Callbacks(Mutex<CallbackState>);

    fn redirect(config: &Config) -> Result<String> {
        match config.provider {
            OAuthProvider::Outlook => Ok(MOBILE_REDIRECT.into()),
            OAuthProvider::Gmail => {
                let id = config
                    .client_id
                    .strip_suffix(".apps.googleusercontent.com")
                    .filter(|id| {
                        !id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                    })
                    .ok_or_else(|| Error::invalid("Google iOS OAuth Client ID 格式无效"))?;
                Ok(format!("com.googleusercontent.apps.{id}:/oauth2redirect"))
            }
        }
    }

    pub fn install_mobile_callback(app: &App) {
        app.manage(Callbacks::default());
        let handle = app.handle().clone();
        app.deep_link().on_open_url(move |event| {
            for url in event.urls() {
                let app = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = complete_mobile(&app, url.as_str()).await;
                });
            }
        });
    }

    pub async fn authorize(
        app: &AppHandle,
        provider: OAuthProvider,
        email: &str,
        route: &Route,
    ) -> Result<Tokens> {
        let config = Config::for_provider(provider)?;
        let redirect = redirect(&config)?;
        let state = nonce()?;
        let verifier = nonce()?;
        let url = config.authorization_url(&redirect, email, &state, &verifier)?;
        let (result, receiver) = oneshot::channel();
        let callbacks = app.state::<Callbacks>();
        {
            let mut callbacks = callbacks
                .0
                .lock()
                .map_err(|_| Error::invalid("OAuth 回调不可用"))?;
            if callbacks
                .pending
                .as_ref()
                .is_some_and(|p| !p.result.is_closed() && p.expiry > Instant::now())
                || callbacks.completion.as_ref().is_some_and(|c| {
                    c.expiry > Instant::now()
                        && c.receipt.has_changed().is_ok()
                        && c.receipt.borrow().is_none()
                })
            {
                return Err(Error::invalid("另一项 OAuth 授权正在等待浏览器回调"));
            }
            callbacks.completion = None;
            callbacks.pending = Some(Pending {
                config,
                redirect,
                route: route.clone(),
                state: state.clone(),
                verifier,
                expiry: Instant::now() + AUTH_TIMEOUT,
                result,
            });
        }
        let result = if app.opener().open_url(url.to_string(), None::<&str>).is_ok() {
            match tokio::time::timeout(AUTH_TIMEOUT, receiver).await {
                Ok(Ok(result)) => result,
                Ok(Err(_)) => Err(Error::invalid("移动端 OAuth 授权已中断")),
                Err(_) => Err(Error::Timeout("浏览器 OAuth 授权")),
            }
        } else {
            Err(Error::invalid("无法打开系统浏览器进行授权"))
        };
        if let Ok(mut callbacks) = callbacks.0.lock() {
            if callbacks.pending.as_ref().is_some_and(|p| p.state == state) {
                callbacks.pending.take();
            }
        }
        result
    }

    pub async fn complete_mobile(app: &AppHandle, callback_url: &str) -> Result<()> {
        if callback_url.len() > 8192 || callback_url.chars().any(char::is_control) {
            return Err(Error::invalid("移动端 OAuth 回调地址无效"));
        }
        let url =
            Url::parse(callback_url).map_err(|_| Error::invalid("移动端 OAuth 回调地址无效"))?;
        let callbacks = app.state::<Callbacks>();
        // Native and WebView listeners receive the same URL. Only the first
        // listener claims the verifier; both callers wait for the same result.
        let fingerprint = Sha256::digest(url.as_str()).into();
        let (mut receipt, redeem) = {
            let mut callbacks = callbacks
                .0
                .lock()
                .map_err(|_| Error::invalid("OAuth 回调不可用"))?;
            if let Some(completion) = callbacks
                .completion
                .as_ref()
                .filter(|c| c.expiry > Instant::now() && c.fingerprint == fingerprint)
            {
                (completion.receipt.clone(), None)
            } else {
                let pending = callbacks
                    .pending
                    .as_ref()
                    .filter(|p| !p.result.is_closed() && p.expiry > Instant::now())
                    .ok_or_else(|| Error::invalid("没有等待中的 OAuth 授权，请重新发起"))?;
                let code = mobile_callback(&url, &pending.redirect, &pending.state)?;
                let (sender, receipt) = watch::channel(None);
                callbacks.completion = Some(Completion {
                    fingerprint,
                    expiry: pending.expiry,
                    receipt: receipt.clone(),
                });
                let pending = callbacks
                    .pending
                    .take()
                    .expect("verified under callback lock");
                (receipt, Some((sender, pending, code)))
            }
        };
        if let Some((sender, pending, code)) = redeem {
            tauri::async_runtime::spawn(async move {
                let result = match code {
                    Some(code) => {
                        redeem_code(
                            &pending.config,
                            &pending.route,
                            &code,
                            &pending.verifier,
                            &pending.redirect,
                        )
                        .await
                    }
                    None => Err(Error::Auth("浏览器中的 OAuth 授权未完成".into())),
                };
                let completion = result.as_ref().map(|_| ()).map_err(ToString::to_string);
                let completion = if pending.result.send(result).is_ok() {
                    completion
                } else {
                    Err("移动端 OAuth 授权已过期".to_owned())
                };
                sender.send_replace(Some(completion));
            });
        }
        let completion = receipt
            .wait_for(Option::is_some)
            .await
            .map_err(|_| Error::invalid("移动端 OAuth 回调已中断"))?
            .clone()
            .expect("receipt has been completed");
        completion.map_err(Error::invalid)
    }
}

#[cfg(mobile)]
pub use mobile_platform::{authorize, complete_mobile, install_mobile_callback};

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

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(desktop)]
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

    #[test]
    fn deep_link_checks_exact_endpoint_and_one_state() {
        let code = |url| mobile_callback(&Url::parse(url).unwrap(), MOBILE_REDIRECT, "expected");
        assert_eq!(
            code("mailhub://oauth/callback?code=a%2Bb&state=expected")
                .unwrap()
                .as_deref(),
            Some("a+b")
        );
        assert_eq!(
            code("mailhub://oauth/callback?state=expected&error=access_denied").unwrap(),
            None
        );
        for url in [
            "mailhub://oauth/callback?code=abc&state=other",
            "mailhub://oauth/wrong?code=abc&state=expected",
            "mailhub://oauth:443/callback?code=abc&state=expected",
            "mailhub://fake@oauth/callback?code=abc&state=expected",
            "mailhub://oauth/callback?code=abc&state=expected#fragment",
            "mailhub://oauth/callback?code=abc&state=expected&state=expected",
            "mailhub://oauth/callback?code=abc&code=def&state=expected",
            "mailhub://oauth/callback?code=abc&state=expected&error=access_denied",
            "mailhub://oauth/callback?code=&state=expected",
        ] {
            assert!(code(url).is_err(), "{url}");
        }
        let google = "com.googleusercontent.apps.example:/oauth2redirect";
        let url = Url::parse(&format!("{google}?state=expected&code=abc")).unwrap();
        assert_eq!(
            mobile_callback(&url, google, "expected")
                .unwrap()
                .as_deref(),
            Some("abc")
        );
    }
}
