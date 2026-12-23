//! OAuth for Granola's MCP server: metadata discovery, dynamic client
//! registration, authorization code + PKCE over a loopback redirect, and
//! refresh-token rotation. Tokens live in the desktop keyring.

use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

const CLIENT_NAME: &str = "Oats (unofficial Linux client)";
const SCOPE: &str = "openid profile email offline_access";
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Clone, Serialize, Deserialize)]
pub struct Tokens {
    client_id: String,
    pub access_token: String,
    refresh_token: Option<String>,
    /// Unix seconds.
    expires_at: i64,
    token_endpoint: String,
    revocation_endpoint: Option<String>,
}

impl Tokens {
    pub fn needs_refresh(&self) -> bool {
        chrono::Utc::now().timestamp() + 60 >= self.expires_at
    }
}

#[derive(Deserialize)]
struct ResourceMetadata {
    authorization_servers: Vec<String>,
}

#[derive(Deserialize)]
struct ServerMetadata {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    registration_endpoint: String,
    revocation_endpoint: Option<String>,
}

#[derive(Deserialize)]
struct Registration {
    client_id: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

fn random_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow!("no system randomness: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Endpoints come from a metadata document, so never follow one onto plain HTTP.
/// The debug mock server on loopback is the only exception.
fn check_endpoint(endpoint: &str) -> Result<()> {
    let url = Url::parse(endpoint)?;
    let mock = cfg!(debug_assertions) && url.host_str() == Some("127.0.0.1");
    if url.scheme() != "https" && !mock {
        bail!("refusing a sign-in endpoint that isn't HTTPS");
    }
    Ok(())
}

async fn json<T: serde::de::DeserializeOwned>(resp: reqwest::Response, what: &str) -> Result<T> {
    let status = resp.status();
    let body = resp.text().await?;
    if !status.is_success() {
        // OAuth error bodies carry a code and description, never the tokens.
        let detail = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v["error_description"].as_str().or(v["error"].as_str()).map(String::from))
            .unwrap_or_default();
        bail!("{what} failed ({status}) {detail}");
    }
    serde_json::from_str(&body).with_context(|| format!("{what}: unexpected response"))
}

async fn discover(http: &reqwest::Client, mcp_url: &str) -> Result<ServerMetadata> {
    let mut well_known = Url::parse(mcp_url)?;
    let path = well_known.path().trim_end_matches('/').to_string();
    well_known.set_path(&format!("/.well-known/oauth-protected-resource{path}"));
    let resource: ResourceMetadata = json(http.get(well_known).send().await?, "Discovery").await?;
    let server = resource.authorization_servers.first().context("Granola lists no sign-in server")?;
    check_endpoint(server)?;
    let url = format!("{}/.well-known/oauth-authorization-server", server.trim_end_matches('/'));
    let meta: ServerMetadata = json(http.get(url).send().await?, "Discovery").await?;
    for endpoint in [&meta.authorization_endpoint, &meta.token_endpoint, &meta.registration_endpoint] {
        check_endpoint(endpoint)?;
    }
    if let Some(endpoint) = &meta.revocation_endpoint {
        check_endpoint(endpoint)?;
    }
    Ok(meta)
}

/// Run the whole browser sign-in. `open` receives the URL to show the user.
pub async fn sign_in(http: &reqwest::Client, mcp_url: &str, open: impl FnOnce(&str) -> Result<()>) -> Result<Tokens> {
    let meta = discover(http, mcp_url).await?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let redirect_uri = format!("http://127.0.0.1:{}/callback", listener.local_addr()?.port());

    // The redirect must match what was registered, port included, so each
    // sign-in registers its own public client.
    let registration: Registration = json(
        http.post(&meta.registration_endpoint)
            .json(&serde_json::json!({
                "client_name": CLIENT_NAME,
                "redirect_uris": [redirect_uri],
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": "none",
            }))
            .send()
            .await?,
        "Client registration",
    )
    .await?;

    let verifier = random_token()?;
    let state = random_token()?;
    let mut authorize = Url::parse(&meta.authorization_endpoint)?;
    authorize
        .query_pairs_mut()
        .append_pair("client_id", &registration.client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("code_challenge", &challenge(&verifier))
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state)
        .append_pair("resource", mcp_url);
    open(authorize.as_str())?;

    let code = tokio::time::timeout(SIGN_IN_TIMEOUT, wait_for_code(listener, &state, &meta.issuer))
        .await
        .map_err(|_| anyhow!("Sign-in timed out. Try again."))??;

    let token: TokenResponse = json(
        http.post(&meta.token_endpoint)
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", &redirect_uri),
                ("client_id", &registration.client_id),
                ("code_verifier", &verifier),
                ("resource", mcp_url),
            ])
            .send()
            .await?,
        "Sign-in",
    )
    .await?;
    Ok(Tokens {
        client_id: registration.client_id,
        access_token: token.access_token,
        refresh_token: token.refresh_token,
        expires_at: chrono::Utc::now().timestamp() + token.expires_in.unwrap_or(300),
        token_endpoint: meta.token_endpoint,
        revocation_endpoint: meta.revocation_endpoint,
    })
}

async fn wait_for_code(listener: TcpListener, state: &str, issuer: &str) -> Result<String> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        let mut buf = vec![0u8; 8192];
        let mut len = 0;
        // Only the request line matters. A silent connection must not block the real one.
        let read = tokio::time::timeout(Duration::from_secs(5), async {
            while len < buf.len() && !buf[..len].contains(&b'\n') {
                match stream.read(&mut buf[len..]).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => len += n,
                }
            }
        });
        let _ = read.await;
        let request = String::from_utf8_lossy(&buf[..len]).into_owned();
        let target = request.split_whitespace().nth(1).unwrap_or_default();
        let outcome = parse_callback(target, state, issuer);
        let (status, message) = match &outcome {
            None => ("404 Not Found", "Not found."),
            Some(Ok(_)) => ("200 OK", "You're signed in. You can close this tab and go back to Oats."),
            Some(Err(_)) => ("400 Bad Request", "Sign-in didn't finish. Go back to Oats and try again."),
        };
        let body = format!("<!doctype html><meta charset=utf-8><title>Oats</title><body style=\"font:16px system-ui;margin:20vh auto;max-width:26rem\"><p>{message}</p>");
        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
        if let Some(result) = outcome {
            return result;
        }
    }
}

/// None: not our callback (a favicon request, or a request with the wrong
/// state), so keep waiting for the real one.
fn parse_callback(target: &str, state: &str, issuer: &str) -> Option<Result<String>> {
    let url = Url::parse("http://127.0.0.1").ok()?.join(target).ok()?;
    if url.path() != "/callback" {
        return None;
    }
    let get = |key: &str| url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned());
    if get("state").as_deref() != Some(state) {
        return None;
    }
    if get("iss").is_some_and(|iss| iss != issuer) {
        return Some(Err(anyhow!("The sign-in response came from an unexpected server")));
    }
    if let Some(error) = get("error") {
        return Some(Err(anyhow!("Granola refused the sign-in: {}", get("error_description").unwrap_or(error))));
    }
    Some(get("code").context("The sign-in response had no code"))
}

pub enum RefreshError {
    /// The grant is gone: the user has to sign in again.
    SignedOut,
    Other(anyhow::Error),
}

pub async fn refresh(http: &reqwest::Client, mcp_url: &str, tokens: &Tokens) -> Result<Tokens, RefreshError> {
    let Some(refresh_token) = &tokens.refresh_token else { return Err(RefreshError::SignedOut) };
    let resp = http
        .post(&tokens.token_endpoint)
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", &tokens.client_id),
            ("resource", mcp_url),
        ])
        .send()
        .await
        .map_err(|e| RefreshError::Other(e.into()))?;
    if matches!(resp.status().as_u16(), 400 | 401) {
        return Err(RefreshError::SignedOut);
    }
    let new: TokenResponse = json(resp, "Session refresh").await.map_err(RefreshError::Other)?;
    Ok(Tokens {
        access_token: new.access_token,
        refresh_token: new.refresh_token.or_else(|| tokens.refresh_token.clone()),
        expires_at: chrono::Utc::now().timestamp() + new.expires_in.unwrap_or(300),
        ..tokens.clone()
    })
}

pub async fn revoke(http: &reqwest::Client, tokens: &Tokens) {
    if let (Some(endpoint), Some(token)) = (&tokens.revocation_endpoint, &tokens.refresh_token) {
        let form = [("token", token.as_str()), ("client_id", tokens.client_id.as_str())];
        if let Err(e) = http.post(endpoint).form(&form).send().await {
            log::warn!("couldn't revoke the session: {e}");
        }
    }
}

// --- storage -------------------------------------------------------------

/// The keyring API blocks on its own runtime, which isn't allowed inside ours, so
/// each call gets a plain thread.
fn with_keyring<T: Send>(f: impl FnOnce(keyring::Entry) -> keyring::Result<T> + Send) -> keyring::Result<T> {
    std::thread::scope(|s| {
        s.spawn(|| keyring::Entry::new("rusty-oats", "granola").and_then(f))
            .join()
            .unwrap_or(Err(keyring::Error::NoEntry))
    })
}

fn fallback_file() -> PathBuf {
    crate::store::data_dir().join("session.json")
}

/// Keyring first. Desktops without a Secret Service get a 0600 file.
pub fn save(tokens: &Tokens) -> Result<()> {
    let text = serde_json::to_string(tokens)?;
    match with_keyring(|e| e.set_password(&text)) {
        Ok(()) => {
            let _ = std::fs::remove_file(fallback_file());
            Ok(())
        }
        Err(e) => {
            log::warn!("no usable keyring ({e}); storing the session in a private file");
            crate::store::write_private(&fallback_file(), text.as_bytes())
        }
    }
}

pub fn load() -> Option<Tokens> {
    // The file exists only when the last save couldn't reach the keyring, so it is the newer copy.
    let text = std::fs::read_to_string(fallback_file())
        .ok()
        .or_else(|| with_keyring(|e| e.get_password()).ok())?;
    serde_json::from_str(&text).ok()
}

pub fn clear() {
    let _ = with_keyring(|e| e.delete_credential());
    let _ = std::fs::remove_file(fallback_file());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc_7636_example() {
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn callback_checks_state_and_issuer() {
        let iss = "https://auth.example";
        assert!(parse_callback("/favicon.ico", "s", iss).is_none());
        assert!(parse_callback("/callback?code=c&state=wrong", "s", iss).is_none());
        assert_eq!(parse_callback("/callback?code=c&state=s", "s", iss).unwrap().unwrap(), "c");
        assert!(parse_callback("/callback?code=c&state=s&iss=https://evil.example", "s", iss).unwrap().is_err());
        assert!(parse_callback("/callback?error=access_denied&state=s", "s", iss).unwrap().is_err());
    }

    #[test]
    fn plain_http_endpoints_are_refused() {
        assert!(check_endpoint("https://auth.example/token").is_ok());
        assert!(check_endpoint("http://auth.example/token").is_err());
    }
}
