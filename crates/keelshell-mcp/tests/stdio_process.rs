#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{process::Stdio, time::Duration};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
};

struct Client {
    child: Child,
    input: Option<ChildStdin>,
    output: Lines<BufReader<ChildStdout>>,
}
impl Client {
    fn spawn() -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_keelshell-mcp"))
            .env_remove(keelshell_mcp::MCP_ADDRESS_ENV)
            .env_remove(keelshell_mcp::MCP_SECRET_ENV)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let input = child.stdin.take();
        let output = BufReader::new(child.stdout.take().unwrap()).lines();
        Self {
            child,
            input,
            output,
        }
    }
    async fn send(&mut self, value: Value) {
        let mut bytes = serde_json::to_vec(&value).unwrap();
        bytes.push(b'\n');
        tokio::time::timeout(
            Duration::from_secs(3),
            self.input.as_mut().unwrap().write_all(&bytes),
        )
        .await
        .unwrap()
        .unwrap();
    }
    async fn read_line(&mut self) -> String {
        let line = tokio::time::timeout(Duration::from_secs(3), self.output.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(line.len() < 256 * 1024);
        line
    }
    async fn read(&mut self) -> Value {
        serde_json::from_str(&self.read_line().await).unwrap()
    }
    async fn initialize(&mut self) {
        self.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"independent-json-test","version":"1.0"}}})).await;
        let response = self.read().await;
        assert_eq!(response["id"], 1);
        assert_eq!(response["result"]["protocolVersion"], "2025-11-25");
        assert_eq!(response["result"]["serverInfo"]["name"], "keelshell-mcp");
        self.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .await;
    }
    async fn confirm_dispatch(&mut self) -> String {
        // This response proves the SDK has left startup. A client merely
        // receiving the initialization line cannot establish that boundary.
        self.send(json!({"jsonrpc":"2.0","id":0,"method":"tools/list","params":{}}))
            .await;
        let line = self.read_line().await;
        let response: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(response["id"], 0);
        assert_eq!(response["result"]["tools"].as_array().unwrap().len(), 8);
        assert!(line.contains("\"id\":0"));
        line
    }
    async fn finish(mut self) {
        drop(self.input.take());
        let status = tokio::time::timeout(Duration::from_secs(3), self.child.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(status.success());
        let mut stderr = String::new();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut stderr)
            .await
            .unwrap();
        assert!(stderr.is_empty(), "unexpected diagnostic: {stderr:?}");
        assert!(self.output.next_line().await.unwrap().is_none());
    }
}

fn meta(version: &str) -> Value {
    json!({"io.modelcontextprotocol/protocolVersion":version,"io.modelcontextprotocol/clientInfo":{"name":"independent-json-test","version":"1.0"},"io.modelcontextprotocol/clientCapabilities":{}})
}

#[tokio::test]
async fn legacy_stdio_discovers_fixed_schemas_and_disabled_access_without_pollution() {
    let mut client = Client::spawn();
    client.initialize().await;
    client
        .send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}))
        .await;
    let tools = client.read().await;
    let tools = tools["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 8);
    assert!(
        tools
            .iter()
            .all(|tool| !tool["name"].as_str().unwrap().contains("approve")
                && !tool["name"].as_str().unwrap().contains("exec"))
    );
    for tool in tools {
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
    }
    let proposal = tools
        .iter()
        .find(|tool| tool["name"] == "keelshell_propose_command")
        .unwrap();
    assert_eq!(proposal["annotations"]["readOnlyHint"], false);
    assert_eq!(proposal["annotations"]["destructiveHint"], false);
    client.send(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"keelshell_list_sessions","arguments":{}}})).await;
    let response = client.read().await;
    assert_eq!(response["result"]["isError"], true);
    assert_eq!(
        response["result"]["structuredContent"]["error"]["code"],
        "DISABLED"
    );
    assert!(!response.to_string().contains("connection_id"));
    client.finish().await;
}

#[tokio::test]
async fn discover_lifecycle_requires_metadata_and_rejects_unsupported_versions() {
    let mut client = Client::spawn();
    client.send(json!({"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":meta("2026-07-28")}})).await;
    let discovered = client.read().await;
    assert_eq!(discovered["id"], 1);
    assert!(discovered.get("error").is_none(), "{discovered}");
    client.send(json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta":meta("2026-07-28")}})).await;
    assert_eq!(
        client.read().await["result"]["tools"]
            .as_array()
            .unwrap()
            .len(),
        8
    );
    client
        .send(json!({"jsonrpc":"2.0","id":3,"method":"tools/list","params":{}}))
        .await;
    assert!(client.read().await["error"]["code"].is_number());
    client.send(json!({"jsonrpc":"2.0","id":4,"method":"tools/list","params":{"_meta":meta("2099-01-01")}})).await;
    assert!(client.read().await["error"]["code"].is_number());
    client.send(json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"_meta":meta("2026-07-28"),"name":"keelshell_list_sessions","arguments":{}}})).await;
    assert_eq!(
        client.read().await["result"]["structuredContent"]["error"]["code"],
        "DISABLED"
    );
    client.finish().await;
}

#[tokio::test]
async fn malformed_shapes_and_unsupported_actions_have_bounded_protocol_errors() {
    let mut client = Client::spawn();
    client.initialize().await;
    client
        .input
        .as_mut()
        .unwrap()
        .write_all(b"not-json\n")
        .await
        .unwrap();
    client.send(json!({"jsonrpc":"2.0","id":2,"method":"keelshell/approve/do-not-echo-method","params":{"secret":"do-not-echo"}})).await;
    let response = client.read().await;
    assert_eq!(response["error"]["code"], -32601);
    assert!(!response.to_string().contains("do-not-echo"));
    client.send(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"keelshell_list_sessions","arguments":{"credential":"do-not-echo"}}})).await;
    let response = client.read().await;
    assert_eq!(response["error"]["code"], -32602);
    assert!(!response.to_string().contains("do-not-echo"));
    client
        .send(json!({"jsonrpc":"2.0","id":4,"method":9}))
        .await;
    assert_eq!(client.read().await["error"]["code"], -32600);
    client
        .send(
            json!({"jsonrpc":"2.0","id":5,"method":"tools/list","params":{"cursor":"unsupported"}}),
        )
        .await;
    assert_eq!(client.read().await["error"]["code"], -32602);
    client.finish().await;
}

#[tokio::test]
async fn concurrent_malformed_frames_and_requests_return_every_reply_without_pollution() {
    let mut clients = tokio::task::JoinSet::new();
    for _ in 0..4 {
        clients.spawn(async {
            let mut client = Client::spawn();
            client.initialize().await;
            // 24 requests plus the unreplied initialized notification remain
            // inside the original 32-frame budget even before any output flush.
            for id in 2..=13 {
                client.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/list","params":{}})).await;
                client.send(json!({"jsonrpc":"2.0","id":id+100,"method":9,"params":{"secret":"private-probe-marker"}})).await;
            }
            let mut valid = std::collections::BTreeSet::new();
            let mut invalid = 0;
            for _ in 0..24 {
                let reply = client.read().await;
                assert!(!reply.to_string().contains("private-probe-marker"));
                if reply["error"]["code"] == -32600 {
                    assert!(reply["id"].is_null());
                    invalid += 1;
                } else {
                    assert_eq!(reply["result"]["tools"].as_array().unwrap().len(), 8);
                    assert!(valid.insert(reply["id"].as_u64().unwrap()), "duplicate reply");
                }
            }
            assert_eq!(invalid, 12);
            assert_eq!(valid, (2..=13).collect());
            client.finish().await;
        });
    }
    while let Some(result) = clients.join_next().await {
        result.unwrap();
    }
}

#[tokio::test]
async fn oversized_unterminated_input_closes_process_with_static_diagnostic() {
    let mut client = Client::spawn();
    let bytes = vec![b'x'; keelshell_mcp::MAX_REQUEST_BYTES + 8192];
    let _ = tokio::time::timeout(
        Duration::from_secs(3),
        client.input.as_mut().unwrap().write_all(&bytes),
    )
    .await
    .unwrap();
    drop(client.input.take());
    let status = tokio::time::timeout(Duration::from_secs(3), client.child.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(!status.success());
    let mut stderr = String::new();
    client
        .child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .await
        .unwrap();
    assert_eq!(stderr, "MCP startup failed or exceeded its deadline\n");
    assert!(client.output.next_line().await.unwrap().is_none());
}

#[tokio::test]
async fn arguments_are_rejected_without_echoing_private_values_or_starting_protocol() {
    let output = Command::new(env!("CARGO_BIN_EXE_keelshell-mcp"))
        .arg("private-argument")
        .kill_on_drop(true)
        .output()
        .await
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!stderr.contains("private-argument"));
    assert!(stderr.len() < 128);
}

#[tokio::test]
async fn idle_client_cannot_keep_process_alive_after_startup_deadline() {
    let mut client = Client::spawn();
    // Keep stdin open without sending bytes; this exercises Tokio's blocking
    // stdin worker as well as the protocol startup deadline.
    let status = tokio::time::timeout(Duration::from_secs(12), client.child.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(!status.success());
    let mut stderr = String::new();
    client
        .child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .await
        .unwrap();
    assert_eq!(stderr, "MCP startup failed or exceeded its deadline\n");
    assert!(client.output.next_line().await.unwrap().is_none());
}

#[tokio::test]
async fn input_eof_before_initialize_remains_a_static_startup_failure() {
    let mut client = Client::spawn();
    drop(client.input.take());
    let status = tokio::time::timeout(Duration::from_secs(3), client.child.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(!status.success());
    let mut stderr = String::new();
    client
        .child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .await
        .unwrap();
    assert_eq!(stderr, "MCP startup failed or exceeded its deadline\n");
    assert!(client.output.next_line().await.unwrap().is_none());
}

#[tokio::test]
async fn unread_stdout_then_eof_still_exits_within_shutdown_deadline() {
    let mut client = Client::spawn();
    client.initialize().await;
    unread_stdout_then_eof(client).await;
}

#[tokio::test]
async fn unread_stdout_after_confirmed_dispatch_still_exits_at_eof() {
    let mut client = Client::spawn();
    client.initialize().await;
    client.confirm_dispatch().await;
    unread_stdout_then_eof(client).await;
}

async fn unread_stdout_then_eof(mut client: Client) {
    for id in 2..=20 {
        client
            .send(json!({"jsonrpc":"2.0","id":id,"method":"tools/list","params":{}}))
            .await;
    }
    // Keep stdout open and unread. Its pipe must not be closed to unblock exit.
    drop(client.input.take());
    let status = tokio::time::timeout(Duration::from_secs(3), client.child.wait())
        .await
        .unwrap()
        .unwrap();
    let mut stderr = String::new();
    client
        .child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .await
        .unwrap();
    assert!(
        status.success(),
        "stdio exit {status}; diagnostic {stderr:?}"
    );
    assert!(stderr.is_empty(), "unexpected diagnostic: {stderr:?}");
}

#[tokio::test]
async fn flooding_unread_stdout_closes_at_frame_budget_without_unbounded_busy_replies() {
    let mut client = Client::spawn();
    client.initialize().await;
    let sample = client.confirm_dispatch().await;
    let mut flood = Vec::new();
    for id in 2..=3001 {
        flood.extend_from_slice(
            &serde_json::to_vec(
                &json!({"jsonrpc":"2.0","id":id,"method":"tools/list","params":{}}),
            )
            .unwrap(),
        );
        flood.push(b'\n');
    }
    let _ = tokio::time::timeout(
        Duration::from_secs(3),
        client.input.as_mut().unwrap().write_all(&flood),
    )
    .await
    .unwrap();
    // stdin and stdout remain open; overload itself closes the process.
    let status = tokio::time::timeout(Duration::from_secs(3), client.child.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(!status.success());
    let mut stderr = String::new();
    client
        .child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .await
        .unwrap();
    assert_eq!(stderr, "MCP transport stopped unexpectedly\n");
    let limit = (sample.len() + 4) * keelshell_mcp::MAX_PENDING_FRAMES;
    let mut bytes = Vec::new();
    tokio::time::timeout(
        Duration::from_secs(3),
        client
            .output
            .into_inner()
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(bytes.len() <= limit && valid_flood_output(&sample, &bytes));
}

fn valid_flood_output(sample: &str, bytes: &[u8]) -> bool {
    let mut ids = std::collections::BTreeSet::new();
    for frame in bytes.split_inclusive(|byte| *byte == b'\n') {
        if ids.len() == keelshell_mcp::MAX_PENDING_FRAMES {
            return false;
        }
        let Some(line) = frame.strip_suffix(b"\n") else {
            // Overload can interrupt the last frame even in the middle of
            // UTF-8. It still consumes one slot and must be a byte prefix of
            // this server's tools/list reply for an outstanding request.
            return (2..=3001).any(|id| {
                !ids.contains(&id)
                    && sample
                        .replacen("\"id\":0", &format!("\"id\":{id}"), 1)
                        .as_bytes()
                        .starts_with(frame)
            });
        };
        let Ok(reply) = serde_json::from_slice::<Value>(line) else {
            return false;
        };
        let Some(id @ 2..=3001) = reply["id"].as_u64() else {
            return false;
        };
        if !ids.insert(id)
            || reply["jsonrpc"] != "2.0"
            || reply["result"]["tools"].as_array().map(Vec::len) != Some(8)
        {
            return false;
        }
    }
    true
}

#[test]
fn flood_check_only_accepts_a_bounded_last_response_prefix() {
    let sample = r#"{"jsonrpc":"2.0","id":0,"result":{"tools":[1,2,3,4,5,6,7,8]}}"#;
    let frame = |id| sample.replacen("\"id\":0", &format!("\"id\":{id}"), 1) + "\n";
    let tail = &frame(3)[..27];
    assert!(valid_flood_output(sample, (frame(2) + tail).as_bytes()));
    assert!(!valid_flood_output(
        sample,
        (frame(2) + "garbage").as_bytes()
    ));
    assert!(!valid_flood_output(sample, (frame(3) + tail).as_bytes()));
    assert!(!valid_flood_output(
        sample,
        (tail.to_owned() + "\n" + &frame(2)).as_bytes()
    ));
    let full: String = (2..2 + keelshell_mcp::MAX_PENDING_FRAMES)
        .map(frame)
        .collect();
    assert!(valid_flood_output(sample, full.as_bytes()));
    assert!(!valid_flood_output(sample, (full + "{").as_bytes()));
}

#[tokio::test]
async fn responsive_client_can_make_more_than_a_frame_budgets_worth_of_calls() {
    let mut client = Client::spawn();
    client.initialize().await;
    for id in 2..=101 {
        client.send(json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"keelshell_list_sessions","arguments":{}}})).await;
        let response = client.read().await;
        assert_eq!(response["id"], id);
        assert_eq!(
            response["result"]["structuredContent"]["error"]["code"],
            "DISABLED"
        );
    }
    client.finish().await;
}
