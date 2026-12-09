//! Per-account TCP routing. TLS endpoints always keep their original server names.

use crate::error::{Error, Result};
use std::{
    net::IpAddr,
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_rustls::{
    rustls::{self, pki_types::ServerName, RootCertStore},
    TlsConnector,
};
use url::Url;

pub const DEFAULT_PROXY: &str = "http://127.0.0.1:7890";

#[derive(Clone)]
pub struct Route(Option<Url>);

fn proxy_url(setting: &str) -> Result<Url> {
    let url = Url::parse(setting).map_err(|_| Error::invalid("代理地址格式无效"))?;
    if !matches!(url.scheme(), "http" | "socks5" | "socks5h")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path(), "" | "/")
    {
        return Err(Error::invalid(
            "请输入无账号密码的 HTTP 或 SOCKS5 代理地址，例如 http://127.0.0.1:7890",
        ));
    }
    Ok(url)
}

pub fn validate_setting(setting: &str) -> Result<()> {
    if setting.trim().eq_ignore_ascii_case("system") {
        return Ok(());
    }
    proxy_url(setting.trim())?;
    Ok(())
}

#[cfg(all(desktop, target_os = "windows"))]
fn platform_proxy() -> Option<String> {
    let key = windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    if key.get_u32("ProxyEnable").ok()? == 0 {
        return None;
    }
    let servers = key.get_string("ProxyServer").ok()?;
    for kind in ["https=", "http=", "socks="] {
        if let Some(server) = servers
            .split(';')
            .find_map(|part| part.trim().strip_prefix(kind))
        {
            let scheme = if kind == "socks=" { "socks5" } else { "http" };
            return Some(if server.contains("://") {
                server.into()
            } else {
                format!("{scheme}://{server}")
            });
        }
    }
    (!servers.contains('=')).then(|| {
        if servers.contains("://") {
            servers
        } else {
            format!("http://{servers}")
        }
    })
}

#[cfg(all(desktop, not(target_os = "windows")))]
fn platform_proxy() -> Option<String> {
    None
}

#[cfg(desktop)]
fn system_proxy() -> Option<String> {
    [
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ]
    .into_iter()
    .find_map(|var| {
        std::env::var(var)
            .ok()
            .filter(|value| !value.trim().is_empty())
    })
    .or_else(platform_proxy)
}

#[cfg(mobile)]
fn system_proxy() -> Option<String> {
    None
}

impl Route {
    pub fn from_setting(enabled: bool, setting: &str) -> Result<Self> {
        if !enabled {
            return Ok(Self(None));
        }
        let setting = setting.trim();
        let url = if setting.eq_ignore_ascii_case("system") {
            let value = system_proxy().ok_or_else(|| {
                Error::invalid("未找到系统代理，请在设置中填写 HTTP 或 SOCKS5 地址")
            })?;
            proxy_url(value.trim())?
        } else {
            proxy_url(setting)?
        };
        Ok(Self(Some(url)))
    }

    pub async fn connect(&self, host: &str, port: u16) -> Result<TcpStream> {
        let result = tokio::time::timeout(Duration::from_secs(15), async {
            let Some(proxy) = &self.0 else {
                return Ok(TcpStream::connect((host, port)).await?);
            };
            let proxy_host = proxy
                .host_str()
                .unwrap_or_default()
                .trim_matches(['[', ']']);
            let proxy_port = proxy.port_or_known_default().unwrap_or(1080);
            match proxy.scheme() {
                "http" => {
                    let tcp = TcpStream::connect((proxy_host, proxy_port)).await?;
                    connect_http(tcp, host, port).await
                }
                _ => {
                    // Give the SOCKS server the name so the operating system never resolves the mail host locally.
                    let tcp = tokio_socks::tcp::Socks5Stream::connect(
                        (proxy_host, proxy_port),
                        (host, port),
                    )
                    .await
                    .map_err(|error| Error::Network(format!("SOCKS5 连接失败 ({error})")))?;
                    Ok(tcp.into_inner())
                }
            }
        })
        .await
        .map_err(|_| Error::Timeout("网络连接"))??;
        result.set_nodelay(true)?;
        Ok(result)
    }

    pub fn http_client(&self) -> Result<reqwest::Client> {
        let mut client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30));
        if let Some(mut url) = self.0.clone() {
            if url.scheme() == "socks5" {
                let _ = url.set_scheme("socks5h");
            }
            client = client.proxy(
                reqwest::Proxy::all(url.as_str()).map_err(|_| Error::invalid("代理地址无效"))?,
            );
        }
        client
            .build()
            .map_err(|_| Error::Network("无法初始化 HTTP 客户端".into()))
    }
}

async fn connect_http(mut tcp: TcpStream, host: &str, port: u16) -> Result<TcpStream> {
    let target = if host.parse::<std::net::Ipv6Addr>().is_ok() {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    tcp.write_all(format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n").as_bytes())
        .await?;
    let mut response = Vec::new();
    // Read exactly the CONNECT header. SMTP/IMAP greetings may arrive in the same packet.
    while response.len() < 8192 {
        response.push(tcp.read_u8().await?);
        if response.ends_with(b"\r\n\r\n") {
            let line = response.split(|b| *b == b'\n').next().unwrap_or_default();
            let status = std::str::from_utf8(line).ok().and_then(|line| {
                let mut pieces = line.split_whitespace();
                match (pieces.next(), pieces.next()) {
                    (Some("HTTP/1.0" | "HTTP/1.1"), Some(code)) => code.parse::<u16>().ok(),
                    _ => None,
                }
            });
            return match status {
                Some(200..=299) => Ok(tcp),
                Some(status) => Err(Error::Network(format!("HTTP 代理拒绝 CONNECT（{status}）"))),
                None => Err(Error::Network("HTTP 代理响应格式无效".into())),
            };
        }
    }
    Err(Error::Network("HTTP 代理响应头过长".into()))
}

pub fn validated_host(host: &str) -> Result<String> {
    let host = host.trim().trim_end_matches('.');
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>() {
        return Ok(ip.to_string());
    }
    if host.is_empty()
        || host.len() > 253
        || !host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return Err(Error::invalid("邮箱服务器主机名无效"));
    }
    Ok(host.to_ascii_lowercase())
}

pub fn tls_config() -> Arc<rustls::ClientConfig> {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            // Keep the TLS provider deterministic when several dependencies enable crypto features.
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .expect("ring supports TLS 1.2 and 1.3")
                .with_root_certificates(roots)
                .with_no_client_auth();
            Arc::new(config)
        })
        .clone()
}

pub async fn tls(host: &str, tcp: TcpStream) -> Result<tokio_rustls::client::TlsStream<TcpStream>> {
    let name =
        ServerName::try_from(host.to_owned()).map_err(|_| Error::invalid("无效的 TLS 服务器名"))?;
    TlsConnector::from(tls_config())
        .connect(name, tcp)
        .await
        .map_err(|error| Error::Network(format!("{host} 的 TLS 握手失败 ({error})")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncBufReadExt, BufReader},
        net::TcpListener,
    };

    #[tokio::test]
    async fn http_client_switches_between_direct_and_configured_proxy() {
        async fn serve(listener: TcpListener, expected: String, body: &'static str) {
            let mut socket = BufReader::new(listener.accept().await.unwrap().0);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line, expected);
            loop {
                line.clear();
                if socket.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket
                .get_mut()
                .write_all(response.as_bytes())
                .await
                .unwrap();
        }
        let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/model", target.local_addr().unwrap());
        let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
        let direct_server = tokio::spawn(serve(target, "GET /model HTTP/1.1\r\n".into(), "direct"));
        let proxy_server = tokio::spawn(serve(proxy, format!("GET {url} HTTP/1.1\r\n"), "proxy"));
        for (enabled, expected) in [(false, "direct"), (true, "proxy")] {
            let client = Route::from_setting(enabled, &proxy_url)
                .unwrap()
                .http_client()
                .unwrap();
            assert_eq!(
                client.get(&url).send().await.unwrap().text().await.unwrap(),
                expected
            );
        }
        direct_server.await.unwrap();
        proxy_server.await.unwrap();
    }

    #[tokio::test]
    async fn http_and_socks_tunnel_pass_original_host() {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = server.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let (mut http, _) = server.accept().await.unwrap();
            let mut request = vec![0; b"CONNECT mail.example.test:465 HTTP/1.1\r\nHost: mail.example.test:465\r\n\r\n".len()];
            http.read_exact(&mut request).await.unwrap();
            assert!(request.starts_with(b"CONNECT mail.example.test:465 "));
            http.write_all(b"HTTP/1.1 200 OK\r\n\r\n220 greeting\r\n")
                .await
                .unwrap();
            let (mut socks, _) = server.accept().await.unwrap();
            let mut hello = [0; 3];
            socks.read_exact(&mut hello).await.unwrap();
            assert_eq!(hello, [5, 1, 0]);
            socks.write_all(&[5, 0]).await.unwrap();
            let mut command = [0; 5];
            socks.read_exact(&mut command).await.unwrap();
            assert_eq!(&command[..4], &[5, 1, 0, 3]);
            let mut target = vec![0; command[4] as usize + 2];
            socks.read_exact(&mut target).await.unwrap();
            assert_eq!(&target[..target.len() - 2], b"mail.example.test");
            assert_eq!(&target[target.len() - 2..], &993u16.to_be_bytes());
            socks
                .write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 0])
                .await
                .unwrap();
        });
        let mut http = Route::from_setting(true, &format!("http://{endpoint}"))
            .unwrap()
            .connect("mail.example.test", 465)
            .await
            .unwrap();
        let mut greeting = [0; 14];
        http.read_exact(&mut greeting).await.unwrap();
        assert_eq!(&greeting, b"220 greeting\r\n");
        Route::from_setting(true, &format!("socks5://{endpoint}"))
            .unwrap()
            .connect("mail.example.test", 993)
            .await
            .unwrap();
        assert!(Route::from_setting(false, "invalid").is_ok());
        task.await.unwrap();
    }
}
