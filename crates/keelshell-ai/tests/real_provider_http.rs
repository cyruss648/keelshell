//! Explicit opt-in tests against an operator-configured inference gateway.
//!
//! These tests are ignored by default. Set the endpoint, model and key variables
//! shown on each test and select `--ignored` to send real provider requests.

use std::{env, error::Error, time::Duration};

use keelshell_ai::{
    AiClient, CONNECTIVITY_PROMPT, ContextDraft, LocalAgentClient, LocalAgentConfig,
    LocalAgentCredential, LocalAgentKind, LocalAgentLimits, ProviderClient, ProviderConfig,
    ProviderEndpoint, ProviderProtocol, RequestCancellation,
};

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
    let (base, _) = endpoint
        .rsplit_once("/v1")
        .map_or((endpoint, ""), |(head, _)| (head, ""));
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
    format!("{}{}", base.trim_end_matches('/'), suffix)
}

fn assert_answer(protocol: ProviderProtocol, answer: &str) -> TestResult {
    let expected = match protocol {
        ProviderProtocol::ChatCompletions => "KEELSHELL-REAL-CHAT-OK",
        ProviderProtocol::Responses => "KEELSHELL-REAL-RESPONSES-OK",
        ProviderProtocol::AnthropicMessages => "KEELSHELL-REAL-MESSAGES-OK",
    };
    if !answer.contains(expected) {
        return Err(
            format!("{protocol:?} reply did not contain the expected marker: {answer:?}").into(),
        );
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
        "protocol={protocol:?} models={} prompt={CONNECTIVITY_PROMPT:?} answer_bytes={}",
        catalog.models().len(),
        accepted.text().len()
    );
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

async fn run_native_cli(kind: LocalAgentKind, variable: &str, model: &str) -> TestResult {
    let (base, configured_model, key) = gateway()?;
    let executable = env::var(variable)?;
    if executable.is_empty() {
        return Err(format!("{variable} must be an absolute executable path").into());
    }
    let model = if configured_model.starts_with("workbuddy/") {
        model.to_owned()
    } else {
        configured_model
    };
    let scratch = tempfile::tempdir()?;
    let config = LocalAgentConfig::new(kind, &executable, scratch.path(), &model)?
        .with_inference_endpoint(&cli_base_url(&base, kind)?)?
        .with_limits(
            LocalAgentLimits::new(
                Duration::from_secs(120),
                4 * 1024 * 1024,
                256 * 1024,
                1024 * 1024,
                1024,
            )
            .map_err(|error| format!("{error:?}"))?,
        );
    let marker = match kind {
        LocalAgentKind::Codex => "KEELSHELL-REAL-CODEX-OK",
        LocalAgentKind::ClaudeCode => "KEELSHELL-REAL-CLAUDE-OK",
    };
    let review = config.prepare(
        ContextDraft::new(format!("Reply with exactly the text: {marker}"))
            .with_host_label("keelshell-operator-gateway"),
        &[&key],
        8192,
    )?;
    if review.preview_json().contains(&key) {
        return Err("CLI review preview leaked the operator key".into());
    }
    let reply = LocalAgentClient
        .ask(
            review.approve(),
            LocalAgentCredential::new(key)?,
            &RequestCancellation::new(),
        )
        .await
        .map_err(|error| format!("{kind:?} ask failed: {error:?}"))?;
    if !reply.text().contains(marker) {
        return Err(format!(
            "{kind:?} reply did not contain the expected marker: {:?}",
            reply.text()
        )
        .into());
    }
    println!(
        "kind={kind:?} model={model} frames={} answer_bytes={} scratch_removed={}",
        reply.frame_count(),
        reply.text().len(),
        std::fs::read_dir(scratch.path())?.count() == 0
    );
    Ok(())
}

#[tokio::test]
#[ignore = "opt-in real gateway: set gateway variables and KEELSHELL_TEST_CODEX_EXECUTABLE"]
async fn real_gateway_native_codex() -> TestResult {
    run_native_cli(
        LocalAgentKind::Codex,
        CODEX_EXECUTABLE_VAR,
        "openai/gpt-6.2-sol",
    )
    .await
}

#[tokio::test]
#[ignore = "opt-in real gateway: set gateway variables and KEELSHELL_TEST_CLAUDE_EXECUTABLE"]
async fn real_gateway_native_claude() -> TestResult {
    run_native_cli(
        LocalAgentKind::ClaudeCode,
        CLAUDE_EXECUTABLE_VAR,
        "claude-sonnet-4-6",
    )
    .await
}
