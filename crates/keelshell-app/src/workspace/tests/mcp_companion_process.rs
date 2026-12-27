//! The production companion must honor grants, cancellation and cleanup across real stdio pipes.
use super::*;
use crate::files::sftp_test_filesystem::CanonicalPathHold;
use keelshell_mcp::{ActionKind, IpcFailure, MCP_ADDRESS_ENV, MCP_SECRET_ENV, content_sha256};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::atomic::Ordering,
    thread::{self, JoinHandle},
    time::Instant,
};
use zeroize::Zeroizing;

const FILE: &str = "/approved/中文.txt";
const MISSING_ROOT: &str = "/approved/missing";
const BODY: &str = "受控中文\n";
const WAIT: Duration = Duration::from_secs(7);

fn companion() -> PathBuf {
    let path =
        PathBuf::from(std::env::var_os("KEELSHELL_TEST_MCP_EXE").checked_option("owned exe"));
    let digest = std::env::var("KEELSHELL_TEST_MCP_SHA256").checked("owned exe hash");
    let name = format!("keelshell-mcp{}", std::env::consts::EXE_SUFFIX);
    assert!(path.is_absolute() && path.is_file() && !path.is_symlink());
    assert!(path.file_name() == Some(std::ffi::OsStr::new(&name)));
    let mut file = std::fs::File::open(&path).checked("open owned exe");
    let mut hash = Sha256::new();
    let mut buf = [0u8; 16384];
    loop {
        let n = file.read(&mut buf).checked("hash owned exe");
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    assert!(hash_hex(hash) == digest);
    path
}

fn hash_hex(hash: Sha256) -> String {
    let mut actual = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(actual, "{byte:02x}").checked("format fixture digest");
    }
    actual
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Launch<'a> {
    command: String,
    args: Vec<String>,
    #[serde(borrow)]
    env: Fields<'a>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Fields<'a> {
    #[serde(rename = "KEELSHELL_MCP_ADDRESS")]
    address: &'a str,
    #[serde(rename = "KEELSHELL_MCP_SECRET")]
    capability: &'a str,
}

fn click(h: &Harness, cx: &mut TestAppContext, id: &str) {
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        if id.starts_with("mcp-reject-") {
            let item = window.find(id.to_owned()).bounds();
            let area = window.find("mcp-scroll").bounds();
            let offset =
                area.origin.y + area.size.height / 2. - item.origin.y - item.size.height / 2.;
            window.scroll("mcp-scroll", ScrollDelta::Pixels(point(px(0.), offset)), cx);
            window.render_frame(cx);
        }
        assert!(window.find(id.to_owned()).visible());
        window.click(id.to_owned(), cx);
        window.render_frame(cx);
    })
    .checked("click the rendered control");
}

// Child stdin lives with the writer. Keep it open through a revocation wait.
struct OwnedChild(Child);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

enum PeerExit {
    Eof,
    Revoked,
    Killed,
}

struct Peer {
    child: OwnedChild,
    // In-memory comparison only. Never print configuration bytes or their digest.
    launch_sha256: Zeroizing<[u8; 32]>,
    requests: SyncSender<Vec<u8>>,
    replies: Receiver<Value>,
    writer: JoinHandle<bool>,
    reader: JoinHandle<bool>,
    scratch: tempfile::TempDir,
}

fn copied_launch(h: &Harness, cx: &mut TestAppContext) -> Zeroizing<String> {
    // GPUI test platform only. The capability is never copied to a real clipboard.
    cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(String::new())));
    click(h, cx, "mcp-copy-launch");
    cx.update(|cx| {
        let text = cx.read_from_clipboard().and_then(|clip| clip.text());
        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        Zeroizing::new(text.checked_option("mock launch clipboard"))
    })
}

fn spawn_child(
    h: &Harness,
    cx: &mut TestAppContext,
    scratch: &Path,
) -> (OwnedChild, Zeroizing<[u8; 32]>) {
    let path = companion();
    h.fixture
        .workspace
        .update(cx, |view, _| view.mcp_test_set_companion(path.clone()));
    let raw = copied_launch(h, cx);
    let cfg: Launch<'_> = serde_json::from_str(&raw)
        .ok()
        .checked_option("launch shape");
    assert!(Path::new(&cfg.command) == path && cfg.args.is_empty());
    assert!(
        cfg.env
            .address
            .parse::<std::net::SocketAddrV4>()
            .is_ok_and(|addr| *addr.ip() == std::net::Ipv4Addr::LOCALHOST && addr.port() != 0)
    );
    assert!(!cfg.env.capability.is_empty());
    let mut launch = Command::new(&path);
    launch
        .env_clear()
        .current_dir(scratch)
        .env(MCP_ADDRESS_ENV, cfg.env.address)
        .env(MCP_SECRET_ENV, cfg.env.capability)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    launch.env(
        "SystemRoot",
        std::env::var_os("SystemRoot").checked_option("system root"),
    );
    let child = OwnedChild(launch.spawn().ok().checked_option("start owned companion"));
    (child, Zeroizing::new(Sha256::digest(raw.as_bytes()).into()))
}

fn pump(h: &Harness, cx: &mut gpui_kit::App) {
    h.fixture
        .workspace
        .update(cx, |view, cx| view.maintain_mcp(cx));
}

impl Peer {
    fn start(h: &Harness, cx: &mut TestAppContext) -> Self {
        let scratch = tempfile::tempdir().checked("isolated cwd");
        let (mut child, launch_sha256) = spawn_child(h, cx, scratch.path());
        let mut stdin = child.0.stdin.take().checked_option("owned stdin");
        let mut pipe = BufReader::new(child.0.stdout.take().checked_option("owned stdout"));
        let (requests, frames) = mpsc::sync_channel::<Vec<u8>>(3);
        let (out, replies) = mpsc::sync_channel::<Value>(2);
        let writer = thread::spawn(move || {
            for frame in frames {
                if stdin.write_all(&frame).and_then(|_| stdin.flush()).is_err() {
                    return false;
                }
            }
            true
        });
        let reader = thread::spawn(move || {
            loop {
                let mut data = Vec::new();
                match (&mut pipe).take(131072).read_until(b'\n', &mut data) {
                    Ok(0) => break true,
                    Ok(_) if data.ends_with(b"\n") => {}
                    _ => break false,
                }
                let Ok(value) = serde_json::from_slice(&data) else {
                    break false;
                };
                if out.try_send(value).is_err() {
                    break false;
                }
            }
        });
        Self {
            child,
            launch_sha256,
            requests,
            replies,
            writer,
            reader,
            scratch,
        }
    }

    async fn open(h: &Harness, cx: &mut TestAppContext) -> Self {
        let peer = Self::start(h, cx);
        let init = peer
            .rpc(
                h,
                cx,
                1,
                "initialize",
                json!({
                    "protocolVersion":"2025-06-18","capabilities":{},
                    "clientInfo":{"name":"owned-headless","version":"1.0"}
                }),
            )
            .await;
        assert!(init["protocolVersion"] == "2025-06-18");
        peer.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        let catalog = peer.rpc(h, cx, 2, "tools/list", json!({})).await;
        let tools = catalog["tools"].as_array().checked_option("tool catalog");
        let all = [
            ToolKind::ListSessions,
            ToolKind::ReadSelection,
            ToolKind::SftpList,
            ToolKind::SftpRead,
            ToolKind::MonitorSnapshot,
            ToolKind::ProposeCommand,
            ToolKind::ProposeFileChange,
            ToolKind::GetActionStatus,
        ];
        assert!(
            tools.len() == all.len()
                && all
                    .iter()
                    .all(|tool| tools.iter().any(|entry| entry["name"] == tool.name()
                        && entry["inputSchema"]["type"] == "object"))
        );
        peer
    }

    fn send(&self, frame: Value) {
        let mut bytes = serde_json::to_vec(&frame)
            .ok()
            .checked_option("encode fixture RPC");
        bytes.push(b'\n');
        assert!(bytes.len() <= 4096 && self.requests.try_send(bytes).is_ok());
    }

    async fn rpc(
        &self,
        h: &Harness,
        cx: &mut TestAppContext,
        id: usize,
        method: &str,
        params: Value,
    ) -> Value {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        let mut reply = None;
        cx.wait_for(h.fixture.window, WAIT, |_, cx| {
            pump(h, cx);
            if reply.is_none() {
                reply = self.replies.try_recv().ok();
            }
            reply.is_some() || self.reader.is_finished()
        })
        .await;
        let reply = reply.checked_option("bounded companion reply");
        assert!(reply["id"] == id && reply["jsonrpc"] == "2.0" && reply.get("error").is_none());
        reply["result"].clone()
    }

    async fn tool(
        &self,
        h: &Harness,
        cx: &mut TestAppContext,
        id: usize,
        tool: ToolKind,
        args: Value,
    ) -> Value {
        let result = self
            .rpc(
                h,
                cx,
                id,
                "tools/call",
                json!({"name":tool.name(),"arguments":args}),
            )
            .await;
        let body = checked_tool_content(&result);
        if body.get("error").is_none() {
            assert!(matches_request(tool, &args, &body));
        }
        body
    }

    async fn session(&self, h: &Harness, cx: &mut TestAppContext) -> Value {
        let result = self.tool(h, cx, 3, ToolKind::ListSessions, json!({})).await;
        let rows = result["sessions"].as_array().checked_option("session list");
        assert!(rows.len() == 1 && rows[0]["target"].is_object());
        rows[0].clone()
    }

    fn assert_running(&mut self) {
        assert!(matches!(self.child.0.try_wait(), Ok(None)));
        assert!(!self.reader.is_finished() && !self.writer.is_finished());
    }

    async fn finish(self, h: &Harness, cx: &mut TestAppContext, revoked: bool) {
        let expected = if revoked {
            PeerExit::Revoked
        } else {
            PeerExit::Eof
        };
        self.reap(h, cx, expected).await;
    }

    async fn reap(self, h: &Harness, cx: &mut TestAppContext, expected: PeerExit) {
        let Self {
            mut child,
            launch_sha256: _,
            requests,
            replies,
            reader,
            writer,
            scratch,
        } = self;
        let mut keep_open = Some(requests);
        if matches!(expected, PeerExit::Eof) {
            drop(keep_open.take());
        }
        cx.wait_for(h.fixture.window, WAIT, |_, cx| {
            pump(h, cx);
            child.0.try_wait().is_ok_and(|result| result.is_some())
        })
        .await;
        let status = child.0.wait().checked("reap owned companion");
        if !matches!(expected, PeerExit::Eof) {
            assert!(keep_open.is_some() && !writer.is_finished());
        }
        drop(keep_open);
        let mut diagnostic = Zeroizing::new(Vec::new());
        child
            .0
            .stderr
            .take()
            .checked_option("stderr")
            .take(192)
            .read_to_end(&mut diagnostic)
            .checked("bounded static diagnostic");
        cx.wait_for(h.fixture.window, Duration::from_secs(2), |_, _| {
            reader.is_finished() && writer.is_finished()
        })
        .await;
        assert!(matches!(reader.join(), Ok(true)) && matches!(writer.join(), Ok(true)));
        assert!(matches!(
            replies.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        match expected {
            PeerExit::Eof => assert!(status.success() && diagnostic.is_empty()),
            PeerExit::Revoked => {
                // Neither revocation nor termination of the listener's executor
                // sends authenticated EOF to an already connected companion.
                let expected = format!("{}\n", IpcFailure::Transport);
                assert!(status.code() == Some(1) && diagnostic.as_slice() == expected.as_bytes());
            }
            PeerExit::Killed => assert!(expected_kill(status) && diagnostic.is_empty()),
        }
        assert!(
            std::fs::read_dir(scratch.path())
                .checked("owned cwd")
                .next()
                .is_none()
        );
        scratch.close().checked("remove owned cwd");
    }
}

// Reject unrelated crashes in the interval between try_wait and Child::kill.
// Rust sends SIGKILL on macOS/Linux and calls TerminateProcess(handle, 1) on Windows.
fn expected_kill(status: std::process::ExitStatus) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        const SIGKILL: i32 = 9;
        status.signal() == Some(SIGKILL)
    }
    #[cfg(windows)]
    {
        status.code() == Some(1)
    }
}

#[test]
fn companion_termination_rejects_unrelated_exit_statuses() {
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt;
    use std::process::ExitStatus;
    #[cfg(unix)]
    let (expected, other) = (9, 15);
    #[cfg(windows)]
    let (expected, other) = (1, 0xc000_0005);
    assert!(expected_kill(ExitStatus::from_raw(expected)));
    assert!(!expected_kill(ExitStatus::from_raw(other)));
    assert!(!expected_kill(ExitStatus::from_raw(0)));
}

// rmcp serializes the same JSON value into a single compact text block.
// Compare text byte for byte, including any hidden suffix or repeated key in
// the text. The outer RPC frame has already been decoded into a JSON value.
fn valid_tool_content(result: &Value) -> bool {
    let body = &result["structuredContent"];
    if !body.is_object() {
        return false;
    }
    let failed = body.get("error").is_some();
    if failed
        && *body
            != json!({"error":{
                "code":"FORBIDDEN","message":McpFailure::Forbidden.to_string()
            }})
    {
        return false;
    }
    exact_tool_envelope(result, body, failed)
}

fn exact_tool_envelope(result: &Value, body: &Value, failed: bool) -> bool {
    let mut expected = json!({
        "content":[{"type":"text","text":body.to_string()}],
        "structuredContent":body,
        "isError":failed,
    });
    if result.get("resultType").is_some() {
        expected["resultType"] = json!("complete");
    }
    *result == expected
}

fn checked_tool_content(result: &Value) -> Value {
    assert!(valid_tool_content(result), "unexpected tool response shape");
    result["structuredContent"].clone()
}

// Recompute the binding with the server-issued id and the original arguments.
// Matching the pending type alone would also accept an unrelated proposal.
fn proposal_digest(tool: ToolKind, args: &Value, id: uuid::Uuid) -> Option<String> {
    let target: SessionIdentity = serde_json::from_value(args["target"].clone()).ok()?;
    let (domain, fields): (&[u8], &[&str]) = match tool {
        ToolKind::ProposeCommand => (b"keelshell-mcp-command-v1\0", &["command"]),
        ToolKind::ProposeFileChange => (
            b"keelshell-mcp-file-change-v1\0",
            &["path", "expected_sha256", "replacement"],
        ),
        _ => return None,
    };
    let mut hash = Sha256::new();
    hash.update(domain);
    for part in [
        id,
        target.connection_id,
        target.session_id,
        target.route_revision,
    ] {
        hash.update(part.as_bytes());
    }
    for &key in fields {
        let value = args[key].as_str()?;
        hash.update((value.len() as u64).to_be_bytes());
        hash.update(value.as_bytes());
    }
    Some(hash_hex(hash))
}

fn matches_request(tool: ToolKind, args: &Value, body: &Value) -> bool {
    use ToolKind::*;
    if tool == ListSessions {
        return body["kind"] == "sessions"
            && body["sessions"].as_array().is_some_and(|rows| {
                rows.len() == 1
                    && serde_json::from_value::<SessionIdentity>(rows[0]["target"].clone()).is_ok()
            });
    }
    if !args["target"].is_object() || args["target"] != body["target"] {
        return false;
    }
    match tool {
        ListSessions => false,
        ReadSelection => {
            body["kind"] == "selection" && body["selection_id"] == args["selection_id"]
        }
        SftpList => body["kind"] == "directory" && body["path"] == args["path"],
        SftpRead => body["kind"] == "file" && body["path"] == args["path"],
        MonitorSnapshot => body["kind"] == "monitor",
        ProposeCommand | ProposeFileChange => {
            let Ok(id) = serde_json::from_value::<uuid::Uuid>(body["action_id"].clone()) else {
                return false;
            };
            let kind = if tool == ProposeCommand {
                "pending_command"
            } else {
                "pending_file_change"
            };
            !id.is_nil() && proposal_digest(tool, args, id).is_some_and(|digest| {
                *body == json!({"kind":kind,"target":args["target"],"action_id":id,"digest":digest})
            })
        }
        GetActionStatus => {
            body["kind"] == "action_status" && body["action_id"] == args["action_id"]
        }
    }
}

fn matches_status(
    body: &Value,
    target: &Value,
    id: uuid::Uuid,
    kind: ActionKind,
    state: ActionState,
) -> bool {
    *body
        == json!({"kind":"action_status","target":target,"action_id":id,"action_kind":kind,"state":state})
}

#[test]
fn mismatched_and_extra_tool_content_never_passes() {
    let envelope = |body: Value, failed: bool| {
        json!({
            "content":[{"type":"text","text":body.to_string()}],
            "structuredContent":body,"isError":failed
        })
    };
    let denied = json!({"error":{"code":"FORBIDDEN","message":McpFailure::Forbidden.to_string()}});
    let good = envelope(denied.clone(), true);
    assert!(valid_tool_content(&good));
    assert!(!valid_tool_content(&envelope(denied.clone(), false)));
    let mut extra = denied.clone();
    extra["text"] = json!("unexpected");
    assert!(!valid_tool_content(&envelope(extra, true)));
    let mut nested = denied.clone();
    nested["error"]["text"] = json!("unexpected");
    assert!(!valid_tool_content(&envelope(nested, true)));
    let mut wrong = denied;
    wrong["error"]["message"] = json!("other");
    assert!(!valid_tool_content(&envelope(wrong, true)));
    for block in [
        json!([{"type":"text","text":"{}"}]),
        json!([{"type":"text","text":format!("{} extra",good["structuredContent"])}]),
        json!([good["content"][0], good["content"][0]]),
        json!([{"type":"other","text":good["content"][0]["text"]}]),
    ] {
        let mut changed = good.clone();
        changed["content"] = block;
        assert!(!valid_tool_content(&changed));
    }
    let mut success = envelope(json!({"kind":"sessions","sessions":[]}), false);
    assert!(valid_tool_content(&success));
    let mut duplicate = success.clone();
    duplicate["content"][0]["text"] = json!(r#"{"kind":"other","kind":"sessions","sessions":[]}"#);
    assert!(!valid_tool_content(&duplicate));
    success["resultType"] = json!("complete");
    assert!(valid_tool_content(&success));
    let mut other = success.clone();
    other["resultType"] = json!("incomplete");
    assert!(!valid_tool_content(&other));
    success["isError"] = json!(true);
    assert!(!valid_tool_content(&success));
    success["isError"] = Value::Null;
    assert!(!valid_tool_content(&success));
}

#[test]
fn review_reply_must_match_the_requested_object_and_action() {
    let id = uuid::Uuid::new_v4();
    let target = json!({"connection_id":uuid::Uuid::new_v4(),"session_id":uuid::Uuid::new_v4(),"route_revision":uuid::Uuid::new_v4()});
    let args = json!({"target":target, "action_id":id});
    let status = json!({"kind":"action_status","target":target,"action_id":id,"state":"rejected","action_kind":"command"});
    let matches = |body: &Value| {
        matches_request(ToolKind::GetActionStatus, &args, body)
            && matches_status(
                body,
                &target,
                id,
                ActionKind::Command,
                ActionState::Rejected,
            )
    };
    assert!(matches(&status));
    for (key, value) in [
        ("kind", json!("pending_command")),
        ("action_kind", json!("file_change")),
        ("action_id", json!(uuid::Uuid::new_v4())),
        ("target", json!({})),
        ("state", json!("pending_review")),
    ] {
        let mut changed = status.clone();
        changed[key] = value;
        assert!(!matches(&changed));
    }
    let mut command = json!({"target":target, "command":"fixture"});
    let pending = json!({"kind":"pending_command","target":target,"action_id":id,
        "digest":proposal_digest(ToolKind::ProposeCommand, &command, id)});
    assert!(matches_request(
        ToolKind::ProposeCommand,
        &command,
        &pending
    ));
    command["command"] = json!("other");
    assert!(!matches_request(
        ToolKind::ProposeCommand,
        &command,
        &pending
    ));
}

#[track_caller]
fn no_effects(h: &Harness) {
    assert_eq!(h.files.exec_request_count(), 0);
    no_mutations(h);
}

#[track_caller]
fn no_mutations(h: &Harness) {
    assert!(h.initial_mutations > 0);
    assert_eq!(h.files.filesystem.mutation_requests(), h.initial_mutations);
    assert!(h.command.request_count() == 0 && h.panes.iter().all(|pane| writes(pane).is_empty()));
    assert_eq!(h.files.non_monitor_exec_count(), 0);
    assert_eq!(
        h.files.filesystem.transfer_writes_started(),
        h.initial_writes
    );
    assert_eq!(h.files.filesystem.atomic_writes_started(), 0);
}

async fn reject(
    h: &Harness,
    cx: &mut TestAppContext,
    peer: &Peer,
    target: &Value,
    pending: &Value,
) -> uuid::Uuid {
    let id: uuid::Uuid = serde_json::from_value(pending["action_id"].clone())
        .ok()
        .checked_option("review id");
    let kind = match pending["kind"].as_str() {
        Some("pending_command") => ActionKind::Command,
        Some("pending_file_change") => ActionKind::FileChange,
        _ => panic!("unexpected review type"),
    };
    let args = json!({"target":target, "action_id":id});
    let state = peer
        .tool(h, cx, 20, ToolKind::GetActionStatus, args.clone())
        .await;
    assert!(matches_status(
        &state,
        target,
        id,
        kind,
        ActionState::PendingReview
    ));
    no_effects(h);
    click(h, cx, &format!("mcp-reject-{id}"));
    let state = peer.tool(h, cx, 21, ToolKind::GetActionStatus, args).await;
    assert!(matches_status(
        &state,
        target,
        id,
        kind,
        ActionState::Rejected
    ));
    assert!(matches!(
        h.fixture
            .workspace
            .read_with(cx, |view, _| view.mcp_test_state(id)),
        Some(ActionState::Rejected)
    ));
    no_effects(h);
    id
}

async fn wait_for_sftp_idle(h: &Harness, cx: &mut TestAppContext) {
    cx.wait_for(h.fixture.window, WAIT, |_, cx| {
        pump(h, cx);
        let view = h.fixture.workspace.read(cx);
        view.mcp_test_enabled()
            && view.mcp_test_workers_finished()
            && h.files.active.load(Ordering::Acquire) == 0
    })
    .await;
}

async fn start_held_read(
    h: &Harness,
    cx: &mut TestAppContext,
    peer: &Peer,
    target: &Value,
    id: usize,
) -> (Instant, CanonicalPathHold) {
    wait_for_sftp_idle(h, cx).await;
    let hold = h
        .files
        .filesystem
        .hold_canonical_path(FILE)
        .checked("single REALPATH hold");
    let started = Instant::now();
    peer.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{
        "name":ToolKind::SftpRead.name(),"arguments":{"target":target,"path":FILE,"max_bytes":128}
    }}));
    let bound = Duration::from_secs(2);
    cx.wait_for(h.fixture.window, bound, |_, cx| {
        pump(h, cx);
        hold.entered() == 1
            && h.files.active.load(Ordering::Acquire) > 0
            && !h.fixture.workspace.read(cx).mcp_test_workers_finished()
    })
    .await;
    assert!(!hold.expired() && matches!(peer.replies.try_recv(), Err(mpsc::TryRecvError::Empty)));
    (started, hold)
}

async fn cancel_held_read(h: &Harness, cx: &mut TestAppContext, peer: &Peer, target: &Value) {
    let (started, hold) = start_held_read(h, cx, peer, target, 30).await;
    let bound = Duration::from_secs(2);
    peer.send(
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":30}}),
    );
    cx.wait_for(h.fixture.window, bound, |_, cx| {
        pump(h, cx);
        let view = h.fixture.workspace.read(cx);
        view.mcp_test_enabled() && view.mcp_test_workers_finished()
    })
    .await;
    // Beat the server's independent five-second timeout while REALPATH is still withheld.
    assert!(started.elapsed() < Duration::from_secs(4) && hold.entered() == 1 && !hold.expired());
    hold.release();
    // Retire the cancelled subsystem before the next call or a reconnect can mask a leak.
    wait_for_sftp_idle(h, cx).await;
    // The SDK drops the cancelled reply. Matching the next id rules out stale content.
    verify_read(h, cx, peer, target).await;
}

async fn verify_read(h: &Harness, cx: &mut TestAppContext, peer: &Peer, target: &Value) {
    let read = peer
        .tool(
            h,
            cx,
            31,
            ToolKind::SftpRead,
            json!({"target":target,"path":FILE,"max_bytes":128}),
        )
        .await;
    assert!(read["text"] == BODY && read["sha256"] == content_sha256(BODY));
    wait_for_sftp_idle(h, cx).await;
}

enum ReadStop {
    Disable,
    ListenerLoss,
}

async fn revoke_held_read(
    h: &Harness,
    cx: &mut TestAppContext,
    command_id: uuid::Uuid,
    stop: ReadStop,
) -> Value {
    h.grant(
        1,
        &[ToolKind::ListSessions, ToolKind::SftpRead],
        "/approved",
        cx,
    )
    .await;
    let listener = match stop {
        ReadStop::Disable => None,
        ReadStop::ListenerLoss => {
            cx.update(|cx| i18n::set_language(Language::En, cx));
            Some(h.fixture.workspace.update(cx, |view, cx| {
                // Isolate only the IPC listener. The workspace, SSH connection
                // and pending SFTP operation still run on the original runtime.
                let executor = view.mcp_test_queue_listener(cx);
                view.maintain_mcp(cx);
                let prior = view
                    .mcp_test_client()
                    .checked("published desktop capability");
                (executor, prior, view.mcp.revision())
            }))
        }
    };
    let mut peer = Peer::open(h, cx).await;
    let target = peer.session(h, cx).await["target"].clone();
    if listener.is_some() {
        click(h, cx, "mcp-close");
        assert!(
            h.fixture
                .workspace
                .read_with(cx, |view, _| { !view.mcp.show && view.mcp_test_enabled() })
        );
    }
    let (started, hold) = start_held_read(h, cx, &peer, &target, 33).await;
    peer.assert_running();
    assert!(h.fixture.workspace.read_with(cx, |view, _| {
        !view.mcp_test_transport_idle() && view.mcp_test_action_count() == 1
    }));
    no_effects(h);

    // Keep child stdin and REALPATH open through both independent stop paths.
    let lost = if let Some((executor, prior, revision)) = listener {
        executor.shutdown_timeout(Duration::from_secs(1));
        Some((prior, revision))
    } else {
        click(h, cx, "mcp-disable");
        assert!(h.fixture.workspace.read_with(cx, |view, _| {
            !view.mcp_test_enabled()
                && matches!(view.mcp_test_client(), Err(IpcFailure::Unavailable))
        }));
        None
    };
    let budget = Duration::from_secs(4);
    cx.wait_for(
        h.fixture.window,
        budget.saturating_sub(started.elapsed()),
        |_, cx| {
            // A hidden panel must retire failed access on its own. Driving
            // maintenance from this test would mask a missing window tick.
            if lost.is_none() {
                pump(h, cx);
            }
            let view = h.fixture.workspace.read(cx);
            !view.mcp_test_enabled()
                && view.mcp_test_workers_finished()
                && view.mcp_test_transport_idle()
                && view.mcp.window_close_idle()
                && matches!(peer.child.0.try_wait(), Ok(Some(_)))
        },
    )
    .await;
    assert!(started.elapsed() < budget && hold.entered() == 1 && !hold.expired());
    assert!(!peer.writer.is_finished());
    assert_eq!(h.files.active.load(Ordering::Acquire), 1);
    if let Some((_, revision)) = &lost {
        h.fixture.workspace.read_with(cx, |view, cx| {
            assert!(!view.mcp.show && !view.mcp.busy);
            assert_ne!(view.mcp.revision(), *revision);
            assert!(matches!(
                view.mcp_test_client(),
                Err(IpcFailure::Unavailable)
            ));
            assert_eq!(view.mcp_test_queued_requests(), 0);
            assert!(
                view.mcp
                    .status
                    .render(cx)
                    .contains("listener stopped unexpectedly")
            );
        });
    }
    no_effects(h);
    hold.release();

    // A disabled listener cannot use wait_for_sftp_idle, which requires a live grant.
    cx.wait_for(h.fixture.window, WAIT, |_, cx| {
        pump(h, cx);
        let view = h.fixture.workspace.read(cx);
        !view.mcp_test_enabled()
            && view.mcp_test_workers_finished()
            && view.mcp_test_transport_idle()
            && h.files.active.load(Ordering::Acquire) == 0
    })
    .await;
    peer.finish(h, cx, true).await;
    if let Some((prior, _)) = lost {
        // The connect deadline and OS refusal behavior vary by platform.
        // A fresh companion below must also reject this precise old target.
        assert!(h.runtime.block_on(prior.connect()).is_err());
    }
    assert!(matches!(
        h.call(
            ToolKind::SftpRead.name(),
            json!({"target":target,"path":FILE,"max_bytes":128}),
            cx,
        )
        .await,
        Err(McpFailure::Disabled)
    ));
    assert!(h.fixture.workspace.read_with(cx, |view, _| {
        view.mcp_test_action_count() == 1
            && !view.mcp_test_action_authorized(command_id)
            && matches!(view.mcp_test_state(command_id), Some(ActionState::Rejected))
            && view.mcp_test_output(command_id) == Some("")
    }));
    assert_eq!(h.files.filesystem.active_directory_handles(), 0);
    no_effects(h);
    target
}

async fn kill_during_read(
    h: &Harness,
    cx: &mut TestAppContext,
    mut peer: Peer,
    target: &Value,
    file_id: uuid::Uuid,
) -> Peer {
    let (started, hold) = start_held_read(h, cx, &peer, target, 32).await;
    no_effects(h);
    peer.assert_running();
    peer.child.0.kill().checked("terminate the owned companion");
    // Neither stdin EOF nor the server's fallback deadline may release the worker.
    let budget = Duration::from_secs(4);
    cx.wait_for(
        h.fixture.window,
        budget.saturating_sub(started.elapsed()),
        |_, cx| {
            pump(h, cx);
            let view = h.fixture.workspace.read(cx);
            view.mcp_test_enabled()
                && view.mcp_test_workers_finished()
                && matches!(peer.child.0.try_wait(), Ok(Some(_)))
        },
    )
    .await;
    assert!(started.elapsed() < budget && hold.entered() == 1 && !hold.expired());
    assert!(!peer.writer.is_finished());
    assert!(h.fixture.workspace.read_with(cx, |view, _| {
        view.mcp_test_action_authorized(file_id)
            && matches!(view.mcp_test_state(file_id), Some(ActionState::Rejected))
            && view.mcp_test_output(file_id) == Some("")
    }));
    no_effects(h);
    hold.release();
    wait_for_sftp_idle(h, cx).await;
    peer.reap(h, cx, PeerExit::Killed).await;
    no_effects(h);

    // No grant, reconnect or review action intervenes. The next process must
    // recover the same target and the prior rejected action under its live lease.
    let next = Peer::open(h, cx).await;
    assert!(next.session(h, cx).await["target"] == *target);
    let state = next
        .tool(
            h,
            cx,
            4,
            ToolKind::GetActionStatus,
            json!({"target":target,"action_id":file_id}),
        )
        .await;
    assert!(matches_status(
        &state,
        target,
        file_id,
        ActionKind::FileChange,
        ActionState::Rejected
    ));
    verify_read(h, cx, &next, target).await;
    no_effects(h);
    next
}

// Start with only session discovery and one reviewed fragment. Resize the
// file pane before making a selection. The first layout can clear selection.
fn prepare_selection_grant(h: &Harness, cx: &mut TestAppContext) -> uuid::Uuid {
    click(h, cx, "mcp-close");
    cx.update_window(h.fixture.window, |_, window, cx| {
        h.fixture.workspace.update(cx, |view, cx| {
            assert!(!view.mcp.show && view.mcp.window_close_idle());
            view.active = 1;
            cx.notify();
        });
        window.render_frame(cx);
        h.fixture
            .workspace
            .update(cx, |view, cx| view.open_mcp(window, cx));
        window.render_frame(cx);
        window.scroll(
            "mcp-scroll",
            ScrollDelta::Pixels(point(px(0.), px(10000.))),
            cx,
        );
        window.render_frame(cx);
    })
    .checked("open the controlled SFTP session before selecting text");
    h.panes[1].terminal.update(cx, |terminal, _| {
        terminal.emulator.feed(b"\x1b[2J\x1b[Hreviewed unshared");
        terminal.emulator.start_selection(0, 0);
        terminal.emulator.update_selection(0, 7);
        assert_eq!(terminal.selected_text(), "reviewed");
    });
    click(h, cx, ToolKind::ListSessions.name());
    click(h, cx, ToolKind::ReadSelection.name());
    click(h, cx, "mcp-capture-selection");
    let original = h.fixture.workspace.read_with(cx, |view, _| {
        let (id, text) = view
            .mcp_test_draft_fragment()
            .checked_option("captured selection");
        assert!(!id.is_nil() && text == "reviewed");
        assert!(!view.mcp_test_draft_contains(ToolKind::SftpRead));
        id
    });
    click(h, cx, "mcp-grant-session");
    original
}

fn edit_selection_change(h: &Harness, cx: &mut TestAppContext, original: uuid::Uuid) -> uuid::Uuid {
    h.panes[1].terminal.update(cx, |terminal, _| {
        terminal.emulator.start_selection(0, 9);
        terminal.emulator.update_selection(0, 16);
        assert_eq!(terminal.selected_text(), "unshared");
    });
    click(h, cx, "mcp-capture-selection");
    click(h, cx, ToolKind::SftpRead.name());
    cx.update_window(h.fixture.window, |_, window, cx| {
        let root = h.fixture.workspace.read(cx).mcp.root.clone();
        root.update(cx, |input, cx| input.set_value(MISSING_ROOT, window, cx));
        window.render_frame(cx);
        let view = h.fixture.workspace.read(cx);
        let (id, text) = view
            .mcp_test_draft_fragment()
            .checked_option("recaptured selection");
        assert!(id != original && !id.is_nil() && text == "unshared");
        assert!(view.mcp_test_draft_contains(ToolKind::ReadSelection));
        assert!(view.mcp_test_draft_contains(ToolKind::SftpRead));
        id
    })
    .checked("edit the new grant without publishing it")
}

// The old capability must actually serve a request while the new draft is
// blocked in REALPATH. The production grant timeout cannot satisfy this check.
async fn read_during_validation(
    h: &Harness,
    cx: &mut TestAppContext,
    peer: &Peer,
    revision: uuid::Uuid,
    request: &Value,
    expected: &Value,
) {
    peer.send(
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{
            "name":ToolKind::ReadSelection.name(),"arguments":request
        }}),
    );
    let mut reply = None;
    cx.wait_for(h.fixture.window, Duration::from_secs(3), |_, cx| {
        pump(h, cx);
        let view = h.fixture.workspace.read(cx);
        assert!(view.mcp.busy && view.mcp.revision() == revision);
        assert!(!view.mcp_test_transport_idle() && h.files.active.load(Ordering::Acquire) > 0);
        if reply.is_none() {
            reply = peer.replies.try_recv().ok();
        }
        reply.is_some() || peer.reader.is_finished()
    })
    .await;
    let reply = reply.checked_option("selection reply during held root validation");
    assert!(reply["id"] == 5 && reply["jsonrpc"] == "2.0" && reply.get("error").is_none());
    assert!(exact_tool_envelope(&reply["result"], expected, false));
}

async fn reject_selection_change(
    h: &Harness,
    cx: &mut TestAppContext,
    peer: &mut Peer,
    original: uuid::Uuid,
    request: &Value,
    expected: &Value,
) -> uuid::Uuid {
    let draft = edit_selection_change(h, cx, original);
    let (previous, accepted) = h.fixture.workspace.read_with(cx, |view, _| {
        let (revision, result) = view
            .mcp
            .last_grant_validation
            .checked_option("original grant");
        assert_eq!(result, Ok(()));
        (view.mcp.revision(), revision)
    });
    let hold = h
        .files
        .filesystem
        .hold_canonical_path(MISSING_ROOT)
        .checked("observe the missing directory's REALPATH");
    let metadata = h
        .files
        .filesystem
        .hold_metadata_path(MISSING_ROOT)
        .checked("observe the missing leaf's LSTAT");
    click(h, cx, "mcp-grant-session");
    let revision = h.fixture.workspace.read_with(cx, |view, _| {
        assert!(view.mcp.busy);
        view.mcp.revision()
    });
    assert!(revision != previous && revision != accepted);
    cx.wait_for(h.fixture.window, WAIT, |_, cx| {
        pump(h, cx);
        let view = h.fixture.workspace.read(cx);
        assert!(view.mcp.busy && view.mcp.revision() == revision);
        assert_eq!(view.mcp.last_grant_validation, Some((accepted, Ok(()))));
        hold.entered() == 1
    })
    .await;
    assert!(!hold.expired() && metadata.entered() == 0);
    Box::pin(read_during_validation(
        h, cx, peer, revision, request, expected,
    ))
    .await;
    peer.assert_running();
    assert!(hold.entered() == 1 && !hold.expired() && metadata.entered() == 0);
    hold.release();
    cx.wait_for(h.fixture.window, WAIT, |_, cx| {
        pump(h, cx);
        let view = h.fixture.workspace.read(cx);
        assert!(view.mcp.busy && view.mcp.revision() == revision);
        assert_eq!(view.mcp.last_grant_validation, Some((accepted, Ok(()))));
        metadata.entered() == 1
    })
    .await;
    assert!(!metadata.expired());
    metadata.release();
    // Check the actual admitted result. The UI deliberately uses the same
    // message for timeouts, transport errors and a missing canonical root.
    wait_for_sftp_idle(h, cx).await;
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        let status = window.find("mcp-status");
        let label = status.label().checked_option("rejected grant feedback");
        assert!(label.contains(i18n::t(
            cx,
            "原有授权仍有效",
            "Existing grants remain active"
        )));
        assert!(label.contains(i18n::t(cx, "实际路径", "canonical remote path")));
        let row = ("mcp-grant-fragment", h.panes[1].terminal.entity_id());
        assert!(
            window
                .find(row)
                .label()
                .is_some_and(|text| text.contains(&original.to_string()))
        );
        assert!(
            window
                .find("mcp-draft-fragment")
                .label()
                .is_some_and(|text| text.contains(&draft.to_string()))
        );
        let view = h.fixture.workspace.read(cx);
        assert_eq!(view.mcp.revision(), revision);
        assert_eq!(
            view.mcp.last_grant_validation,
            Some((revision, Err(McpFailure::Forbidden)))
        );
        assert_eq!(view.mcp_test_draft_fragment(), Some((draft, "unshared")));
        assert!(view.mcp_test_enabled() && !view.mcp_test_transport_idle());
    })
    .checked("distinguish the original active fragment from the rejected draft");
    draft
}

// The production companion opens one authenticated stream for its lifetime.
// Keep this same child, both stdio pumps and its initialized MCP session live
// across the rejected regrant. No replacement client or local server.invoke.
async fn verify_failed_regrant(h: &Harness, cx: &mut TestAppContext) {
    use ToolKind::*;
    h.wait_for_disabled_cleanup(cx).await;
    let prior_validation = h
        .fixture
        .workspace
        .read_with(cx, |view, _| view.mcp.last_grant_validation);
    let original = prepare_selection_grant(h, cx);
    wait_for_sftp_idle(h, cx).await;
    let prior = h
        .fixture
        .workspace
        .read_with(cx, |view, _| {
            assert_ne!(view.mcp.last_grant_validation, prior_validation);
            view.mcp_test_client()
        })
        .checked("prior desktop capability");
    let mut peer = Peer::open(h, cx).await;
    let pid = peer.child.0.id();
    let session = peer.session(h, cx).await;
    assert!(
        session["selection_ids"] == json!([original]) && session.get("granted_roots").is_none()
    );
    let target = &session["target"];
    let request = json!({"target":target,"selection_id":original});
    let before = peer.tool(h, cx, 4, ReadSelection, request.clone()).await;
    assert!(
        before
            == json!({"kind":"selection","target":target,"selection_id":original,"text":"reviewed"})
    );
    peer.assert_running();

    let draft = Box::pin(reject_selection_change(
        h, cx, &mut peer, original, &request, &before,
    ))
    .await;
    peer.assert_running();
    assert_eq!(peer.child.0.id(), pid);
    {
        let current = copied_launch(h, cx);
        let digest = Zeroizing::new(<[u8; 32]>::from(Sha256::digest(current.as_bytes())));
        assert!(
            *digest == *peer.launch_sha256,
            "launch configuration changed"
        );
    }
    let sessions = peer.tool(h, cx, 6, ListSessions, json!({})).await;
    assert!(sessions == json!({"kind":"sessions","sessions":[session]}));
    let denied = peer
        .tool(
            h,
            cx,
            7,
            ReadSelection,
            json!({"target":target,"selection_id":draft}),
        )
        .await;
    assert!(denied["error"]["code"] == "FORBIDDEN" && denied.get("text").is_none());
    let after = peer.tool(h, cx, 8, ReadSelection, request).await;
    assert!(after == before);
    // The existing file is outside the rejected root. A leak confined to
    // that root would still reject it, so also probe inside the draft scope.
    let inside = format!("{MISSING_ROOT}/probe.txt");
    for (id, path) in [(9, FILE), (10, inside.as_str())] {
        let untouched = h
            .files
            .filesystem
            .hold_canonical_path(path)
            .checked("deny file access before the first SFTP REALPATH");
        let file = peer
            .tool(
                h,
                cx,
                id,
                SftpRead,
                json!({"target":target,"path":path,"max_bytes":128}),
            )
            .await;
        assert!(file["error"]["code"] == "FORBIDDEN" && file.get("text").is_none());
        wait_for_sftp_idle(h, cx).await;
        assert_eq!(untouched.entered(), 0);
        assert!(!untouched.expired());
        untouched.release();
    }
    peer.assert_running();
    assert_eq!(peer.child.0.id(), pid);
    no_effects(h);

    click(h, cx, "mcp-disable");
    assert!(h.fixture.workspace.read_with(cx, |view, _| {
        !view.mcp_test_enabled() && matches!(view.mcp_test_client(), Err(IpcFailure::Unavailable))
    }));
    peer.finish(h, cx, true).await;
    h.wait_for_disabled_cleanup(cx).await;
    assert!(h.runtime.block_on(prior.connect()).is_err());
    no_effects(h);
}

#[gpui_kit::test]
#[ignore = "requires verified owned keelshell-mcp binary, isolated test HOME and real loopback only"]
async fn mcp_companion_process_connects_to_granted_loopback_ssh(cx: &mut TestAppContext) {
    use ToolKind::*;
    let h = Harness::new(cx);
    h.panes[0].terminal.update(cx, |terminal, _| {
        terminal.emulator.start_selection(0, 0);
        terminal.emulator.update_selection(0, 3);
    });
    h.grant(
        0,
        &[ListSessions, ReadSelection, ProposeCommand, GetActionStatus],
        "",
        cx,
    )
    .await;
    let first = Peer::open(&h, cx).await;
    let session = first.session(&h, cx).await;
    let a = &session["target"];
    let selection = first
        .tool(
            &h,
            cx,
            4,
            ReadSelection,
            json!({"target":a,"selection_id":session["selection_ids"][0]}),
        )
        .await;
    assert!(selection["text"] == "left");
    let denied = first
        .tool(&h, cx, 5, MonitorSnapshot, json!({"target":a}))
        .await;
    assert!(denied["error"]["code"] == "FORBIDDEN");
    let proposal = first
        .tool(
            &h,
            cx,
            6,
            ProposeCommand,
            json!({"target":a,"command":"fixture-reject-only"}),
        )
        .await;
    assert!(proposal["kind"] == "pending_command");
    let command_id = reject(&h, cx, &first, a, &proposal).await;
    first.finish(&h, cx, false).await;
    no_effects(&h);
    assert!(
        h.fixture
            .workspace
            .read_with(cx, |view, _| view.mcp_test_enabled())
    );

    // Stdio EOF ended the client but not its desktop grant. Now revoke it with stdin open.
    let mut second = Peer::open(&h, cx).await;
    assert!(second.session(&h, cx).await["target"] == *a);
    assert!(
        h.fixture
            .workspace
            .read_with(cx, |view, _| view.mcp_test_action_authorized(command_id))
    );
    second.assert_running();
    click(&h, cx, "mcp-disable");
    assert!(
        h.fixture
            .workspace
            .read_with(cx, |view, _| !view.mcp_test_enabled()
                && !view.mcp_test_action_authorized(command_id))
    );
    second.finish(&h, cx, true).await;
    no_effects(&h);

    // Keep the extra process scenario out of the outer Windows test future.
    Box::pin(verify_failed_regrant(&h, cx)).await;

    let old = h.panes[1].terminal.entity_id();
    let profile = keelshell_core::Connection::new("controlled route", "127.0.0.1", "fixture");
    let profile_id = profile.id;
    h.fixture.workspace.update(cx, |view, _| {
        view.state.connections.push(profile);
        let route = view
            .state
            .connection_route(profile_id)
            .checked("controlled route");
        view.bind_remote_tab(old, route);
    });
    let revoked = revoke_held_read(&h, cx, command_id, ReadStop::Disable).await;
    let lost = revoke_held_read(&h, cx, command_id, ReadStop::ListenerLoss).await;
    assert_ne!(revoked["session_id"], lost["session_id"]);
    h.grant(
        1,
        &[
            ListSessions,
            SftpList,
            SftpRead,
            ProposeFileChange,
            GetActionStatus,
        ],
        "/approved",
        cx,
    )
    .await;
    let third = Peer::open(&h, cx).await;
    let file_session = third.session(&h, cx).await;
    let b = &file_session["target"];
    assert!(b != a);
    // The new grant names the same saved profile but cannot revive either target.
    let error = json!({"error":{
        "code":"STALE_SESSION","message":McpFailure::StaleSession.to_string()
    }});
    for (id, retired) in [(34, &revoked), (35, &lost)] {
        assert_eq!(b["connection_id"], retired["connection_id"]);
        assert_ne!(b["session_id"], retired["session_id"]);
        let denied = third
            .rpc(
                &h,
                cx,
                id,
                "tools/call",
                json!({"name":SftpRead.name(),"arguments":{
                    "target":retired,"path":FILE,"max_bytes":128
                }}),
            )
            .await;
        assert!(exact_tool_envelope(&denied, &error, true));
    }
    no_effects(&h);
    let stale = third
        .tool(
            &h,
            cx,
            4,
            GetActionStatus,
            json!({"target":a,"action_id":command_id}),
        )
        .await;
    assert!(stale["error"]["code"] == "FORBIDDEN");
    let list = third
        .tool(&h, cx, 5, SftpList, json!({"target":b,"path":"/approved"}))
        .await;
    assert!(
        list["entries"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|r| r["name"] == "中文.txt"))
    );
    let denied = third
        .tool(
            &h,
            cx,
            6,
            SftpRead,
            json!({"target":b,"path":"/outside","max_bytes":128}),
        )
        .await;
    assert!(denied["error"]["code"] == "FORBIDDEN" && denied.get("text").is_none());
    let read = third
        .tool(
            &h,
            cx,
            7,
            SftpRead,
            json!({"target":b,"path":FILE,"max_bytes":128}),
        )
        .await;
    assert!(read["text"] == BODY && read["sha256"] == content_sha256(BODY));
    let proposal = third.tool(&h, cx, 8, ProposeFileChange,
        json!({"target":b,"path":FILE,"expected_sha256":read["sha256"],"replacement":"fixture only\n"})).await;
    assert!(proposal["kind"] == "pending_file_change");
    let file_id = reject(&h, cx, &third, b, &proposal).await;
    cancel_held_read(&h, cx, &third, b).await;
    no_effects(&h);
    let mut fourth = kill_during_read(&h, cx, third, b, file_id).await;

    // Existing reconnect fixture installs a separately authenticated SSH handle.
    // No old grant may survive the production replacement call.
    click(&h, cx, "mcp-close");
    let replacement = h.files.connect(&h.runtime);
    no_effects(&h);
    fourth.assert_running();
    cx.update_window(h.fixture.window, |_, window, cx| {
        h.fixture.workspace.update(cx, |view, cx| {
            let route = view
                .state
                .connection_route(profile_id)
                .checked("same test route");
            let ticket = crate::workspace::reconnect::budget_tests::owned_fixture_ticket(view, old);
            assert!(view.mcp_test_action_authorized(file_id));
            assert!(view.finish_reconnect(ticket, replacement, route, window, cx));
            let new = view.tabs[1].entity_id();
            assert!(new != old && view.remote_sessions.contains_key(&new));
            assert!(!view.remote_sessions.contains_key(&old) && !view.mcp_test_enabled());
            assert!(!view.mcp_test_action_authorized(file_id));
        });
    })
    .checked("install replacement SSH connection");
    fourth.finish(&h, cx, true).await;
    // The replacement monitor immediately attempts its fixed read-only probe.
    // The peer rejects exec and counts any other command independently.
    cx.wait_for(h.fixture.window, WAIT, |_, _| {
        h.files.exec_request_count() > 0
    })
    .await;
    no_mutations(&h);
}
