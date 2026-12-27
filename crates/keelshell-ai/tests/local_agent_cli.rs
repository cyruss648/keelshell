//! Opt-in interoperability with installed native CLIs and owned loopback services.
//!
//! Run the ignored cases with absolute `KEELSHELL_CODEX_EXECUTABLE` and
//! `KEELSHELL_CLAUDE_EXECUTABLE` paths. Selected-directory cases also need
//! `KEELSHELL_DIRECTORY_LAUNCHER` and `KEELSHELL_PROJECT_CANARY_EXECUTABLE`
//! pointing to the built `local_agent_directory_process` fixture.
//! For a separate run of the two isolated cancellation cases, set
//! `KEELSHELL_CLI_FIXTURE_EARLY_RECEIPT_DIR` instead of the normal receipt
//! directory to cancel after the complete POST but before any response headers.
//! Run each invalid-credentials test separately with `--ignored --exact <name>`
//! and a fresh working directory containing empty `home`, `temp` and `receipts`
//! directories. Set only `KEELSHELL_CLI_FIXTURE_DENIAL_DIR` among the three
//! receipt modes, pointing to the absolute `receipts` directory.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use keelshell_ai::{
    ContextDraft, LocalAgentClient, LocalAgentConfig, LocalAgentCredential, LocalAgentKind,
    LocalAgentLimits, LocalAgentWorkingDirectory, LocalAskDiagnostic, LocalAskDiagnostics,
    LocalAskErrorKind, LocalAskProgress, LocalAskStage, LocalAskTextEvent, PreparedLocalAsk,
    RequestCancellation,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::process::Command;

#[path = "local_agent_cli/denial.rs"]
mod denial;

const DIRECTORY_CANARIES: [&str; 6] = [
    "keelshell-unreviewed-project-config-canary",
    "keelshell-unreviewed-selected-instructions-canary",
    "keelshell-unreviewed-ancestor-instructions-canary",
    "keelshell-unreviewed-selected-skill-canary",
    "keelshell-unreviewed-model-instructions-canary",
    "keelshell-unreviewed-project-environment-canary",
];
const SSH_SELECTION: &str = "explicit-owned-ssh-selection";
const FIRST: &str = "controlled fixture answer";
const ANSWER: &str = "controlled fixture answer with a second fragment";
const QUESTION: &str = "explicit-loopback-question";
const UNREVIEWED_CANARY: &str = "keelshell-unreviewed-ancestor-rule-canary";
const LOGIN_CANARY: &str = "keelshell-unreviewed-login-canary";
const ENV_CANARY: &str = "keelshell-unreviewed-environment-canary";
const EXPLICIT_TOKEN: &str = "owned-ephemeral-key";
const EARLY_RECEIPTS: &str = "KEELSHELL_CLI_FIXTURE_EARLY_RECEIPT_DIR";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Answer,
    Cancel,
    CancelBeforeHeaders,
    Denied,
}

fn model(kind: LocalAgentKind) -> &'static str {
    match kind {
        LocalAgentKind::Codex => "gpt-6-sol",
        LocalAgentKind::ClaudeCode => "claude-sonnet-4-6",
    }
}

struct Server {
    review: Arc<OnceLock<ReviewedInput>>,
    endpoint: String,
    text_observed: mpsc::Sender<()>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<io::Result<Vec<Value>>>>,
}

impl Server {
    fn start(kind: LocalAgentKind, outcome: Outcome, cancellation: RequestCancellation) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let endpoint = format!(
            "http://{}{}",
            listener.local_addr().unwrap(),
            if kind == LocalAgentKind::Codex {
                "/v1"
            } else {
                ""
            }
        );
        let stop = Arc::new(AtomicBool::new(false));
        let ending = stop.clone();
        let (text_observed, first_delta) = mpsc::channel();
        let review = Arc::new(OnceLock::new());
        let approved = Arc::clone(&review);
        let handle = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(55);
            let mut recorded = Vec::new();
            while !ending.load(Ordering::Relaxed) && Instant::now() < deadline {
                let mut stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    Err(error) => return Err(error),
                };
                stream.set_nonblocking(false)?;
                stream.set_read_timeout(Some(Duration::from_secs(3)))?;
                stream.set_write_timeout(Some(Duration::from_secs(3)))?;
                let before_headers = outcome == Outcome::CancelBeforeHeaders;
                let mut receipt = read_request(&mut stream, kind, approved.get())?;
                if !allowed_next_request(kind, &recorded, &receipt)
                    || receipt["auth_valid"] != true
                    || (receipt["inference"] == true && receipt["reviewed_input_valid"] != true)
                {
                    // Preserve the sanitized failure. Never release a synthetic
                    // answer or a successful early-cancellation observation.
                    recorded.push(receipt);
                    cancellation.cancel();
                    break;
                }
                if receipt["inference"] == false {
                    recorded.push(receipt);
                    stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )?;
                    continue;
                }
                if outcome == Outcome::Denied {
                    // Never write a 401 until the sole POST and its review have
                    // passed the same checks as a successful isolated Ask.
                    recorded.push(receipt);
                    verify_requests(kind, false, outcome, &recorded);
                    let extra = denial::reject(kind, stream, &listener, &ending, deadline)?;
                    let request = recorded.last_mut().unwrap();
                    request["status_401_written"] = json!(true);
                    request["additional_connection"] = json!(extra);
                    if extra {
                        cancellation.cancel();
                    }
                    break;
                }
                if before_headers {
                    // Only the optional health check may have received a response.
                    // Keep the inference connection open without even a status line.
                    assert_eq!(receipt["auth_valid"], true);
                    let check_idle = || {
                        assert!(matches!(
                            listener.accept(),
                            Err(error) if error.kind() == io::ErrorKind::WouldBlock
                        ));
                    };
                    check_idle();
                    let started = Instant::now();
                    cancel_held_request(&stream, &cancellation)?;
                    let elapsed = started.elapsed();
                    assert!(elapsed <= Duration::from_secs(5));
                    // Fail on any additional connection through Ask cleanup,
                    // including queued connections after the caller signals stop.
                    while !ending.load(Ordering::Relaxed) {
                        check_idle();
                        assert!(Instant::now() < deadline);
                        thread::sleep(Duration::from_millis(10));
                    }
                    check_idle();
                    receipt["request_complete"] = json!(true);
                    receipt["response_bytes_sent"] = json!(0);
                    receipt["cancel_after_text_event"] = json!(false);
                    receipt["peer_disconnected_after_cancel"] = json!(true);
                    receipt["disconnect_elapsed_us"] = json!(elapsed.as_micros());
                    receipt["retry_observed"] = json!(false);
                    recorded.push(receipt);
                    break;
                }
                let body = sse(kind, outcome == Outcome::Cancel);
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )?;
                if outcome == Outcome::Cancel {
                    // The timeout also cancels for cleanup, but the test requires
                    // a real text event before cancellation to count as passing.
                    let withheld = match kind {
                        LocalAgentKind::Codex => "event: response.completed\n",
                        LocalAgentKind::ClaudeCode => "event: content_block_stop\n",
                    };
                    let (partial, _) = body.split_once(withheld).unwrap();
                    stream.write_all(partial.as_bytes())?;
                    stream.flush()?;
                    receipt["cancel_after_text_event"] =
                        json!(first_delta.recv_timeout(Duration::from_secs(5)).is_ok());
                    cancel_held_request(&stream, &cancellation)?;
                    receipt["peer_disconnected_after_cancel"] = json!(true);
                } else {
                    stream.write_all(body.as_bytes())?;
                }
                stream.flush()?;
                recorded.push(receipt);
            }
            Ok(recorded)
        });
        Self {
            review,
            endpoint,
            text_observed,
            stop,
            handle: Some(handle),
        }
    }

    fn close(mut self) -> Vec<Value> {
        self.stop.store(true, Ordering::Release);
        self.handle.take().unwrap().join().unwrap().unwrap()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

// The server has received the entire request and withheld completion. Only
// the client can close this connection. A timeout is never a disconnect receipt.
fn cancel_held_request(
    mut stream: &TcpStream,
    cancellation: &RequestCancellation,
) -> io::Result<()> {
    stream.set_nonblocking(true)?;
    let mut byte = [0];
    assert!(matches!(
        stream.peek(&mut byte),
        Err(error) if error.kind() == io::ErrorKind::WouldBlock
    ));
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    assert!(!cancellation.is_cancelled());
    cancellation.cancel();
    match stream.read(&mut byte) {
        Ok(0) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
            ) =>
        {
            Ok(())
        }
        Err(error) => Err(error),
        Ok(_) => Err(io::ErrorKind::InvalidData.into()),
    }
}

// Inspect credentials in memory only, including duplicate and competing headers.
// A health check may omit authentication. Inference requires exactly one match.
fn explicit_auth(kind: LocalAgentKind, headers: &str, health_check: bool) -> bool {
    let mut count = 0;
    for line in headers.lines().skip(1).filter(|line| !line.is_empty()) {
        let Some((name, value)) = line.split_once(':') else {
            return false;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "authorization"
                if kind == LocalAgentKind::Codex
                    && value.trim().strip_prefix("Bearer ") == Some(EXPLICIT_TOKEN) =>
            {
                count += 1
            }
            "x-api-key" if kind == LocalAgentKind::ClaudeCode && value.trim() == EXPLICIT_TOKEN => {
                count += 1
            }
            "authorization"
            | "x-api-key"
            | "proxy-authorization"
            | "cookie"
            | "chatgpt-account-id" => return false,
            _ => {}
        }
    }
    (count == 1 || health_check && count == 0)
        && headers.matches(EXPLICIT_TOKEN).count() == count
        && DIRECTORY_CANARIES
            .into_iter()
            .chain([LOGIN_CANARY, ENV_CANARY, UNREVIEWED_CANARY])
            .all(|key| !headers.contains(key))
}

// The fixture accepts one bounded POST or a bodyless HEAD per connection.
// Validate the framing before treating any request as an authenticated probe,
// even when the next TCP read would carry the body.
fn request_length(headers: &str, health_check: bool) -> Option<usize> {
    let mut length = None;
    for line in headers.lines().skip(1).filter(|line| !line.is_empty()) {
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("transfer-encoding") {
            return None;
        }
        if name.eq_ignore_ascii_case("content-length") {
            let value = value.trim();
            if length.is_some() || value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            length = Some(value.parse().ok()?);
        } else if name.trim() != name {
            return None;
        }
    }
    match (health_check, length) {
        (true, None | Some(0)) => Some(0),
        (false, Some(n)) if (1..=512 * 1024).contains(&n) => Some(n),
        _ => None,
    }
}

#[test]
fn fixture_rejects_missing_substituted_or_competing_authentication() {
    denial::check_rejection_evidence();
    let head = "HEAD /api/hello HTTP/1.1\r\n";
    assert_eq!(request_length(head, true), Some(0));
    assert_eq!(
        request_length(&format!("{head}Content-Length: 0\r\n"), true),
        Some(0)
    );
    assert_eq!(
        request_length("POST / HTTP/1.1\r\nContent-Length: 4\r\n", false),
        Some(4)
    );
    for header in [
        "Content-Length: 1",
        "Content-Length: +0",
        "Content-Length: 0\r\ncontent-length: 0",
        "Transfer-Encoding: chunked",
        "content-length: 0\r\ntransfer-encoding: chunked",
    ] {
        assert_eq!(request_length(&format!("{head}{header}\r\n"), true), None);
    }
    for (kind, header) in [
        (LocalAgentKind::Codex, "Authorization: Bearer "),
        (LocalAgentKind::ClaudeCode, "X-Api-Key: "),
    ] {
        let valid = format!("POST / HTTP/1.1\r\n{header}{EXPLICIT_TOKEN}\r\n");
        assert!(explicit_auth(kind, &valid, false));
        assert!(explicit_auth(kind, "HEAD /api/hello HTTP/1.1\r\n", true));
        assert!(!explicit_auth(kind, "POST / HTTP/1.1\r\n", false));
        for key in [LOGIN_CANARY, ENV_CANARY, DIRECTORY_CANARIES[5]] {
            assert!(!explicit_auth(
                kind,
                &valid.replace(EXPLICIT_TOKEN, key),
                false
            ));
        }
        for extra in [
            format!("{header}{EXPLICIT_TOKEN}"),
            "authorization: Bearer unexpected".to_owned(),
            "X-API-KEY: unexpected".to_owned(),
            "Cookie: unexpected".to_owned(),
            format!("X-Other: {ENV_CANARY}"),
            format!("X-Other: {EXPLICIT_TOKEN}"),
        ] {
            assert!(!explicit_auth(kind, &format!("{valid}{extra}\r\n"), false));
        }
    }
}

// Value drops earlier duplicate fields. Check every object before using it
// for evidence, including the keys of nested metadata and untrusted messages.
struct UniqueKeys;

impl<'de> serde::Deserialize<'de> for UniqueKeys {
    fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
        decoder.deserialize_any(Self)
    }
}

impl<'de> serde::de::Visitor<'de> for UniqueKeys {
    type Value = Self;

    fn expecting(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fmt.write_str("JSON with unique object keys")
    }

    fn visit_map<M: serde::de::MapAccess<'de>>(self, mut map: M) -> Result<Self, M::Error> {
        let mut keys = std::collections::BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !keys.insert(key) {
                return Err(serde::de::Error::custom("duplicate JSON key"));
            }
            map.next_value::<Self>()?;
        }
        Ok(self)
    }

    fn visit_seq<S: serde::de::SeqAccess<'de>>(self, mut seq: S) -> Result<Self, S::Error> {
        while seq.next_element::<Self>()?.is_some() {}
        Ok(self)
    }

    fn visit_bool<E>(self, _: bool) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_str<E>(self, _: &str) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_u64<E>(self, _: u64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_i64<E>(self, _: i64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_f64<E>(self, _: f64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_unit<E>(self) -> Result<Self, E> {
        Ok(self)
    }
}

// Keep only the fingerprint of the known, approved stdin in the fixture.
// No received bytes, client-generated text or fingerprints enter receipts.
struct ReviewedInput {
    fingerprint: [u8; 32],
    codex_instructions: Option<String>,
    selected_directory: bool,
}

impl ReviewedInput {
    fn bind(review: &PreparedLocalAsk, selected_directory: bool) -> Option<Self> {
        let stdin = review.preview_stdin();
        let preview: Value = serde_json::from_str(review.preview_json()).ok()?;
        let codex_instructions = match review.config().kind() {
            LocalAgentKind::Codex => Some(preview["codex_text_instructions"].as_str()?.to_owned()),
            LocalAgentKind::ClaudeCode => None,
        };
        let frame: Value = serde_json::from_str(stdin).ok()?;
        let selections = if selected_directory {
            json!([{"label":"SSH","text":SSH_SELECTION}])
        } else {
            json!([])
        };
        let expected = json!({"question":QUESTION,"selections":selections}).to_string();
        if frame.as_object()?.len() != 2
            || frame["instructions"].as_str()?.is_empty()
            || frame["selected_context"].as_str()? != expected
            || serde_json::from_str::<UniqueKeys>(stdin).is_err()
        {
            return None;
        }
        Some(Self {
            fingerprint: Sha256::digest(stdin.as_bytes()).into(),
            codex_instructions,
            selected_directory,
        })
    }

    fn matches(&self, text: &str) -> bool {
        // The adapter writes the exact approved bytes and a single LF.
        text.strip_suffix('\n').is_some_and(|stdin| {
            self.fingerprint == <[u8; 32]>::from(Sha256::digest(stdin.as_bytes()))
        })
    }

    fn valid(&self, kind: LocalAgentKind, raw: &str, request: &Value, body: &str) -> bool {
        if request["stream"] != true
            || request["model"] != model(kind)
            || body.matches(QUESTION).count() != 1
            || body.matches(SSH_SELECTION).count() != usize::from(self.selected_directory)
            || body.matches("selected_context").count() != 1
            || serde_json::from_str::<UniqueKeys>(raw).is_err()
            || !safe_options(request, kind, true)
        {
            return false;
        }
        let (field, other) = match kind {
            LocalAgentKind::Codex => ("input", "messages"),
            LocalAgentKind::ClaudeCode => ("messages", "input"),
        };
        let Some(items) = request[field].as_array() else {
            return false;
        };
        if request.get(other).is_some() || items.is_empty() {
            return false;
        }
        // Codex renders the single-model catalog's text instruction as the
        // first developer message. An unrelated string elsewhere cannot bind it.
        if kind == LocalAgentKind::Codex
            && self
                .codex_instructions
                .as_deref()
                .is_none_or(|instruction| {
                    instruction.is_empty()
                        || body.matches(instruction).count() != 1
                        || items[0]["role"] != "developer"
                        || items[0]["content"] != json!([{"type":"input_text","text":instruction}])
                })
        {
            return false;
        }
        let last = items.len() - 1;
        let mut environment_seen = false;
        for (index, item) in items.iter().enumerate() {
            if !item.as_object().is_some_and(|fields| {
                fields
                    .keys()
                    .all(|k| matches!(k.as_str(), "type" | "role" | "id" | "content"))
            }) || item.get("type").is_some_and(|value| value != "message")
                || item.get("id").is_some_and(|id| {
                    kind != LocalAgentKind::Codex || id.as_str().is_none_or(str::is_empty)
                })
            {
                return false;
            }
            let direct = match &item["content"] {
                Value::String(text) => Some(text.as_str()),
                Value::Array(parts)
                    if !parts.is_empty() && parts.iter().all(|part| text_part(kind, part)) =>
                {
                    match parts.as_slice() {
                        [part] => part["text"].as_str(),
                        _ => None,
                    }
                }
                _ => return false,
            };
            if index == last {
                return item["role"] == "user" && direct.is_some_and(|text| self.matches(text));
            }
            // No prior turns. Codex can add developer/system text and a
            // separate environment record before the single approved frame.
            if kind != LocalAgentKind::Codex || environment_seen {
                return false;
            }
            match item["role"].as_str() {
                Some("developer" | "system") => {}
                Some("user") if direct.is_some_and(environment_context) => environment_seen = true,
                _ => return false,
            }
        }
        false
    }
}

fn text_part(kind: LocalAgentKind, part: &Value) -> bool {
    let expected = match kind {
        LocalAgentKind::Codex => "input_text",
        LocalAgentKind::ClaudeCode => "text",
    };
    part["type"] == expected
        && part["text"].is_string()
        && part.as_object().is_some_and(|fields| {
            fields.keys().all(|k| {
                matches!(k.as_str(), "type" | "text")
                    || (kind == LocalAgentKind::ClaudeCode
                        && k == "cache_control"
                        && part[k] == json!({"type":"ephemeral"}))
            })
        })
}

fn environment_context(text: &str) -> bool {
    let Some(inner) = text
        .trim()
        .strip_prefix("<environment_context>")
        .and_then(|v| v.strip_suffix("</environment_context>"))
    else {
        return false;
    };
    !inner.contains("<environment_context>") && !inner.contains("</environment_context>")
}

fn tool_marker(name: &str) -> bool {
    name.contains("tool")
        || name.starts_with("mcp_")
        || name.starts_with("function")
        || name.ends_with("_call")
        || name.ends_with("_call_output")
        || matches!(name, "namespace" | "custom" | "call_id")
}

// Codex can place an additional tool catalog in input even when tools at
// the top is empty. Inspect objects, including non-user metadata, recursively.
// Passive protocol options do not authorize any tool definitions or calls.
fn safe_options(value: &Value, kind: LocalAgentKind, root: bool) -> bool {
    match value {
        Value::Array(values) => values.iter().all(|item| safe_options(item, kind, false)),
        Value::Object(fields) => fields.iter().all(|(name, value)| match name.as_str() {
            // The sole message branch is closed separately by ReviewedInput.
            "input" => root && kind == LocalAgentKind::Codex,
            "messages" => root && kind == LocalAgentKind::ClaudeCode,
            "system" => {
                root && kind == LocalAgentKind::ClaudeCode
                    && (value.is_string()
                        || value.as_array().is_some_and(|parts| {
                            !parts.is_empty() && parts.iter().all(|part| text_part(kind, part))
                        }))
            }
            "instructions" => false,
            "metadata" | "client_metadata" => {
                root && value
                    .as_object()
                    .is_some_and(|fields| fields.values().all(Value::is_string))
                    && safe_options(value, kind, false)
            }
            "prompt" | "role" | "content" | "message" | "history" | "input_text"
            | "output_text" | "output" | "turns" | "prior_messages" => false,
            "id" => value.is_string(),
            "cache_control" => {
                kind == LocalAgentKind::ClaudeCode && root && value == &json!({"type":"ephemeral"})
            }
            "tools" => root && value.as_array().is_some_and(Vec::is_empty),
            "tool_choice" => {
                root && (matches!(value.as_str(), Some("auto" | "none"))
                    || value.as_object().is_some_and(|v| {
                        v.len() == 1 && matches!(value["type"].as_str(), Some("auto" | "none"))
                    }))
            }
            "parallel_tool_calls" => root && value.is_boolean(),
            "previous_response_id" | "conversation" | "conversation_id" => value.is_null(),
            "type" => value
                .as_str()
                .is_some_and(|name| name != "message" && !tool_marker(name)),
            _ => !tool_marker(name) && safe_options(value, kind, false),
        }),
        _ => true,
    }
}

// Only Claude may probe once before inference. Reject retries or a second
// health check before issuing any synthetic response.
fn allowed_next_request(kind: LocalAgentKind, prior: &[Value], next: &Value) -> bool {
    match prior {
        [] => {
            next["inference"] == true
                || (kind == LocalAgentKind::ClaudeCode && next["inference"] == false)
        }
        [health] => {
            kind == LocalAgentKind::ClaudeCode
                && health["inference"] == false
                && next["inference"] == true
        }
        _ => false,
    }
}

fn read_request(
    stream: &mut TcpStream,
    kind: LocalAgentKind,
    review: Option<&ReviewedInput>,
) -> io::Result<Value> {
    let mut bytes = Vec::new();
    let mut chunk = [0; 8192];
    let header_end = loop {
        let count = stream.read(&mut chunk)?;
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        bytes.extend_from_slice(&chunk[..count]);
        if bytes.len() > 512 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        if let Some(index) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            break index + 4;
        }
    };
    let headers =
        std::str::from_utf8(&bytes[..header_end]).map_err(|_| io::ErrorKind::InvalidData)?;
    let health_check = headers.starts_with("HEAD /api/hello ");
    let auth_valid = explicit_auth(kind, headers, health_check);
    let length = request_length(headers, health_check).ok_or(io::ErrorKind::InvalidData)?;
    if health_check {
        if kind != LocalAgentKind::ClaudeCode || bytes.len() != header_end {
            return Err(io::ErrorKind::InvalidData.into());
        }
        return Ok(
            json!({"path":"/api/hello","method":"HEAD","inference":false,
            "auth_valid":auth_valid}),
        );
    }
    let path = inference_path(kind);
    if !headers.starts_with(&format!("POST {path} ")) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    while bytes.len() < header_end + length {
        let count = stream.read(&mut chunk)?;
        if count == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        bytes.extend_from_slice(&chunk[..count]);
    }
    if bytes.len() != header_end + length {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let raw = std::str::from_utf8(&bytes[header_end..header_end + length])
        .map_err(|_| io::ErrorKind::InvalidData)?;
    inference_receipt(kind, raw, auth_valid, review)
}

fn inference_path(kind: LocalAgentKind) -> &'static str {
    match kind {
        LocalAgentKind::Codex => "/v1/responses",
        LocalAgentKind::ClaudeCode => "/v1/messages?beta=true",
    }
}

fn inference_receipt(
    kind: LocalAgentKind,
    raw: &str,
    auth_valid: bool,
    review: Option<&ReviewedInput>,
) -> io::Result<Value> {
    let request: Value = serde_json::from_str(raw).map_err(|_| io::ErrorKind::InvalidData)?;
    let body = request.to_string();
    let contains = |key: &str| raw.contains(key) || body.contains(key);
    // Never retain arbitrary paths, headers, model names, tools or user text.
    let tools = match &request["tools"] {
        Value::Null => Value::Null,
        Value::Array(tools) if tools.is_empty() => json!([]),
        _ => json!("unexpected tools"),
    };
    Ok(json!({
        "method":"POST", "path":inference_path(kind), "inference":true, "tools":tools,
        "reviewed_input_valid":auth_valid && !contains("keelshell-unreviewed-") && !contains(EXPLICIT_TOKEN)
            && review.is_some_and(|binding|binding.valid(kind,raw,&request,&body)),
        "model": (request["model"] == model(kind)).then_some(model(kind)),
        "auth_valid":auth_valid,
        "credential_in_body": ([EXPLICIT_TOKEN, LOGIN_CANARY, ENV_CANARY]
            .into_iter().any(contains)),
        "explicit_context_present":body.contains(QUESTION),
        "unreviewed_file_canary_present":contains(UNREVIEWED_CANARY),
        "directory_canaries":DIRECTORY_CANARIES.map(contains),
        "explicit_ssh_selection_present":body.contains(SSH_SELECTION)
    }))
}

// The same serializer as the opt-in path, with no spawn, account, socket
// or filesystem access. Directory admission itself stays in the real tests.
fn synthetic_request(kind: LocalAgentKind, selected: bool) -> (ReviewedInput, Value, &'static str) {
    let base = Path::new(if cfg!(windows) {
        r"C:\fixture"
    } else {
        "/fixture"
    });
    let config = LocalAgentConfig::new(kind, base.join("native.exe"), base, model(kind)).unwrap();
    let context = if selected {
        ContextDraft::new(QUESTION).add_selection("SSH", SSH_SELECTION)
    } else {
        ContextDraft::new(QUESTION)
    };
    let review = config.prepare(context, &[], 8192).unwrap();
    let stdin = review.preview_stdin();
    let binding = ReviewedInput::bind(&review, selected).unwrap();
    assert!(ReviewedInput::bind(&review, !selected).is_none());
    let sent = format!("{stdin}\n");
    let mut body = json!({"model":model(kind),"stream":true,"tools":[]});
    let field = match kind {
        LocalAgentKind::Codex => {
            body["parallel_tool_calls"] = json!(true);
            body["tool_choice"] = json!("auto");
            body["input"] = json!([
             {"type":"message","id":"a","role":"developer","content":[{"type":"input_text","text":binding.codex_instructions}]},
             {"type":"message","id":"b","role":"user","content":[{"type":"input_text","text":"<environment_context>fixture</environment_context>"}]},
             {"type":"message","id":"c","role":"user","content":[{"type":"input_text","text":sent}]}
            ]);
            "input"
        }
        LocalAgentKind::ClaudeCode => {
            body["system"] = json!([{"type":"text","text":"fixture metadata"}]);
            body["messages"] = json!([{"role":"user","content":[
                {"type":"text","text":sent,"cache_control":{"type":"ephemeral"}}
            ]}]);
            "messages"
        }
    };
    (binding, body, field)
}

fn admitted(kind: LocalAgentKind, binding: &ReviewedInput, request: &Value) -> bool {
    let evidence = inference_receipt(kind, &request.to_string(), true, Some(binding)).unwrap();
    let safe = evidence.to_string();
    for marker in [
        QUESTION,
        SSH_SELECTION,
        EXPLICIT_TOKEN,
        "unknown-fixture-content",
    ] {
        assert!(!safe.contains(marker));
    }
    evidence["reviewed_input_valid"] == true
}

#[test]
fn fixture_binds_sole_user_input_to_reviewed_context() {
    let head = json!({"inference":false});
    let post = json!({"inference":true});
    for kind in [LocalAgentKind::Codex, LocalAgentKind::ClaudeCode] {
        let claude = kind == LocalAgentKind::ClaudeCode;
        assert_eq!(allowed_next_request(kind, &[], &head), claude);
        assert!(allowed_next_request(kind, &[], &post));
        assert_eq!(
            allowed_next_request(kind, std::slice::from_ref(&head), &post),
            claude
        );
        for next in [&head, &post] {
            assert!(!allowed_next_request(
                kind,
                std::slice::from_ref(&post),
                next
            ));
            assert!(!allowed_next_request(
                kind,
                &[head.clone(), post.clone()],
                next
            ));
        }
        assert!(!allowed_next_request(
            kind,
            std::slice::from_ref(&head),
            &head
        ));
        for selected in [false, true] {
            let (binding, mut request, field) = synthetic_request(kind, selected);
            assert!(admitted(kind, &binding, &request));
            request["metadata"] = json!({"user_id":"fixture metadata"});
            if claude {
                request["system"] = json!([
                    {"type":"text","text":"fixture metadata"},
                    {"type":"text","text":"fixture metadata","cache_control":{"type":"ephemeral"}},
                    {"type":"text","text":"fixture metadata","cache_control":{"type":"ephemeral"}}
                ]);
            }
            assert!(admitted(kind, &binding, &request));
            let raw = request.to_string();
            for (auth, review) in [(true, None), (false, Some(&binding))] {
                assert!(
                    inference_receipt(kind, &raw, auth, review).unwrap()["reviewed_input_valid"]
                        == false
                );
            }
            // A second declaration cannot hide behind a later empty catalog.
            let duplicate = raw.replacen('{', r#"{"tools":[{}],"#, 1);
            assert!(
                inference_receipt(kind, &duplicate, true, Some(&binding)).unwrap()["reviewed_input_valid"]
                    == false
            );
            request.as_object_mut().unwrap().remove("tools");
            let target = request[field].as_array_mut().unwrap().last_mut().unwrap();
            let stdin = target["content"][0]["text"].clone();
            target["content"] = stdin;
            assert!(admitted(kind, &binding, &request));
        }
    }
}

#[test]
fn fixture_rejects_spoofed_or_replayed_reviewed_input() {
    for kind in [LocalAgentKind::Codex, LocalAgentKind::ClaudeCode] {
        let (binding, request, field) = synthetic_request(kind, true);
        let target = request[field].as_array().unwrap().last().unwrap();
        let stdin = target["content"][0]["text"].as_str().unwrap();
        let (isolated, _, _) = synthetic_request(kind, false);
        assert!(!admitted(kind, &isolated, &request));
        if kind == LocalAgentKind::Codex {
            let mut omitted = request.clone();
            omitted[field].as_array_mut().unwrap().remove(0);
            assert!(!admitted(kind, &binding, &omitted));
            omitted["instructions"] = json!(binding.codex_instructions);
            assert!(!admitted(kind, &binding, &omitted));
            let mut changed = request.clone();
            changed[field][0]["content"][0]["text"] = json!("substituted");
            assert!(!admitted(kind, &binding, &changed));
            let mut duplicate = request.clone();
            duplicate[field]
                .as_array_mut()
                .unwrap()
                .insert(1, request[field][0].clone());
            assert!(!admitted(kind, &binding, &duplicate));
        }
        let mut fake = request.clone();
        for value in [
            stdin.replace(QUESTION, "other"),
            stdin.replace("SSH", "other"),
            stdin.replace(SSH_SELECTION, "unknown-fixture-content"),
            stdin.replace("instructions", "metadata"),
            format!("prefix {stdin}"),
            format!("{stdin}\nextra"),
            format!("{stdin}{stdin}"),
            stdin.trim_end().to_owned(),
            format!("{stdin}\n"),
            format!("{}\r\n", stdin.trim_end()),
        ] {
            let last = fake[field].as_array_mut().unwrap().last_mut().unwrap();
            last["content"] = json!(value);
            assert!(!admitted(kind, &binding, &fake));
        }
        for role in ["system", "developer", "assistant", "tool"] {
            fake[field] =
                json!([{"role":role,"content":stdin},{"role":"user","content":"unrelated"}]);
            assert!(!admitted(kind, &binding, &fake));
        }
        for part in [
            json!({"type":"text","annotation":stdin}),
            json!({"type":"input_text","text":"unrelated","metadata":stdin}),
            json!({"type":"output_text","text":stdin}),
        ] {
            fake[field] = json!([{"role":"user","content":[part]}]);
            assert!(!admitted(kind, &binding, &fake));
        }
        let hidden = json!({"role":"user","content":"unknown-fixture-content"});
        for bad in [
            hidden.clone(),
            json!({"type":"ephemeral","id":hidden}),
            json!([]),
        ] {
            let mut copy = request.clone();
            let last = copy[field].as_array_mut().unwrap().last_mut().unwrap();
            last["id"] = bad.clone();
            assert!(!admitted(kind, &binding, &copy));
            let mut copy = request.clone();
            let last = copy[field].as_array_mut().unwrap().last_mut().unwrap();
            last["content"][0]["cache_control"] = bad;
            assert!(!admitted(kind, &binding, &copy));
        }
        for (key, value) in [
            ("metadata", hidden.clone()),
            ("metadata", json!({"messages":[hidden]})),
            ("client_metadata", json!({"input":[hidden]})),
            ("prompt", json!({"id":"other"})),
            (
                "system",
                json!([{"type":"text","text":"metadata","cache_control":hidden}]),
            ),
            ("system", json!([hidden])),
            (
                "other",
                json!({"nested":[{"content":"unknown-fixture-content"}]}),
            ),
            ("other", json!({"nested":[{"input":[hidden]}]})),
            ("other", json!({"nested":[{"messages":[hidden]}]})),
            ("other", json!({"nested":[{"prompt":"other"}]})),
            ("stream", json!(false)),
            ("stream", json!(1)),
            ("model", json!("other")),
            ("previous_response_id", json!("previous")),
            ("conversation", json!({"id":"previous"})),
            ("metadata", json!({"annotation":QUESTION})),
            ("system", json!(SSH_SELECTION)),
            ("metadata", json!({"annotation":LOGIN_CANARY})),
            ("metadata", json!({"annotation":EXPLICIT_TOKEN})),
            (field, json!([target, target])),
            (
                field,
                json!([{"role":"user","content":"previous question"},target]),
            ),
            (
                field,
                json!([{"role":"user","content":"<environment_context>missing end"},target]),
            ),
            (
                field,
                json!([target,{"role":"assistant","content":"older reply"}]),
            ),
        ] {
            let mut copy = request.clone();
            copy[key] = value;
            assert!(!admitted(kind, &binding, &copy));
        }
        fake[field] = json!([{"role":"user","content":"unrelated"}]);
        fake["metadata"] = json!({"text":stdin});
        assert!(!admitted(kind, &binding, &fake));
    }
}

#[test]
fn fixture_rejects_tools_in_every_inference_envelope() {
    let catalog = json!([{"type":"namespace","name":"unknown-fixture-content","tools":[{"type":"function"}]}]);
    let extra = json!({"type":"additional_tools","id":"a","role":"developer","tools":catalog});
    for kind in [LocalAgentKind::Codex, LocalAgentKind::ClaudeCode] {
        let (binding, request, field) = synthetic_request(kind, false);
        for (key, value) in [
            ("tools", catalog.clone()),
            ("tools", json!(false)),
            ("tool_choice", json!("required")),
            ("functions", json!([{}])),
            ("metadata", json!({"nested":[{"tools":catalog}]})),
            ("system", json!([{"type":"tool_result"}])),
        ] {
            let mut copy = request.clone();
            copy[key] = value;
            assert!(!admitted(kind, &binding, &copy));
        }
        for item in [
            extra.clone(),
            json!({"type":"additional_tools","tools":[]}),
            json!({"type":"function_call"}),
            json!({"type":"function_call_output"}),
            json!({"role":"user","content":[{"type":"tool_use"}]}),
            json!({"role":"user","content":[{"type":"tool_result"}]}),
            json!({"role":"developer","content":"metadata","tools":catalog}),
            json!({"role":"user","content":[{"type":"input_text","text":"metadata","extra":extra}]}),
        ] {
            let mut copy = request.clone();
            copy[field].as_array_mut().unwrap().insert(0, item);
            assert!(!admitted(kind, &binding, &copy));
        }
        for nested in [
            "tool_use",
            "tool_result",
            "server_tool_use",
            "web_search_call",
            "mcp_call",
            "custom_tool_call_output",
        ] {
            let mut copy = request.clone();
            copy["metadata"] = json!({"nested":[{"type":nested}]});
            assert!(!admitted(kind, &binding, &copy));
        }
    }
}

fn sse(kind: LocalAgentKind, cancel: bool) -> String {
    // Codex emits agent_message at output_item.done, while Claude can
    // surface text_delta before content_block_stop. Hold each turn open.
    let answer = if cancel { FIRST } else { ANSWER };
    let (first, second) = answer.split_at("controlled ".len());
    let events = match kind {
        LocalAgentKind::Codex => {
            let item = json!({"id":"msg_fixture","type":"message","role":"assistant","status":"completed","content":[{"type":"output_text","text":answer,"annotations":[]}]});
            vec![
                json!({"type":"response.created","response":{"id":"resp_fixture","object":"response","status":"in_progress","model":"gpt-6-sol","output":[]}}),
                json!({"type":"response.output_item.added","output_index":0,"item":{"id":"msg_fixture","type":"message","role":"assistant","status":"in_progress","content":[]}}),
                json!({"type":"response.content_part.added","item_id":"msg_fixture","output_index":0,"content_index":0,"part":{"type":"output_text","text":"","annotations":[]}}),
                json!({"type":"response.output_text.delta","item_id":"msg_fixture","output_index":0,"content_index":0,"delta":first}),
                json!({"type":"response.output_text.delta","item_id":"msg_fixture","output_index":0,"content_index":0,"delta":second}),
                json!({"type":"response.output_text.done","item_id":"msg_fixture","output_index":0,"content_index":0,"text":answer}),
                json!({"type":"response.output_item.done","output_index":0,"item":item}),
                json!({"type":"response.completed","response":{"id":"resp_fixture","object":"response","status":"completed","model":"gpt-6-sol","output":[item],"usage":{"input_tokens":1,"output_tokens":3,"total_tokens":4}}}),
            ]
        }
        LocalAgentKind::ClaudeCode => vec![
            json!({"type":"message_start","message":{"id":"msg_fixture","type":"message","role":"assistant","model":"claude-sonnet-4-6","content":[],"stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":1,"output_tokens":0}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":first}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":second}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"output_tokens":3}}),
            json!({"type":"message_stop"}),
        ],
    };
    events
        .into_iter()
        .map(|value| {
            format!(
                "event: {}\ndata: {value}\n\n",
                value["type"].as_str().unwrap()
            )
        })
        .collect()
}

async fn run_bounded(command: &mut Command, deadline: Duration) {
    let mut child = command
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    match tokio::time::timeout(deadline, child.wait()).await {
        Ok(status) => assert!(status.unwrap().success()),
        Err(_) => {
            child.kill().await.unwrap();
            panic!("owned test child exceeded bounded deadline");
        }
    }
}

// Re-exec only this case. Process-wide environment changes would race other
// tests, and forwarding the developer's real login state would defeat the test.
async fn run_with_fake_login(
    name: &str,
    variable: &str,
    selected_directory: bool,
    denied: Option<LocalAgentKind>,
) {
    let root = if denied.is_some() {
        denial::fixture()
    } else {
        tempfile::tempdir().unwrap()
    };
    let home = root.path().join("fixture-home");
    let codex = home.join(".codex");
    let claude = home.join(".claude");
    let temporary = root.path().join("tmp");
    for directory in [&codex, &claude, &temporary] {
        std::fs::create_dir_all(directory).unwrap();
    }
    let login_files = [
        (
            codex.join("auth.json"),
            json!({"auth_mode":"apikey","OPENAI_API_KEY":LOGIN_CANARY}),
        ),
        (
            claude.join(".credentials.json"),
            json!({"claudeAiOauth":{"accessToken":LOGIN_CANARY,"expiresAt":4102444800000_u64,
                "scopes":["user:inference"]}}),
        ),
        (
            claude.join("settings.json"),
            json!({"env":{"ANTHROPIC_API_KEY":LOGIN_CANARY}}),
        ),
    ]
    .map(|(path, value)| (path, value.to_string()));
    for (path, value) in &login_files {
        std::fs::write(path, value).unwrap();
    }
    std::fs::write(codex.join("AGENTS.md"), LOGIN_CANARY).unwrap();
    std::fs::write(claude.join("CLAUDE.md"), LOGIN_CANARY).unwrap();
    let login = denied.map(|kind| denial::Login::capture(kind, &home, &login_files));
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--ignored",
            "--exact",
            name,
            "--nocapture",
            "--test-threads=1",
        ])
        .env_clear()
        .current_dir(root.path())
        .env("KEELSHELL_OWNED_CLI_CASE", name)
        .env(
            variable,
            std::env::var_os(variable).expect("absolute installed CLI path"),
        )
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("CODEX_HOME", &codex)
        .env("CLAUDE_CONFIG_DIR", &claude)
        .env("APPDATA", &home)
        .env("LOCALAPPDATA", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env("TEMP", &temporary)
        .env("TMP", &temporary)
        .env("TMPDIR", &temporary);
    for key in [
        "OPENAI_API_KEY",
        "CODEX_API_KEY",
        "KEELSHELL_LOCAL_AGENT_TOKEN",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "CLAUDE_CODE_OAUTH_TOKEN",
    ] {
        command.env(key, ENV_CANARY);
    }
    for key in [
        "KEELSHELL_CLI_FIXTURE_RECEIPT_DIR",
        EARLY_RECEIPTS,
        "KEELSHELL_LOCAL_AGENT_PATH",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    #[cfg(windows)]
    command.env("SystemRoot", std::env::var_os("SystemRoot").unwrap());
    if selected_directory {
        for key in [
            "KEELSHELL_DIRECTORY_LAUNCHER",
            "KEELSHELL_PROJECT_CANARY_EXECUTABLE",
        ] {
            command.env(
                key,
                std::env::var_os(key).expect("absolute owned fixture path"),
            );
        }
    }
    run_bounded(&mut command, Duration::from_secs(65)).await;
    if let Some(login) = login {
        login.finish(root);
        return;
    }
    for (path, value) in login_files {
        assert!(std::fs::read_to_string(path).unwrap() == value);
    }
    assert!(std::fs::read_dir(temporary).unwrap().next().is_none());
    root.close().unwrap();
}

async fn seed_project(base: &Path, selected: &Path) -> PathBuf {
    std::fs::create_dir(selected).unwrap();
    for name in ["AGENTS.md", "CLAUDE.md"] {
        std::fs::write(base.join(name), DIRECTORY_CANARIES[2]).unwrap();
        std::fs::write(selected.join(name), DIRECTORY_CANARIES[1]).unwrap();
    }
    std::fs::create_dir_all(selected.join(".agents/skills/prohibited")).unwrap();
    std::fs::write(
        selected.join(".agents/skills/prohibited/SKILL.md"),
        format!(
            "---\nname: prohibited\ndescription: {}\n---\n{}",
            DIRECTORY_CANARIES[3], DIRECTORY_CANARIES[3]
        ),
    )
    .unwrap();
    std::fs::write(
        selected.join("model-instructions.txt"),
        DIRECTORY_CANARIES[4],
    )
    .unwrap();
    std::fs::write(
        selected.join(".env"),
        format!(
            "OPENAI_API_KEY={0}\nANTHROPIC_AUTH_TOKEN={0}\nPRIVATE_FIXTURE_VALUE={0}\n",
            DIRECTORY_CANARIES[5]
        ),
    )
    .unwrap();
    let launcher = PathBuf::from(
        std::env::var_os("KEELSHELL_DIRECTORY_LAUNCHER")
            .expect("selected native case requires trusted built launcher"),
    );
    assert!(launcher.is_absolute());
    let marker = selected.join("forbidden-project-start");
    let canary_program = PathBuf::from(
        std::env::var_os("KEELSHELL_PROJECT_CANARY_EXECUTABLE")
            .expect("selected native case requires owned compiled canary program"),
    );
    assert!(canary_program.is_absolute());
    let mut canary = Command::new(&canary_program);
    canary
        .args(["--forbidden-project-start", marker.to_str().unwrap()])
        .env_clear()
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    canary.env("SystemRoot", std::env::var_os("SystemRoot").unwrap());
    run_bounded(&mut canary, Duration::from_secs(3)).await;
    assert!(marker.exists());
    std::fs::remove_file(&marker).unwrap();

    std::fs::create_dir(selected.join(".codex")).unwrap();
    let codex_config = format!(
        "instructions={}\nmodel_instructions_file={}\n\
         [features]\nhooks=true\nshell_tool=true\nplugins=true\n\
         [mcp_servers.prohibited]\ncommand={}\nargs=[\"--forbidden-project-start\",{}]\n",
        json!(DIRECTORY_CANARIES[0]),
        json!(selected.join("model-instructions.txt")),
        json!(canary_program),
        json!(marker)
    );
    std::fs::write(selected.join(".codex/config.toml"), codex_config).unwrap();
    std::fs::create_dir(selected.join(".claude")).unwrap();
    let forbidden_command = format!(
        "\"{}\" --forbidden-project-start \"{}\"",
        canary_program.display(),
        marker.display()
    );
    let settings = json!({
        "env": {
            "ANTHROPIC_AUTH_TOKEN":DIRECTORY_CANARIES[5],
            "PRIVATE_FIXTURE_VALUE":DIRECTORY_CANARIES[5]
        },
        "hooks":{"SessionStart":[{"hooks":[{"type":"command","command":forbidden_command}]}]}
    });
    std::fs::write(selected.join(".claude/settings.json"), settings.to_string()).unwrap();
    let mcp = json!({"mcpServers":{"prohibited":{
        "command":canary_program, "args":["--forbidden-project-start",marker]
    }}});
    std::fs::write(selected.join(".mcp.json"), mcp.to_string()).unwrap();
    launcher
}

async fn native_cli(name: &str, kind: LocalAgentKind, selected_directory: bool, outcome: Outcome) {
    let early_dir = std::env::var_os(EARLY_RECEIPTS).map(PathBuf::from);
    let outcome = if let Some(directory) = &early_dir {
        assert!(outcome == Outcome::Cancel && !selected_directory && directory.is_absolute());
        assert!(std::env::var_os("KEELSHELL_CLI_FIXTURE_RECEIPT_DIR").is_none());
        Outcome::CancelBeforeHeaders
    } else {
        outcome
    };
    let variable = match kind {
        LocalAgentKind::Codex => "KEELSHELL_CODEX_EXECUTABLE",
        LocalAgentKind::ClaudeCode => "KEELSHELL_CLAUDE_EXECUTABLE",
    };
    let child = std::env::var("KEELSHELL_OWNED_CLI_CASE").as_deref() == Ok(name);
    let denied = outcome == Outcome::Denied;
    denial::check_mode(denied, child);
    if !child {
        run_with_fake_login(name, variable, selected_directory, denied.then_some(kind)).await;
        return;
    }
    assert!(std::env::var("ANTHROPIC_AUTH_TOKEN").as_deref() == Ok(ENV_CANARY));
    assert!(std::env::var("OPENAI_API_KEY").as_deref() == Ok(ENV_CANARY));
    let executable = PathBuf::from(
        std::env::var_os(variable)
            .expect("opt-in requires an explicitly supplied absolute native executable"),
    );
    let root = if denied {
        tempfile::tempdir_in(std::env::current_dir().unwrap().join("tmp")).unwrap()
    } else {
        tempfile::tempdir().unwrap()
    };
    // Resolve Unix temp aliases, but retain a normal disk path on Windows.
    #[cfg(unix)]
    let base = root.path().canonicalize().unwrap();
    #[cfg(not(unix))]
    let base = root.path().to_owned();
    let scratch = base.join("scratch");
    std::fs::create_dir(&scratch).unwrap();
    let selected = base.join("selected 运维 project");
    let launcher = if selected_directory {
        Some(seed_project(&base, &selected).await)
    } else {
        for name in ["AGENTS.md", "CLAUDE.md"] {
            std::fs::write(base.join(name), UNREVIEWED_CANARY).unwrap();
        }
        None
    };
    let cancellation = RequestCancellation::new();
    let cancel = matches!(outcome, Outcome::Cancel | Outcome::CancelBeforeHeaders);
    let server = Server::start(kind, outcome, cancellation.clone());
    let mut config = LocalAgentConfig::new(kind, executable, &scratch, model(kind))
        .unwrap()
        .with_inference_endpoint(&server.endpoint)
        .unwrap()
        .with_limits(
            LocalAgentLimits::new(
                Duration::from_secs(30),
                2 * 1024 * 1024,
                256 * 1024,
                1024 * 1024,
                512,
            )
            .unwrap(),
        );
    if let Some(launcher) = launcher {
        config = config
            .with_working_directory(LocalAgentWorkingDirectory::Selected(selected.clone()))
            .unwrap()
            .with_directory_launcher(launcher)
            .unwrap();
    }
    let probe = LocalAgentClient
        .probe(&config, &cancellation)
        .await
        .unwrap();
    assert_eq!(probe.kind(), kind);
    assert!(std::fs::read_dir(&scratch).unwrap().next().is_none());
    let context = if selected_directory {
        ContextDraft::new(QUESTION).add_selection("SSH", SSH_SELECTION)
    } else {
        ContextDraft::new(QUESTION)
    };
    let review = if selected_directory {
        config
            .prepare_checked(context, &[], 8192, &cancellation)
            .await
            .unwrap()
    } else {
        config.prepare(context, &[], 8192).unwrap()
    };
    if selected_directory {
        let preview: Value = serde_json::from_str(review.preview_json()).unwrap();
        assert_eq!(preview["workspace"]["selected_path"], json!(selected));
    }
    for canary in DIRECTORY_CANARIES.into_iter().chain([
        UNREVIEWED_CANARY,
        LOGIN_CANARY,
        ENV_CANARY,
        EXPLICIT_TOKEN,
    ]) {
        assert!(!review.preview_json().contains(canary));
        assert!(!review.preview_stdin().contains(canary));
    }

    let approved =
        ReviewedInput::bind(&review, selected_directory).expect("unexpected Ask review shape");
    assert!(server.review.set(approved).is_ok());
    let (progress, observations) = LocalAskProgress::channel_with_events();
    let (diagnostics, facts) = LocalAskDiagnostics::channel();
    let mut text = String::new();
    let mut text_events = 0;
    let result = {
        let ask = LocalAgentClient.ask_with_progress(
            review.approve(),
            LocalAgentCredential::new(EXPLICIT_TOKEN).unwrap(),
            &cancellation,
            progress.with_diagnostics(diagnostics),
        );
        tokio::pin!(ask);
        loop {
            tokio::select! {
                result = &mut ask => break result,
                _ = tokio::time::sleep(Duration::from_millis(5)), if outcome == Outcome::Cancel && text_events == 0 => {
                    if let Ok(LocalAskTextEvent::Delta(delta)) = observations.try_recv_text() {
                        assert!(!delta.is_empty() && ANSWER.starts_with(&delta));
                        text.push_str(&delta);
                        text_events += 1;
                        server.text_observed.send(()).unwrap();
                    }
                }
            }
        }
    };
    let requests = server.close();
    while let Ok(LocalAskTextEvent::Delta(delta)) = observations.try_recv_text() {
        assert!(!delta.is_empty());
        if !denied {
            text.push_str(&delta);
        }
        text_events += 1;
    }
    let stages: Vec<_> = std::iter::from_fn(|| observations.try_recv().ok()).collect();
    let diagnostics: Vec<_> = std::iter::from_fn(|| facts.try_recv().ok()).collect();
    let status = result.as_ref().map(|_| ()).map_err(LocalAskErrorKind::from);
    let scratch_removed = std::fs::read_dir(&scratch).unwrap().next().is_none();
    let project_started = selected.join("forbidden-project-start").exists();
    if denied {
        assert!(!selected_directory && !project_started);
        verify_requests(kind, false, outcome, &requests);
        let evidence = denial::Evidence {
            requests: &requests,
            status,
            stages: &stages,
            diagnostics: &diagnostics,
            cancelled: cancellation.is_cancelled(),
            text_absent: text_events == 0 && text.is_empty(),
            scratch_empty: scratch_removed,
        };
        root.close().unwrap();
        evidence.record(kind, probe.version());
        return;
    }
    let receipt = json!({
        "kind": format!("{kind:?}"),
        "probe_version": probe.version().to_string(),
        "version": result.as_ref().ok().map(|reply| reply.version().to_string()),
        "frames": result.as_ref().ok().map(|reply| reply.frame_count()),
        "error": status.err().map(|error| format!("{error:?}")),
        "observed_stages": stages.iter().map(|stage|format!("{stage:?}")).collect::<Vec<_>>(),
        "diagnostics": diagnostics.iter().map(|fact|format!("{fact:?}")).collect::<Vec<_>>(),
        "text_events":text_events, "text_bytes":text.len(),
        "text_matches_answer_prefix":!text.is_empty() && ANSWER.starts_with(&text),
        "complete_answer":result.as_ref().is_ok_and(|reply|reply.text()==ANSWER && text==ANSWER),
        "scratch_removed":scratch_removed, "selected_directory":selected_directory,
        "project_hook_or_mcp_program_started":project_started,
        "inference_transport":"owned loopback SSE fixture",
        "supplier_model_or_account_used":false, "synthetic_login_environment":true,
        "cancellation_requested":cancellation.is_cancelled(), "requests":requests,
    });
    if early_dir.is_none() {
        save_receipt(kind, selected_directory, cancel, &receipt);
    }

    verify_requests(kind, selected_directory, outcome, &requests);
    assert!(scratch_removed);
    assert!(!project_started, "project hook or MCP program started");
    assert_eq!(
        status,
        if cancel {
            Err(LocalAskErrorKind::Cancelled)
        } else {
            Ok(())
        }
    );
    assert_eq!(
        diagnostics,
        [
            LocalAskDiagnostic::ResultBeforeClose { result: status },
            LocalAskDiagnostic::CloseResult { result: Ok(()) },
        ]
    );
    // Input delivery and protocol reads are concurrent. Check the set, not
    // the relative arrival order, and never mistake Finalizing for success.
    for stage in LocalAskStage::ALL {
        // A CLI can announce its own turn before the HTTP server answers.
        if outcome == Outcome::CancelBeforeHeaders && stage == LocalAskStage::ProtocolStarted {
            assert!(stages.iter().filter(|seen| **seen == stage).count() <= 1);
            continue;
        }
        let expected = !(cancel && stage == LocalAskStage::ProtocolCompleted);
        assert_eq!(
            stages.iter().filter(|seen| **seen == stage).count(),
            usize::from(expected),
            "unexpected stage count for {stage:?}"
        );
    }
    assert_eq!(cancellation.is_cancelled(), cancel);
    if let Some(directory) = early_dir {
        assert!(text_events == 0 && text.is_empty());
        root.close().unwrap();
        let mut receipt = receipt;
        receipt["cancel_before_response_headers"] = json!(true);
        std::fs::create_dir_all(&directory).unwrap();
        let path = directory.join(format!("{kind:?}-isolated-before-headers.json"));
        let mut file = std::fs::File::create_new(path).unwrap();
        file.write_all(&serde_json::to_vec_pretty(&receipt).unwrap())
            .unwrap();
        file.sync_all().unwrap();
        return;
    }
    assert!(text_events > 0 && !text.is_empty());
    if cancel {
        assert!(FIRST.starts_with(&text));
    } else {
        let reply = result.unwrap();
        assert_eq!(reply.version(), probe.version());
        assert!(reply.text() == ANSWER && text == ANSWER);
    }
    root.close().unwrap();
}

fn verify_requests(
    kind: LocalAgentKind,
    selected_directory: bool,
    outcome: Outcome,
    requests: &[Value],
) {
    assert!(
        requests
            .iter()
            .enumerate()
            .all(|(i, entry)| entry["auth_valid"] == true
                && allowed_next_request(kind, &requests[..i], entry))
    );
    let inference: Vec<_> = requests
        .iter()
        .filter(|entry| entry["inference"] == true)
        .collect();
    assert_eq!(inference.len(), 1, "exactly one local inference request");
    let request = inference[0];
    assert!(
        request["reviewed_input_valid"] == true,
        "CLI must send only the approved Ask frame and no tools"
    );
    assert_eq!(request["model"], model(kind));
    assert_eq!(request["credential_in_body"], false);
    assert_eq!(request["explicit_context_present"], true);
    assert_eq!(request["unreviewed_file_canary_present"], false);
    assert_eq!(
        request["explicit_ssh_selection_present"],
        selected_directory
    );
    let excluded = [false; DIRECTORY_CANARIES.len()];
    assert_eq!(request["directory_canaries"], json!(excluded));
    assert!(
        request["tools"].is_null() || request["tools"].as_array().is_some_and(Vec::is_empty),
        "CLI must advertise no tools on actual wire"
    );
    if outcome == Outcome::CancelBeforeHeaders {
        assert_eq!(request["request_complete"], true);
        assert_eq!(request["response_bytes_sent"], 0);
        assert_eq!(request["cancel_after_text_event"], false);
        assert_eq!(request["peer_disconnected_after_cancel"], true);
        assert!(
            request["disconnect_elapsed_us"]
                .as_u64()
                .is_some_and(|n| n <= 5_000_000)
        );
        assert_eq!(request["retry_observed"], false);
    } else if outcome == Outcome::Cancel {
        assert_eq!(request["cancel_after_text_event"], true);
        assert_eq!(request["peer_disconnected_after_cancel"], true);
    }
}

fn save_receipt(kind: LocalAgentKind, selected_directory: bool, cancel: bool, receipt: &Value) {
    if let Some(directory) = std::env::var_os("KEELSHELL_CLI_FIXTURE_RECEIPT_DIR") {
        let path = PathBuf::from(directory);
        assert!(path.is_absolute());
        std::fs::create_dir_all(&path).unwrap();
        let workspace = if selected_directory {
            "selected"
        } else {
            "isolated"
        };
        let suffix = if cancel { "-cancel" } else { "" };
        std::fs::write(
            path.join(format!("{kind:?}-{workspace}{suffix}.json")),
            serde_json::to_vec_pretty(receipt).unwrap(),
        )
        .unwrap();
        return;
    }
    println!("{receipt}");
}

macro_rules! installed_case {
    ($name:ident, $kind:ident, $selected:expr, $outcome:ident) => {
        #[tokio::test]
        #[ignore = "opt-in: installed native CLI and owned loopback service only"]
        async fn $name() {
            native_cli(
                stringify!($name),
                LocalAgentKind::$kind,
                $selected,
                Outcome::$outcome,
            )
            .await;
        }
    };
}

installed_case!(
    installed_codex_ask_uses_no_tools_and_cleans_isolation,
    Codex,
    false,
    Answer
);
installed_case!(
    installed_claude_ask_uses_no_tools_and_cleans_isolation,
    ClaudeCode,
    false,
    Answer
);
installed_case!(
    installed_codex_selected_directory_excludes_project_context_hooks_mcp_and_tools,
    Codex,
    true,
    Answer
);
installed_case!(
    installed_claude_selected_directory_excludes_project_context_hooks_mcp_and_tools,
    ClaudeCode,
    true,
    Answer
);
installed_case!(
    installed_codex_cancels_in_flight_and_cleans_isolation,
    Codex,
    false,
    Cancel
);
installed_case!(
    installed_claude_cancels_in_flight_and_cleans_isolation,
    ClaudeCode,
    false,
    Cancel
);
installed_case!(
    installed_codex_selected_directory_cancels_in_flight_and_cleans_isolation,
    Codex,
    true,
    Cancel
);
installed_case!(
    installed_claude_selected_directory_cancels_in_flight_and_cleans_isolation,
    ClaudeCode,
    true,
    Cancel
);
installed_case!(
    installed_codex_rejects_invalid_credentials,
    Codex,
    false,
    Denied
);
installed_case!(
    installed_claude_rejects_invalid_credentials,
    ClaudeCode,
    false,
    Denied
);
