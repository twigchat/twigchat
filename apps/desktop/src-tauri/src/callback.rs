use crate::twitch::REDIRECT_URI;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use url::{Position, Url, form_urlencoded};

pub(crate) struct Callback {
    listener: TcpListener,
    other_family: Option<TcpListener>,
    redirect: Url,
}

impl Callback {
    pub(crate) async fn bind() -> Result<Self, String> {
        Self::bind_redirect(Url::parse(REDIRECT_URI).expect("invalid Twitch redirect URI")).await
    }

    #[cfg(test)]
    pub(crate) async fn for_test() -> (Self, std::net::SocketAddr) {
        let mut redirect = Url::parse(REDIRECT_URI).unwrap();
        redirect.set_port(Some(0)).unwrap();
        let callback = Self::bind_redirect(redirect).await.unwrap();
        let address = (Ipv4Addr::LOCALHOST, callback.redirect.port().unwrap()).into();
        (callback, address)
    }

    pub(crate) async fn bind_redirect(mut redirect: Url) -> Result<Self, String> {
        let mut port = redirect
            .port_or_known_default()
            .expect("missing redirect port");
        let mut listeners = Vec::with_capacity(2);
        for ip in [
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
        ] {
            match TcpListener::bind((ip, port)).await {
                Ok(listener) => {
                    // When requesting an ephemeral port, reserve the same one on both families.
                    port = listener
                        .local_addr()
                        .map_err(|_| "Couldn't read the callback address.")?
                        .port();
                    listeners.push(listener);
                }
                Err(error) if family_unavailable(&error) => continue,
                Err(_) => {
                    return Err(format!(
                        "Couldn't open the sign-in callback on port {port}."
                    ));
                }
            }
        }
        let listener = listeners
            .pop()
            .ok_or("Localhost is unavailable for sign-in.")?;
        redirect
            .set_port(Some(port))
            .expect("invalid redirect port");
        Ok(Self {
            listener,
            other_family: listeners.pop(),
            redirect,
        })
    }

    pub(crate) fn redirect(&self) -> &Url {
        &self.redirect
    }

    pub(crate) async fn code(&self, state: &str) -> Result<String, String> {
        let host = &self.redirect[Position::BeforeHost..Position::AfterPort];
        loop {
            let incoming = match &self.other_family {
                Some(other) => tokio::select! {
                    incoming = self.listener.accept() => incoming,
                    incoming = other.accept() => incoming,
                },
                None => self.listener.accept().await,
            };
            let (mut socket, _) = incoming.map_err(|_| "The sign-in callback closed.")?;
            let head = timeout(Duration::from_secs(2), read_headers(&mut socket)).await;
            let result = match head {
                Ok(Some(head)) => parse_redirect(&head, host, self.redirect.path(), state),
                _ => None,
            };
            match result {
                Some(Ok(code)) => {
                    respond(
                        &mut socket,
                        "200 OK",
                        "Return to Twigchat to finish signing in.",
                    )
                    .await;
                    return Ok(code);
                }
                Some(Err(message)) => {
                    respond(&mut socket, "200 OK", message).await;
                    return Err(message.to_string());
                }
                None => {
                    respond(
                        &mut socket,
                        "400 Bad Request",
                        "This request doesn't match the pending sign-in.",
                    )
                    .await
                }
            }
        }
    }
}

fn family_unavailable(error: &io::Error) -> bool {
    // Windows may report WSAEAFNOSUPPORT when IPv6 is disabled.
    matches!(
        error.kind(),
        ErrorKind::AddrNotAvailable | ErrorKind::Unsupported
    ) || (cfg!(windows) && error.raw_os_error() == Some(10047))
}

async fn read_headers(socket: &mut TcpStream) -> Option<String> {
    const LIMIT: usize = 8192;
    let mut buffer = [0; LIMIT];
    let mut used: usize = 0;
    while used < LIMIT {
        let count = socket.read(&mut buffer[used..]).await.ok()?;
        if count == 0 {
            return None;
        }
        let start = used.saturating_sub(3);
        used += count;
        if let Some(end) = buffer[start..used]
            .windows(4)
            .position(|bytes| bytes == b"\r\n\r\n")
        {
            return String::from_utf8(buffer[..start + end].to_vec()).ok();
        }
    }
    None
}

fn parse_redirect(
    head: &str,
    host: &str,
    path: &str,
    expected_state: &str,
) -> Option<Result<String, &'static str>> {
    let mut lines = head.split("\r\n");
    let mut request = lines.next()?.split_whitespace();
    let method = request.next()?;
    let (target_path, query) = request.next()?.split_once('?')?;
    if method != "GET"
        || target_path != path
        || request.next()? != "HTTP/1.1"
        || request.next().is_some()
    {
        return None;
    }
    let mut hosts = lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("Host").then(|| value.trim())
    });
    if !hosts.next()?.eq_ignore_ascii_case(host) || hosts.next().is_some() {
        return None;
    }
    let mut state = None;
    let mut code = None;
    let mut error = None;
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "state" if state.is_none() => state = Some(value),
            "code" if code.is_none() && !value.is_empty() => code = Some(value),
            "error" if error.is_none() && !value.is_empty() => error = Some(value),
            "state" | "code" | "error" => return None,
            _ => {}
        }
    }
    if state.as_deref() != Some(expected_state) {
        return None;
    }
    match (code, error.as_deref()) {
        (Some(code), None) => Some(Ok(code.into_owned())),
        (None, Some("access_denied")) => {
            Some(Err("Sign-in was declined. You can try again in Twigchat."))
        }
        (None, Some(_)) => Some(Err(
            "Sign-in could not be authorized. Try again in Twigchat.",
        )),
        _ => None,
    }
}

async fn respond(socket: &mut TcpStream, status: &str, message: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{message}",
        message.len()
    );
    let _ = socket.write_all(response.as_bytes()).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    async fn bind_port(port: u16) -> Result<Callback, String> {
        let mut redirect = Url::parse(REDIRECT_URI).unwrap();
        redirect.set_port(Some(port)).unwrap();
        Callback::bind_redirect(redirect).await
    }

    async fn browser_get(address: SocketAddr, target: &str) -> String {
        let mut browser = TcpStream::connect(address).await.unwrap();
        let request = format!(
            "GET {target} HTTP/1.1\r\nHost: localhost:{}\r\nConnection: close\r\n\r\n",
            address.port()
        );
        browser.write_all(request.as_bytes()).await.unwrap();
        let mut response = String::new();
        browser.read_to_string(&mut response).await.unwrap();
        response
    }

    #[tokio::test]
    async fn returns_the_authorized_code_to_rust() {
        let (callback, address) = Callback::for_test().await;
        let receive = tokio::spawn(async move { callback.code("this-attempt").await });
        let response = browser_get(address, "/?code=viewer%2Bgrant&state=this-attempt").await;
        assert_eq!(receive.await.unwrap().unwrap(), "viewer+grant");
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(!response.contains("viewer"));
        assert!(!response.contains("this-attempt"));
    }

    #[tokio::test]
    async fn consent_denial_finishes_the_attempt_and_releases_the_port() {
        let (callback, address) = Callback::for_test().await;
        let receive = tokio::spawn(async move { callback.code("this-attempt").await });
        let response = browser_get(address, "/?error=access_denied&state=this-attempt").await;
        assert!(response.contains("declined"));
        let denial = timeout(Duration::from_secs(2), receive)
            .await
            .unwrap()
            .unwrap()
            .unwrap_err();
        assert!(denial.contains("declined"));
        assert!(!denial.contains("this-attempt"));
        assert!(bind_port(address.port()).await.is_ok());
    }

    #[tokio::test]
    async fn unrelated_requests_leave_the_real_attempt_pending() {
        let (callback, address) = Callback::for_test().await;
        let receive = tokio::spawn(async move { callback.code("matching-state").await });
        for target in [
            "/favicon.ico?state=matching-state&code=unused",
            "/?state=other-attempt&code=unused",
            "/?state=other-attempt&error=access_denied",
            "/?state=matching-state&state=other-attempt&code=unused",
        ] {
            let rejected = browser_get(address, target).await;
            assert!(rejected.starts_with("HTTP/1.1 400"));
            assert!(!rejected.contains("unused"));
            assert!(!rejected.contains("matching-state"));
        }
        browser_get(address, "/?state=matching-state&code=accepted").await;
        assert_eq!(receive.await.unwrap().unwrap(), "accepted");
    }

    #[tokio::test]
    async fn an_occupied_port_is_retryable_after_cancelling_the_pending_attempt() {
        let (callback, address) = Callback::for_test().await;
        let port = address.port();
        let receive = tokio::spawn(async move { callback.code("active").await });
        assert!(bind_port(port).await.is_err());
        receive.abort();
        assert!(receive.await.unwrap_err().is_cancelled());
        assert!(bind_port(port).await.is_ok());
    }

    async fn available_ipv6_listener() -> Option<TcpListener> {
        match TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).await {
            Ok(socket) => Some(socket),
            Err(error) if family_unavailable(&error) => None,
            Err(error) => panic!("IPv6 loopback failed: {error}"),
        }
    }

    #[tokio::test]
    async fn accepts_an_ipv6_localhost_redirect() {
        let Some(probe) = available_ipv6_listener().await else {
            return;
        };
        drop(probe);
        let (callback, ipv4) = Callback::for_test().await;
        let address = SocketAddr::from((Ipv6Addr::LOCALHOST, ipv4.port()));
        let receive = tokio::spawn(async move { callback.code("this-attempt").await });
        let response = browser_get(address, "/?code=from-v6&state=this-attempt").await;
        assert!(response.starts_with("HTTP/1.1 200"));
        assert_eq!(receive.await.unwrap().unwrap(), "from-v6");
    }

    #[tokio::test]
    async fn an_occupied_ipv6_port_aborts_the_bind_and_releases_ipv4() {
        let Some(occupied) = available_ipv6_listener().await else {
            return;
        };
        let port = occupied.local_addr().unwrap().port();
        assert!(bind_port(port).await.is_err());
        let ipv4 = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        drop(ipv4);
        drop(occupied);
        assert!(bind_port(port).await.is_ok());
    }
}
