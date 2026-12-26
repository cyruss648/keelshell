//! Explicit opt-in tests against an operator-configured inference gateway.
//!
//! These tests are ignored by default. Set the endpoint, model and key variables
//! shown on each test and select `--ignored` to send real provider requests.

use std::{
    env,
    error::Error,
    future::poll_fn,
    path::Path,
    time::{Duration, Instant},
};

use keelshell_ai::{
    AiClient, CONNECTIVITY_PROMPT, ContextDraft, LocalAgentClient, LocalAgentConfig,
    LocalAgentCredential, LocalAgentError, LocalAgentKind, LocalAgentLimits, LocalAskDiagnostic,
    LocalAskDiagnostics, LocalAskErrorKind, LocalAskProgress, LocalAskStage, LocalAskTextEvent,
    ProviderClient, ProviderConfig, ProviderEndpoint, ProviderProtocol, ProviderStreamEvent,
    RequestCancellation,
};
use tokio::sync::mpsc;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const ENDPOINT_VAR: &str = "KEELSHELL_TEST_PROVIDER_ENDPOINT";
const MODEL_VAR: &str = "KEELSHELL_TEST_PROVIDER_MODEL";
const KEY_VAR: &str = "KEELSHELL_TEST_PROVIDER_KEY";
const CODEX_EXECUTABLE_VAR: &str = "KEELSHELL_TEST_CODEX_EXECUTABLE";
const CLAUDE_EXECUTABLE_VAR: &str = "KEELSHELL_TEST_CLAUDE_EXECUTABLE";

fn gateway() -> TestResult<(String, String, String)> {
    let endpoint = env::var(ENDPOINT_VAR)?;
    let model = env::var(MODEL_VAR)?;
    let key = env::var(KEY_VAR)?;
    if endpoint.is_empty() || model.is_empty() || key.is_empty() {
        return Err("gateway configuration must be nonempty".into());
    }
    Ok((endpoint, model, key))
}

fn cli_base_url(endpoint: &str, kind: LocalAgentKind) -> TestResult<String> {
    let endpoint = endpoint.trim_end_matches('/');
    let base = endpoint.strip_suffix("/v1").unwrap_or(endpoint);
    match kind {
        // Claude Code appends `/v1/messages` to ANTHROPIC_BASE_URL.
        LocalAgentKind::ClaudeCode => Ok(base.trim_end_matches('/').to_owned()),
        LocalAgentKind::Codex => Ok(endpoint.trim_end_matches('/').to_owned()),
    }
}

fn endpoint_for(base: &str, protocol: ProviderProtocol) -> String {
    let suffix = match protocol {
        ProviderProtocol::ChatCompletions => "/chat/completions",
        ProviderProtocol::Responses => "/responses",
        ProviderProtocol::AnthropicMessages => "/messages",
    };
    let base = base.trim_end_matches('/');
    if base.ends_with(suffix) {
        base.to_owned()
    } else {
        format!("{base}{suffix}")
    }
}

fn negative_gateway(scenario: &str) -> TestResult<(String, String, String)> {
    let prefix = format!("KEELSHELL_TEST_PROVIDER_{}", scenario.to_uppercase());
    let endpoint = env::var(format!("{prefix}_ENDPOINT"))
        .map_err(|_| format!("missing required {prefix}_ENDPOINT for real negative evidence"))?;
    let model = env::var(format!("{prefix}_MODEL"))
        .map_err(|_| format!("missing required {prefix}_MODEL for real negative evidence"))?;
    let key = env::var(format!("{prefix}_KEY"))
        .map_err(|_| format!("missing required {prefix}_KEY for real negative evidence"))?;
    if endpoint.trim().is_empty() || model.trim().is_empty() || key.trim().is_empty() {
        return Err(format!("{prefix} endpoint, model and key must be nonempty").into());
    }
    Ok((endpoint, model, key))
}

fn negative_prompt(scenario: &str) -> (&'static str, u32) {
    match scenario {
        "EMPTY" | "EMPTY_RESPONSE" => (
            "Return an empty assistant response with no text. Do not emit any characters.",
            1,
        ),
        "TIMEOUT" => (
            "List the decimal integers 1 to 256, one per line. Do not add commentary.",
            512,
        ),
        _ => (
            "This is an explicitly configured negative acceptance probe. Return a short answer.",
            256,
        ),
    }
}

async fn run_negative_request(
    protocol: ProviderProtocol,
    scenario: &str,
    timeout: Duration,
) -> TestResult<keelshell_ai::AiError> {
    let (base, model, key) = negative_gateway(scenario)?;
    let endpoint = endpoint_for(&base, protocol);
    let provider = ProviderConfig::new_with_protocol(&endpoint, &model, protocol)?;
    let (prompt, max_tokens) = negative_prompt(scenario);
    let request = ContextDraft::new(prompt)
        .with_host_label("keelshell-negative-acceptance")
        .prepare_with_max_tokens(&provider, &[&key], 8192, max_tokens)?
        .approve();
    let client = ProviderClient::new(timeout, 4 * 1024 * 1024)?;
    let cancellation = RequestCancellation::new();
    let result = client
        .send_approved(request, Some(&key), &cancellation)
        .await;
    match result {
        Err(error) => Ok(error),
        Ok(reply) => Err(format!(
            "{protocol:?} {scenario} probe unexpectedly succeeded with {} answer bytes",
            reply.text().len()
        )
        .into()),
    }
}

async fn run_cancelled_request(protocol: ProviderProtocol) -> TestResult<keelshell_ai::AiError> {
    let (base, model, key) = negative_gateway("CANCELLED")?;
    let endpoint = endpoint_for(&base, protocol);
    let provider = ProviderConfig::new_with_protocol(&endpoint, &model, protocol)?;
    let request = ContextDraft::new(
        "Write a long answer with many separate sentences for the cancellation acceptance probe.",
    )
    .with_host_label("keelshell-negative-cancellation")
    .prepare_with_max_tokens(&provider, &[&key], 8192, 2048)?
    .with_streaming()?
    .approve();
    let client = ProviderClient::new(Duration::from_secs(30), 4 * 1024 * 1024)?;
    let cancellation = RequestCancellation::new();
    let cancellation_for_task = cancellation.clone();
    let (sender, mut receiver) = mpsc::channel(16);
    let operation = tokio::spawn(async move {
        client
            .send_approved_sse(request, Some(&key), &cancellation_for_task, sender)
            .await
    });
    let started = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            match receiver.recv().await {
                Some(ProviderStreamEvent::Delta(delta)) if !delta.is_empty() => break true,
                Some(ProviderStreamEvent::Completed { .. }) => break false,
                Some(ProviderStreamEvent::Delta(_)) => {}
                None => break false,
            }
        }
    })
    .await;
    // Also release the transport on a failed observation. Only a decoded
    // nonempty SSE delta before cancellation qualifies for this receipt.
    cancellation.cancel();
    let outcome = operation.await?;
    if !started
        .map_err(|_| "cancel probe did not receive a gateway stream event within 15 seconds")?
    {
        return Err("cancel probe completed without an incremental gateway event".into());
    }
    println!(
        "evidence=REAL_PROVIDER_CANCEL_START protocol={protocol:?} content_type=text/event-stream delta_observed=true"
    );
    match outcome {
        Err(error) => Ok(error),
        Ok(reply) => Err(format!(
            "{protocol:?} CANCELLED probe completed after request-start with {} answer bytes",
            reply.text().len()
        )
        .into()),
    }
}

fn print_negative_evidence(
    protocol: ProviderProtocol,
    scenario: &str,
    error: &keelshell_ai::AiError,
) {
    println!(
        "evidence=REAL_PROVIDER_NEGATIVE_OPT_IN protocol={protocol:?} scenario={scenario} error={error:?} category={:?}",
        error.category()
    );
}

fn assert_answer(protocol: ProviderProtocol, answer: &str) -> TestResult {
    let expected = match protocol {
        ProviderProtocol::ChatCompletions => "KEELSHELL-REAL-CHAT-OK",
        ProviderProtocol::Responses => "KEELSHELL-REAL-RESPONSES-OK",
        ProviderProtocol::AnthropicMessages => "KEELSHELL-REAL-MESSAGES-OK",
    };
    if !answer.contains(expected) {
        return Err(format!("{protocol:?} reply did not contain the expected marker").into());
    }
    Ok(())
}

async fn run_protocol(protocol: ProviderProtocol) -> TestResult {
    let (base, model, key) = gateway()?;
    let endpoint = endpoint_for(&base, protocol);
    let provider = ProviderConfig::new_with_protocol(&endpoint, &model, protocol)?;
    let client = ProviderClient::new(Duration::from_secs(60), 4 * 1024 * 1024)?;
    let catalog = client
        .discover_models(
            &ProviderEndpoint::new_with_protocol(&endpoint, protocol)?,
            Some(&key),
            &RequestCancellation::new(),
        )
        .await?;
    if !catalog.models().contains(&model) {
        return Err("configured model was absent from the real catalog".into());
    }

    let report = client
        .test_connection_with_limits(
            &provider,
            Some(&key),
            &RequestCancellation::new(),
            Some(2048),
            None,
        )
        .await?;
    println!(
        "connectivity elapsed_ms={} reported_model={:?}",
        report.elapsed().as_millis(),
        report.actual_model()
    );

    let question = format!(
        "Reply with exactly the text: {}",
        match protocol {
            ProviderProtocol::ChatCompletions => "KEELSHELL-REAL-CHAT-OK",
            ProviderProtocol::Responses => "KEELSHELL-REAL-RESPONSES-OK",
            ProviderProtocol::AnthropicMessages => "KEELSHELL-REAL-MESSAGES-OK",
        }
    );
    let key_for_send = key.clone();
    let draft = ContextDraft::new(question)
        .with_host_label("keelshell-operator-gateway")
        .add_selection("acceptance marker", "KEELSHELL-SELECTION-BOUND")
        .prepare_with_max_tokens(&provider, &[&key_for_send], 8192, 2048)?;
    let preview = draft.preview_json().to_owned();
    if preview.contains(&key) || !preview.contains("KEELSHELL-SELECTION-BOUND") {
        return Err("review preview leaked the key or lost the selected context".into());
    }
    let approved = draft.approve();
    let accepted = tokio::task::spawn_blocking(move || {
        AiClient::new(Duration::from_secs(60), 4 * 1024 * 1024)?.send(approved, Some(&key_for_send))
    })
    .await??;
    assert_answer(protocol, accepted.text())?;
    println!(
        "evidence=REAL_PROVIDER_OPT_IN protocol={protocol:?} mode=non_stream models={} prompt={CONNECTIVITY_PROMPT:?} answer_bytes={}",
        catalog.models().len(),
        accepted.text().len()
    );
    Ok(())
}

async fn run_streaming_protocol(protocol: ProviderProtocol) -> TestResult {
    let (base, model, key) = gateway()?;
    let endpoint = endpoint_for(&base, protocol);
    let provider = ProviderConfig::new_with_protocol(&endpoint, &model, protocol)?;
    let marker = match protocol {
        ProviderProtocol::ChatCompletions => "KEELSHELL-REAL-STREAM-CHAT-OK",
        ProviderProtocol::Responses => "KEELSHELL-REAL-STREAM-RESPONSES-OK",
        ProviderProtocol::AnthropicMessages => "KEELSHELL-REAL-STREAM-MESSAGES-OK",
    };
    let key_for_prepare = key.clone();
    let draft = ContextDraft::new(format!("Reply with exactly the text: {marker}"))
        .with_host_label("keelshell-operator-gateway")
        .prepare_with_max_tokens(&provider, &[&key_for_prepare], 8192, 2048)?
        .with_streaming()?;
    let preview: serde_json::Value = serde_json::from_str(draft.preview_json())?;
    if preview["stream"] != true || draft.preview_json().contains(&key) {
        return Err("streaming review preview did not bind stream=true safely".into());
    }
    let approved = draft.approve();
    let client = ProviderClient::new(Duration::from_secs(60), 4 * 1024 * 1024)?;
    let (sender, mut receiver) = mpsc::channel(32);
    let key_for_send = key.clone();
    let operation = tokio::spawn(async move {
        let cancellation = RequestCancellation::new();
        client
            .send_approved_sse(approved, Some(&key_for_send), &cancellation, sender)
            .await
    });
    let mut text = String::new();
    let mut completed = false;
    while let Some(event) = tokio::time::timeout(Duration::from_secs(70), receiver.recv()).await? {
        match event {
            ProviderStreamEvent::Delta(delta) if !completed => text.push_str(&delta),
            ProviderStreamEvent::Completed { .. } if !completed => completed = true,
            _ => return Err("late or duplicate streaming event".into()),
        }
    }
    let reply = operation.await??;
    if !completed || !text.contains(marker) || text != reply.text() || text.contains(&key) {
        return Err(
            format!("{protocol:?} streaming reply did not contain the expected marker").into(),
        );
    }
    println!(
        "evidence=REAL_PROVIDER_OPT_IN protocol={protocol:?} mode=stream content_type=text/event-stream completed={completed} answer_bytes={}",
        reply.text().len()
    );
    Ok(())
}

async fn run_negative_matrix_scenario(
    scenario: &str,
    timeout: Duration,
    assert_error: impl Fn(&keelshell_ai::AiError) -> TestResult + Copy,
) -> TestResult {
    for protocol in [
        ProviderProtocol::ChatCompletions,
        ProviderProtocol::Responses,
        ProviderProtocol::AnthropicMessages,
    ] {
        let error = run_negative_request(protocol, scenario, timeout).await?;
        assert_error(&error)?;
        print_negative_evidence(protocol, scenario, &error);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "opt-in real provider: set endpoint, model and key variables"]
async fn real_gateway_chat_completions() -> TestResult {
    run_protocol(ProviderProtocol::ChatCompletions).await
}

#[tokio::test]
#[ignore = "opt-in real provider: set endpoint, model and key variables"]
async fn real_gateway_responses() -> TestResult {
    run_protocol(ProviderProtocol::Responses).await
}

#[tokio::test]
#[ignore = "opt-in real provider: set endpoint, model and key variables"]
async fn real_gateway_anthropic_messages() -> TestResult {
    run_protocol(ProviderProtocol::AnthropicMessages).await
}

#[tokio::test]
#[ignore = "opt-in real provider streaming: set endpoint, model and key variables"]
async fn real_gateway_streaming_chat_completions() -> TestResult {
    run_streaming_protocol(ProviderProtocol::ChatCompletions).await
}

#[tokio::test]
#[ignore = "opt-in real provider streaming: set endpoint, model and key variables"]
async fn real_gateway_streaming_responses() -> TestResult {
    run_streaming_protocol(ProviderProtocol::Responses).await
}

#[tokio::test]
#[ignore = "opt-in real provider streaming: set endpoint, model and key variables"]
async fn real_gateway_streaming_anthropic_messages() -> TestResult {
    run_streaming_protocol(ProviderProtocol::AnthropicMessages).await
}

#[tokio::test]
#[ignore = "opt-in real provider negative: set KEELSHELL_TEST_PROVIDER_REJECTION_ENDPOINT, _MODEL and _KEY"]
async fn real_gateway_negative_rejection() -> TestResult {
    run_negative_matrix_scenario("REJECTION", Duration::from_secs(30), |error| {
        if matches!(error, keelshell_ai::AiError::HttpStatus(401)) {
            Ok(())
        } else {
            Err(format!("expected HTTP 401 authentication rejection, got {error:?}").into())
        }
    })
    .await
}

#[tokio::test]
#[ignore = "opt-in real provider negative: set KEELSHELL_TEST_PROVIDER_RATE_LIMITED_ENDPOINT, _MODEL and _KEY"]
async fn real_gateway_negative_rate_limited() -> TestResult {
    run_negative_matrix_scenario("RATE_LIMITED", Duration::from_secs(30), |error| {
        if matches!(error, keelshell_ai::AiError::HttpStatus(429)) {
            Ok(())
        } else {
            Err(format!("expected HTTP 429, got category {:?}", error.category()).into())
        }
    })
    .await
}

#[tokio::test]
#[ignore = "opt-in real provider negative: set KEELSHELL_TEST_PROVIDER_TIMEOUT_ENDPOINT, _MODEL and _KEY"]
async fn real_gateway_negative_timeout() -> TestResult {
    run_negative_matrix_scenario("TIMEOUT", Duration::from_millis(900), |error| {
        if matches!(error, keelshell_ai::AiError::Timeout) {
            Ok(())
        } else {
            Err(format!(
                "expected local timeout, got category {:?}",
                error.category()
            )
            .into())
        }
    })
    .await
}

#[tokio::test]
#[ignore = "opt-in real provider negative: set KEELSHELL_TEST_PROVIDER_CANCELLED_ENDPOINT, _MODEL and _KEY"]
async fn real_gateway_negative_cancelled() -> TestResult {
    for protocol in [
        ProviderProtocol::ChatCompletions,
        ProviderProtocol::Responses,
        ProviderProtocol::AnthropicMessages,
    ] {
        let error = run_cancelled_request(protocol).await?;
        if !matches!(error, keelshell_ai::AiError::Cancelled) {
            return Err(format!(
                "expected local cancellation after gateway stream start, got {error:?}"
            )
            .into());
        }
        print_negative_evidence(protocol, "CANCELLED_AFTER_STREAM_START", &error);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "opt-in real provider negative: set KEELSHELL_TEST_PROVIDER_EMPTY_RESPONSE_ENDPOINT, _MODEL and _KEY"]
async fn real_gateway_negative_empty_response() -> TestResult {
    run_negative_matrix_scenario("EMPTY_RESPONSE", Duration::from_secs(30), |error| {
        if matches!(error, keelshell_ai::AiError::EmptyReply) {
            Ok(())
        } else {
            Err(format!("expected empty reply, got category {:?}", error.category()).into())
        }
    })
    .await
}

#[tokio::test]
#[ignore = "opt-in real provider negative: set KEELSHELL_TEST_PROVIDER_MODEL_ERROR_ENDPOINT, _MODEL and _KEY"]
async fn real_gateway_negative_model_error() -> TestResult {
    run_negative_matrix_scenario("MODEL_ERROR", Duration::from_secs(30), |error| {
        if matches!(error, keelshell_ai::AiError::HttpStatus(404)) {
            Ok(())
        } else {
            Err(format!("expected HTTP 404 model error, got {error:?}").into())
        }
    })
    .await
}

async fn run_native_cli(kind: LocalAgentKind, cancel: bool) -> TestResult {
    let (base, model, key) = gateway()?;
    let (variable, marker) = match kind {
        LocalAgentKind::Codex => (CODEX_EXECUTABLE_VAR, "KEELSHELL-REAL-CODEX-OK"),
        LocalAgentKind::ClaudeCode => (CLAUDE_EXECUTABLE_VAR, "KEELSHELL-REAL-CLAUDE-OK"),
    };
    let executable = env::var(variable)?;
    if !Path::new(&executable).is_absolute() {
        return Err(format!("{variable} must be an absolute executable path").into());
    }
    let scratch = tempfile::tempdir()?;
    let config = LocalAgentConfig::new(kind, &executable, scratch.path(), &model)?
        .with_inference_endpoint(&cli_base_url(&base, kind)?)?
        .with_limits(LocalAgentLimits::new(
            Duration::from_secs(90),
            4 * 1024 * 1024,
            256 * 1024,
            1024 * 1024,
            1024,
        )?);
    let signal = RequestCancellation::new();
    let probe = LocalAgentClient.probe(&config, &signal).await?;
    if probe.kind() != kind || std::fs::read_dir(scratch.path())?.next().is_some() {
        return Err("installed CLI probe did not complete in a clean workspace".into());
    }
    let review = config.prepare(
        ContextDraft::new(format!("Reply with exactly the text: {marker}"))
            .with_host_label("keelshell-operator-gateway"),
        &[&key],
        8192,
    )?;
    if review.preview_json().contains(&key)
        || review.preview_stdin().contains(&key)
        || !review.preview_stdin().contains(marker)
    {
        return Err("CLI preview did not bind the synthetic request safely".into());
    }
    let (progress, observations) = LocalAskProgress::channel_with_events();
    let (diagnostics, receipts) = LocalAskDiagnostics::channel();
    let ask = LocalAgentClient.ask_with_progress(
        review.approve(),
        LocalAgentCredential::new(key.as_str())?,
        &signal,
        progress.with_diagnostics(diagnostics),
    );
    tokio::pin!(ask);
    let mut stages = Vec::new();
    let mut text = String::new();
    let mut deltas = 0;
    let mut first_at = None;
    let mut pre_terminal = false;
    let started = Instant::now();
    // Observe the public channels on every poll, including the last. A
    // drained queue after await alone cannot establish pre-terminal delivery.
    let result = tokio::time::timeout(
        Duration::from_secs(105),
        poll_fn(|cx| {
            let state = ask.as_mut().poll(cx);
            stages.extend(std::iter::from_fn(|| observations.try_recv().ok()));
            while let Ok(LocalAskTextEvent::Delta(delta)) = observations.try_recv_text() {
                if !delta.is_empty() {
                    if deltas == 0 {
                        first_at = Some(Instant::now());
                        pre_terminal = state.is_pending()
                            && !stages.contains(&LocalAskStage::ProtocolCompleted)
                            && !stages.contains(&LocalAskStage::Finalizing);
                        if cancel && pre_terminal {
                            signal.cancel();
                        }
                    }
                    text.push_str(&delta);
                    deltas += 1;
                }
            }
            state
        }),
    )
    .await?;
    let elapsed = started.elapsed();
    let after_first = first_at.map(|time| time.elapsed());
    let cleanup: Vec<_> = std::iter::from_fn(|| receipts.try_recv().ok()).collect();
    let scratch_removed = std::fs::read_dir(scratch.path())?.next().is_none();
    let status = result.as_ref().map(|_| ()).map_err(LocalAskErrorKind::from);
    println!(
        "evidence=INSTALLED_CLI_REAL_GATEWAY platform={} kind={kind:?} version={} cancel={cancel} result={status:?} stages={stages:?} deltas={deltas} bytes={} pre_terminal={pre_terminal} elapsed_ms={} after_first_ms={:?} scratch_removed={scratch_removed} receipts={cleanup:?}",
        std::env::consts::OS,
        probe.version(),
        text.len(),
        elapsed.as_millis(),
        after_first.map(|duration| duration.as_millis())
    );
    if !scratch_removed
        || cleanup
            != [
                LocalAskDiagnostic::ResultBeforeClose { result: status },
                LocalAskDiagnostic::CloseResult { result: Ok(()) },
            ]
    {
        return Err("CLI request or cleanup receipt mismatch".into());
    }
    let expected = LocalAskStage::ALL
        .iter()
        .copied()
        .filter(|stage| !cancel || *stage != LocalAskStage::ProtocolCompleted);
    if stages.len() != expected.clone().count()
        || !expected.into_iter().all(|stage| stages.contains(&stage))
        || !pre_terminal
        || text.contains(&key)
    {
        return Err("missing or unexpected lifecycle, text, or isolation observation".into());
    }
    if cancel {
        if !matches!(result, Err(LocalAgentError::Cancelled))
            || deltas != 1
            || !after_first.is_some_and(|time| time < Duration::from_secs(8))
        {
            return Err("CLI cancellation did not stop cleanly after the first fragment".into());
        }
    } else {
        let reply = result?;
        if reply.version() != probe.version()
            || !reply.text().contains(marker)
            || reply.text() != text
            || reply.frame_count() == 0
        {
            return Err("CLI text events, final marker, or version did not agree".into());
        }
        println!(
            "validated_frames={} exact_event_reconstruction=true",
            reply.frame_count()
        );
    }
    Ok(())
}

#[tokio::test]
#[ignore = "opt-in real gateway: set gateway variables and KEELSHELL_TEST_CODEX_EXECUTABLE"]
async fn real_gateway_native_codex() -> TestResult {
    run_native_cli(LocalAgentKind::Codex, false).await
}

#[tokio::test]
#[ignore = "opt-in real gateway: set gateway variables and KEELSHELL_TEST_CLAUDE_EXECUTABLE"]
async fn real_gateway_native_claude() -> TestResult {
    run_native_cli(LocalAgentKind::ClaudeCode, false).await
}

#[tokio::test]
#[ignore = "opt-in real gateway cancellation: gateway variables and KEELSHELL_TEST_CODEX_EXECUTABLE"]
async fn real_gateway_native_codex_cancel() -> TestResult {
    run_native_cli(LocalAgentKind::Codex, true).await
}

#[tokio::test]
#[ignore = "opt-in real gateway cancellation: gateway variables and KEELSHELL_TEST_CLAUDE_EXECUTABLE"]
async fn real_gateway_native_claude_cancel() -> TestResult {
    run_native_cli(LocalAgentKind::ClaudeCode, true).await
}
