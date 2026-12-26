//! Bounded server-sent event decoding for explicitly reviewed provider requests.
//!
//! The decoder accepts only response events. It never creates a request, grants
//! execution authority, or changes an approved request body. Text is withheld at
//! secret-length boundaries so a credential split across HTTP chunks cannot be
//! emitted as a partial delta.

use std::fmt;

use serde_json::Value;

use crate::{
    AiError, AssistantReply, ProviderProtocol, Redactor,
    provider::valid_model,
    redact::{LineFilter, SecretPrefix},
};
use zeroize::Zeroizing;

const DEFAULT_STREAM_LIMIT: usize = 8 * 1024 * 1024;

/// One safe event emitted while an explicitly approved provider response is read.
#[derive(Clone, PartialEq, Eq)]
pub enum ProviderStreamEvent {
    /// A new assistant-text fragment that is safe to display as an unapproved suggestion.
    Delta(String),
    /// The provider reached a terminal event.
    Completed {
        /// Optional untrusted model metadata returned by the provider.
        model: Option<String>,
    },
}

impl fmt::Debug for ProviderStreamEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Delta(text) => f.debug_tuple("Delta").field(&text.len()).finish(),
            Self::Completed { model } => f
                .debug_struct("Completed")
                .field("model_reported", &model.is_some())
                .finish(),
        }
    }
}

/// Incremental SSE decoder for the three supported provider protocols.
///
/// `feed` accepts arbitrary HTTP chunk boundaries, including boundaries inside
/// UTF-8 code points. `finish` requires a terminal event and a nonempty textual
/// answer. Every raw byte and assistant text value is bounded. Known secrets are
/// never returned in a delta or in the completed reply.
pub struct ProviderStreamDecoder {
    protocol: ProviderProtocol,
    secrets: Vec<SecretPrefix>,
    max_bytes: usize,
    raw_bytes: usize,
    line: Vec<u8>,
    event_data: String,
    answer: Zeroizing<String>,
    sent_bytes: usize,
    shown_bytes: usize,
    lines: LineFilter,
    model: Option<String>,
    completion: Completion,
    message_started: bool,
    part_start: usize,
    failed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Completion {
    #[default]
    Streaming,
    // A normal stop is necessary but distinct from the final SSE envelope.
    Stopped,
    Completed,
    Done,
}

impl Completion {
    fn complete(self) -> bool {
        matches!(self, Self::Completed | Self::Done)
    }
}

impl fmt::Debug for ProviderStreamDecoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProviderStreamDecoder")
            .field("protocol", &self.protocol)
            .field("raw_bytes", &self.raw_bytes)
            .field("answer_bytes", &self.answer.len())
            .field("completion", &self.completion)
            .finish_non_exhaustive()
    }
}

impl ProviderStreamDecoder {
    /// Create a decoder with an explicit response bound. Empty secrets are ignored.
    pub fn new(
        protocol: ProviderProtocol,
        secrets: &[&str],
        max_bytes: usize,
    ) -> Result<Self, AiError> {
        if max_bytes == 0 || max_bytes > DEFAULT_STREAM_LIMIT {
            return Err(AiError::InvalidLimits);
        }
        let mut values = secrets
            .iter()
            .copied()
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>();
        values.sort_unstable();
        values.dedup();
        Ok(Self {
            protocol,
            secrets: values.into_iter().map(SecretPrefix::new).collect(),
            max_bytes,
            raw_bytes: 0,
            line: Vec::new(),
            event_data: String::new(),
            answer: Zeroizing::new(String::new()),
            sent_bytes: 0,
            shown_bytes: 0,
            lines: LineFilter::default(),
            model: None,
            completion: Completion::default(),
            message_started: false,
            part_start: 0,
            failed: false,
        })
    }

    /// Feed one arbitrary HTTP response chunk and return safe display events.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<ProviderStreamEvent>, AiError> {
        if self.failed {
            return Err(AiError::InvalidResponse);
        }
        // A caller cannot disregard an error and later finish the same stream.
        self.failed = true;
        self.raw_bytes = self
            .raw_bytes
            .checked_add(bytes.len())
            .ok_or(AiError::ResponseTooLarge)?;
        if self.raw_bytes > self.max_bytes {
            return Err(AiError::ResponseTooLarge);
        }
        let mut events = Vec::new();
        for byte in bytes {
            self.line.push(*byte);
            if *byte == b'\n' {
                let line = std::mem::take(&mut self.line);
                self.handle_line(&line, &mut events)?;
            }
        }
        self.failed = false;
        Ok(events)
    }

    /// Finish the response and return the complete redacted-safe assistant reply.
    pub fn finish(self) -> Result<AssistantReply, AiError> {
        self.finish_with_events().map(|(reply, _)| reply)
    }

    /// Finish the response and return the reply together with events emitted by
    /// a final unterminated SSE line or event block.
    pub fn finish_with_events(
        mut self,
    ) -> Result<(AssistantReply, Vec<ProviderStreamEvent>), AiError> {
        if self.failed {
            return Err(AiError::InvalidResponse);
        }
        let mut events = Vec::new();
        if !self.line.is_empty() {
            let line = std::mem::take(&mut self.line);
            self.handle_line(&line, &mut events)?;
        }
        if !self.event_data.is_empty() {
            self.dispatch_event(&mut events)?;
        }
        if self.answer.trim().is_empty() {
            return Err(AiError::EmptyReply);
        }
        if !self.completion.complete() {
            return Err(AiError::InvalidResponse);
        }
        // Every decoded fragment passed exact, cross-frame credential checks.
        // A final pass applies whole-line heuristics to the complete reply.
        let secrets: Vec<_> = self
            .secrets
            .iter()
            .map(|value| value.secret.as_str())
            .collect();
        let text = Redactor::new(&secrets)
            .redact_bounded(&self.answer, self.max_bytes)
            .ok_or(AiError::ResponseTooLarge)?;
        if text.trim().is_empty() {
            return Err(AiError::EmptyReply);
        }
        Ok((AssistantReply { text }, events))
    }

    fn handle_line(
        &mut self,
        bytes: &[u8],
        events: &mut Vec<ProviderStreamEvent>,
    ) -> Result<(), AiError> {
        let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
        let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
        if bytes.is_empty() {
            if !self.event_data.is_empty() {
                self.dispatch_event(events)?;
            }
            return Ok(());
        }
        if bytes[0] == b':' {
            return Ok(());
        }
        let Ok(line) = std::str::from_utf8(bytes) else {
            return Err(AiError::InvalidResponse);
        };
        let Some((field, value)) = line.split_once(':') else {
            return Ok(());
        };
        if field == "data" {
            let value = value.strip_prefix(' ').unwrap_or(value);
            if !self.event_data.is_empty() {
                self.event_data.push('\n');
            }
            self.event_data.push_str(value);
            if self.event_data.len() > self.max_bytes {
                return Err(AiError::ResponseTooLarge);
            }
        }
        Ok(())
    }

    fn dispatch_event(&mut self, events: &mut Vec<ProviderStreamEvent>) -> Result<(), AiError> {
        let data = std::mem::take(&mut self.event_data);
        if data == "[DONE]" {
            // Some compatible gateways append a sentinel to a completed
            // Responses or Messages event. It cannot substitute for success.
            match (self.protocol, self.completion) {
                (ProviderProtocol::ChatCompletions, Completion::Stopped) => {
                    self.mark_terminal(events)?
                }
                (_, Completion::Completed) => {}
                _ => return Err(AiError::InvalidResponse),
            }
            self.completion = Completion::Done;
            return Ok(());
        }
        if self.completion.complete() {
            return Err(AiError::InvalidResponse);
        }
        let value: Value = serde_json::from_str(&data).map_err(|_| AiError::InvalidResponse)?;
        if value.get("error").is_some_and(|error| !error.is_null()) {
            return Err(AiError::InvalidResponse);
        }
        if self.has_secret(&data) {
            return Err(AiError::CredentialInContext);
        }
        match self.protocol {
            ProviderProtocol::ChatCompletions => self.chat_event(value, events),
            ProviderProtocol::Responses => self.responses_event(value, events),
            ProviderProtocol::AnthropicMessages => self.anthropic_event(value, events),
        }
    }

    fn chat_event(
        &mut self,
        value: Value,
        events: &mut Vec<ProviderStreamEvent>,
    ) -> Result<(), AiError> {
        let object = value.as_object().ok_or(AiError::InvalidResponse)?;
        if let Some(model) = object.get("model").and_then(Value::as_str) {
            self.set_model(model)?;
        }
        let choices = object
            .get("choices")
            .and_then(Value::as_array)
            .ok_or(AiError::InvalidResponse)?;
        if choices.is_empty() && object.get("usage").is_some_and(Value::is_object) {
            return Ok(());
        }
        let [choice] = choices.as_slice() else {
            return Err(AiError::InvalidResponse);
        };
        if self.completion != Completion::Streaming
            || choice
                .get("index")
                .is_some_and(|index| index.as_u64() != Some(0))
        {
            return Err(AiError::InvalidResponse);
        }
        let choice = choice.as_object().ok_or(AiError::InvalidResponse)?;
        if let Some(delta) = choice.get("delta") {
            let delta = delta.as_object().ok_or(AiError::InvalidResponse)?;
            if ["tool_calls", "function_call", "refusal"]
                .iter()
                .any(|key| delta.get(*key).is_some_and(|value| !value.is_null()))
            {
                return Err(AiError::InvalidResponse);
            }
            if let Some(content) = delta.get("content").filter(|value| !value.is_null()) {
                self.push_text(content.as_str().ok_or(AiError::InvalidResponse)?, events)?;
            }
        }
        if let Some(reason) = choice.get("finish_reason").filter(|value| !value.is_null()) {
            if reason.as_str() != Some("stop") {
                return Err(AiError::InvalidResponse);
            }
            self.completion = Completion::Stopped;
        }
        Ok(())
    }

    fn responses_event(
        &mut self,
        value: Value,
        events: &mut Vec<ProviderStreamEvent>,
    ) -> Result<(), AiError> {
        let object = value.as_object().ok_or(AiError::InvalidResponse)?;
        let kind = object.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "response.output_text.delta" => {
                let delta = object
                    .get("delta")
                    .and_then(Value::as_str)
                    .ok_or(AiError::InvalidResponse)?;
                self.push_text(delta, events)?;
            }
            "response.output_text.done" => {
                // This closes a text part, not the response. No terminal
                // event or withheld secret suffix may escape here.
                if let Some(snapshot) = object.get("text")
                    && snapshot.as_str() != self.answer.get(self.part_start..) {
                    return Err(AiError::InvalidResponse);
                }
                self.part_start = self.answer.len();
            }
            "response.completed" => {
                let response = object.get("response").and_then(Value::as_object)
                    .ok_or(AiError::InvalidResponse)?;
                if response.get("status").is_some_and(|status| status != "completed")
                    || ["error", "incomplete_details"].iter().any(|key| {
                        response.get(*key).is_some_and(|value| !value.is_null())
                    })
                {
                    return Err(AiError::InvalidResponse);
                }
                if let Some(model) = response.get("model").and_then(Value::as_str) {
                    self.set_model(model)?;
                }
                self.mark_terminal(events)?;
            }
            "response.failed" | "response.incomplete" => return Err(AiError::InvalidResponse),
            "response.created"
            | "response.in_progress"
            | "response.output_item.added"
            | "response.content_part.added"
            | "response.content_part.done"
            | "response.output_item.done"
            | "response.queued"
            // Responses may interleave reasoning summaries with the user-visible
            // output. Reasoning is deliberately observed and discarded.
            | "response.reasoning_summary_part.added"
            | "response.reasoning_summary_text.delta"
            | "response.reasoning_summary_text.done"
            | "response.reasoning_summary_part.done"
            | "response.output_text.annotation.added" => {}
            _ => return Err(AiError::InvalidResponse),
        }
        Ok(())
    }

    fn anthropic_event(
        &mut self,
        value: Value,
        events: &mut Vec<ProviderStreamEvent>,
    ) -> Result<(), AiError> {
        let object = value.as_object().ok_or(AiError::InvalidResponse)?;
        let kind = object
            .get("type")
            .and_then(Value::as_str)
            .ok_or(AiError::InvalidResponse)?;
        if kind == "ping" {
            return Ok(());
        }
        if !self.message_started {
            if kind != "message_start" {
                return Err(AiError::InvalidResponse);
            }
            let message = object
                .get("message")
                .and_then(Value::as_object)
                .ok_or(AiError::InvalidResponse)?;
            if message.get("role").is_some_and(|role| role != "assistant") {
                return Err(AiError::InvalidResponse);
            }
            if let Some(model) = message.get("model").and_then(Value::as_str) {
                self.set_model(model)?;
            }
            self.message_started = true;
            return Ok(());
        }
        if self.completion == Completion::Stopped && kind != "message_stop" {
            return Err(AiError::InvalidResponse);
        }
        match kind {
            "content_block_delta" => {
                let delta = object
                    .get("delta")
                    .and_then(Value::as_object)
                    .ok_or(AiError::InvalidResponse)?;
                match delta.get("type").and_then(Value::as_str) {
                    Some("text_delta") => self.push_text(
                        delta
                            .get("text")
                            .and_then(Value::as_str)
                            .ok_or(AiError::InvalidResponse)?,
                        events,
                    )?,
                    Some("thinking_delta" | "signature_delta") => {}
                    _ => return Err(AiError::InvalidResponse),
                }
            }
            "content_block_start" => {
                if !matches!(
                    value.pointer("/content_block/type").and_then(Value::as_str),
                    Some("text" | "thinking" | "redacted_thinking")
                ) {
                    return Err(AiError::InvalidResponse);
                }
            }
            "content_block_stop" => {}
            "message_delta" => {
                if let Some(reason) = value
                    .pointer("/delta/stop_reason")
                    .filter(|value| !value.is_null())
                {
                    if reason != "end_turn" {
                        return Err(AiError::InvalidResponse);
                    }
                    self.completion = Completion::Stopped;
                }
            }
            "message_stop" if self.completion == Completion::Stopped => {
                self.mark_terminal(events)?
            }
            _ => return Err(AiError::InvalidResponse),
        }
        Ok(())
    }

    fn set_model(&mut self, model: &str) -> Result<(), AiError> {
        if !valid_model(model) || self.has_secret(model) {
            return Err(AiError::InvalidResponse);
        }
        self.model = Some(model.to_owned());
        Ok(())
    }

    fn push_text(
        &mut self,
        text: &str,
        events: &mut Vec<ProviderStreamEvent>,
    ) -> Result<(), AiError> {
        if text.is_empty() {
            return Ok(());
        }
        if text.len() > self.max_bytes.saturating_sub(self.answer.len()) {
            return Err(AiError::ResponseTooLarge);
        }
        let mut held = 0;
        for secret in &mut self.secrets {
            if secret.scan(text) {
                return Err(AiError::CredentialInContext);
            }
            held = held.max(secret.pending_len());
        }
        self.answer.push_str(text);
        self.emit_to(self.answer.len() - held, false, events)
    }

    fn emit_to(
        &mut self,
        end: usize,
        last: bool,
        events: &mut Vec<ProviderStreamEvent>,
    ) -> Result<(), AiError> {
        let safe = self
            .answer
            .get(self.sent_bytes..end)
            .ok_or(AiError::InvalidResponse)?;
        let delta = self.lines.feed(safe, None, last);
        self.sent_bytes = end;
        if !delta.is_empty() {
            if delta.len() > self.max_bytes.saturating_sub(self.shown_bytes) {
                return Err(AiError::ResponseTooLarge);
            }
            self.shown_bytes += delta.len();
            events.push(ProviderStreamEvent::Delta(delta));
        }
        Ok(())
    }

    fn mark_terminal(&mut self, events: &mut Vec<ProviderStreamEvent>) -> Result<(), AiError> {
        if self.answer.trim().is_empty() {
            return Err(AiError::EmptyReply);
        }
        self.emit_to(self.answer.len(), true, events)?;
        self.completion = Completion::Completed;
        events.push(ProviderStreamEvent::Completed {
            model: self.model.clone(),
        });
        Ok(())
    }

    fn has_secret(&self, value: &str) -> bool {
        self.secrets
            .iter()
            .any(|secret| value.contains(secret.secret.as_str()))
    }
}
