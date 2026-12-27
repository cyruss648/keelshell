//! Explicit Ask-only CLI invocations with owned processes and bounded JSONL.
//!
//! Local CLIs still send context to an inference service. They are not an offline
//! model or a local terminal. Releases are not restricted by version number; each
//! invocation still checks strict version output, effective capabilities,
//! isolation policy and the supported wire protocol.

mod bootstrap;
mod claude_partial;
mod codex;
mod config;
mod diagnostics;
mod directory;
mod process;
mod progress;
mod protocol;

use std::{fmt, time::Instant};

use serde_json::Value;
use zeroize::Zeroizing;

use crate::{AiError, ContextDraft, ProviderConfig, ProviderProtocol, RedactionReport};

pub use bootstrap::run_local_agent_directory_launcher;
pub use config::{LocalAgentConfig, LocalAgentKind, LocalAgentLimits, LocalAgentVersion};
pub use diagnostics::{
    LocalAskDiagnostic, LocalAskDiagnostics, LocalAskDiagnosticsReceiver, LocalAskErrorKind,
    LocalAskOperation, LocalAskWorkerJoinKind,
};
pub use directory::{LocalAgentWorkingDirectory, ValidatedLocalAgentDirectory};
pub use process::{LocalAgentClient, LocalAgentProbe};
pub use progress::{LocalAskProgress, LocalAskProgressReceiver, LocalAskStage, LocalAskTextEvent};

/// CLI failures omit process output, user paths, context and credential values.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum LocalAgentError {
    /// The executable or scratch-directory configuration is invalid.
    #[error("Local agent requires an absolute executable and an existing scratch directory")]
    InvalidConfiguration,
    /// Windows batch launchers implicitly invoke a shell and are not accepted.
    #[error("Select the native CLI executable; batch and command launchers are unsupported")]
    UnsupportedExecutable,
    /// The configured inference URL is not an absolute HTTP or HTTPS URL.
    #[error(
        "Local agent inference endpoint must be HTTP or HTTPS without credentials, query or fragment"
    )]
    InvalidEndpoint,
    /// The request timeout or byte/frame limits exceed supported bounds.
    #[error("Local agent limits are outside the bounded supported range")]
    InvalidLimits,
    /// The CLI could not be spawned; no OS error text is exposed.
    #[error("Local agent executable could not be started")]
    SpawnFailed,
    /// Scratch data could not be created or removed.
    #[error("Local agent isolated scratch data could not be created or removed")]
    ScratchFailed,
    /// Selected directory metadata is not a bounded absolute native path.
    #[error("Local agent working directory must be a bounded absolute native path")]
    DirectoryInvalid,
    /// The explicitly selected directory no longer exists.
    #[error("Local agent working directory does not exist")]
    DirectoryMissing,
    /// A selected path component is a file or another non-directory object.
    #[error("Local agent working directory path contains a non-directory object")]
    DirectoryNotDirectory,
    /// A selected path or project-metadata entry is a symbolic link/reparse point.
    #[error("Local agent working directory or project metadata contains a symbolic link")]
    DirectorySymlink,
    /// Directory access was refused or filesystem identity could not be read.
    #[error("Local agent working directory cannot be accessed")]
    DirectoryUnavailable,
    /// A reviewed directory was moved, replaced or otherwise ceased to match.
    #[error("Local agent reviewed working directory changed; review again")]
    DirectoryChanged,
    /// Codex project metadata is malformed, special or outside its size bound.
    #[error("Local agent project metadata is invalid or outside its supported bound")]
    DirectoryMetadataInvalid,
    /// Codex project metadata appeared, disappeared or changed after review.
    #[error("Local agent reviewed project metadata changed; review again")]
    DirectoryMetadataChanged,
    /// A selected directory requires background validation and an exact preview.
    #[error("Local agent selected directory requires background validation and review")]
    DirectoryReviewRequired,
    /// Native directory anchoring cannot be enforced on this platform.
    #[error("Local agent working directory cannot be safely anchored on this platform")]
    DirectoryUnsupported,
    /// Background directory validation exceeded its separate bounded deadline.
    #[error("Local agent working directory validation timed out; authority is revoked")]
    DirectoryValidationTimedOut,
    /// The reviewed native CLI was moved, replaced or changed during admission.
    #[error("Local agent executable changed during admission; review again")]
    ExecutableChanged,
    /// The CLI did not report a strict three-component version.
    #[error("Local agent reported an invalid version format")]
    UnsupportedVersion,
    /// Required arguments or effective disabling flags are missing.
    #[error("Local agent cannot enforce the required Ask capability policy")]
    IsolationUnsupported,
    /// No explicit ephemeral inference credential was supplied.
    #[error("Local agent Ask requires an explicit ephemeral inference credential")]
    MissingCredential,
    /// The credential is malformed or appears in the approved context.
    #[error("Local agent credential is invalid or present in the approved context")]
    CredentialInContext,
    /// The immutable Ask review was not consumed within five minutes.
    #[error("Local agent Ask review expired; prepare and review the request again")]
    ReviewExpired,
    /// The local deadline expired. This does not cancel service-side inference.
    #[error("Local agent timed out locally; service processing may already have begun")]
    Timeout,
    /// Cancellation was requested. This does not prove service-side cancellation.
    #[error("Local agent cancelled locally; service processing may already have begun")]
    Cancelled,
    /// A pipe operation failed without exposing captured content.
    #[error("Local agent input or output pipe failed")]
    PipeFailed,
    /// Combined output, a JSONL line, answer or frame count exceeded its bound.
    #[error("Local agent output exceeded its configured bound")]
    OutputTooLarge,
    /// JSONL does not match the supported ordering or complete-answer contract.
    #[error("Local agent returned invalid or incomplete supported-protocol JSONL")]
    InvalidProtocol,
    /// A supposedly Ask-only stream advertises or attempts a tool or hook.
    #[error("Local agent advertised or attempted an operation outside Ask scope")]
    UnexpectedOperation,
    /// A structured service error occurred. Its arbitrary message is suppressed.
    #[error("Local agent reported an inference failure")]
    InferenceFailed,
    /// The incremental answer consumer fell behind the bounded event channel.
    #[error("Local agent incremental answer consumer fell behind")]
    ProgressBackpressure,
    /// The process ended unsuccessfully without a successful protocol receipt.
    #[error("Local agent exited unsuccessfully")]
    ProcessFailed,
    /// Killing or reaping the owned process containment did not complete.
    #[error("Local agent process cleanup could not be confirmed")]
    CleanupFailed,
    /// No complete non-whitespace assistant answer was returned.
    #[error("Local agent returned no complete textual answer")]
    EmptyReply,
    /// Explicit context preparation failed before any process was started.
    #[error("Local agent context could not be prepared: {0}")]
    Context(AiError),
}

/// An in-memory inference credential; it is never serialized or placed in argv.
///
/// This first adapter intentionally does not reuse CLI subscription logins.
/// Claude bare mode excludes OAuth and keychain reads; both CLIs receive only
/// this supplied API credential. The caller must resolve secret references in
/// its credential service rather than storing values in profile metadata.
pub struct LocalAgentCredential(Zeroizing<String>);

impl LocalAgentCredential {
    /// Take ownership of a nonempty credential without reading the environment.
    pub fn new(value: impl Into<String>) -> Result<Self, LocalAgentError> {
        let value = Zeroizing::new(value.into());
        if value.trim().is_empty() || value.len() > 8192 || value.chars().any(char::is_control) {
            return Err(LocalAgentError::MissingCredential);
        }
        Ok(Self(value))
    }
}

impl fmt::Debug for LocalAgentCredential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LocalAgentCredential(<redacted>)")
    }
}

/// An immutable exact stdin/context preview bound to executable and policy.
pub struct PreparedLocalAsk {
    config: LocalAgentConfig,
    stdin: Zeroizing<String>,
    launch_review: Zeroizing<String>,
    preview: Zeroizing<String>,
    report: RedactionReport,
    // These copies protect answer events, never authentication or stdin.
    // They expire with the exact approved request.
    response_secrets: Vec<Zeroizing<String>>,
    directory: Option<ValidatedLocalAgentDirectory>,
}

impl PreparedLocalAsk {
    /// Review the CLI settings, inference destination, requested restrictions and stdin.
    ///
    /// The CLI constructs the HTTP request and may add its own instructions and
    /// metadata. This review describes the inputs KeelShell supplies to the CLI.
    /// It may include selected private information. Do not log it.
    pub fn preview_json(&self) -> &str {
        &self.preview
    }

    /// The immutable launch settings and restrictions, excluding the input
    /// and the separate Codex instruction. Includes paths. Do not log it.
    pub fn launch_review_json(&self) -> &str {
        &self.launch_review
    }

    /// The exact UTF-8 input for the CLI. The writer appends a single LF.
    pub fn preview_stdin(&self) -> &str {
        &self.stdin
    }

    /// The fixed text-only instruction supplied through the Codex model catalog.
    ///
    /// This instruction is separate from [`Self::preview_stdin`]. A Claude Code
    /// review returns `None`. The choice is bound to the prepared configuration.
    pub fn codex_text_instructions(&self) -> Option<&'static str> {
        self.config.codex_text_instructions()
    }

    /// Literal/heuristic redaction and truncation statistics for the review.
    pub fn redaction_report(&self) -> RedactionReport {
        self.report
    }

    /// The immutable executable, service and permissions bound to this request.
    pub fn config(&self) -> &LocalAgentConfig {
        &self.config
    }

    /// Consume the exact review only after an explicit human send action.
    pub fn approve(self) -> ApprovedLocalAsk {
        ApprovedLocalAsk {
            prepared: self,
            approved_at: Instant::now(),
        }
    }
}

impl fmt::Debug for PreparedLocalAsk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedLocalAsk")
            .field("kind", &self.config.kind())
            .field("stdin_bytes", &self.stdin.len())
            .field("report", &self.report)
            .finish_non_exhaustive()
    }
}

/// A single-use, five-minute human approval of a complete immutable Ask request.
pub struct ApprovedLocalAsk {
    prepared: PreparedLocalAsk,
    approved_at: Instant,
}

/// A successful, complete assistant answer, distinct from reasoning and tool output.
pub struct LocalAgentReply {
    text: Zeroizing<String>,
    version: LocalAgentVersion,
    frames: usize,
}

impl LocalAgentReply {
    /// Complete assistant text. Treat any proposed command as untrusted text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The checked installed CLI version actually used for this invocation.
    pub fn version(&self) -> LocalAgentVersion {
        self.version
    }

    /// Validated protocol frame count, without retaining reasoning or diagnostics.
    pub fn frame_count(&self) -> usize {
        self.frames
    }
}

impl fmt::Debug for LocalAgentReply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalAgentReply")
            .field("answer_bytes", &self.text.len())
            .field("version", &self.version)
            .field("frames", &self.frames)
            .finish_non_exhaustive()
    }
}

impl LocalAgentConfig {
    /// Sanitize explicitly supplied context and create an immutable CLI Ask review.
    ///
    /// Uses the same conservative context admission as the HTTP adapters, then
    /// extracts only the instructions and selected user context. No HTTP request
    /// is created or sent and no CLI/configuration file is read by preparation.
    /// `byte_budget` must be 1–65536 bytes; show the preview and redaction report.
    ///
    /// ```
    /// use keelshell_ai::{ContextDraft, LocalAgentConfig, LocalAgentKind};
    /// # fn main() -> Result<(), keelshell_ai::LocalAgentError> {
    /// let root = std::env::temp_dir();
    /// let config = LocalAgentConfig::new(
    ///     LocalAgentKind::Codex, root.join("codex"), root, "selected-model",
    /// )?;
    /// let review = config.prepare(ContextDraft::new("Explain selected output"), &[], 8192)?;
    /// assert!(review.preview_stdin().contains("Explain selected output"));
    /// // Display review.preview_json(); an explicit send action consumes approve().
    /// # Ok(())
    /// # }
    /// ```
    pub fn prepare(
        &self,
        context: ContextDraft,
        secrets: &[&str],
        byte_budget: usize,
    ) -> Result<PreparedLocalAsk, LocalAgentError> {
        if self.working_directory != LocalAgentWorkingDirectory::Isolated {
            return Err(LocalAgentError::DirectoryReviewRequired);
        }
        self.prepare_inner(context, secrets, byte_budget, None)
    }

    /// Prepare an exact Ask preview after background directory validation.
    ///
    /// A selected path authorizes inspecting its project metadata, not sending
    /// its contents or activating tools/hooks/MCP. The preview displays selected
    /// and canonical paths and warns that directory metadata can reach the
    /// inference service. Only explicit stdin context is included; the runtime
    /// rechecks the retained directory authority after every admission wait.
    pub async fn prepare_checked(
        &self,
        context: ContextDraft,
        secrets: &[&str],
        byte_budget: usize,
        cancellation: &crate::RequestCancellation,
    ) -> Result<PreparedLocalAsk, LocalAgentError> {
        self.validate_context_metadata(secrets)?;
        let directory = self.validate_working_directory(cancellation).await?;
        if let Some(directory) = &directory {
            crate::RequestOptions::default()
                .with_context_secrets(secrets)
                .map_err(LocalAgentError::Context)?
                .validate_metadata_text(directory.canonical_path().to_string_lossy().as_ref())
                .map_err(LocalAgentError::Context)?;
        }
        let config = self.clone();
        #[cfg(unix)]
        let config = {
            let mut config = config;
            if directory.is_some() && config.directory_launcher.is_none() {
                // Resolve the current trusted application on a worker, never the UI.
                config.directory_launcher = Some(
                    crate::task_tracker::spawn_blocking(std::env::current_exe)
                        .await
                        .map_err(|_| LocalAgentError::DirectoryUnsupported)?
                        .map_err(|_| LocalAgentError::DirectoryUnsupported)?,
                );
            }
            config
        };
        config.prepare_inner(context, secrets, byte_budget, directory)
    }

    fn codex_text_instructions(&self) -> Option<&'static str> {
        match self.kind {
            LocalAgentKind::Codex => Some(codex::INSTRUCTIONS),
            LocalAgentKind::ClaudeCode => None,
        }
    }

    fn prepare_inner(
        &self,
        context: ContextDraft,
        secrets: &[&str],
        byte_budget: usize,
        directory: Option<ValidatedLocalAgentDirectory>,
    ) -> Result<PreparedLocalAsk, LocalAgentError> {
        self.validate_context_metadata(secrets)?;
        // Reuse the existing admission/redaction implementation. This formatter
        // never sends HTTP; its endpoint is not part of the CLI request or review.
        let formatter = ProviderConfig::new_with_protocol(
            "https://api.openai.com/v1/responses",
            &self.model,
            ProviderProtocol::Responses,
        )
        .map_err(LocalAgentError::Context)?;
        let sanitized = context
            .prepare(&formatter, secrets, byte_budget)
            .map_err(LocalAgentError::Context)?;
        let fields: Value = serde_json::from_str(sanitized.preview_json())
            .map_err(|_| LocalAgentError::InvalidProtocol)?;
        let input = serde_json::json!({
            "instructions": fields["instructions"],
            "selected_context": fields["input"],
        });
        let encode = |value: &Value| {
            serde_json::to_string_pretty(value)
                .map(Zeroizing::new)
                .map_err(|_| LocalAgentError::InvalidProtocol)
        };
        let stdin = encode(&input)?;
        let workspace = match &directory {
            None => serde_json::json!({
                "mode":"isolated",
                "description":"KeelShell creates a fresh empty temporary workspace.",
            }),
            Some(directory) => serde_json::json!({
                "mode":"selected",
                "selected_path":directory.selected_path(),
                "canonical_path":directory.canonical_path(),
                "directory_authority":"The CLI may inspect project metadata in this directory. This grants no permission to share file contents.",
                "inference_metadata":"The CLI may send the selected path and directory metadata to the inference service.",
                "context":"KeelShell supplies only the reviewed context on stdin. It does not append project instructions, skills or files.",
                "configuration":"KeelShell isolates the home, environment and temporary data. It grants no project hooks, MCP, tools or inherited credentials.",
            }),
        };
        let mut review = serde_json::json!({
            "kind": self.kind.label(),
            "executable": self.executable,
            "scratch_parent": self.scratch_parent,
            "workspace": workspace,
            "inference_endpoint": self.endpoint,
            "model": self.model,
            "review_scope": "KeelShell supplies the CLI settings and appends one LF to the UTF-8 stdin. The CLI builds the HTTP request and may add instructions and metadata.",
            "inference_network": "After approval the CLI is configured to send the reviewed context over the network to the inference service.",
            "mode": "KeelShell requests text-only answers without CLI tools, installed hooks, plugins, skills or MCP.",
            "credential": "KeelShell supplies an explicit ephemeral API credential (subscription login not reused).",
            "credential_environment_reference": self.credential_environment_reference,
            "timeout_ms": self.limits.timeout.as_millis(),
            "combined_output_bytes": self.limits.output_bytes,
            "jsonl_line_bytes": self.limits.line_bytes,
            "answer_bytes": self.limits.answer_bytes,
            "maximum_frames": self.limits.frames,
        });
        if self.kind == LocalAgentKind::Codex {
            let workspace = if directory.is_some() {
                "reviewed directory"
            } else {
                "isolated workspace"
            };
            review["codex_permissions"] = Value::from(format!(
                "KeelShell asks Codex to deny filesystem access by default, allow reads of minimal runtime paths and the {workspace}, and disable network access for commands. The CLI can still contact the inference service."
            ));
        } else {
            review["claude_permissions"] = Value::from(
                "KeelShell requests bare mode, one turn, no tools or hooks, a strict empty MCP configuration and no session persistence. It accepts fixed Claude built-in metadata.",
            );
        }
        // Both presentations come from the same approved values. The UI shows
        // the actual writer input, never a re-indented copy nested in JSON.
        let launch_review = encode(&review)?;
        if let Some(instructions) = self.codex_text_instructions() {
            review["codex_text_instructions"] = Value::from(instructions);
        }
        review["stdin"] = input;
        let preview = encode(&review)?;
        Ok(PreparedLocalAsk {
            config: self.clone(),
            stdin,
            launch_review,
            preview,
            report: sanitized.redaction_report(),
            response_secrets: secrets
                .iter()
                .filter(|value| !value.is_empty())
                .map(|value| Zeroizing::new((*value).to_owned()))
                .collect(),
            directory,
        })
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    fn config(kind: LocalAgentKind) -> Result<LocalAgentConfig, LocalAgentError> {
        let root = std::env::temp_dir();
        LocalAgentConfig::new(kind, root.join("unused-cli"), root, "fixture-model")?
            .with_inference_endpoint("https://inference.invalid/v1")?
            .with_credential_environment_reference(Some("FIXTURE_IMPORT_ONLY"))
    }

    fn checked_review(request: &PreparedLocalAsk) -> TestResult<Value> {
        let review: Value = serde_json::from_str(request.preview_json())?;
        let scope = review["review_scope"]
            .as_str()
            .ok_or(LocalAgentError::InvalidProtocol)?;
        assert!(scope.contains("The CLI builds the HTTP request") && scope.contains("metadata"));
        assert!(review["inference_network"].as_str().is_some_and(|text| {
            text.contains("reviewed context over the network") && text.contains("inference service")
        }));
        assert_eq!(review["kind"], request.config().kind().label());
        assert_eq!(review["model"], request.config().model());
        assert_eq!(
            review["inference_endpoint"],
            request.config().inference_endpoint()
        );
        assert_eq!(
            review["credential_environment_reference"],
            "FIXTURE_IMPORT_ONLY"
        );
        assert!(!request.preview_stdin().contains("FIXTURE_IMPORT_ONLY"));
        assert!(!request.preview_stdin().contains("inference.invalid"));
        assert_eq!(
            serde_json::to_string_pretty(&review["stdin"])?,
            request.preview_stdin()
        );
        assert!(!request.preview_stdin().ends_with('\n'));
        let mut launch: Value = serde_json::from_str(request.launch_review_json())?;
        assert!(launch.get("stdin").is_none() && launch.get("codex_text_instructions").is_none());
        if let Some(instructions) = request.codex_text_instructions() {
            launch["codex_text_instructions"] = Value::from(instructions);
        }
        launch["stdin"] = serde_json::from_str(request.preview_stdin())?;
        assert_eq!(launch, review);
        Ok(review)
    }

    #[test]
    fn codex_review_matches_catalog_and_scopes_command_network_access() -> TestResult {
        let request =
            config(LocalAgentKind::Codex)?.prepare(ContextDraft::new("Explain"), &[], 8192)?;
        let review = checked_review(&request)?;
        let home = tempfile::tempdir()?;
        codex::create(home.path(), request.config().model())?;
        let catalog: Value = serde_json::from_slice(&std::fs::read(codex::path(home.path()))?)?;
        let instructions = request
            .codex_text_instructions()
            .ok_or(LocalAgentError::InvalidProtocol)?;
        assert_eq!(catalog["models"][0]["base_instructions"], instructions);
        assert_eq!(review["codex_text_instructions"], instructions);
        assert!(!request.preview_stdin().contains(instructions));
        let permissions = review["codex_permissions"]
            .as_str()
            .ok_or(LocalAgentError::InvalidProtocol)?;
        assert!(permissions.contains("isolated workspace"));
        assert!(permissions.contains("disable network access for commands"));
        assert!(permissions.contains("can still contact the inference service"));
        assert!(review.get("claude_permissions").is_none());
        assert!(
            review["mode"]
                .as_str()
                .is_some_and(|text| !text.contains("Claude"))
        );
        Ok(())
    }

    #[test]
    fn claude_review_omits_codex_policy_and_preserves_the_redacted_input() -> TestResult {
        const SECRET: &str = "private-fixture-value";
        const QUESTION: &str = "Explain \"quoted\" text\n中文";
        let draft = || ContextDraft::new(QUESTION).add_selection("SSH", SECRET);
        let request = config(LocalAgentKind::ClaudeCode)?.prepare(draft(), &[SECRET], 8192)?;
        let review = checked_review(&request)?;
        assert_eq!(request.codex_text_instructions(), None);
        for key in ["codex_permissions", "codex_text_instructions"] {
            assert!(review.get(key).is_none());
        }
        assert!(review["claude_permissions"].as_str().is_some_and(|text| {
            text.contains("bare mode") && text.contains("one turn") && !text.contains("Codex")
        }));
        assert!(!request.preview_json().contains(SECRET));
        assert!(request.redaction_report().total_redactions() > 0);
        let codex = config(LocalAgentKind::Codex)?.prepare(draft(), &[SECRET], 8192)?;
        assert_eq!(request.preview_stdin(), codex.preview_stdin());
        let context: Value = serde_json::from_str(
            review["stdin"]["selected_context"]
                .as_str()
                .ok_or(LocalAgentError::InvalidProtocol)?,
        )?;
        assert_eq!(context["question"], QUESTION);
        assert_eq!(context["selections"][0]["label"], "SSH");
        Ok(())
    }

    #[tokio::test]
    async fn selected_directory_discloses_metadata_and_preserves_stdin() -> TestResult {
        let root = tempfile::tempdir()?;
        // Windows admission requires an ordinary drive path.
        #[cfg(unix)]
        let path = root.path().canonicalize()?;
        #[cfg(not(unix))]
        let path = root.path().to_path_buf();
        const PRIVATE: &str = "private-project-file-fixture";
        std::fs::write(path.join("AGENTS.md"), PRIVATE)?;
        std::fs::write(path.join("CLAUDE.md"), PRIVATE)?;
        for kind in [LocalAgentKind::Codex, LocalAgentKind::ClaudeCode] {
            let config = config(kind)?;
            let isolated = config.prepare(ContextDraft::new("Explain"), &[], 8192)?;
            let selected = config
                .with_working_directory(LocalAgentWorkingDirectory::Selected(path.clone()))?;
            let request = selected
                .prepare_checked(
                    ContextDraft::new("Explain"),
                    &[],
                    8192,
                    &crate::RequestCancellation::new(),
                )
                .await?;
            let review = checked_review(&request)?;
            assert_eq!(
                review["workspace"]["selected_path"],
                serde_json::json!(path)
            );
            assert_eq!(
                review["workspace"]["canonical_path"],
                serde_json::json!(path.canonicalize()?)
            );
            assert!(
                review["workspace"]["inference_metadata"]
                    .as_str()
                    .is_some_and(|text| {
                        text.contains("selected path") && text.contains("inference service")
                    })
            );
            assert!(!request.preview_json().contains(PRIVATE));
            assert_eq!(request.preview_stdin(), isolated.preview_stdin());
            assert_eq!(
                request.codex_text_instructions(),
                isolated.codex_text_instructions()
            );
            match kind {
                LocalAgentKind::Codex => {
                    assert!(
                        review["codex_permissions"]
                            .as_str()
                            .is_some_and(|text| text.contains("reviewed directory"))
                    );
                    assert!(review.get("claude_permissions").is_none());
                }
                LocalAgentKind::ClaudeCode => {
                    assert!(review.get("codex_permissions").is_none());
                    assert!(review.get("codex_text_instructions").is_none());
                    assert!(review["claude_permissions"].is_string());
                }
            }
        }
        Ok(())
    }
}
