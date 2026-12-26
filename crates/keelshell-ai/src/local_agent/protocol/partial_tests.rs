//! Sanitized equivalents of the negotiated JSONL sequence. No supplier data
//! or private reasoning is captured in the fixture.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;
use serde_json::json;

fn claude(partial: bool) -> AnswerStream {
    let mut stream = AnswerStream::new(LocalAgentKind::ClaudeCode, LocalAgentLimits::default())
        .with_partial_messages(partial);
    let init = json!({
        "type": "system", "subtype": "init", "tools": [], "mcp_servers": [],
        "plugins": [{"name":"cc-plugin-flag","path":"builtin","source":"cc-plugin-flag@builtin"}],
        "agents": [], "skills": [], "slash_commands": [], "analytics_disabled": true,
        "product_feedback_disabled": true, "permissionMode": "default",
        "claude_code_version": "2.1.358", "apiKeySource": "ANTHROPIC_API_KEY"
    });
    accept(&mut stream, &init);
    stream
}

fn frame(stream: &mut AnswerStream, value: &Value) -> Result<(), LocalAgentError> {
    stream.frame(&serde_json::to_vec(value).unwrap())
}

fn accept(stream: &mut AnswerStream, value: &Value) {
    frame(stream, value).unwrap();
    assert!(stream.take_delta().is_none());
}

fn event(value: Value) -> Value {
    json!({"type":"stream_event", "parent_tool_use_id":null, "event":value})
}

fn start() -> Value {
    event(
        json!({"type":"message_start","message":{"id":"m","type":"message","role":"assistant","content":[]}}),
    )
}

fn block(index: u64, content: Value) -> Value {
    event(json!({"type":"content_block_start","index":index,"content_block":content}))
}

fn delta(index: u64, content: Value) -> Value {
    event(json!({"type":"content_block_delta","index":index,"delta":content}))
}

fn text(index: u64, value: &str) -> Value {
    delta(index, json!({"type":"text_delta","text":value}))
}

fn snapshot(id: &str, content: Value) -> Value {
    json!({"type":"assistant","parent_tool_use_id":null,
        "message":{"role":"assistant","id":id,"content":[content]}})
}

fn stop(index: u64) -> Value {
    event(json!({"type":"content_block_stop","index":index}))
}

fn ending() -> Value {
    event(json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}))
}

fn stopped() -> Value {
    event(json!({"type":"message_stop"}))
}

fn result(answer: &str) -> Value {
    json!({"type":"result","subtype":"success","is_error":false,"result":answer,"num_turns":1})
}

fn open_text() -> AnswerStream {
    let mut stream = claude(true);
    accept(&mut stream, &start());
    accept(&mut stream, &block(0, json!({"type":"text","text":""})));
    stream
}

fn with_text() -> AnswerStream {
    let mut stream = open_text();
    frame(&mut stream, &text(0, "ok")).unwrap();
    assert_eq!(stream.take_delta().as_deref(), Some("ok"));
    stream
}

fn closed_block() -> AnswerStream {
    let mut stream = with_text();
    accept(
        &mut stream,
        &snapshot("m", json!({"type":"text","text":"ok"})),
    );
    accept(&mut stream, &stop(0));
    stream
}

#[test]
fn partial_text_is_incremental_and_thinking_and_snapshots_do_not_repeat_it() {
    let mut stream = claude(true);
    for value in [
        json!({"type":"system","subtype":"status","status":"requesting"}),
        start(),
        block(0, json!({"type":"thinking","thinking":""})),
        json!({"type":"system","subtype":"thinking_tokens","estimated_tokens":3,"estimated_tokens_delta":3}),
        delta(
            0,
            json!({"type":"thinking_delta","thinking":"private-fixture"}),
        ),
        delta(
            0,
            json!({"type":"signature_delta","signature":"opaque-fixture"}),
        ),
        snapshot("m", json!({"type":"thinking"})),
        stop(0),
        block(1, json!({"type":"redacted_thinking"})),
        snapshot("m", json!({"type":"redacted_thinking"})),
        stop(1),
        block(2, json!({"type":"text","text":""})),
        text(2, ""),
    ] {
        accept(&mut stream, &value);
    }
    for part in ["中", "文", "🦀"] {
        frame(&mut stream, &text(2, part)).unwrap();
        assert_eq!(stream.take_delta().as_deref(), Some(part));
        assert!(stream.started() && !stream.completed());
    }
    for value in [
        snapshot("m", json!({"type":"text","text":"中文🦀"})),
        stop(2),
        block(3, json!({"type":"text","text":""})),
    ] {
        accept(&mut stream, &value);
    }
    frame(&mut stream, &text(3, "!")).unwrap();
    assert_eq!(stream.take_delta().as_deref(), Some("!"));
    for value in [
        snapshot("m", json!({"type":"text","text":"!"})),
        stop(3),
        ending(),
        stopped(),
        result("中文🦀!"),
    ] {
        accept(&mut stream, &value);
    }
    assert!(stream.completed());
    assert_eq!(stream.finish().unwrap().0.as_str(), "中文🦀!");
}

#[test]
fn partial_stream_requires_capability_and_rejects_nested_or_tool_events() {
    assert_eq!(
        frame(&mut claude(false), &start()),
        Err(LocalAgentError::UnexpectedOperation)
    );
    let mut nested = start();
    nested["parent_tool_use_id"] = json!("tool");
    assert_eq!(
        frame(&mut claude(true), &nested),
        Err(LocalAgentError::UnexpectedOperation)
    );
    for value in [
        block(0, json!({"type":"tool_use"})),
        block(0, json!({"type":"server_tool_use"})),
        block(0, json!({"type":"text","text":"initial"})),
        block(1, json!({"type":"text","text":""})),
        text(0, "before-block"),
        start(),
        ending(),
        stopped(),
        result(""),
    ] {
        let mut stream = claude(true);
        accept(&mut stream, &start());
        assert!(frame(&mut stream, &value).is_err());
    }
    let mut stream = open_text();
    assert_eq!(
        frame(&mut stream, &delta(0, json!({"type":"input_json_delta"}))),
        Err(LocalAgentError::UnexpectedOperation)
    );
}

#[test]
fn malformed_partial_snapshot_order_or_identity_cannot_complete() {
    for value in [
        text(1, "wrong index"),
        snapshot("other", json!({"type":"text","text":"ok"})),
        snapshot("m", json!({"type":"text","text":"mismatch"})),
        snapshot("m", json!({"type":"tool_use"})),
        stop(0),
        ending(),
        result("ok"),
    ] {
        let mut stream = with_text();
        assert!(frame(&mut stream, &value).is_err());
        assert!(stream.finish().is_err());
    }
    let same = snapshot("m", json!({"type":"text","text":"ok"}));
    for late in [
        same.clone(),
        text(0, "late"),
        stop(1),
        ending(),
        result("ok"),
    ] {
        let mut stream = with_text();
        accept(&mut stream, &same);
        assert!(frame(&mut stream, &late).is_err());
    }
}

#[test]
fn partial_success_requires_block_end_turn_stop_and_matching_terminal_receipt() {
    for invalid in [
        stopped(),
        result("ok"),
        event(json!({"type":"message_delta","delta":{"stop_reason":"tool_use"}})),
    ] {
        let mut stream = closed_block();
        assert!(frame(&mut stream, &invalid).is_err());
    }
    let mut stream = closed_block();
    accept(&mut stream, &ending());
    assert!(frame(&mut stream, &result("ok")).is_err());
    for invalid in [stopped(), start(), result("changed"), text(0, "late")] {
        let mut stream = closed_block();
        accept(&mut stream, &ending());
        accept(&mut stream, &stopped());
        assert!(!stream.completed());
        assert!(frame(&mut stream, &invalid).is_err());
        assert!(stream.finish().is_err());
    }
    let mut stream = closed_block();
    for frame in [ending(), stopped(), result("ok")] {
        accept(&mut stream, &frame);
    }
    assert!(frame(&mut stream, &result("ok")).is_err());
}

#[test]
fn partial_limits_count_utf8_bytes_and_reject_untyped_metadata() {
    let mut stream = open_text();
    stream.limits.answer_bytes = 4;
    frame(&mut stream, &text(0, "🦀")).unwrap();
    assert_eq!(stream.take_delta().as_deref(), Some("🦀"));
    assert_eq!(
        frame(&mut stream, &text(0, "a")),
        Err(LocalAgentError::OutputTooLarge)
    );
    assert!(stream.take_delta().is_none());
    let metadata = json!({"type":"system","subtype":"thinking_tokens","estimated_tokens":"3","estimated_tokens_delta":1});
    assert_eq!(
        frame(&mut claude(true), &metadata),
        Err(LocalAgentError::InvalidProtocol)
    );
}

#[test]
fn legacy_split_thinking_and_text_must_share_one_message() {
    for id in ["m", "other"] {
        let mut stream = claude(false);
        accept(&mut stream, &snapshot("m", json!({"type":"thinking"})));
        let next = frame(
            &mut stream,
            &snapshot(id, json!({"type":"text","text":"ok"})),
        );
        if id == "m" {
            assert!(next.is_ok());
            assert_eq!(stream.take_delta().as_deref(), Some("ok"));
            accept(&mut stream, &result("ok"));
            assert_eq!(stream.finish().unwrap().0.as_str(), "ok");
        } else {
            assert_eq!(next, Err(LocalAgentError::InvalidProtocol));
        }
    }
}

#[test]
fn codex_non_append_replacement_stops_preview_until_authoritative_completion() {
    let mut stream = AnswerStream::new(LocalAgentKind::Codex, LocalAgentLimits::default());
    accept(
        &mut stream,
        &json!({"type":"thread.started","thread_id":"thread"}),
    );
    accept(&mut stream, &json!({"type":"turn.started"}));
    for (id, body, expected) in [
        ("a", "draft", Some("draft")),
        ("b", "final", None),
        ("c", "final extended", None),
        ("d", "draft again", None),
    ] {
        frame(
            &mut stream,
            &json!({"type":"item.completed","item":{"id":id,"type":"agent_message","text":body}}),
        )
        .unwrap();
        assert_eq!(stream.take_delta().as_deref(), expected);
    }
    accept(&mut stream, &json!({"type":"turn.completed","usage":{}}));
    assert_eq!(stream.finish().unwrap().0.as_str(), "draft again");
}
