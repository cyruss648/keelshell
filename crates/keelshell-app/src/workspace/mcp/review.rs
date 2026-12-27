use super::*;
use keelshell_session::{SessionError, sftp::ReviewedWriteError};

impl ActionOutput {
    // Bound decoded Unicode scalars before escaping. The longest escape in
    // the reviewed set is nine ASCII bytes (e.g. \u{e007f} for CANCEL TAG).
    pub(super) fn capture(text: &str) -> Self {
        let cutoff = text.char_indices().nth(4096).map(|(index, _)| index);
        Self {
            visible: visible_command(&text[..cutoff.unwrap_or(text.len())]),
            truncated: cutoff.is_some(),
            posix_rename_unavailable: false,
        }
    }
}

impl Workspace {
    pub(in crate::workspace) fn review_mcp_action(
        &mut self,
        id: uuid::Uuid,
        approve: bool,
        cx: &mut Context<Self>,
    ) {
        if self.retire_failed_mcp_listener(cx) || (approve && self.mcp.busy) {
            return;
        }
        if approve
            && self
                .mcp
                .actions
                .iter()
                .any(|action| matches!(action.state, ActionState::Running))
        {
            return;
        }
        let Some(index) = self
            .mcp
            .actions
            .iter()
            .position(|action| action.proposal.id() == id)
        else {
            return;
        };
        let current = self.mcp_target_current(self.mcp.actions[index].entity, cx);
        let action = &mut self.mcp.actions[index];
        if !matches!(action.state, ActionState::PendingReview) {
            return;
        }
        if Instant::now() >= action.deadline {
            action.state = ActionState::Expired;
            cx.notify();
            return;
        }
        if action.lease.check().is_err() || !current {
            action.state = ActionState::Cancelled;
            cx.notify();
            return;
        }
        if !approve {
            action.state = ActionState::Rejected;
            cx.notify();
            return;
        }
        let Some(session) = self
            .remote_sessions
            .get(&action.entity)
            .filter(|session| action.session.same_connection(session))
            .cloned()
        else {
            action.state = ActionState::Cancelled;
            cx.notify();
            return;
        };
        // Consume exactly once on the UI thread before any network execution.
        // External MCP methods can neither approve this path nor modify bytes.
        action.state = ActionState::Running;
        self.mcp.reviewing = None;
        let proposal = match &action.proposal {
            ReviewedProposal::Command(proposal) => Execution::Command(proposal.command.clone()),
            ReviewedProposal::File {
                proposal, baseline, ..
            } => Execution::File {
                baseline: baseline.clone(),
                replacement: proposal.replacement.clone(),
            },
        };
        let lease = action.lease.clone();
        let sender = self.mcp.result_sender.clone();
        self.mcp.workers.push(self.runtime.spawn(async move {
            if let Execution::File { baseline, replacement } = proposal {
                let (state, output) = tokio::select! {
                    biased;
                    _ = lease.revoked() => (ActionState::OutcomeUnknown, ActionOutput::default()),
                    result = tokio::time::timeout(Duration::from_secs(30), execute_file(session, baseline, replacement, &lease)) => result.unwrap_or_else(|_| (ActionState::OutcomeUnknown, ActionOutput::default())),
                };
                let _ = sender.send(Completion::Executed { id, state, output }).await;
                return;
            }
            let Execution::Command(command) = proposal else { return; };
            if lease.check().is_err() || session.is_closed() {
                let _ = sender.send(Completion::Executed { id, state: ActionState::OutcomeUnknown, output: ActionOutput::default() }).await;
                return;
            }
            let result = tokio::select! {
                biased;
                _ = lease.revoked() => Err(McpFailure::Revoked),
                result = tokio::time::timeout(Duration::from_secs(30), session.exec_limited(&command, 64 * 1024)) =>
                    result.map_err(|_| McpFailure::Timeout).and_then(|result| result.map_err(|_| McpFailure::BackendFailure)),
            };
            let (state, output) = match result {
                Ok(output) if lease.check().is_ok() => {
                    let state = match output.exit_status { Some(0) => ActionState::Succeeded, Some(_) => ActionState::Failed, None => ActionState::OutcomeUnknown };
                    let output = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
                    (state, ActionOutput::capture(&output))
                }
                Ok(_) | Err(_) => (ActionState::OutcomeUnknown, ActionOutput::default()),
            };
            let _ = sender.send(Completion::Executed { id, state, output }).await;
        }));
        cx.notify();
    }
}

enum Execution {
    Command(String),
    File {
        baseline: keelshell_session::sftp::RegularFileSnapshot,
        replacement: String,
    },
}

async fn execute_file(
    session: keelshell_session::SshSession,
    baseline: keelshell_session::sftp::RegularFileSnapshot,
    replacement: String,
    lease: &SessionAuthorization,
) -> (ActionState, ActionOutput) {
    if lease.check().is_err() || session.is_closed() {
        return (ActionState::OutcomeUnknown, ActionOutput::default());
    }
    // Setup and the initial read are still outside the writer. They can
    // fail without staging bytes and do not prove a capability mismatch.
    let Ok(sftp) = session.sftp().await else {
        return (ActionState::Failed, ActionOutput::default());
    };
    let result = async {
        let current = sftp
            .read_regular_snapshot(&baseline.entry.path, 64 * 1024)
            .await;
        if !current.is_ok_and(|current| {
            current.content == baseline.content
                && current.entry.size == baseline.entry.size
                && current.entry.permissions == baseline.entry.permissions
                && current.entry.modified == baseline.entry.modified
        }) {
            return (ActionState::Failed, ActionOutput::default());
        }
        if lease.check().is_err() {
            return (ActionState::OutcomeUnknown, ActionOutput::default());
        }
        // Failure after mutation begins is conservatively unknown. The writer
        // never falls back from POSIX rename, truncates, or retries a proposal.
        let authorized = || lease.check().is_ok();
        match sftp
            .write_regular_reviewed_detailed(&baseline, replacement.as_bytes(), &authorized)
            .await
        {
            Ok(()) => {}
            Err(ReviewedWriteError::PosixRenameUnavailable) => {
                return (
                    ActionState::Failed,
                    ActionOutput {
                        posix_rename_unavailable: true,
                        ..ActionOutput::default()
                    },
                );
            }
            Err(ReviewedWriteError::Session(
                error @ (SessionError::MutationBusy | SessionError::MutationQuarantined),
            )) => {
                // Human proposal approval cannot release another mutation's
                // active ownership or unresolved-risk quarantine.
                return (
                    ActionState::Failed,
                    ActionOutput::capture(&error.to_string()),
                );
            }
            Err(_) => return (ActionState::OutcomeUnknown, ActionOutput::default()),
        }
        if lease.check().is_err() {
            return (ActionState::OutcomeUnknown, ActionOutput::default());
        }
        match sftp.read_regular(&baseline.entry.path, 64 * 1024).await {
            Ok(bytes) if bytes == replacement.as_bytes() => {
                (ActionState::Succeeded, ActionOutput::default())
            }
            _ => (ActionState::OutcomeUnknown, ActionOutput::default()),
        }
    }
    .await;
    let closed = sftp.close().await;
    if lease.check().is_err() || closed.is_err() {
        (ActionState::OutcomeUnknown, ActionOutput::default())
    } else {
        result
    }
}

pub(super) use crate::command_text::visible_command;

#[cfg(test)]
mod tests {
    use super::{ActionOutput, visible_command};

    #[test]
    fn output_limit_counts_characters_and_never_guesses_from_a_literal_ellipsis() {
        let prefix = "中".repeat(4095);
        let complete = ActionOutput::capture(&format!("{prefix}…"));
        assert_eq!(complete.visible, format!("{prefix}…"));
        assert!(!complete.truncated);

        for (last, expected) in [
            ("…", "…"),
            ("\u{1b}", r"\u{001b}"),
            ("😀", "😀"),
            ("\u{e007f}", r"\u{e007f}"),
            ("\r", r"\u{000d}"),
        ] {
            let mut clipped = ActionOutput::capture(&format!("{prefix}{last}尾"));
            assert_eq!(clipped.visible, format!("{prefix}{expected}"));
            assert!(clipped.truncated);
            clipped.clear();
            assert!(clipped.visible.is_empty() && !clipped.truncated);
        }
        let control = ActionOutput::capture("\u{1b}[31m\\u{001b}\t");
        assert_eq!(control.visible, r"\u{001b}[31m\u{005c}u{001b}\u{0009}");
        assert!(!control.truncated);

        for (raw, escaped, width) in [("\t", r"\u{0009}", 8), ("\u{e007f}", r"\u{e007f}", 9)] {
            let maximum = ActionOutput::capture(&raw.repeat(4096));
            assert_eq!(maximum.visible, escaped.repeat(4096));
            assert_eq!(maximum.visible.len(), 4096 * width);
            assert!(!maximum.truncated);
            let longer = ActionOutput::capture(&raw.repeat(4097));
            assert_eq!(longer.visible, maximum.visible);
            assert!(longer.truncated);
        }
    }

    #[test]
    fn review_exposes_hidden_controls_without_changing_ordinary_multiline_text() {
        assert_eq!(
            visible_command("printf '中文'\nprintf 'two'"),
            "printf '中文'\nprintf 'two'"
        );
        assert_eq!(
            visible_command("echo\u{202e}x\u{1b}\t"),
            "echo\\u{202e}x\\u{001b}\\u{0009}"
        );
        assert_eq!(visible_command("e\u{061c}\u{2060}"), "e\\u{061c}\\u{2060}");
    }
}
