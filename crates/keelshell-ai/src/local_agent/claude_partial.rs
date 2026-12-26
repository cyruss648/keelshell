//! Additional checks for Claude Code's negotiated partial-message protocol.
//! The content-block wire and the assistant snapshot must describe the same
//! message. Only the text deltas are displayed, never a second snapshot copy.

use serde_json::Value;

use super::{
    LocalAgentError,
    protocol::{nonempty_string, string},
};
use LocalAgentError::{InvalidProtocol, UnexpectedOperation};

#[derive(Clone, Copy)]
enum Block {
    Text { from: usize },
    Thinking,
    RedactedThinking,
}

#[derive(Default)]
pub(super) struct ClaudePartial {
    message: Option<String>,
    index: u64,
    block: Option<Block>,
    snapshot: bool,
    has_text: bool,
    ending: bool,
    stopped: bool,
}

impl ClaudePartial {
    pub(super) fn event<'a>(
        &mut self,
        frame: &'a Value,
        answer_len: usize,
    ) -> Result<Option<&'a str>, LocalAgentError> {
        if frame.get("parent_tool_use_id") != Some(&Value::Null) {
            return Err(UnexpectedOperation);
        }
        let event = frame.get("event").ok_or(InvalidProtocol)?;
        let kind = string(event, "type")?;
        if self.stopped || (self.ending && kind != "message_stop") {
            return Err(InvalidProtocol);
        }
        if self.message.is_none() {
            if kind != "message_start" {
                return Err(InvalidProtocol);
            }
            let message = event.get("message").ok_or(InvalidProtocol)?;
            let id = nonempty_string(message, "id")?;
            if string(message, "type")? != "message"
                || string(message, "role")? != "assistant"
                || !message
                    .get("content")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty)
            {
                return Err(InvalidProtocol);
            }
            self.message = Some(id.to_owned());
            return Ok(None);
        }
        if kind.starts_with("content_block_")
            && event.get("index").and_then(Value::as_u64) != Some(self.index)
        {
            return Err(InvalidProtocol);
        }
        match kind {
            "content_block_start" if self.block.is_none() => {
                let block = event.get("content_block").ok_or(InvalidProtocol)?;
                self.block = Some(match string(block, "type")? {
                    "text" if string(block, "text")?.is_empty() => Block::Text { from: answer_len },
                    "thinking" => Block::Thinking,
                    "redacted_thinking" => Block::RedactedThinking,
                    _ => return Err(UnexpectedOperation),
                });
                self.snapshot = false;
            }
            "content_block_delta" if !self.snapshot => {
                let delta = event.get("delta").ok_or(InvalidProtocol)?;
                match (self.block.ok_or(InvalidProtocol)?, string(delta, "type")?) {
                    (Block::Text { .. }, "text_delta") => return Ok(Some(string(delta, "text")?)),
                    (Block::Thinking, "thinking_delta") => {
                        string(delta, "thinking")?;
                    }
                    (Block::Thinking, "signature_delta") => {
                        string(delta, "signature")?;
                    }
                    _ => return Err(UnexpectedOperation),
                }
            }
            "content_block_stop" if self.block.is_some() && self.snapshot => {
                self.index += 1;
                self.block = None;
            }
            "message_delta" if self.block.is_none() && self.has_text => {
                let delta = event.get("delta").ok_or(InvalidProtocol)?;
                if string(delta, "stop_reason")? != "end_turn" {
                    return Err(UnexpectedOperation);
                }
                self.ending = true;
            }
            "message_stop" if self.ending => self.stopped = true,
            _ => return Err(InvalidProtocol),
        }
        Ok(None)
    }

    pub(super) fn snapshot(
        &mut self,
        id: &str,
        content: &[Value],
        answer: &str,
    ) -> Result<(), LocalAgentError> {
        if self.snapshot || self.message.as_deref() != Some(id) {
            return Err(InvalidProtocol);
        }
        // The installed CLI emits exactly one assistant snapshot for the
        // active block immediately before its content_block_stop event.
        let [block] = content else {
            return Err(InvalidProtocol);
        };
        match (self.block.ok_or(InvalidProtocol)?, string(block, "type")?) {
            (Block::Text { from }, "text") => {
                if answer.get(from..) != Some(string(block, "text")?) {
                    return Err(InvalidProtocol);
                }
                self.has_text = true;
            }
            (Block::Thinking, "thinking") | (Block::RedactedThinking, "redacted_thinking") => {}
            _ => return Err(UnexpectedOperation),
        }
        self.snapshot = true;
        Ok(())
    }

    pub(super) fn complete(&self) -> bool {
        self.stopped && self.has_text
    }
}
