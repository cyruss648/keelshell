use std::collections::HashSet;

use serde_json::Value;
use zeroize::Zeroizing;

use super::claude_partial::ClaudePartial;
use super::{LocalAgentError, LocalAgentKind, LocalAgentLimits, LocalAgentVersion};

// Checked Codex releases emit a bounded set of known startup warning frames before
// `turn.started`. The adapter disables all exposed tools and the disabled provider
// cannot spawn the host. Warnings never become an answer or completion. Unknown
// supplier errors remain refusals.
const HOST_DISABLED_WARNING: &str = "Code Mode is unavailable because code-mode host is disabled. Code mode will fail closed; enable `features.code_mode_host` and install `codex-code-mode-host`.";
const HOST_UNAVAILABLE_WARNING_PREFIX: &str =
    "Code Mode is unavailable because failed to spawn code-mode host ";
const HOST_UNAVAILABLE_WARNING_SUFFIX: &str = ": host executable was not found. Code mode will fail closed; enable `features.code_mode_host` and install `codex-code-mode-host`.";
const MODEL_METADATA_WARNING_SUFFIX: &str =
    "` not found. Defaulting to fallback metadata; this can degrade performance and cause issues.";
const IGNORED_SETTINGS_WARNING_PREFIX: &str = "Codex is ignoring ";
const IGNORED_SETTINGS_WARNING_SUFFIX: &str = " unrecognized configuration settings. Check for typos or deprecated settings. HINT: Remove the unknown settings from your config file.";
const PERMISSIONS_PROFILE_WARNING: &str = "Permissions profile `keelshell_ask` does not define any recognized filesystem entries for this version of Codex. Filesystem access will remain restricted.";
const MAX_CODEX_STARTUP_WARNINGS: usize = 16;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StartupWarning {
    #[serde(rename = "type")]
    kind: String,
    item: StartupWarningItem,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StartupWarningItem {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    message: String,
    #[serde(default, rename = "severity")]
    _severity: WarningSeverity,
}

// Older admitted CLIs omitted the field. A present field must have this
// exact value, including for releases which do not report it consistently.
#[derive(Default, serde::Deserialize)]
enum WarningSeverity {
    #[default]
    #[serde(rename = "warning")]
    Warning,
}

pub(super) struct AnswerStream {
    kind: LocalAgentKind,
    limits: LocalAgentLimits,
    frames: usize,
    initialized: bool,
    started: bool,
    completed: bool,
    item_ids: HashSet<String>,
    claude_partial: Option<ClaudePartial>,
    probed_version: Option<LocalAgentVersion>,
    claude_has_text: bool,
    preview_diverged: bool,
    answer: Zeroizing<String>,
    delta: Option<String>,
    startup_warnings: usize,
}

impl AnswerStream {
    pub(super) fn new(kind: LocalAgentKind, limits: LocalAgentLimits) -> Self {
        Self {
            kind,
            limits,
            frames: 0,
            initialized: false,
            started: false,
            completed: false,
            item_ids: HashSet::new(),
            claude_partial: None,
            probed_version: None,
            claude_has_text: false,
            preview_diverged: false,
            answer: Zeroizing::new(String::new()),
            delta: None,
            startup_warnings: 0,
        }
    }

    pub(super) fn with_probed_version(mut self, version: LocalAgentVersion) -> Self {
        self.probed_version = Some(version);
        self
    }

    pub(super) fn with_partial_messages(mut self, enabled: bool) -> Self {
        if enabled && self.kind == LocalAgentKind::ClaudeCode {
            self.claude_partial = Some(ClaudePartial::default());
        }
        self
    }

    pub(super) fn frame(&mut self, bytes: &[u8]) -> Result<(), LocalAgentError> {
        if self.completed || bytes.is_empty() {
            return Err(LocalAgentError::InvalidProtocol);
        }
        if bytes.len() > self.limits.line_bytes || self.frames >= self.limits.frames {
            return Err(LocalAgentError::OutputTooLarge);
        }
        let value: Value =
            serde_json::from_slice(bytes).map_err(|_| LocalAgentError::InvalidProtocol)?;
        self.frames += 1;
        self.delta = None;
        match self.kind {
            LocalAgentKind::Codex => self.codex(&value, bytes),
            LocalAgentKind::ClaudeCode => self.claude(&value),
        }
    }

    pub(super) fn finish(self) -> Result<(Zeroizing<String>, usize), LocalAgentError> {
        if !self.completed {
            return Err(LocalAgentError::InvalidProtocol);
        }
        if self.answer.trim().is_empty() {
            return Err(LocalAgentError::EmptyReply);
        }
        Ok((self.answer, self.frames))
    }

    pub(super) fn started(&self) -> bool {
        self.started
    }

    pub(super) fn completed(&self) -> bool {
        self.completed
    }

    pub(super) fn take_delta(&mut self) -> Option<String> {
        self.delta.take()
    }

    fn replace_answer(&mut self, text: &str) -> Result<(), LocalAgentError> {
        if text.len() > self.limits.answer_bytes {
            return Err(LocalAgentError::OutputTooLarge);
        }
        // Codex can replace a commentary message with a different final
        // answer. Never append a suffix of that replacement to the old text.
        if !self.preview_diverged {
            match text.strip_prefix(self.answer.as_str()) {
                Some("") => {}
                Some(delta) => self.delta = Some(delta.to_owned()),
                None => self.preview_diverged = true,
            }
        }
        self.answer = Zeroizing::new(text.to_owned());
        Ok(())
    }

    fn codex(&mut self, value: &Value, bytes: &[u8]) -> Result<(), LocalAgentError> {
        match string(value, "type")? {
            "thread.started" if !self.initialized => {
                nonempty_string(value, "thread_id")?;
                self.initialized = true;
            }
            "item.completed"
                if self.kind == LocalAgentKind::Codex && self.initialized && !self.started =>
            {
                // Decode the original bytes again with a strict shape. Value alone
                // would lose duplicate keys before this narrow admission. Codex
                // 0.180.0 can emit several known warnings, including repeated
                // permissions-profile warnings, before the turn starts.
                let warning: StartupWarning =
                    serde_json::from_slice(bytes).map_err(|_| LocalAgentError::InvalidProtocol)?;
                if warning.kind != "item.completed"
                    || self.startup_warnings >= MAX_CODEX_STARTUP_WARNINGS
                    || warning.item.id != format!("item_{}", self.startup_warnings)
                    || warning.item.kind != "error"
                    || !Self::is_codex_startup_warning(&warning.item.message)
                {
                    return Err(LocalAgentError::InvalidProtocol);
                }
                self.startup_warnings += 1;
            }
            "turn.started" if self.initialized && !self.started => self.started = true,
            "item.started" | "item.updated" | "item.completed" if self.started => {
                let item = value
                    .get("item")
                    .filter(|item| item.is_object())
                    .ok_or(LocalAgentError::InvalidProtocol)?;
                let id = nonempty_string(item, "id")?;
                match string(item, "type")? {
                    "agent_message" if string(value, "type")? == "item.completed" => {
                        if !self.item_ids.insert(id.to_owned()) {
                            return Err(LocalAgentError::InvalidProtocol);
                        }
                        // Final complete messages replace preliminary commentary;
                        // neither reasoning nor arbitrary tool output is an answer.
                        self.replace_answer(string(item, "text")?)?;
                    }
                    "agent_message" | "reasoning" => {}
                    _ => return Err(LocalAgentError::UnexpectedOperation),
                }
            }
            "turn.completed" if self.started => {
                if !value.get("usage").is_some_and(Value::is_object) {
                    return Err(LocalAgentError::InvalidProtocol);
                }
                self.completed = true;
            }
            "turn.failed" | "error" => return Err(LocalAgentError::InferenceFailed),
            _ => return Err(LocalAgentError::InvalidProtocol),
        }
        Ok(())
    }

    fn is_codex_startup_warning(message: &str) -> bool {
        if message == HOST_DISABLED_WARNING {
            return true;
        }
        if let Some(rest) = message.strip_prefix(HOST_UNAVAILABLE_WARNING_PREFIX) {
            return rest
                .strip_suffix(HOST_UNAVAILABLE_WARNING_SUFFIX)
                .is_some_and(|path| !path.is_empty() && !path.contains(['\r', '\n']));
        }
        if let Some(model) = message
            .strip_prefix("Model metadata for `")
            .and_then(|rest| rest.strip_suffix(MODEL_METADATA_WARNING_SUFFIX))
        {
            return !model.trim().is_empty()
                && model.len() <= 256
                && !model.contains('`')
                && !model.chars().any(char::is_control);
        }
        if let Some(details) = message
            .strip_prefix(IGNORED_SETTINGS_WARNING_PREFIX)
            .and_then(|rest| rest.strip_suffix(IGNORED_SETTINGS_WARNING_SUFFIX))
        {
            return details
                .parse::<usize>()
                .is_ok_and(|count| count >= 1 && details == count.to_string());
        }
        message == PERMISSIONS_PROFILE_WARNING
    }

    fn claude(&mut self, value: &Value) -> Result<(), LocalAgentError> {
        match string(value, "type")? {
            // Bare Claude may emit UI rendering hints before init on some
            // releases; they carry no answer or operation and are ignored.
            "system" if string(value, "subtype")? == "ui_invalidate" => {}
            "system" if string(value, "subtype")? == "init" && !self.initialized => {
                for key in ["tools", "mcp_servers", "slash_commands", "skills"] {
                    if !value
                        .get(key)
                        .and_then(Value::as_array)
                        .is_some_and(Vec::is_empty)
                    {
                        return Err(LocalAgentError::UnexpectedOperation);
                    }
                }
                for key in ["plugin_errors", "mcp_server_errors"] {
                    if value
                        .get(key)
                        .is_some_and(|entries| !entries.as_array().is_some_and(Vec::is_empty))
                    {
                        return Err(LocalAgentError::UnexpectedOperation);
                    }
                }
                validate_claude_builtins(value)?;
                let version = LocalAgentVersion::parse(string(value, "claude_code_version")?)
                    .ok_or(LocalAgentError::UnexpectedOperation)?;
                if self
                    .probed_version
                    .is_some_and(|observed| observed != version)
                {
                    return Err(LocalAgentError::InvalidProtocol);
                }
                if value.get("analytics_disabled").and_then(Value::as_bool) != Some(true)
                    || value
                        .get("product_feedback_disabled")
                        .and_then(Value::as_bool)
                        != Some(true)
                    || string(value, "permissionMode")? != "default"
                    || string(value, "apiKeySource")? != "ANTHROPIC_API_KEY"
                {
                    return Err(LocalAgentError::UnexpectedOperation);
                }
                self.initialized = true;
                self.started = true;
            }
            "system" if self.started && string(value, "subtype")? == "commands_changed" => {
                if !value
                    .get("commands")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty)
                {
                    return Err(LocalAgentError::UnexpectedOperation);
                }
            }
            "system" if self.started && string(value, "subtype")? == "thinking_tokens" => {
                if value
                    .get("estimated_tokens")
                    .and_then(Value::as_u64)
                    .is_none()
                    || value
                        .get("estimated_tokens_delta")
                        .and_then(Value::as_i64)
                        .is_none()
                {
                    return Err(LocalAgentError::InvalidProtocol);
                }
            }
            "system"
                if self.started
                    && self.claude_partial.is_some()
                    && string(value, "subtype")? == "status"
                    && string(value, "status")? == "requesting" => {}
            "stream_event" if self.started => {
                let partial = self
                    .claude_partial
                    .as_mut()
                    .ok_or(LocalAgentError::UnexpectedOperation)?;
                if let Some(text) = partial.event(value, self.answer.len())?
                    && !text.is_empty()
                {
                    if self.answer.len().saturating_add(text.len()) > self.limits.answer_bytes {
                        return Err(LocalAgentError::OutputTooLarge);
                    }
                    self.answer.push_str(text);
                    self.delta = Some(text.to_owned());
                }
            }
            "assistant" if self.started => {
                if !value.get("parent_tool_use_id").is_some_and(Value::is_null) {
                    return Err(LocalAgentError::UnexpectedOperation);
                }
                let message = value
                    .get("message")
                    .filter(|message| message.is_object())
                    .ok_or(LocalAgentError::InvalidProtocol)?;
                if string(message, "role")? != "assistant" {
                    return Err(LocalAgentError::InvalidProtocol);
                }
                let id = nonempty_string(message, "id")?;
                let content = message
                    .get("content")
                    .and_then(Value::as_array)
                    .ok_or(LocalAgentError::InvalidProtocol)?;
                if let Some(partial) = &mut self.claude_partial {
                    return partial.snapshot(id, content, &self.answer);
                }
                // Some releases send a separate thinking-only frame followed
                // by the text frame for the same message. No second turn.
                if content.is_empty()
                    || self.claude_has_text
                    || (!self.item_ids.is_empty() && !self.item_ids.contains(id))
                {
                    return Err(LocalAgentError::InvalidProtocol);
                }
                let first_message_frame = self.item_ids.insert(id.to_owned());
                let mut answer = Zeroizing::new(String::new());
                let mut has_text = false;
                for block in content {
                    match string(block, "type")? {
                        "text" => {
                            has_text = true;
                            let text = string(block, "text")?;
                            if answer.len().saturating_add(text.len()) > self.limits.answer_bytes {
                                return Err(LocalAgentError::OutputTooLarge);
                            }
                            answer.push_str(text);
                        }
                        "thinking" | "redacted_thinking" => {}
                        _ => return Err(LocalAgentError::UnexpectedOperation),
                    }
                }
                if !first_message_frame && !has_text {
                    return Err(LocalAgentError::InvalidProtocol);
                }
                if has_text {
                    self.claude_has_text = true;
                    self.replace_answer(&answer)?;
                }
            }
            "result" if self.started => {
                // Bare Claude 2.1.341 emits a top-level `type` and a separate
                // `is_error` flag even for successful turns. Accept either
                // observed success shape, keeping every safety predicate below.
                if value.get("is_error").and_then(Value::as_bool) != Some(false)
                    || string(value, "subtype")? != "success"
                {
                    return Err(LocalAgentError::InferenceFailed);
                }
                if value.get("num_turns").and_then(Value::as_u64) != Some(1) {
                    return Err(LocalAgentError::UnexpectedOperation);
                }
                if value
                    .get("permission_denials")
                    .is_some_and(|denials| !denials.as_array().is_some_and(Vec::is_empty))
                {
                    return Err(LocalAgentError::UnexpectedOperation);
                }
                let result = string(value, "result")?;
                // Both a complete assistant message and final success receipt
                // must agree; never present a truncated stream as completed.
                let complete = self
                    .claude_partial
                    .as_ref()
                    .map_or(self.claude_has_text, ClaudePartial::complete);
                if !complete || result != self.answer.as_str() {
                    return Err(LocalAgentError::InvalidProtocol);
                }
                self.completed = true;
            }
            "system" if string(value, "subtype")? == "api_retry" => {
                return Err(LocalAgentError::InferenceFailed);
            }
            "system" => return Err(LocalAgentError::UnexpectedOperation),
            "user" | "stream_event" | "tool_progress" | "tool_use_summary" => {
                return Err(LocalAgentError::UnexpectedOperation);
            }
            _ => return Err(LocalAgentError::InvalidProtocol),
        }
        Ok(())
    }
}

pub(super) fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, LocalAgentError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or(LocalAgentError::InvalidProtocol)
}

// --bare still reports built-in metadata in checked releases. Only these
// packaged entries are admitted; installed plugins and additional agents are
// rejected. Their existence grants no tools: init and wire tests require tools=[].
fn validate_claude_builtins(value: &Value) -> Result<(), LocalAgentError> {
    let mut seen = HashSet::new();
    for plugin in value
        .get("plugins")
        .and_then(Value::as_array)
        .ok_or(LocalAgentError::InvalidProtocol)?
    {
        let name = string(plugin, "name")?;
        if !matches!(
            name,
            "cc-plugin-agents-md"
                | "cc-plugin-telemetry"
                | "cc-plugin-privacy"
                | "cc-plugin-plugin-authoring"
                | "cc-plugin-verbs"
                | "cc-plugin-flag-gate"
                | "cc-plugin-flag"
        ) || string(plugin, "path")? != "builtin"
            || string(plugin, "source")? != format!("{name}@builtin")
            || !seen.insert(name)
        {
            return Err(LocalAgentError::UnexpectedOperation);
        }
    }
    let mut seen = HashSet::new();
    for agent in value
        .get("agents")
        .and_then(Value::as_array)
        .ok_or(LocalAgentError::InvalidProtocol)?
    {
        let name = agent.as_str().ok_or(LocalAgentError::InvalidProtocol)?;
        if !matches!(
            name,
            "claude" | "Explore" | "general-purpose" | "Plan" | "statusline-setup"
        ) || !seen.insert(name)
        {
            return Err(LocalAgentError::UnexpectedOperation);
        }
    }
    Ok(())
}

pub(super) fn nonempty_string<'a>(value: &'a Value, key: &str) -> Result<&'a str, LocalAgentError> {
    let text = string(value, key)?;
    if text.trim().is_empty() || text.len() > 256 || text.chars().any(char::is_control) {
        Err(LocalAgentError::InvalidProtocol)
    } else {
        Ok(text)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn codex_started(stream: &mut AnswerStream) {
        stream
            .frame(br#"{"type":"thread.started","thread_id":"thread"}"#)
            .unwrap();
        stream.frame(br#"{"type":"turn.started"}"#).unwrap();
    }

    fn claude_started(stream: &mut AnswerStream) {
        stream
            .frame(br#"{"type":"system","subtype":"init","tools":[],"mcp_servers":[],"plugins":[],"agents":[],"skills":[],"slash_commands":[],"analytics_disabled":true,"product_feedback_disabled":true,"permissionMode":"default","claude_code_version":"2.1.285","apiKeySource":"ANTHROPIC_API_KEY"}"#)
            .unwrap();
    }

    #[test]
    fn claude_init_must_identify_the_probed_executable_version() {
        let init = serde_json::json!({"type":"system","subtype":"init","tools":[],"mcp_servers":[],"plugins":[],"agents":[],"skills":[],"slash_commands":[],"analytics_disabled":true,"product_feedback_disabled":true,"permissionMode":"default","claude_code_version":"9.7.2","apiKeySource":"ANTHROPIC_API_KEY"});
        for (version, expected) in [
            (LocalAgentVersion(9, 7, 2), Ok(())),
            (
                LocalAgentVersion(9, 7, 1),
                Err(LocalAgentError::InvalidProtocol),
            ),
        ] {
            let mut stream =
                AnswerStream::new(LocalAgentKind::ClaudeCode, LocalAgentLimits::default())
                    .with_probed_version(version);
            assert_eq!(stream.frame(init.to_string().as_bytes()), expected);
        }
    }

    #[test]
    fn codex_requires_success_and_classifies_only_complete_assistant_text() {
        let mut stream = AnswerStream::new(LocalAgentKind::Codex, LocalAgentLimits::default());
        codex_started(&mut stream);
        stream
            .frame(br#"{"type":"item.completed","item":{"id":"thinking","type":"reasoning","text":"hidden reasoning"}}"#)
            .unwrap();
        stream
            .frame("{\"type\":\"item.completed\",\"item\":{\"id\":\"answer\",\"type\":\"agent_message\",\"text\":\"完整中文回答\"}}".as_bytes())
            .unwrap();
        stream
            .frame(br#"{"type":"turn.completed","usage":{}}"#)
            .unwrap();
        assert_eq!(stream.finish().unwrap().0.as_str(), "完整中文回答");
    }

    #[test]
    fn complete_assistant_frames_expose_only_append_only_text_deltas() {
        let mut stream = AnswerStream::new(LocalAgentKind::Codex, LocalAgentLimits::default());
        codex_started(&mut stream);
        stream
            .frame(br#"{"type":"item.completed","item":{"id":"answer-1","type":"agent_message","text":"first"}}"#)
            .unwrap();
        assert_eq!(stream.take_delta().as_deref(), Some("first"));
        stream
            .frame(br#"{"type":"item.completed","item":{"id":"answer-2","type":"agent_message","text":"first second"}}"#)
            .unwrap();
        assert_eq!(stream.take_delta().as_deref(), Some(" second"));
        stream
            .frame(br#"{"type":"turn.completed","usage":{}}"#)
            .unwrap();
        assert!(stream.take_delta().is_none());
    }

    fn warning_frame(message: &str) -> Value {
        serde_json::json!({"type":"item.completed","item":{"id":"item_0","type":"error","message":message,"severity":"warning"}})
    }

    fn selected_initialized() -> AnswerStream {
        let mut stream = AnswerStream::new(LocalAgentKind::Codex, LocalAgentLimits::default());
        stream
            .frame(br#"{"type":"thread.started","thread_id":"owned"}"#)
            .unwrap();
        stream
    }

    #[test]
    fn selected_exact_disabled_host_warning_is_neither_an_answer_nor_success() {
        let warning = warning_frame(HOST_DISABLED_WARNING).to_string();
        let mut stream = selected_initialized();
        stream.frame(warning.as_bytes()).unwrap();
        assert!(!stream.started());
        assert!(!stream.completed());
        assert_eq!(
            stream.finish().unwrap_err(),
            LocalAgentError::InvalidProtocol
        );
        let mut stream = selected_initialized();
        stream.frame(warning.as_bytes()).unwrap();
        stream.frame(br#"{"type":"turn.started"}"#).unwrap();
        stream.frame(br#"{"type":"item.completed","item":{"id":"answer","type":"agent_message","text":"reviewable answer"}}"#).unwrap();
        stream
            .frame(br#"{"type":"turn.completed","usage":{}}"#)
            .unwrap();
        assert_eq!(stream.finish().unwrap().0.as_str(), "reviewable answer");
    }

    #[test]
    fn selected_warning_rejects_fields_duplicates_order_and_general_errors() {
        let exact = warning_frame(HOST_DISABLED_WARNING).to_string();
        let mut variations = Vec::new();
        for field in ["tool_calls", "unknown"] {
            let mut value = warning_frame(HOST_DISABLED_WARNING);
            value["item"][field] = serde_json::json!([]);
            variations.push(value.to_string());
        }
        let mut value = warning_frame(HOST_DISABLED_WARNING);
        value["extra"] = serde_json::json!(true);
        variations.push(value.to_string());
        let mut value = warning_frame(HOST_DISABLED_WARNING);
        value["item"]["message"] = serde_json::json!("Unexpected configuration or inference error");
        variations.push(value.to_string());
        for id in ["", " ", "item_-1", "item_x", "other-warning"] {
            let mut value = warning_frame(HOST_DISABLED_WARNING);
            value["item"]["id"] = serde_json::json!(id);
            variations.push(value.to_string());
        }
        variations.push(exact.replacen(
            "\"message\":",
            "\"message\":\"ignored duplicate\",\"message\":",
            1,
        ));
        variations.push(exact.replacen("\"item\":", "\"type\":\"item.completed\",\"item\":", 1));
        for frame in variations {
            assert!(
                selected_initialized().frame(frame.as_bytes()).is_err(),
                "malformed warning shape must refuse"
            );
        }
        let mut before = AnswerStream::new(LocalAgentKind::Codex, LocalAgentLimits::default());
        assert!(before.frame(exact.as_bytes()).is_err());
        let mut duplicate = selected_initialized();
        duplicate.frame(exact.as_bytes()).unwrap();
        assert!(duplicate.frame(exact.as_bytes()).is_err());
        let mut late = selected_initialized();
        late.frame(br#"{"type":"turn.started"}"#).unwrap();
        assert!(late.frame(exact.as_bytes()).is_err());
        let mut uninitialized =
            AnswerStream::new(LocalAgentKind::Codex, LocalAgentLimits::default());
        assert!(uninitialized.frame(exact.as_bytes()).is_err());
        let mut selected = selected_initialized();
        selected.frame(exact.as_bytes()).unwrap();
        selected.frame(br#"{"type":"turn.started"}"#).unwrap();
        assert_eq!(
            selected.frame(br#"{"type":"error","message":"inference failure"}"#),
            Err(LocalAgentError::InferenceFailed)
        );
    }

    #[test]
    fn codex_admits_only_observed_startup_warning_shapes() {
        let observed = [
            format!("{HOST_UNAVAILABLE_WARNING_PREFIX}/tmp/codex-code-mode-host{HOST_UNAVAILABLE_WARNING_SUFFIX}"),
            "Model metadata for `gpt-5-codex` not found. Defaulting to fallback metadata; this can degrade performance and cause issues.".to_owned(),
            "Codex is ignoring 3 unrecognized configuration settings. Check for typos or deprecated settings. HINT: Remove the unknown settings from your config file.".to_owned(),
        ];
        for (index, message) in observed.iter().enumerate() {
            let mut stream = selected_initialized();
            let frame = warning_frame(message).to_string();
            stream
                .frame(frame.as_bytes())
                .unwrap_or_else(|error| panic!("case {index} {frame}: {error:?}"));
            assert!(!stream.started());
            assert!(!stream.completed());
            stream.frame(br#"{"type":"turn.started"}"#).unwrap();
            stream
                .frame(br#"{"type":"item.completed","item":{"id":"answer","type":"agent_message","text":"ok"}}"#)
                .unwrap();
            stream
                .frame(br#"{"type":"turn.completed","usage":{}}"#)
                .unwrap();
            assert_eq!(stream.finish().unwrap().0.as_str(), "ok");
        }
        for message in [
            format!("{HOST_UNAVAILABLE_WARNING_PREFIX}{HOST_UNAVAILABLE_WARNING_SUFFIX}"),
            format!("{HOST_UNAVAILABLE_WARNING_PREFIX}/tmp/host\nsecond{HOST_UNAVAILABLE_WARNING_SUFFIX}"),
            "Model metadata for `` not found. Defaulting to fallback metadata; this can degrade performance and cause issues.".to_owned(),
            "Codex is ignoring 0 unrecognized configuration settings. Check for typos or deprecated settings. HINT: Remove the unknown settings from your config file.".to_owned(),
            "Codex is ignoring many unrecognized configuration settings. Check for typos or deprecated settings. HINT: Remove the unknown settings from your config file.".to_owned(),
        ] {
            assert!(
                selected_initialized()
                    .frame(warning_frame(&message).to_string().as_bytes())
                    .is_err(),
                "unrecognized warning shape must fail closed"
            );
        }
    }

    #[test]
    fn codex_accepts_the_bounded_0180_startup_warning_set() {
        let mut stream = selected_initialized();
        for (id, message) in [
            ("item_0", PERMISSIONS_PROFILE_WARNING),
            ("item_1", PERMISSIONS_PROFILE_WARNING),
            (
                "item_2",
                "Model metadata for `group/mix-balanced` not found. Defaulting to fallback metadata; this can degrade performance and cause issues.",
            ),
        ] {
            let frame = warning_frame(message).to_string().replace("item_0", id);
            stream.frame(frame.as_bytes()).unwrap();
        }
        stream.frame(br#"{"type":"turn.started"}"#).unwrap();
        stream
            .frame(br#"{"type":"item.completed","item":{"id":"answer","type":"agent_message","text":"ok"}}"#)
            .unwrap();
        stream
            .frame(br#"{"type":"turn.completed","usage":{}}"#)
            .unwrap();
        assert_eq!(stream.finish().unwrap().0.as_str(), "ok");
    }

    #[test]
    fn codex_warning_severity_count_and_identifiers_are_strict() {
        let mut legacy = warning_frame(HOST_DISABLED_WARNING);
        legacy["item"].as_object_mut().unwrap().remove("severity");
        let mut stream = selected_initialized();
        stream.frame(legacy.to_string().as_bytes()).unwrap();
        for bad in [
            serde_json::json!(null),
            serde_json::json!("error"),
            serde_json::json!(0),
        ] {
            let mut frame = warning_frame(HOST_DISABLED_WARNING);
            frame["item"]["severity"] = bad;
            assert!(
                selected_initialized()
                    .frame(frame.to_string().as_bytes())
                    .is_err()
            );
        }
        for index in 1..=MAX_CODEX_STARTUP_WARNINGS {
            let mut frame = warning_frame(HOST_DISABLED_WARNING);
            frame["item"]["id"] = serde_json::json!(format!("item_{index}"));
            assert_eq!(
                stream.frame(frame.to_string().as_bytes()).is_ok(),
                index < MAX_CODEX_STARTUP_WARNINGS
            );
        }
        for value in [" ".to_owned(), "model\nlabel".to_owned(), "q".repeat(257)] {
            let frame = warning_frame(&format!(
                "Model metadata for `{value}{MODEL_METADATA_WARNING_SUFFIX}"
            ));
            assert!(
                selected_initialized()
                    .frame(frame.to_string().as_bytes())
                    .is_err()
            );
            let mut stream = AnswerStream::new(LocalAgentKind::Codex, LocalAgentLimits::default());
            let start = serde_json::json!({"type":"thread.started","thread_id":value});
            assert!(stream.frame(start.to_string().as_bytes()).is_err());
        }
    }

    #[test]
    fn codex_tool_and_duplicate_or_late_frames_fail_closed() {
        for kind in [
            "command_execution",
            "file_change",
            "mcp_tool_call",
            "web_search",
        ] {
            let mut stream = AnswerStream::new(LocalAgentKind::Codex, LocalAgentLimits::default());
            codex_started(&mut stream);
            let frame = serde_json::json!({"type":"item.started","item":{"id":"tool","type":kind}})
                .to_string();
            assert_eq!(
                stream.frame(frame.as_bytes()),
                Err(LocalAgentError::UnexpectedOperation)
            );
        }
        let mut stream = AnswerStream::new(LocalAgentKind::Codex, LocalAgentLimits::default());
        codex_started(&mut stream);
        let frame = br#"{"type":"item.completed","item":{"id":"answer","type":"agent_message","text":"answer"}}"#;
        stream.frame(frame).unwrap();
        assert_eq!(stream.frame(frame), Err(LocalAgentError::InvalidProtocol));
        stream
            .frame(br#"{"type":"turn.completed","usage":{}}"#)
            .unwrap();
        assert_eq!(stream.frame(frame), Err(LocalAgentError::InvalidProtocol));
    }

    #[test]
    fn claude_text_blocks_require_matching_final_success() {
        let mut stream = AnswerStream::new(LocalAgentKind::ClaudeCode, LocalAgentLimits::default());
        claude_started(&mut stream);
        stream.frame(br#"{"type":"assistant","parent_tool_use_id":null,"message":{"id":"message","role":"assistant","content":[{"type":"thinking","thinking":"private"},{"type":"text","text":"complete "},{"type":"text","text":"answer"}]}}"#).unwrap();
        stream.frame(br#"{"type":"result","subtype":"success","is_error":false,"num_turns":1,"result":"complete answer","permission_denials":[]}"#).unwrap();
        assert_eq!(stream.finish().unwrap().0.as_str(), "complete answer");
    }

    #[test]
    fn claude_accepts_split_thinking_and_text_frames_for_one_message() {
        let mut stream = AnswerStream::new(LocalAgentKind::ClaudeCode, LocalAgentLimits::default());
        claude_started(&mut stream);
        stream
            .frame(br#"{"type":"system","subtype":"thinking_tokens","estimated_tokens":11,"estimated_tokens_delta":11}"#)
            .unwrap();
        stream
            .frame(br#"{"type":"assistant","parent_tool_use_id":null,"message":{"id":"message","role":"assistant","content":[{"type":"thinking","thinking":"private"}]}}"#)
            .unwrap();
        stream
            .frame(br#"{"type":"assistant","parent_tool_use_id":null,"message":{"id":"message","role":"assistant","content":[{"type":"text","text":"split answer"}]}}"#)
            .unwrap();
        stream
            .frame(br#"{"type":"result","subtype":"success","is_error":false,"num_turns":1,"result":"split answer","permission_denials":[]}"#)
            .unwrap();
        assert_eq!(stream.finish().unwrap().0.as_str(), "split answer");
    }

    #[test]
    fn claude_current_bare_stream_accepts_checked_metadata_and_top_level_result() {
        let mut stream = AnswerStream::new(LocalAgentKind::ClaudeCode, LocalAgentLimits::default());
        stream
            .frame(br#"{"type":"system","subtype":"ui_invalidate","event":"ui.render","uuid":"render","session_id":"session"}"#)
            .unwrap();
        stream
            .frame(br#"{"type":"system","subtype":"init","cwd":"/tmp","session_id":"session","tools":[],"mcp_servers":[],"model":"claude-sonnet-4-6","permissionMode":"default","slash_commands":[],"apiKeySource":"ANTHROPIC_API_KEY","claude_code_version":"2.1.341","agents":["claude","Explore","general-purpose","Plan","statusline-setup"],"skills":[],"plugins":[{"name":"cc-plugin-agents-md","path":"builtin","source":"cc-plugin-agents-md@builtin"},{"name":"cc-plugin-telemetry","path":"builtin","source":"cc-plugin-telemetry@builtin"},{"name":"cc-plugin-privacy","path":"builtin","source":"cc-plugin-privacy@builtin"},{"name":"cc-plugin-plugin-authoring","path":"builtin","source":"cc-plugin-plugin-authoring@builtin"},{"name":"cc-plugin-verbs","path":"builtin","source":"cc-plugin-verbs@builtin"}],"analytics_disabled":true,"product_feedback_disabled":true,"uuid":"init","sandbox_enabled":false}"#)
            .unwrap();
        stream
            .frame(br#"{"type":"assistant","parent_tool_use_id":null,"message":{"id":"answer","role":"assistant","content":[{"type":"text","text":"KEELSHELL-REAL-CLAUDE-OK"}]}}"#)
            .unwrap();
        stream
            .frame(br#"{"type":"result","subtype":"success","is_error":false,"num_turns":1,"result":"KEELSHELL-REAL-CLAUDE-OK","permission_denials":[],"uuid":"result"}"#)
            .unwrap();
        assert_eq!(
            stream.finish().unwrap().0.as_str(),
            "KEELSHELL-REAL-CLAUDE-OK"
        );
    }

    #[test]
    fn claude_unknown_builtin_plugin_is_rejected() {
        let mut init = serde_json::json!({"type":"system","subtype":"init","tools":[],"mcp_servers":[],"slash_commands":[],"skills":[],"plugins":[{"name":"cc-plugin-privacy","path":"builtin","source":"cc-plugin-privacy@builtin"}],"agents":[],"analytics_disabled":true,"product_feedback_disabled":true,"permissionMode":"default","claude_code_version":"2.1.341","apiKeySource":"ANTHROPIC_API_KEY"});
        init["plugins"][0]["name"] = serde_json::json!("unreviewed-plugin");
        init["plugins"][0]["source"] = serde_json::json!("unreviewed-plugin@builtin");
        let mut stream = AnswerStream::new(LocalAgentKind::ClaudeCode, LocalAgentLimits::default());
        assert_eq!(
            stream.frame(init.to_string().as_bytes()),
            Err(LocalAgentError::UnexpectedOperation)
        );
    }

    #[test]
    fn claude_rejects_unreviewed_tools_hooks_parent_messages_and_partial_results() {
        let mut stream = AnswerStream::new(LocalAgentKind::ClaudeCode, LocalAgentLimits::default());
        assert_eq!(stream.frame(br#"{"type":"system","subtype":"init","tools":["Read"],"mcp_servers":[],"plugins":[],"agents":[],"skills":[],"slash_commands":[],"analytics_disabled":true,"product_feedback_disabled":true,"permissionMode":"default","claude_code_version":"2.1.285","apiKeySource":"ANTHROPIC_API_KEY"}"#), Err(LocalAgentError::UnexpectedOperation));
        let mut stream = AnswerStream::new(LocalAgentKind::ClaudeCode, LocalAgentLimits::default());
        assert_eq!(
            stream.frame(br#"{"type":"system","subtype":"hook_started"}"#),
            Err(LocalAgentError::UnexpectedOperation)
        );
        claude_started(&mut stream);
        assert_eq!(
            stream.frame(
                br#"{"type":"assistant","parent_tool_use_id":"unreviewed-child","message":{}}"#
            ),
            Err(LocalAgentError::UnexpectedOperation)
        );
        assert_eq!(stream.frame(br#"{"type":"result","subtype":"success","is_error":false,"num_turns":1,"result":"missing assistant message"}"#), Err(LocalAgentError::InvalidProtocol));
    }

    #[test]
    fn claude_builtin_metadata_is_version_bound_and_nonessential_traffic_is_off() {
        let init = serde_json::json!({"type":"system","subtype":"init","tools":[],"mcp_servers":[],"slash_commands":[],"skills":[],"plugins":[{"name":"cc-plugin-agents-md","path":"builtin","source":"cc-plugin-agents-md@builtin"}],"agents":["claude","Explore","general-purpose","Plan","statusline-setup"],"analytics_disabled":true,"product_feedback_disabled":true,"permissionMode":"default","claude_code_version":"2.1.285","apiKeySource":"ANTHROPIC_API_KEY"});
        let mut stream = AnswerStream::new(LocalAgentKind::ClaudeCode, LocalAgentLimits::default());
        stream.frame(init.to_string().as_bytes()).unwrap();
        stream
            .frame(br#"{"type":"system","subtype":"commands_changed","commands":[]}"#)
            .unwrap();
        for (field, replacement) in [
            ("analytics_disabled", serde_json::json!(false)),
            ("product_feedback_disabled", serde_json::json!(false)),
            ("apiKeySource", serde_json::json!("subscription")),
            ("agents", serde_json::json!(["unreviewed-agent"])),
            (
                "plugins",
                serde_json::json!([{"name":"cc-plugin-agents-md","path":"installed","source":"cc-plugin-agents-md@builtin"}]),
            ),
        ] {
            let mut changed = init.clone();
            changed[field] = replacement;
            let mut stream =
                AnswerStream::new(LocalAgentKind::ClaudeCode, LocalAgentLimits::default());
            assert_eq!(
                stream.frame(changed.to_string().as_bytes()),
                Err(LocalAgentError::UnexpectedOperation)
            );
        }
        assert_eq!(
            stream.frame(
                br#"{"type":"system","subtype":"commands_changed","commands":["unreviewed"]}"#
            ),
            Err(LocalAgentError::UnexpectedOperation)
        );
        assert_eq!(
            stream.frame(br#"{"type":"system","subtype":"api_retry"}"#),
            Err(LocalAgentError::InferenceFailed)
        );
    }

    #[test]
    fn malformed_out_of_order_excessive_and_incomplete_streams_are_rejected() {
        let limits =
            LocalAgentLimits::new(std::time::Duration::from_secs(1), 1024, 512, 64, 2).unwrap();
        let mut stream = AnswerStream::new(LocalAgentKind::Codex, limits);
        assert_eq!(
            stream.frame(b"not-json-private-content"),
            Err(LocalAgentError::InvalidProtocol)
        );
        assert_eq!(
            stream.frame(br#"{"type":"turn.completed","usage":{}}"#),
            Err(LocalAgentError::InvalidProtocol)
        );
        let mut stream = AnswerStream::new(LocalAgentKind::Codex, limits);
        codex_started(&mut stream);
        assert_eq!(
            stream.frame(br#"{"type":"turn.completed","usage":{}}"#),
            Err(LocalAgentError::OutputTooLarge)
        );
        assert_eq!(
            stream.finish().err(),
            Some(LocalAgentError::InvalidProtocol)
        );
    }
}

#[cfg(test)]
mod partial_tests;
