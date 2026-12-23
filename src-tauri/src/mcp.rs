//! A small MCP client over Streamable HTTP: just what calling tools needs.

use crate::auth::{self, RefreshError, Tokens};
use anyhow::{anyhow, bail, Context, Result};
use reqwest::StatusCode;
use serde_json::{json, Value};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tokio::sync::Mutex;

const PROTOCOL_VERSION: &str = "2025-06-18";
pub const SIGNED_OUT: &str = "You're signed out of Granola. Sign in to continue.";

pub fn server_url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("OATS_MCP_URL") {
        return url;
    }
    "https://mcp.granola.ai/mcp".into()
}

pub struct Client {
    pub http: reqwest::Client,
    pub url: String,
    /// Held across a refresh: Granola rotates refresh tokens, so two refreshes
    /// at once would invalidate each other.
    tokens: Mutex<Option<Tokens>>,
    session: Mutex<Option<Session>>,
    next_id: AtomicU64,
}

#[derive(Clone)]
struct Session {
    id: Option<String>,
    version: String,
}

enum Reply {
    Result(Value),
    Unauthorized,
    SessionExpired,
}

impl Client {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: reqwest::Client::builder()
                .user_agent(concat!("rusty-oats/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(15))
                .read_timeout(Duration::from_secs(90))
                .build()?,
            url: server_url(),
            tokens: Mutex::new(auth::load()),
            session: Mutex::new(None),
            next_id: AtomicU64::new(1),
        })
    }

    pub async fn signed_in(&self) -> bool {
        self.tokens.lock().await.is_some()
    }

    pub async fn set_tokens(&self, tokens: Tokens) -> Result<()> {
        auth::save(&tokens)?;
        *self.tokens.lock().await = Some(tokens);
        *self.session.lock().await = None;
        Ok(())
    }

    pub async fn sign_out(&self) {
        let old = self.tokens.lock().await.take();
        *self.session.lock().await = None;
        auth::clear();
        if let Some(tokens) = old {
            auth::revoke(&self.http, &tokens).await;
        }
    }

    /// A usable access token. `rejected` is one the server just refused.
    async fn access_token(&self, rejected: Option<&str>) -> Result<String> {
        let mut guard = self.tokens.lock().await;
        let tokens = guard.as_ref().context(SIGNED_OUT)?;
        if !tokens.needs_refresh() && rejected != Some(tokens.access_token.as_str()) {
            return Ok(tokens.access_token.clone());
        }
        match auth::refresh(&self.http, &self.url, tokens).await {
            Ok(new) => {
                // Persist before use: the old refresh token is already spent.
                if let Err(e) = auth::save(&new) {
                    log::error!("couldn't store the refreshed session: {e:#}");
                }
                let access = new.access_token.clone();
                *guard = Some(new);
                Ok(access)
            }
            Err(RefreshError::SignedOut) => {
                *guard = None;
                auth::clear();
                bail!(SIGNED_OUT)
            }
            Err(RefreshError::Other(e)) => Err(e.context("Couldn't reach Granola")),
        }
    }

    async fn post(&self, token: &str, session: Option<&Session>, body: &Value) -> Result<(Reply, Option<String>)> {
        let mut req = self
            .http
            .post(&self.url)
            .bearer_auth(token)
            .header("accept", "application/json, text/event-stream")
            .json(body);
        if let Some(session) = session {
            req = req.header("mcp-protocol-version", &session.version);
            if let Some(id) = &session.id {
                req = req.header("mcp-session-id", id);
            }
        }
        let mut resp = req.send().await.context("Couldn't reach Granola")?;
        let session_id = resp.headers().get("mcp-session-id").and_then(|v| v.to_str().ok()).map(String::from);
        match resp.status() {
            StatusCode::UNAUTHORIZED => return Ok((Reply::Unauthorized, None)),
            StatusCode::NOT_FOUND if session.is_some_and(|s| s.id.is_some()) => return Ok((Reply::SessionExpired, None)),
            StatusCode::TOO_MANY_REQUESTS => bail!("Granola's rate limit was reached. Wait a minute and try again."),
            s if !s.is_success() => bail!("Granola answered with an error ({s})"),
            _ => {}
        }
        let Some(id) = body.get("id") else { return Ok((Reply::Result(Value::Null), session_id)) };

        let is_stream = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/event-stream"));
        let message = if is_stream {
            let mut events = SseBuffer::default();
            loop {
                // Stop at our answer; the server may keep the stream open.
                let chunk = resp.chunk().await?.context("Granola closed the connection early")?;
                if let Some(m) = events.push(&chunk).into_iter().find(|m| m.get("id") == Some(id)) {
                    break m;
                }
            }
        } else {
            resp.json().await.context("Granola sent an unreadable answer")?
        };
        if let Some(error) = message.get("error") {
            bail!("Granola: {}", error["message"].as_str().unwrap_or("unknown error"));
        }
        Ok((Reply::Result(message["result"].clone()), session_id))
    }

    fn request(&self, method: &str, params: Value) -> Value {
        json!({ "jsonrpc": "2.0", "id": self.next_id.fetch_add(1, Ordering::Relaxed), "method": method, "params": params })
    }

    async fn ensure_session(&self, token: &str) -> Result<Option<Session>> {
        let mut guard = self.session.lock().await;
        if guard.is_none() {
            let body = self.request(
                "initialize",
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {},
                    "clientInfo": { "name": "rusty-oats", "version": env!("CARGO_PKG_VERSION") }
                }),
            );
            let (reply, id) = self.post(token, None, &body).await?;
            let Reply::Result(result) = reply else { return Ok(None) };
            let version = result["protocolVersion"].as_str().unwrap_or(PROTOCOL_VERSION).to_string();
            let session = Session { id, version };
            self.post(token, Some(&session), &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await?;
            *guard = Some(session);
        }
        Ok(guard.clone())
    }

    async fn call(&self, method: &str, params: Value) -> Result<Value> {
        let mut rejected: Option<String> = None;
        for _ in 0..3 {
            let token = self.access_token(rejected.as_deref()).await?;
            let Some(session) = self.ensure_session(&token).await? else {
                rejected = Some(token);
                continue;
            };
            match self.post(&token, Some(&session), &self.request(method, params.clone())).await?.0 {
                Reply::Result(value) => return Ok(value),
                Reply::Unauthorized => rejected = Some(token),
                Reply::SessionExpired => *self.session.lock().await = None,
            }
        }
        Err(anyhow!("Granola keeps rejecting this session. Sign out and in again."))
    }

    pub async fn tool_names(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        let mut params = json!({});
        for _ in 0..20 {
            let page = self.call("tools/list", params).await?;
            names.extend(page["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().map(String::from)));
            match page["nextCursor"].as_str() {
                Some(cursor) => params = json!({ "cursor": cursor }),
                None => break,
            }
        }
        Ok(names)
    }

    /// Call a tool and return its text.
    pub async fn tool(&self, name: &str, arguments: Value) -> Result<String> {
        let result = self.call("tools/call", json!({ "name": name, "arguments": arguments })).await?;
        let text = result["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["text"].as_str())
            .filter(|t| !is_conversation_trailer(t))
            .collect::<Vec<_>>()
            .join("\n");
        if result["isError"].as_bool() == Some(true) {
            bail!("Granola: {}", text.chars().take(400).collect::<String>());
        }
        Ok(text)
    }
}

/// Granola appends a separate `{"conversation_id": ...}` block meant for chat assistants.
fn is_conversation_trailer(text: &str) -> bool {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| v.as_object().map(|o| o.len() == 1 && o.contains_key("conversation_id")))
        .unwrap_or(false)
}

/// Reassembles server-sent events from arbitrary byte chunks.
#[derive(Default)]
struct SseBuffer {
    bytes: Vec<u8>,
    data: String,
}

impl SseBuffer {
    fn push(&mut self, chunk: &[u8]) -> Vec<Value> {
        self.bytes.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(end) = self.bytes.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.bytes.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                if let Ok(value) = serde_json::from_str(&self.data) {
                    out.push(value);
                }
                self.data.clear();
            } else if let Some(data) = line.strip_prefix("data:") {
                if !self.data.is_empty() {
                    self.data.push('\n');
                }
                self.data.push_str(data.strip_prefix(' ').unwrap_or(data));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_survives_split_chunks_and_multibyte_text() {
        let raw = "event: message\r\ndata: {\"id\":1,\"result\":\"caf\u{e9}\"}\r\n\r\n: ping\n\ndata: {\"id\":2}\n\n".as_bytes();
        for size in [1, 3, 7, raw.len()] {
            let mut sse = SseBuffer::default();
            let got: Vec<Value> = raw.chunks(size).flat_map(|c| sse.push(c)).collect();
            assert_eq!(got, vec![json!({"id":1,"result":"café"}), json!({"id":2})]);
        }
    }

    #[test]
    fn trailer_is_recognised() {
        assert!(is_conversation_trailer(r#"{"conversation_id":"x"}"#));
        assert!(!is_conversation_trailer(r#"{"conversation_id":"x","url":"y"}"#));
        assert!(!is_conversation_trailer("hello"));
    }
}
