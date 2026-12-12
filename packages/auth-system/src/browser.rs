//! Sign-in through the player's own browser (authorization code flow with
//! PKCE, RFC 8252): the launcher opens Microsoft's page and Microsoft sends the
//! browser back to a one-off address on this machine with a single-use code.
//!
//! The password is only ever typed on Microsoft's page. The code is useless
//! without the PKCE verifier, which never leaves the launcher, and answers
//! without the random `state` of this sign-in are ignored.

use crate::{oauth_error, parse_token, AuthError, AuthResult, MicrosoftAuth, MinecraftSession};
use crate::{SCOPE, TOKEN_URL};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use reqwest::Url;
use sha2::{Digest, Sha256};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

const AUTHORIZE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
/// How long the player has to finish on Microsoft's page.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Browsers open spare connections that never send anything.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REQUEST_BYTES: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 32;

/// Removes the (already used) code from the address bar and the history. The
/// only script allowed on the page shown with [`BrowserTab::show`].
pub const CLEAN_URL_SCRIPT: &str = "history.replaceState(null,'','/')";

/// A sign-in waiting for the player. Dropping it closes the local address.
pub struct BrowserLogin {
    /// Microsoft page to open in the browser.
    pub url: String,
    ipv4: TcpListener,
    ipv6: Option<TcpListener>,
    redirect_uri: String,
    state: String,
    verifier: String,
}

/// The browser came back from Microsoft, with a code or with a refusal.
pub struct BrowserReturn {
    code: AuthResult<String>,
    tab: BrowserTab,
    redirect_uri: String,
    verifier: String,
}

/// The browser tab, still loading until it is given a page.
pub struct BrowserTab(TcpStream);

impl MicrosoftAuth {
    /// Prepare a browser sign-in. Nothing is sent until the URL is opened.
    pub async fn start_browser_flow(&self) -> AuthResult<BrowserLogin> {
        let ipv4 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.map_err(local)?;
        let port = ipv4.local_addr().map_err(local)?.port();
        // "localhost" may resolve to ::1 first; without IPv6 browsers use IPv4.
        let ipv6 = TcpListener::bind((Ipv6Addr::LOCALHOST, port)).await.ok();

        // Microsoft ignores the port of a registered `http://localhost`, but for
        // personal accounts only when the address ends in a slash.
        let redirect_uri = format!("http://localhost:{port}/");
        let state = random_token();
        let verifier = random_token();
        let url = Url::parse_with_params(
            AUTHORIZE_URL,
            &[
                ("client_id", self.client_id.as_str()),
                ("response_type", "code"),
                ("response_mode", "query"),
                ("redirect_uri", &redirect_uri),
                ("scope", SCOPE),
                ("state", &state),
                ("code_challenge", &challenge(&verifier)),
                ("code_challenge_method", "S256"),
                // Always let the player see and choose which account is used.
                ("prompt", "select_account"),
            ],
        )
        .map_err(|e| AuthError::AuthenticationFailed(e.to_string()))?;

        Ok(BrowserLogin {
            url: url.into(),
            ipv4,
            ipv6,
            redirect_uri,
            state,
            verifier,
        })
    }

    /// Complete the Minecraft sign-in. The tab is returned in every case, so
    /// the player can be told how it went.
    pub async fn complete_browser_flow(&self, back: BrowserReturn) -> (AuthResult<MinecraftSession>, BrowserTab) {
        let result = match back.code {
            Ok(code) => self.redeem(&code, &back.redirect_uri, &back.verifier).await,
            Err(error) => Err(error),
        };
        (result, back.tab)
    }

    async fn redeem(&self, code: &str, redirect_uri: &str, verifier: &str) -> AuthResult<MinecraftSession> {
        let body = self
            .post_form(
                TOKEN_URL,
                &[
                    ("grant_type", "authorization_code"),
                    ("client_id", &self.client_id),
                    ("code", code),
                    ("redirect_uri", redirect_uri),
                    ("code_verifier", verifier),
                    ("scope", SCOPE),
                ],
            )
            .await?;
        if let Some(error) = oauth_error(&body) {
            return Err(AuthError::AuthenticationFailed(error));
        }
        self.exchange(parse_token(body)?).await
    }
}

impl BrowserLogin {
    /// Wait until Microsoft sends the browser back (or the time runs out).
    pub async fn wait(self) -> AuthResult<BrowserReturn> {
        let (code, stream) = tokio::time::timeout(SIGN_IN_TIMEOUT, self.receive())
            .await
            .map_err(|_| AuthError::TokenExpired)?;
        Ok(BrowserReturn {
            code,
            tab: BrowserTab(stream),
            redirect_uri: self.redirect_uri,
            verifier: self.verifier,
        })
    }

    async fn receive(&self) -> (AuthResult<String>, TcpStream) {
        // Every connection on its own, so an idle one does not hold up the real one.
        let mut requests = JoinSet::new();
        loop {
            let accepted = tokio::select! {
                accepted = self.ipv4.accept(), if requests.len() < MAX_CONNECTIONS => accepted,
                accepted = accept_optional(&self.ipv6), if requests.len() < MAX_CONNECTIONS => accepted,
                Some(finished) = requests.join_next() => {
                    if let Ok(Some(answer)) = finished {
                        return answer;
                    }
                    continue;
                }
            };
            match accepted {
                Ok((stream, _)) => {
                    requests.spawn(read_callback(stream, self.state.clone()));
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
    }
}

impl BrowserTab {
    /// Show `html` in the tab. Best effort: the player may have closed it.
    pub async fn show(mut self, html: &str) {
        let script_hash = STANDARD.encode(Sha256::digest(CLEAN_URL_SCRIPT));
        let response = format!(
            "HTTP/1.1 200 OK\r\n\
             Content-Type: text/html; charset=utf-8\r\n\
             Content-Length: {}\r\n\
             Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; img-src data:; \
             script-src 'sha256-{script_hash}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
             Cache-Control: no-store\r\n\
             Referrer-Policy: no-referrer\r\n\
             X-Content-Type-Options: nosniff\r\n\
             Connection: close\r\n\r\n{html}",
            html.len()
        );
        send(&mut self.0, &response).await;
    }
}

async fn accept_optional(listener: &Option<TcpListener>) -> std::io::Result<(TcpStream, std::net::SocketAddr)> {
    match listener {
        Some(listener) => listener.accept().await,
        None => std::future::pending().await,
    }
}

/// Read one request: Microsoft's answer, or `None` for anything else (the
/// favicon, idle connections, other programs).
async fn read_callback(mut stream: TcpStream, state: String) -> Option<(AuthResult<String>, TcpStream)> {
    let head = tokio::time::timeout(REQUEST_TIMEOUT, read_head(&mut stream))
        .await
        .ok()??;
    let target = head.strip_prefix("GET ").and_then(|rest| rest.split(' ').next());
    match target.and_then(|target| parse_callback(target, &state)) {
        Some(code) => Some((code, stream)),
        None => {
            send(
                &mut stream,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await;
            None
        }
    }
}

async fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut chunk = [0u8; 2048];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = stream.read(&mut chunk).await.ok()?;
        if read == 0 || head.len() + read > MAX_REQUEST_BYTES {
            return None;
        }
        head.extend_from_slice(&chunk[..read]);
    }
    String::from_utf8(head).ok()
}

async fn send(stream: &mut TcpStream, response: &str) {
    let _ = tokio::time::timeout(REQUEST_TIMEOUT, async {
        stream.write_all(response.as_bytes()).await?;
        stream.shutdown().await
    })
    .await;
}

/// The code (or the refusal) in the address Microsoft sends the browser to.
/// `None` when it does not belong to this sign-in.
fn parse_callback(target: &str, state: &str) -> Option<AuthResult<String>> {
    let query = target.strip_prefix("/?")?;
    let url = Url::parse(&format!("http://localhost/?{query}")).ok()?;
    let value = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    if value("state")? != state {
        return None;
    }
    if let Some(code) = value("code") {
        return Some(Ok(code));
    }
    let error = value("error")?;
    Some(Err(if error == "access_denied" {
        AuthError::Cancelled
    } else {
        let description = value("error_description").unwrap_or_default();
        AuthError::AuthenticationFailed(match description.lines().next() {
            Some(line) if !line.is_empty() => format!("{error}: {line}"),
            _ => error,
        })
    }))
}

/// 64 hexadecimal characters from the system's random generator (244 random
/// bits), valid as a PKCE verifier.
fn random_token() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

/// PKCE S256 challenge of a verifier.
fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
}

fn local(error: std::io::Error) -> AuthError {
    AuthError::Network(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth() -> MicrosoftAuth {
        MicrosoftAuth::new(reqwest::Client::new(), "client-id")
    }

    fn param(url: &str, name: &str) -> String {
        let url = Url::parse(url).unwrap();
        let value = url.query_pairs().find(|(key, _)| key == name).unwrap().1;
        value.into_owned()
    }

    async fn request(address: &str, target: &str) -> TcpStream {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let head = format!("GET {target} HTTP/1.1\r\nHost: localhost\r\n\r\n");
        stream.write_all(head.as_bytes()).await.unwrap();
        stream
    }

    async fn answer(mut stream: TcpStream) -> String {
        let mut text = String::new();
        stream.read_to_string(&mut text).await.unwrap();
        text
    }

    #[test]
    fn pkce_challenge_matches_the_rfc() {
        // RFC 7636, appendix B.
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn random_tokens_are_valid_and_distinct() {
        let token = random_token();
        assert!((43..=128).contains(&token.len()));
        assert!(token.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(token, random_token());
    }

    #[test]
    fn callback_parsing() {
        assert_eq!(parse_callback("/?code=a%2Bb&state=s", "s").unwrap().unwrap(), "a+b");
        assert!(matches!(
            parse_callback("/?error=access_denied&state=s", "s"),
            Some(Err(AuthError::Cancelled))
        ));
        let error = parse_callback("/?error=server_error&error_description=Nope%0ATrace&state=s", "s");
        let error = error.unwrap().unwrap_err().to_string();
        assert!(
            error.contains("server_error: Nope") && !error.contains("Trace"),
            "{error}"
        );

        // Not an answer to this sign-in.
        assert!(parse_callback("/?code=a&state=other", "s").is_none());
        assert!(parse_callback("/?code=a", "s").is_none());
        assert!(parse_callback("/?state=s", "s").is_none());
        assert!(parse_callback("/favicon.ico", "s").is_none());
        assert!(parse_callback("/other?code=a&state=s", "s").is_none());
    }

    #[tokio::test]
    async fn sign_in_url_asks_for_this_attempt() {
        let login = auth().start_browser_flow().await.unwrap();
        assert!(login.url.starts_with(AUTHORIZE_URL));
        assert_eq!(param(&login.url, "client_id"), "client-id");
        assert_eq!(param(&login.url, "redirect_uri"), login.redirect_uri);
        // Without the final slash Microsoft rejects it for personal accounts.
        let port = login.ipv4.local_addr().unwrap().port();
        assert_eq!(login.redirect_uri, format!("http://localhost:{port}/"));
        assert_eq!(param(&login.url, "code_challenge"), challenge(&login.verifier));
        assert_eq!(param(&login.url, "code_challenge_method"), "S256");
        // The verifier is the secret half: it must not travel through the browser.
        assert!(!login.url.contains(&login.verifier));
    }

    #[tokio::test]
    async fn only_the_matching_answer_ends_the_wait() {
        let login = auth().start_browser_flow().await.unwrap();
        let address = login.ipv4.local_addr().unwrap().to_string();
        let state = login.state.clone();
        let waiting = tokio::spawn(login.wait());

        // A spare connection that stays silent must not block the rest.
        let _idle = TcpStream::connect(&address).await.unwrap();
        for target in ["/favicon.ico", "/?code=stolen&state=guess"] {
            let reply = answer(request(&address, target).await).await;
            assert!(reply.starts_with("HTTP/1.1 404"), "{reply}");
        }

        let browser = request(&address, &format!("/?code=good&state={state}")).await;
        let back = waiting.await.unwrap().unwrap();
        assert_eq!(back.code.as_deref().unwrap(), "good");

        back.tab.show("<p>¡Listo!</p>").await;
        let reply = answer(browser).await;
        assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
        assert!(reply.contains("Content-Security-Policy: default-src 'none'"));
        assert!(reply.ends_with("\r\n\r\n<p>¡Listo!</p>"), "{reply}");
        // The local address is gone once the sign-in is over.
        assert!(TcpStream::connect(&address).await.is_err());
    }

    #[tokio::test]
    async fn refusal_keeps_the_tab_to_explain_it() {
        let auth = auth();
        let login = auth.start_browser_flow().await.unwrap();
        let address = login.ipv4.local_addr().unwrap().to_string();
        let target = format!("/?error=access_denied&state={}", login.state);
        let waiting = tokio::spawn(login.wait());
        let browser = request(&address, &target).await;

        let (result, tab) = auth.complete_browser_flow(waiting.await.unwrap().unwrap()).await;
        assert!(matches!(result, Err(AuthError::Cancelled)));
        tab.show("no").await;
        assert!(answer(browser).await.ends_with("no"));
    }
}
