use std::time::Duration;

use keelshell_ai::{
    AiError, ContextDraft, ProviderClient, ProviderConfig, ProviderProtocol, ProviderStreamDecoder,
    ProviderStreamEvent, RequestCancellation,
};
use tokio::{
    io::AsyncWriteExt,
    net::{TcpListener, TcpStream},
    sync::mpsc,
    time::{sleep, timeout},
};

#[path = "support/provider_request.rs"]
mod provider_request;

async fn accept_streaming_request(listener: TcpListener) -> std::io::Result<TcpStream> {
    let (mut stream, _) = timeout(Duration::from_secs(3), listener.accept()).await??;
    let request = provider_request::read_request(&mut stream).await?;
    let body: serde_json::Value = serde_json::from_str(&request.body)?;
    if !request.headers.starts_with("POST /v1/chat/completions ")
        || body["stream"] != true
        || body["model"] != "fixture-model"
    {
        return Err(std::io::Error::other(
            "unexpected approved streaming request",
        ));
    }
    Ok(stream)
}

fn decode(protocol: ProviderProtocol, frames: &[&[u8]]) -> Result<(String, usize), AiError> {
    let mut decoder = ProviderStreamDecoder::new(protocol, &[], 8 * 1024 * 1024)?;
    let mut deltas = String::new();
    let mut completed = 0;
    for frame in frames {
        for event in decoder.feed(frame)? {
            match event {
                ProviderStreamEvent::Delta(text) => deltas.push_str(&text),
                ProviderStreamEvent::Completed { .. } => completed += 1,
            }
        }
    }
    let reply = decoder.finish()?;
    assert_eq!(reply.text(), deltas);
    Ok((deltas, completed))
}

#[test]
fn chat_completions_accepts_http_chunks_split_inside_utf8_and_done() -> Result<(), AiError> {
    let body = "data: {\"id\":\"x\",\"model\":\"fixture\",\"choices\":[{\"delta\":{\"content\":\"你好\"},\"finish_reason\":null}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\" world\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    let bytes = body.as_bytes();
    let split = bytes
        .iter()
        .position(|byte| *byte == 0xe5)
        .ok_or(AiError::InvalidResponse)?
        + 1;
    let (text, completed) = decode(
        ProviderProtocol::ChatCompletions,
        &[
            &bytes[..split],
            &bytes[split..split + 1],
            &bytes[split + 1..],
        ],
    )?;
    assert_eq!(text, "你好 world");
    assert_eq!(completed, 1);
    Ok(())
}

#[test]
fn responses_stream_decodes_text_delta_and_completed_event() -> Result<(), AiError> {
    let chunks: &[&[u8]] = &[
        br#"event: response.created

data: {"type":"response.created","response":{"model":"responses-fixture"}}

"#,
        br#"data: {"type":"response.output_text.delta","delta":"first "}

data: {"type":"response.output_text.delta","delta":"second"}

"#,
        br#"data: {"type":"response.completed","response":{"model":"responses-fixture"}}

"#,
    ];
    let (text, completed) = decode(ProviderProtocol::Responses, chunks)?;
    assert_eq!(text, "first second");
    assert_eq!(completed, 1);
    Ok(())
}

#[test]
fn responses_stream_discards_reasoning_summary_events_and_keeps_answer_delta() -> Result<(), AiError>
{
    let chunks: &[&[u8]] = &[
        br#"data: {"type":"response.reasoning_summary_part.added","part":{}}

"#,
        br#"data: {"type":"response.reasoning_summary_text.delta","delta":"private reasoning"}

"#,
        br#"data: {"type":"response.reasoning_summary_text.done","text":"private reasoning"}

data: {"type":"response.output_text.delta","delta":"visible answer"}

data: {"type":"response.reasoning_summary_part.done","part":{} }

data: {"type":"response.output_text.annotation.added","annotation":{} }

data: {"type":"response.completed","response":{"model":"responses-fixture"}}

"#,
    ];
    let (text, completed) = decode(ProviderProtocol::Responses, chunks)?;
    assert_eq!(text, "visible answer");
    assert_eq!(completed, 1);
    Ok(())
}

#[test]
fn anthropic_stream_decodes_text_delta_and_message_stop() -> Result<(), AiError> {
    let chunks: &[&[u8]] = &[
        br#"data: {"type":"message_start","message":{"model":"anthropic-fixture"}}

"#,
        br#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"hello"}}

"#,
        br#"data: {"type":"message_delta","delta":{"stop_reason":"end_turn"}}

data: {"type":"message_stop"}

"#,
    ];
    let (text, completed) = decode(ProviderProtocol::AnthropicMessages, chunks)?;
    assert_eq!(text, "hello");
    assert_eq!(completed, 1);
    Ok(())
}

#[test]
fn anthropic_stream_discards_thinking_delta_and_keeps_text_delta() -> Result<(), AiError> {
    let chunks: &[&[u8]] = &[
        br#"data: {"type":"message_start","message":{"model":"anthropic-fixture"}}

data: {"type":"content_block_start","index":0,"content_block":{"type":"thinking"}}

data: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"private"}}

data: {"type":"content_block_stop","index":0}

data: {"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}

data: {"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"visible"}}

data: {"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{}}

data: {"type":"message_stop"}

"#,
    ];
    let (text, completed) = decode(ProviderProtocol::AnthropicMessages, chunks)?;
    assert_eq!(text, "visible");
    assert_eq!(completed, 1);
    Ok(())
}

#[test]
fn split_secret_is_rejected_before_finish() -> Result<(), AiError> {
    let mut decoder = ProviderStreamDecoder::new(
        ProviderProtocol::ChatCompletions,
        &["secret-token"],
        8 * 1024 * 1024,
    )?;
    let first = br#"data: {"choices":[{"delta":{"content":"secret-"},"finish_reason":null}]}

"#;
    let second = br#"data: {"choices":[{"delta":{"content":"token"},"finish_reason":"stop"}]}

"#;
    let first_events = decoder.feed(first)?;
    assert!(first_events.iter().all(
        |event| matches!(event, ProviderStreamEvent::Delta(text) if !text.contains("secret"))
    ));
    assert_eq!(decoder.feed(second), Err(AiError::CredentialInContext));
    Ok(())
}

#[test]
fn malformed_unknown_or_incomplete_stream_fails_closed() -> Result<(), AiError> {
    let mut decoder =
        ProviderStreamDecoder::new(ProviderProtocol::Responses, &[], 8 * 1024 * 1024)?;
    assert_eq!(
        decoder.feed(
            br#"data: {"type":"unexpected.event"}

"#
        ),
        Err(AiError::InvalidResponse)
    );

    let mut incomplete =
        ProviderStreamDecoder::new(ProviderProtocol::AnthropicMessages, &[], 8 * 1024 * 1024)?;
    incomplete.feed(
        br#"data: {"type":"message_start","message":{"model":"fixture"}}

"#,
    )?;
    assert!(matches!(incomplete.finish(), Err(AiError::EmptyReply)));
    Ok(())
}

#[test]
fn response_bound_is_enforced_across_http_chunks() -> Result<(), AiError> {
    let mut decoder = ProviderStreamDecoder::new(ProviderProtocol::ChatCompletions, &[], 32)?;
    assert_eq!(decoder.feed(&[b'x'; 33]), Err(AiError::ResponseTooLarge));
    Ok(())
}

#[tokio::test]
async fn approved_streaming_transport_emits_bounded_events_and_reply()
-> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let fixture = tokio::spawn(async move {
        let mut stream = accept_streaming_request(listener).await?;
        let frames = [
            b"data: {\"choices\":[{\"delta\":{\"content\":\"hello \"},\"finish_reason\":null}]}\n\n" as &[u8],
            b"data: {\"choices\":[{\"delta\":{\"content\":\"stream\"},\"finish_reason\":\"stop\"}]}\n\n",
            b"data: [DONE]\n\n" as &[u8],
        ];
        stream
            .write_all(b"HTTP/1.1 200 Fixture\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n")
            .await?;
        for frame in frames {
            stream
                .write_all(format!("{:x}\r\n", frame.len()).as_bytes())
                .await?;
            stream.write_all(frame).await?;
            stream.write_all(b"\r\n").await?;
            sleep(Duration::from_millis(5)).await;
        }
        stream.write_all(b"0\r\n\r\n").await?;
        Ok::<(), std::io::Error>(())
    });

    let provider = ProviderConfig::new_with_protocol(
        &format!("http://{address}/v1/chat/completions"),
        "fixture-model",
        ProviderProtocol::ChatCompletions,
    )?;
    let prepared = ContextDraft::new("stream this")
        .prepare(&provider, &[], 4096)?
        .with_streaming()?;
    let approved = prepared.approve();
    let client = ProviderClient::new(Duration::from_secs(3), 8 * 1024 * 1024)?;
    let cancellation = RequestCancellation::new();
    let (sender, mut receiver) = mpsc::channel(1);
    let request = tokio::spawn(async move {
        client
            .send_approved_streaming(approved, None, &cancellation, sender)
            .await
    });

    let mut text = String::new();
    let mut completed = 0;
    while let Some(event) = timeout(Duration::from_secs(3), receiver.recv()).await? {
        match event {
            ProviderStreamEvent::Delta(delta) => text.push_str(&delta),
            ProviderStreamEvent::Completed { .. } => completed += 1,
        }
    }
    let request_result = request.await?;
    fixture.await??;
    let reply = request_result?;
    assert_eq!(text, "hello stream");
    assert_eq!(completed, 1);
    assert_eq!(reply.text(), "hello stream");
    Ok(())
}

#[tokio::test]
async fn approved_streaming_falls_back_to_bounded_json_and_redacts_secrets()
-> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let fixture = tokio::spawn(async move {
        let mut stream = accept_streaming_request(listener).await?;
        let body = br#"{"choices":[{"message":{"content":"safe fixture-secret"}}]}"#;
        stream
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n",
                    body.len()
                )
                .as_bytes(),
            )
            .await?;
        stream.write_all(body).await?;
        sleep(Duration::from_millis(5)).await;
        Ok::<(), std::io::Error>(())
    });

    let provider = ProviderConfig::new_with_protocol(
        &format!("http://{address}/v1/chat/completions"),
        "fixture-model",
        ProviderProtocol::ChatCompletions,
    )?;
    let approved = ContextDraft::new("stream this")
        .prepare(&provider, &[], 4096)?
        .with_streaming()?
        .approve();
    let client = ProviderClient::new(Duration::from_secs(3), 8 * 1024 * 1024)?;
    let cancellation = RequestCancellation::new();
    let (sender, mut receiver) = mpsc::channel(1);
    let request = tokio::spawn(async move {
        client
            .send_approved_streaming(approved, Some("fixture-secret"), &cancellation, sender)
            .await
    });

    let mut text = String::new();
    let mut completed = 0;
    while let Some(event) = timeout(Duration::from_secs(3), receiver.recv()).await? {
        match event {
            ProviderStreamEvent::Delta(delta) => {
                assert!(!delta.contains("fixture-secret"));
                text.push_str(&delta);
            }
            ProviderStreamEvent::Completed { model } => {
                assert!(model.is_none());
                completed += 1;
            }
        }
    }
    let request_result = request.await?;
    let fixture_result = fixture.await?;
    fixture_result?;
    let reply = request_result?;
    assert_eq!(text, "safe [REDACTED]");
    assert_eq!(completed, 1);
    assert_eq!(reply.text(), "safe [REDACTED]");
    Ok(())
}

fn event(
    decoder: &mut ProviderStreamDecoder,
    data: serde_json::Value,
) -> Result<Vec<ProviderStreamEvent>, AiError> {
    decoder.feed(format!("data: {data}\n\n").as_bytes())
}

#[test]
fn responses_done_closes_only_the_part_and_never_releases_review() -> Result<(), AiError> {
    use serde_json::json;
    let mut decoder = ProviderStreamDecoder::new(ProviderProtocol::Responses, &["xyz"], 4096)?;
    for (chunk, expected) in [("first", "first"), (" block x", " block ")] {
        let mut preview = event(
            &mut decoder,
            json!({"type":"response.output_text.delta","delta":chunk}),
        )?;
        preview.extend(event(
            &mut decoder,
            json!({"type":"response.output_text.done","text":chunk}),
        )?);
        assert_eq!(preview, [ProviderStreamEvent::Delta(expected.into())]);
    }
    let last = event(
        &mut decoder,
        json!({"type":"response.completed","response":{"status":"completed"}}),
    )?;
    assert_eq!(
        last,
        [
            ProviderStreamEvent::Delta("x".into()),
            ProviderStreamEvent::Completed { model: None }
        ]
    );
    assert_eq!(decoder.finish()?.text(), "first block x");

    let mut incomplete = ProviderStreamDecoder::new(ProviderProtocol::Responses, &[], 4096)?;
    event(
        &mut incomplete,
        json!({"type":"response.output_text.delta","delta":"partial command"}),
    )?;
    assert!(
        event(
            &mut incomplete,
            json!({"type":"response.output_text.done","text":"partial command"})
        )?
        .is_empty()
    );
    assert!(matches!(incomplete.finish(), Err(AiError::InvalidResponse)));
    Ok(())
}

#[test]
fn success_requires_the_correct_protocol_receipt_and_no_late_mutations() -> Result<(), AiError> {
    use serde_json::json;
    for protocol in [
        ProviderProtocol::Responses,
        ProviderProtocol::AnthropicMessages,
        ProviderProtocol::ChatCompletions,
    ] {
        let mut decoder = ProviderStreamDecoder::new(protocol, &[], 4096)?;
        assert_eq!(
            decoder.feed(b"data: [DONE]\n\n"),
            Err(AiError::InvalidResponse)
        );
        assert!(decoder.finish().is_err());
    }
    let mut decoder = ProviderStreamDecoder::new(ProviderProtocol::Responses, &[], 4096)?;
    event(
        &mut decoder,
        json!({"type":"response.output_text.delta","delta":"ok"}),
    )?;
    event(
        &mut decoder,
        json!({"type":"response.completed","response":{"status":"completed"}}),
    )?;
    assert_eq!(
        event(
            &mut decoder,
            json!({"type":"response.output_text.delta","delta":"late"})
        ),
        Err(AiError::InvalidResponse)
    );
    assert!(decoder.finish().is_err());
    for receipt in [
        json!({"type":"error"}),
        json!({"type":"response.failed"}),
        json!({"type":"response.incomplete"}),
        json!({"type":"response.completed","response":{"status":"incomplete"}}),
        json!({"type":"response.completed","response":{"error":{"code":"failure"}}}),
        json!({"type":"response.completed","response":{"incomplete_details":{"reason":"max_output_tokens"}}}),
        json!({"type":"response.output_text.done","text":"changed"}),
    ] {
        let mut decoder = ProviderStreamDecoder::new(ProviderProtocol::Responses, &[], 4096)?;
        event(
            &mut decoder,
            json!({"type":"response.output_text.delta","delta":"partial"}),
        )?;
        assert_eq!(event(&mut decoder, receipt), Err(AiError::InvalidResponse));
        assert!(decoder.finish().is_err());
    }
    Ok(())
}

#[test]
fn chat_requires_normal_stop_and_consumes_usage_before_single_done() -> Result<(), AiError> {
    use serde_json::json;
    for reason in [
        "length",
        "content_filter",
        "tool_calls",
        "function_call",
        "unknown",
    ] {
        let mut decoder = ProviderStreamDecoder::new(ProviderProtocol::ChatCompletions, &[], 4096)?;
        let truncated = json!({"choices":[{"delta":{"content":"partial"},"finish_reason":reason}]});
        assert_eq!(
            event(&mut decoder, truncated),
            Err(AiError::InvalidResponse)
        );
        assert!(decoder.finish().is_err());
    }
    let mut decoder = ProviderStreamDecoder::new(ProviderProtocol::ChatCompletions, &[], 4096)?;
    let stop = json!({"choices":[{"delta":{"content":"ok"},"finish_reason":"stop"}]});
    assert_eq!(
        event(&mut decoder, stop.clone())?,
        [ProviderStreamEvent::Delta("ok".to_owned())]
    );
    assert!(
        event(
            &mut decoder,
            json!({"choices":[],"usage":{"total_tokens":1}})
        )?
        .is_empty()
    );
    assert_eq!(
        decoder.feed(b"data: [DONE]\n\n")?,
        [ProviderStreamEvent::Completed { model: None }]
    );
    assert_eq!(decoder.finish()?.text(), "ok");
    let mut interrupted = ProviderStreamDecoder::new(ProviderProtocol::ChatCompletions, &[], 4096)?;
    event(&mut interrupted, stop.clone())?;
    assert!(matches!(
        interrupted.finish(),
        Err(AiError::InvalidResponse)
    ));
    let mut duplicate = ProviderStreamDecoder::new(ProviderProtocol::ChatCompletions, &[], 4096)?;
    event(&mut duplicate, stop.clone())?;
    assert_eq!(event(&mut duplicate, stop), Err(AiError::InvalidResponse));
    Ok(())
}

#[test]
fn messages_requires_normal_end_turn_and_matching_stop() -> Result<(), AiError> {
    use serde_json::json;
    for reason in ["max_tokens", "tool_use", "refusal", "pause_turn", ""] {
        let mut decoder =
            ProviderStreamDecoder::new(ProviderProtocol::AnthropicMessages, &[], 4096)?;
        event(
            &mut decoder,
            json!({"type":"message_start","message":{"role":"assistant"}}),
        )?;
        event(
            &mut decoder,
            json!({"type":"content_block_delta","delta":{"type":"text_delta","text":"preview"}}),
        )?;
        let receipt = if reason.is_empty() {
            json!({"type":"message_stop"})
        } else {
            json!({"type":"message_delta","delta":{"stop_reason":reason}})
        };
        assert_eq!(event(&mut decoder, receipt), Err(AiError::InvalidResponse));
        assert!(decoder.finish().is_err());
    }
    Ok(())
}

#[test]
fn api_events_protect_credential_markers_across_every_split() -> Result<(), AiError> {
    use serde_json::json;
    for (line, hidden) in [
        ("password=fixture-value", "fixture-value"),
        ("ghp_abcdefghijk", "abc"),
        ("Bearer xyz-private-value", "xyz-private-value"),
        (
            "密钥 -----BEGIN PRIVATE KEY-----\nsynthetic-body\n-----END PRIVATE KEY-----",
            "synthetic-body",
        ),
    ] {
        for (index, _) in line.char_indices() {
            let mut decoder = ProviderStreamDecoder::new(ProviderProtocol::Responses, &[], 4096)?;
            let mut preview = String::new();
            for part in [&line[..index], &line[index..], "\nvisible"] {
                for next in event(
                    &mut decoder,
                    json!({"type":"response.output_text.delta","delta":part}),
                )? {
                    let ProviderStreamEvent::Delta(shown) = next else {
                        panic!("premature finish")
                    };
                    preview.push_str(&shown);
                    assert!(!preview.contains(hidden));
                }
            }
            let events = event(
                &mut decoder,
                json!({"type":"response.completed","response":{"status":"completed"}}),
            )?;
            for next in events {
                if let ProviderStreamEvent::Delta(shown) = next {
                    preview.push_str(&shown);
                }
            }
            assert!(!preview.contains(hidden));
            assert!(
                preview.ends_with("visible"),
                "missing safe text for fixture split {index} ({hidden})"
            );
            let reply = decoder.finish()?;
            assert!(!reply.text().contains(hidden));
        }
    }
    Ok(())
}

#[tokio::test]
async fn bounded_json_fallback_rejects_redaction_growth_before_any_event()
-> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let fixture = tokio::spawn(async move {
        let mut stream = accept_streaming_request(listener).await?;
        let body =
            serde_json::json!({"choices":[{"message":{"content":"xy".repeat(256)}}]}).to_string();
        let wire = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(wire.as_bytes()).await
    });
    let provider = ProviderConfig::new_with_protocol(
        &format!("http://{address}/v1/chat/completions"),
        "fixture-model",
        ProviderProtocol::ChatCompletions,
    )?;
    let approved = ContextDraft::new("stream this")
        .prepare(&provider, &[], 4096)?
        .with_streaming()?
        .approve();
    let client = ProviderClient::new(Duration::from_secs(3), 1024)?;
    let (sender, mut receiver) = mpsc::channel(2);
    let outcome = client
        .send_approved_streaming(approved, Some("xy"), &RequestCancellation::new(), sender)
        .await;
    fixture.await??;
    assert!(matches!(outcome, Err(AiError::ResponseTooLarge)));
    assert!(receiver.try_recv().is_err());
    Ok(())
}

#[tokio::test]
async fn strict_event_stream_verification_rejects_json_and_ambiguous_media_types_before_preview()
-> Result<(), Box<dyn std::error::Error>> {
    let json = r#"{"choices":[{"message":{"content":"expected marker"}}]}"#;
    let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"expected marker\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
    for (header, body, accepted) in [
        ("Content-Type: application/json\r\n", json, false),
        ("", json, false),
        ("Content-Type: text/event-stream-old\r\n", json, false),
        (
            "Content-Type: text/event-stream\r\nContent-Type: application/json\r\n",
            sse,
            false,
        ),
        (
            "Content-Type: Text/Event-Stream ; charset=utf-8\r\n",
            sse,
            true,
        ),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let fixture = tokio::spawn(async move {
            let mut stream = accept_streaming_request(listener).await?;
            let wire = format!(
                "HTTP/1.1 200 OK\r\n{header}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(wire.as_bytes()).await
        });
        let provider = ProviderConfig::new_with_protocol(
            &format!("http://{address}/v1/chat/completions"),
            "fixture-model",
            ProviderProtocol::ChatCompletions,
        )?;
        let approved = ContextDraft::new("stream this")
            .prepare(&provider, &[], 4096)?
            .with_streaming()?
            .approve();
        let client = ProviderClient::new(Duration::from_secs(3), 4096)?;
        let (sender, mut receiver) = mpsc::channel(4);
        let outcome = client
            .send_approved_sse(approved, None, &RequestCancellation::new(), sender)
            .await;
        fixture.await??;
        if accepted {
            assert_eq!(outcome?.text(), "expected marker");
            assert_eq!(
                receiver.try_recv()?,
                ProviderStreamEvent::Delta("expected marker".into())
            );
            assert!(matches!(
                receiver.try_recv()?,
                ProviderStreamEvent::Completed { .. }
            ));
        } else {
            assert!(
                matches!(outcome, Err(AiError::InvalidResponse)),
                "{header:?}"
            );
        }
        assert!(matches!(
            receiver.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
    }
    Ok(())
}
