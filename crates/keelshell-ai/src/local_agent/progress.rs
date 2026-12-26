//! Bounded observations; they never authorize actions or represent a reply.

use std::sync::{
    Mutex,
    atomic::{AtomicU8, Ordering},
    mpsc::{self, Receiver, SyncSender, TryRecvError},
};

use super::{LocalAgentError, LocalAskDiagnostics, diagnostics::DiagnosticSink};
use zeroize::Zeroizing;

/// A bounded, display-only fragment of the untrusted assistant answer.
///
/// This event carries no command, target, tool or execution authority. The UI
/// may render it as a suggestion while the final `LocalAgentReply` remains the
/// only complete result eligible for review.
#[derive(Clone, PartialEq, Eq)]
pub enum LocalAskTextEvent {
    /// Newly available assistant text in protocol order.
    Delta(String),
}

impl std::fmt::Debug for LocalAskTextEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Delta(text) => f.debug_tuple("Delta").field(&text.len()).finish(),
        }
    }
}

/// An observed fact from one local Ask invocation, without supplier text or secrets.
///
/// Input delivery and protocol reads run concurrently. These facts are not a
/// percentage or a total ordering, and a later fact does not imply earlier ones
/// were observed. Only the final Ask result can confirm successful completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LocalAskStage {
    /// A fresh owned temporary workspace and isolated configuration were created.
    WorkspaceReady,
    /// The request entered its fresh version and capability admission checks.
    CheckingCli,
    /// Both version and effective capabilities passed the supported Ask policy.
    CliAdmitted,
    /// The isolated inference child was actually spawned.
    ProcessStarted,
    /// The complete reviewed stdin and terminating newline were written and closed.
    /// This does not prove the supplier or inference service consumed the input.
    InputDelivered,
    /// The adapter validated the supported Ask protocol's start receipt.
    ProtocolStarted,
    /// The adapter validated a supported protocol end receipt.
    /// Later output, exit or cleanup can still fail; this is not a successful reply.
    ProtocolCompleted,
    /// The request entered owned process or scratch cleanup, without confirming it.
    Finalizing,
}

impl LocalAskStage {
    /// The eight possible observations; this order is for presentation only.
    pub const ALL: [Self; 8] = [
        Self::WorkspaceReady,
        Self::CheckingCli,
        Self::CliAdmitted,
        Self::ProcessStarted,
        Self::InputDelivered,
        Self::ProtocolStarted,
        Self::ProtocolCompleted,
        Self::Finalizing,
    ];
}

/// A single-invocation progress producer consumed by `ask_with_progress`.
///
/// It emits each static fact at most once through nonblocking `try_send`. A
/// stopped, slow or dropped consumer cannot block pipe drainage or cleanup.
/// Static facts and diagnostics contain no supplier data. Only the opt-in text
/// channel carries untrusted answer previews. The final reply supersedes them,
/// including when a later marker causes a complete line to be redacted.
pub struct LocalAskProgress {
    sender: SyncSender<LocalAskStage>,
    text_sender: Option<SyncSender<LocalAskTextEvent>>,
    text_filter: Option<Mutex<TextFilter>>,
    observed: AtomicU8,
    diagnostics: DiagnosticSink,
}

impl LocalAskProgress {
    /// Create an inert observation channel without processes, files or network I/O.
    ///
    /// Sixteen slots exceed the eight possible once-only facts, so an unread
    /// receiver cannot fill the channel during a supported invocation. The
    /// producer is intentionally not cloneable or reusable between requests.
    pub fn channel() -> (Self, LocalAskProgressReceiver) {
        let (sender, receiver) = mpsc::sync_channel(16);
        (
            Self {
                sender,
                text_sender: None,
                text_filter: None,
                observed: AtomicU8::new(0),
                diagnostics: DiagnosticSink::default(),
            },
            LocalAskProgressReceiver {
                receiver,
                text_receiver: None,
            },
        )
    }

    /// Create lifecycle and bounded incremental-text channels for one request.
    ///
    /// The text receiver must be drained by the request owner. If it falls
    /// behind, the producer fails closed with [`LocalAgentError::ProgressBackpressure`]
    /// instead of silently dropping answer fragments.
    pub fn channel_with_events() -> (Self, LocalAskProgressReceiver) {
        let (mut progress, mut receiver) = Self::channel();
        let (text_sender, text_receiver) = mpsc::sync_channel(16);
        progress.text_sender = Some(text_sender);
        receiver.text_receiver = Some(text_receiver);
        (progress, receiver)
    }

    /// Attach optional diagnostics for this exact request, consuming the producer.
    ///
    /// No work is started. `ask_with_progress` consumes this progress producer,
    /// preventing diagnostics from being reused by another request. Dropping
    /// either receiver has no effect on request results or the other channel.
    ///
    /// ```
    /// use keelshell_ai::{LocalAskDiagnostics, LocalAskProgress};
    /// let (diagnostics, diagnostic_receiver) = LocalAskDiagnostics::channel();
    /// let (progress, stage_receiver) = LocalAskProgress::channel();
    /// let progress = progress.with_diagnostics(diagnostics);
    /// // Pass progress to the explicitly approved ask_with_progress invocation.
    /// assert!(diagnostic_receiver.try_recv().is_err());
    /// assert!(stage_receiver.try_recv().is_err());
    /// ```
    ///
    /// ```compile_fail
    /// use keelshell_ai::{LocalAskDiagnostics, LocalAskProgress};
    /// let (diagnostics, _) = LocalAskDiagnostics::channel();
    /// let (first, _) = LocalAskProgress::channel();
    /// let (second, _) = LocalAskProgress::channel();
    /// let first = first.with_diagnostics(diagnostics);
    /// let second = second.with_diagnostics(diagnostics);
    /// ```
    pub fn with_diagnostics(mut self, diagnostics: LocalAskDiagnostics) -> Self {
        self.diagnostics = diagnostics.into_sink();
        self
    }

    pub(super) fn diagnostics(&self) -> &DiagnosticSink {
        &self.diagnostics
    }

    pub(super) fn observe(&self, stage: LocalAskStage) {
        let bit = 1_u8 << stage as u8;
        if self.observed.fetch_or(bit, Ordering::Relaxed) & bit == 0 {
            // Observations are optional. In particular, a closed UI receiver
            // cannot turn a valid request into an error or delay cancellation.
            let _ = self.sender.try_send(stage);
        }
    }

    pub(super) fn observe_delta(&self, text: String) -> Result<(), LocalAgentError> {
        self.send_text(Some(text))
    }

    pub(super) fn wants_text(&self) -> bool {
        self.text_sender.is_some()
    }

    pub(super) fn set_text_secrets(&mut self, secret: &str, others: &[&str], budget: usize) {
        if self.wants_text() && !secret.is_empty() {
            self.text_filter = Some(Mutex::new(TextFilter::new(secret, others, budget)));
        }
    }

    pub(super) fn flush_delta(&self) -> Result<(), LocalAgentError> {
        self.send_text(None)
    }

    fn send_text(&self, text: Option<String>) -> Result<(), LocalAgentError> {
        let Some(sender) = &self.text_sender else {
            return Ok(());
        };
        let text = if let Some(filter) = &self.text_filter {
            let mut filter = filter
                .lock()
                .map_err(|_| LocalAgentError::ProgressBackpressure)?;
            let text = text.map(Zeroizing::new);
            filter.feed(text.as_ref().map(|text| text.as_str()))?
        } else {
            text.unwrap_or_default()
        };
        if text.is_empty() {
            return Ok(());
        }
        match sender.try_send(LocalAskTextEvent::Delta(text)) {
            Ok(()) | Err(mpsc::TrySendError::Disconnected(_)) => Ok(()),
            Err(mpsc::TrySendError::Full(_)) => Err(LocalAgentError::ProgressBackpressure),
        }
    }
}

struct TextFilter {
    guard: crate::PreviewRedactor,
    remaining: usize,
}

impl TextFilter {
    fn new(secret: &str, others: &[&str], budget: usize) -> Self {
        let mut secrets = others.to_vec();
        secrets.push(secret);
        Self {
            guard: crate::PreviewRedactor::new(&secrets),
            remaining: budget,
        }
    }

    fn feed(&mut self, delta: Option<&str>) -> Result<String, LocalAgentError> {
        let safe = self
            .guard
            .feed(delta.unwrap_or_default(), delta.is_none(), self.remaining)
            .ok_or(LocalAgentError::OutputTooLarge)?;
        self.remaining -= safe.len();
        Ok(safe)
    }
}

/// A bounded, nonblocking receiver owned by the caller's exact request.
///
/// Dropping it discards observations but does not cancel the Ask invocation.
/// The caller still owns its [`crate::RequestCancellation`] token and final result.
pub struct LocalAskProgressReceiver {
    receiver: Receiver<LocalAskStage>,
    text_receiver: Option<Receiver<LocalAskTextEvent>>,
}

impl LocalAskProgressReceiver {
    /// Read one observed fact immediately, without registering a foreign executor waker.
    pub fn try_recv(&self) -> Result<LocalAskStage, TryRecvError> {
        self.receiver.try_recv()
    }

    /// Read one bounded, display-only answer fragment without blocking.
    pub fn try_recv_text(&self) -> Result<LocalAskTextEvent, TryRecvError> {
        self.text_receiver
            .as_ref()
            .map_or(Err(TryRecvError::Empty), Receiver::try_recv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redact::MASK;

    #[test]
    fn unread_channel_is_bounded_by_once_only_static_facts() {
        let (progress, receiver) = LocalAskProgress::channel();
        for _ in 0..1024 {
            for stage in LocalAskStage::ALL {
                progress.observe(stage);
            }
        }
        let facts: Vec<_> = std::iter::from_fn(|| receiver.try_recv().ok()).collect();
        assert_eq!(facts, LocalAskStage::ALL);
        assert_eq!(receiver.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn closed_receiver_never_blocks_observations() {
        let (progress, receiver) = LocalAskProgress::channel();
        drop(receiver);
        for stage in LocalAskStage::ALL {
            progress.observe(stage);
        }
    }

    #[test]
    fn stages_and_diagnostics_remain_independent_when_one_receiver_is_dropped() {
        let (diagnostics, receiver) = LocalAskDiagnostics::channel();
        let (progress, stages) = LocalAskProgress::channel();
        let progress = progress.with_diagnostics(diagnostics);
        drop(stages);
        progress.observe(LocalAskStage::Finalizing);
        progress.diagnostics().close_result(&Ok(()));
        assert_eq!(
            receiver.try_recv(),
            Ok(super::super::LocalAskDiagnostic::CloseResult { result: Ok(()) })
        );

        let (diagnostics, receiver) = LocalAskDiagnostics::channel();
        let (progress, stages) = LocalAskProgress::channel();
        let progress = progress.with_diagnostics(diagnostics);
        drop(receiver);
        progress.diagnostics().close_result(&Ok(()));
        progress.observe(LocalAskStage::Finalizing);
        assert_eq!(stages.try_recv(), Ok(LocalAskStage::Finalizing));
    }

    #[test]
    fn bounded_text_events_preserve_order_and_fail_closed_on_backpressure() {
        let (progress, receiver) = LocalAskProgress::channel_with_events();
        assert_eq!(progress.observe_delta("first".to_owned()), Ok(()));
        assert_eq!(progress.observe_delta("second".to_owned()), Ok(()));
        assert_eq!(
            receiver.try_recv_text(),
            Ok(LocalAskTextEvent::Delta("first".to_owned()))
        );
        assert_eq!(
            receiver.try_recv_text(),
            Ok(LocalAskTextEvent::Delta("second".to_owned()))
        );
        for index in 0..16 {
            assert_eq!(progress.observe_delta(index.to_string()), Ok(()));
        }
        assert_eq!(
            progress.observe_delta("overflow".to_owned()),
            Err(LocalAgentError::ProgressBackpressure)
        );
    }

    #[test]
    fn legacy_channel_does_not_accumulate_text_events() {
        let (mut progress, receiver) = LocalAskProgress::channel();
        assert!(!progress.wants_text());
        progress.set_text_secrets("fixture", &[], 1024 * 1024);
        assert!(progress.text_filter.is_none());
        assert_eq!(
            progress.observe_delta("ignored without event mode".to_owned()),
            Ok(())
        );
        assert_eq!(receiver.try_recv_text(), Err(TryRecvError::Empty));
    }

    fn with_secret(secret: &str) -> (LocalAskProgress, LocalAskProgressReceiver) {
        let (mut progress, receiver) = LocalAskProgress::channel_with_events();
        assert!(progress.wants_text());
        progress.set_text_secrets(secret, &[], 1024 * 1024);
        (progress, receiver)
    }

    fn take_text(receiver: &LocalAskProgressReceiver) -> String {
        let mut text = String::new();
        while let Ok(LocalAskTextEvent::Delta(delta)) = receiver.try_recv_text() {
            assert!(!delta.is_empty());
            text.push_str(&delta);
        }
        text
    }

    #[test]
    fn text_events_redact_the_bound_ephemeral_credential() -> Result<(), LocalAgentError> {
        let (progress, receiver) = with_secret("fixture-secret");
        progress.observe_delta("prefix fixture-secret suffix".into())?;
        // The last three letters of "suffix" could start another "fixture".
        assert_eq!(take_text(&receiver), "prefix [REDACTED] suf");
        progress.flush_delta()?;
        assert_eq!(take_text(&receiver), "fix");
        assert_eq!(receiver.try_recv_text(), Err(TryRecvError::Empty));
        Ok(())
    }

    #[test]
    fn only_the_live_credential_prefix_waits_for_more_text() -> Result<(), LocalAgentError> {
        let (progress, receiver) = with_secret("fixture-secret");
        for (input, expected) in [
            ("你", "你"),
            ("好🦀", "好🦀"),
            (" a fi", " a "),
            ("xture", ""),
            ("", ""),
            ("-se", ""),
            ("cret!", "[REDACTED]!"),
            ("fix", ""),
            ("Xf", "fixX"),
        ] {
            progress.observe_delta(input.to_owned())?;
            assert_eq!(take_text(&receiver), expected);
        }
        progress.flush_delta()?;
        assert_eq!(take_text(&receiver), "f");
        progress.flush_delta()?;
        assert_eq!(receiver.try_recv_text(), Err(TryRecvError::Empty));
        Ok(())
    }

    #[test]
    fn every_pair_of_utf8_frame_boundaries_agrees_with_final_redaction()
    -> Result<(), LocalAgentError> {
        for (secret, value) in [
            ("a", "abacaa"),
            ("密", "中密号密"),
            ("aba", "ababaababaa"),
            ("aaaab", "aaaaaabaaaaaba"),
            ("密🔐密", "🦀密🔐密🔐密密🔐密密🔐"),
            ("e\u{301}!", "e\u{301}!é!e\u{301}"),
            ("ab", "你🦀多文字"),
            ("fixture", "hi fixture!\nfixture..fi"),
            ("sk-fixture-only", "sk-fixture-only\nsafe"),
            ("sk-fixture-only", "prefixsk-fixture-onlysuffix"),
            ("ghp_fixture_only", "ghp_fixture_only\nagain"),
        ] {
            let expected = crate::Redactor::new(&[secret]).redact(value).0;
            let boundaries = value
                .char_indices()
                .map(|(i, _)| i)
                .chain([value.len()])
                .collect::<Vec<_>>();
            for &first in &boundaries {
                for &second in boundaries.iter().filter(|&&i| i >= first) {
                    let (progress, receiver) = with_secret(secret);
                    let mut shown = String::new();
                    for chunk in [&value[..first], &value[first..second], &value[second..]] {
                        progress.observe_delta(chunk.to_owned())?;
                        shown.push_str(&take_text(&receiver));
                        assert!(expected.starts_with(&shown));
                        assert!(!shown.contains(secret));
                    }
                    progress.flush_delta()?;
                    shown.push_str(&take_text(&receiver));
                    assert_eq!(shown, expected);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn markers_split_over_frames_never_expose_later_credential_values()
    -> Result<(), LocalAgentError> {
        for chunks in [
            ["pass", "word", " = ", "hidden"],
            ["a", "uthori", "zation:", "hidden"],
            ["--pas", "sw", "d ", "hidden"],
            ["Bea", "re", "r\t", "hidden"],
            ["token", &" ".repeat(512), ":", "hidden"],
        ] {
            let (progress, receiver) = with_secret("unrelated");
            for chunk in chunks {
                progress.observe_delta(chunk.to_owned())?;
            }
            progress.observe_delta(" and hidden\nsafe".into())?;
            progress.flush_delta()?;
            let preview = take_text(&receiver);
            assert!(!preview.contains("hidden"));
            assert!(preview.ends_with("[REDACTED]\nsafe"));
        }
        Ok(())
    }

    #[test]
    fn clipped_marker_context_preserves_ordinary_words_and_spacing() -> Result<(), LocalAgentError>
    {
        for (first, last) in [
            (format!("ask-{}", "q".repeat(29)), "!"),
            (format!("ask-{}", "q".repeat(28)), "!"),
            ("api  ".to_owned(), "key=ordinary"),
            ("中ask-progress".to_owned(), "-review-canary"),
        ] {
            let (progress, receiver) = with_secret("fixture-only");
            let text = format!("{first}{last}");
            progress.observe_delta(first)?;
            progress.observe_delta(last.into())?;
            progress.flush_delta()?;
            assert_eq!(take_text(&receiver), text);
        }
        Ok(())
    }

    #[test]
    fn whole_line_and_private_key_redaction_follow_the_final_reply() -> Result<(), LocalAgentError>
    {
        for chunks in [
            ["password=", "private-value\n", "visible"],
            ["token: abc", "xyz\nnext line", " again"],
            [
                "-----BEGIN RSA ",
                "PRIVATE KEY-----\nkey-material\n",
                "-----END RSA PRIVATE KEY-----\nend",
            ],
            [
                "-----BEGIN PRIVATE KEY-----\n",
                "key-material",
                "more-material",
            ],
            ["a", "sk-progress-", "review-canary"],
        ] {
            let (progress, receiver) = with_secret("fixture-only");
            for chunk in chunks {
                progress.observe_delta(chunk.to_owned())?;
            }
            progress.flush_delta()?;
            let expected = crate::Redactor::new(&["fixture-only"])
                .redact(&chunks.concat())
                .0;
            assert_eq!(take_text(&receiver), expected);
        }
        Ok(())
    }

    #[test]
    fn private_key_header_split_on_an_already_masked_line_cannot_unmask_its_body()
    -> Result<(), LocalAgentError> {
        let (progress, receiver) = with_secret("fixture-only");
        for part in [
            "password=hidden ---",
            "--BEGIN PRIVATE KEY-----\n",
            "key-material\n",
            "-----END PRIVATE KEY-----\nsafe",
        ] {
            progress.observe_delta(part.into())?;
        }
        progress.flush_delta()?;
        assert_eq!(take_text(&receiver), "[REDACTED]\nsafe");
        Ok(())
    }

    #[test]
    fn closed_text_receivers_and_full_channels_do_not_block_finalization()
    -> Result<(), LocalAgentError> {
        let (progress, receiver) = with_secret("fixture");
        drop(receiver);
        for _ in 0..32 {
            progress.observe_delta("safef".into())?;
        }
        progress.flush_delta()?;

        let (progress, receiver) = with_secret("fixture");
        for _ in 0..16 {
            progress.observe_delta("safe".into())?;
        }
        progress.observe_delta("fix".into())?;
        assert_eq!(
            progress.flush_delta(),
            Err(LocalAgentError::ProgressBackpressure)
        );
        progress.observe(LocalAskStage::Finalizing);
        assert_eq!(receiver.try_recv(), Ok(LocalAskStage::Finalizing));
        assert_eq!(take_text(&receiver), "safe".repeat(16));
        Ok(())
    }

    #[test]
    fn long_repeated_prefixes_and_unterminated_lines_keep_only_bounded_state()
    -> Result<(), LocalAgentError> {
        let secret = format!("{}b", "a".repeat(8191));
        let mut filter = TextFilter::new(&secret, &[], 1024 * 1024);
        assert_eq!(filter.feed(Some(&"a".repeat(8191)))?, "");
        for _ in 0..1024 {
            assert_eq!(filter.feed(Some("a"))?, "a");
        }
        let (held, tail) = filter.guard.pending_bytes();
        assert_eq!(held, 8191);
        assert!(tail <= 32);
        assert_eq!(filter.feed(Some("b"))?, MASK);
        assert_eq!(filter.feed(None)?, "");
        Ok(())
    }

    #[test]
    fn approved_other_credentials_never_cross_the_event_boundary() -> Result<(), LocalAgentError> {
        let (mut progress, receiver) = LocalAskProgress::channel_with_events();
        progress.set_text_secrets("active", &["other-value", "密🔑", "draft"], 1024);
        for (input, shown) in [
            ("prefix other-", "prefix "),
            ("value 密", "[REDACTED] "),
            ("🔑 act", "[REDACTED] "),
            ("ive dra", "[REDACTED] "),
        ] {
            progress.observe_delta(input.into())?;
            assert_eq!(take_text(&receiver), shown);
        }
        progress.flush_delta()?;
        assert_eq!(take_text(&receiver), "dra");
        let (mut limited, queue) = LocalAskProgress::channel_with_events();
        limited.set_text_secrets("active", &["other"], MASK.len());
        limited.observe_delta("other".into())?;
        assert_eq!(take_text(&queue), MASK);
        assert_eq!(
            limited.observe_delta("!".into()),
            Err(LocalAgentError::OutputTooLarge)
        );
        assert!(take_text(&queue).is_empty());
        Ok(())
    }

    #[test]
    fn active_and_retained_secrets_share_longest_first_matching() -> Result<(), LocalAgentError> {
        for (active, retained, tail) in [
            ("stream", "stream-secret", "-secret!"),
            ("中文", "中文🔑值", "🔑值!"),
        ] {
            let (mut progress, receiver) = LocalAskProgress::channel_with_events();
            progress.set_text_secrets(active, &[retained], 1024);
            progress.observe_delta(active.to_owned())?;
            assert!(take_text(&receiver).is_empty());
            progress.observe_delta(tail.to_owned())?;
            progress.flush_delta()?;
            assert_eq!(take_text(&receiver), "[REDACTED]!");
        }
        Ok(())
    }

    #[test]
    fn heuristic_token_payload_waits_for_classification_across_all_boundaries()
    -> Result<(), LocalAgentError> {
        for prefix in [
            "sk-",
            "ghp_",
            "github_pat_",
            "xoxb-",
            "xoxp-",
            "AKIA",
            "ASIA",
        ] {
            let candidate = format!("{prefix}abcdefg");
            for i in 0..=candidate.len() {
                let (progress, receiver) = with_secret("fixture");
                let mut shown = String::new();
                for part in [&candidate[..i], &candidate[i..]] {
                    progress.observe_delta(part.to_owned())?;
                    shown.push_str(&take_text(&receiver));
                    assert!(
                        prefix.starts_with(&shown),
                        "payload exposed at {prefix} {i}"
                    );
                }
                progress.observe_delta("hijk\nsafe".to_owned())?;
                progress.flush_delta()?;
                shown.push_str(&take_text(&receiver));
                assert!(!shown.contains("abc"));
                assert!(shown.ends_with("[REDACTED]\nsafe"));
            }
            for ending in ["", "!", "\nnext", " 中文"] {
                let (progress, receiver) = with_secret("fixture");
                progress.observe_delta(candidate.clone())?;
                progress.observe_delta(ending.into())?;
                progress.flush_delta()?;
                assert_eq!(take_text(&receiver), format!("{candidate}{ending}"));
            }
        }
        Ok(())
    }

    #[test]
    fn debug_omits_supplier_text() {
        let event = LocalAskTextEvent::Delta("private answer".to_owned());
        assert!(!format!("{event:?}").contains("private answer"));
    }
}
