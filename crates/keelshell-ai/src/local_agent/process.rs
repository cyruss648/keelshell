use std::{
    io::ErrorKind,
    path::PathBuf,
    process::Stdio,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use tempfile::TempDir;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::Instant,
};
use zeroize::Zeroizing;

use super::{
    ApprovedLocalAsk, LocalAgentConfig, LocalAgentCredential, LocalAgentError, LocalAgentKind,
    LocalAgentLimits, LocalAgentReply, LocalAgentVersion, LocalAskOperation, LocalAskProgress,
    LocalAskStage, codex, diagnostics::DiagnosticSink, protocol::AnswerStream,
};
use crate::{Redactor, RequestCancellation, provider::payload_contains_secret};

const CLEANUP_DEADLINE: Duration = Duration::from_secs(3);
const PROBE_DEADLINE: Duration = Duration::from_secs(10);
const PROBE_BYTES: usize = 64 * 1024;
const STDERR_BYTES: usize = 64 * 1024;
const APPROVAL_LIFETIME: Duration = Duration::from_secs(300);

// Each checked Codex feature must be known and effectively disabled. The
// unified_exec flag is deliberately absent: 0.160.0 reports it true even when
// disabled. Both the switch list and loaded model policy must pass. The
// installed tests independently inspect the actual inference envelopes.
const DISABLED_CODEX_FEATURES: &[&str] = &[
    "hooks",
    "shell_tool",
    "view_image",
    "image_generation",
    "plugins",
    "apps",
    "multi_agent",
    "js_repl",
    "code_mode",
    "browser_use",
    "computer_use",
    "skill_search",
    "memories",
    "goals",
    "remote_control",
    "shell_snapshot",
    "skill_mcp_dependency_install",
    "remote_plugin",
    "sleep_tool",
    "api_key_model_discovery",
];

/// The installed version and Ask policy capability observed without inference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalAgentProbe {
    kind: LocalAgentKind,
    version: LocalAgentVersion,
    partial_messages: bool,
}

impl LocalAgentProbe {
    /// CLI adapter for which version, arguments and effective flags were checked.
    pub fn kind(self) -> LocalAgentKind {
        self.kind
    }

    /// Installed version, parsed from strict three-component output.
    pub fn version(self) -> LocalAgentVersion {
        self.version
    }
}

/// A stateless, Ask-only CLI worker. No shell or PTY is opened.
/// Selected directories require explicit review and fresh identity checks.
///
/// Run these async methods on a background Tokio executor, never directly on
/// the GPUI thread. There is no automatic retry, resume, CLI install or login.
/// stdout is bounded protocol data; stderr is drained, counted and discarded.
/// Every terminal outcome kills the owned Unix process group or Windows Job
/// Object and awaits bounded cleanup before removing its scratch tree.
///
/// Containment is not a sandbox around a malicious executable, and POSIX
/// descendants which deliberately detach from the process group can escape it.
/// Ordinary contained descendants are covered by the real-process tests.
/// Cleanup permits one termination attempt, then requires leader wait and
/// a zero-signal observation of group absence on Unix or an empty independent
/// Job on Windows, all within one three-second deadline. An interrupted wait
/// resumes under the original deadline. An inconclusive group observation
/// cannot establish success or authorize a second termination.
/// Drop may initiate best-effort cleanup only before that attempt begins.
/// Callers should cancel with the supplied signal and await the result for a
/// cleanup receipt rather than dropping the in-flight future.
#[derive(Clone, Copy, Debug, Default)]
pub struct LocalAgentClient;

impl LocalAgentClient {
    /// Check the selected executable's version/help and effective Ask capability.
    ///
    /// The isolated probe inherits no credential/configuration environment and
    /// never invokes a model or authentication command. Existence, incompatibility,
    /// deadline and cleanup failures are reported as typed errors.
    pub async fn probe(
        &self,
        config: &LocalAgentConfig,
        cancellation: &RequestCancellation,
    ) -> Result<LocalAgentProbe, LocalAgentError> {
        check_cancelled(cancellation)?;
        let mut scratch = Scratch::create(config, DiagnosticSink::default()).await?;
        let result = probe_in(
            config,
            &mut scratch,
            Instant::now() + PROBE_DEADLINE,
            cancellation,
            None,
        )
        .await;
        scratch.finish(result).await
    }

    /// Invoke one exact, single-use human-approved request with an ephemeral key.
    ///
    /// The deadline includes fresh version/capability admission. Input never
    /// enters argv or a shell. The known inference key must not be in reviewed
    /// context, and a returned literal copy of it is redacted from the answer.
    /// A successful process exit alone is insufficient: the stream must contain
    /// a complete assistant message plus matching final success receipt.
    pub async fn ask(
        &self,
        approved: ApprovedLocalAsk,
        credential: LocalAgentCredential,
        cancellation: &RequestCancellation,
    ) -> Result<LocalAgentReply, LocalAgentError> {
        self.ask_inner(approved, credential, cancellation, None)
            .await
    }

    /// Invoke a reviewed Ask while reporting bounded, nonblocking lifecycle facts.
    ///
    /// The producer belongs to this request and is consumed here. Dropping or
    /// ignoring lifecycle observations never delays cleanup. A live, saturated
    /// text receiver fails with [`LocalAgentError::ProgressBackpressure`].
    /// Stages contain no supplier output or request content. Only
    /// this method's final result establishes success after all cleanup gates.
    /// Optional diagnostics attached with [`LocalAskProgress::with_diagnostics`]
    /// follow the same request ownership and never change error precedence.
    pub async fn ask_with_progress(
        &self,
        approved: ApprovedLocalAsk,
        credential: LocalAgentCredential,
        cancellation: &RequestCancellation,
        progress: LocalAskProgress,
    ) -> Result<LocalAgentReply, LocalAgentError> {
        self.ask_inner(approved, credential, cancellation, Some(progress))
            .await
    }

    async fn ask_inner(
        &self,
        approved: ApprovedLocalAsk,
        credential: LocalAgentCredential,
        cancellation: &RequestCancellation,
        progress: Option<LocalAskProgress>,
    ) -> Result<LocalAgentReply, LocalAgentError> {
        if approved.approved_at.elapsed() > APPROVAL_LIFETIME {
            return Err(LocalAgentError::ReviewExpired);
        }
        check_cancelled(cancellation)?;
        if payload_contains_secret(&approved.prepared.stdin, credential.0.as_str())
            || payload_contains_secret(&approved.prepared.preview, credential.0.as_str())
        {
            return Err(LocalAgentError::CredentialInContext);
        }
        approved
            .prepared
            .config
            .validate_context_metadata(&[credential.0.as_str()])
            .map_err(|_| LocalAgentError::CredentialInContext)?;
        let mut progress = progress;
        let prepared = approved.prepared;
        let mut response_secrets: Vec<&str> = prepared
            .response_secrets
            .iter()
            .map(|value| value.as_str())
            .filter(|value| *value != credential.0.as_str())
            .collect();
        if let Some(progress) = progress.as_mut() {
            progress.set_text_secrets(
                credential.0.as_str(),
                &response_secrets,
                prepared.config.limits.answer_bytes,
            );
        }
        response_secrets.push(credential.0.as_str());
        let deadline = Instant::now() + prepared.config.limits.timeout;
        recheck_directory(prepared.directory.as_ref(), deadline, cancellation).await?;
        let diagnostics = progress
            .as_ref()
            .map(|progress| progress.diagnostics().clone())
            .unwrap_or_default();
        let mut scratch = Scratch::create(&prepared.config, diagnostics).await?;
        // An aborted Ask can outlive the caller's prepared request. Retain the
        // same directory handles without keeping its prompt or credentials.
        scratch.reviewed_directory = prepared.directory.clone();
        observe(progress.as_ref(), LocalAskStage::WorkspaceReady);
        let result = async {
            recheck_directory(prepared.directory.as_ref(), deadline, cancellation).await?;
            #[cfg(unix)]
            let executable_review = if prepared.directory.is_some() {
                Some(
                    tokio::time::timeout_at(
                        deadline,
                        super::bootstrap::ExecutableReview::acquire(
                            prepared.config.executable.clone(),
                            cancellation,
                        ),
                    )
                    .await
                    .map_err(|_| LocalAgentError::Timeout)??,
                )
            } else {
                None
            };
            #[cfg(unix)]
            let owned_binary = if let Some(binary) = &executable_review {
                #[cfg(target_os = "macos")]
                verify_signed_bundle(binary, &mut scratch, deadline, cancellation).await?;
                let owned = tokio::time::timeout_at(
                    deadline,
                    binary.owned_copy(&scratch.temporary, cancellation, &scratch.diagnostics),
                )
                .await
                .map_err(|_| LocalAgentError::Timeout)??;
                #[cfg(target_os = "macos")]
                verify_signed_bundle(&owned, &mut scratch, deadline, cancellation).await?;
                recheck_directory(prepared.directory.as_ref(), deadline, cancellation).await?;
                Some(owned)
            } else {
                None
            };
            let probe_config = prepared.config.clone();
            #[cfg(unix)]
            let probe_config = {
                let mut probe_config = probe_config;
                if let Some(binary) = &owned_binary {
                    // Capabilities are observed on the immutable owned bytes that
                    // will execute Ask, rather than a replaceable supplier pathname.
                    probe_config.executable = binary.path().to_owned();
                }
                probe_config
            };
            observe(progress.as_ref(), LocalAskStage::CheckingCli);
            let probe = probe_in(
                &probe_config,
                &mut scratch,
                deadline,
                cancellation,
                prepared.directory.as_ref(),
            )
            .await?;
            observe(progress.as_ref(), LocalAskStage::CliAdmitted);
            check_cancelled(cancellation)?;
            let partial_messages = probe.partial_messages
                && progress.as_ref().is_some_and(LocalAskProgress::wants_text);
            let (command, input, mode) = if prepared.directory.is_some() && cfg!(unix) {
                #[cfg(unix)]
                {
                    let directory = prepared
                        .directory
                        .as_ref()
                        .ok_or(LocalAgentError::DirectoryReviewRequired)?;
                    let binary = executable_review
                        .as_ref()
                        .ok_or(LocalAgentError::ExecutableChanged)?;
                    tokio::time::timeout_at(deadline, binary.recheck(cancellation))
                        .await
                        .map_err(|_| LocalAgentError::Timeout)??;
                    let owned_binary = owned_binary
                        .as_ref()
                        .ok_or(LocalAgentError::ExecutableChanged)?;
                    tokio::time::timeout_at(deadline, owned_binary.recheck(cancellation))
                        .await
                        .map_err(|_| LocalAgentError::Timeout)??;
                    recheck_directory(Some(directory), deadline, cancellation).await?;
                    let mut command = base_command(&prepared.config, &scratch);
                    configure_ask_command(
                        &mut command,
                        &prepared.config,
                        &scratch.home,
                        Some(directory),
                        credential.0.as_str(),
                        partial_messages,
                    )?;
                    super::bootstrap::wrap(
                        command,
                        super::bootstrap::WrapRequest {
                            config: &prepared.config,
                            directory,
                            binary: owned_binary,
                            home: &scratch.home,
                            temporary: &scratch.temporary,
                            input: &prepared.stdin,
                            version: probe.version,
                            partial_messages,
                            diagnostics: &scratch.diagnostics,
                        },
                    )?
                }
                #[cfg(not(unix))]
                {
                    return Err(LocalAgentError::DirectoryUnsupported);
                }
            } else {
                let mut command = base_command(&prepared.config, &scratch);
                #[cfg(windows)]
                if let Some(directory) = &prepared.directory {
                    command.current_dir(directory.child_path());
                }
                configure_ask_command(
                    &mut command,
                    &prepared.config,
                    &scratch.home,
                    prepared.directory.as_ref(),
                    credential.0.as_str(),
                    partial_messages,
                )?;
                (
                    command,
                    Zeroizing::new(prepared.stdin.to_string()),
                    if prepared.directory.is_some() {
                        OutputMode::GuardedProtocol(
                            prepared.config.kind,
                            probe.version,
                            partial_messages,
                        )
                    } else {
                        OutputMode::Protocol(prepared.config.kind, probe.version, partial_messages)
                    },
                )
            };
            recheck_directory(prepared.directory.as_ref(), deadline, cancellation).await?;
            let output = run_command(
                scratch.start(command, deadline, cancellation)?,
                input.as_bytes(),
                mode,
                prepared.config.limits,
                deadline,
                cancellation,
                progress.as_ref(),
            )
            .await?;
            // Directory handles survive until the owned group/job is cleaned.
            // A changed review discards even a successfully completed candidate.
            recheck_directory(prepared.directory.as_ref(), deadline, cancellation).await?;
            match output {
                RunOutput::Answer(text, frames) => {
                    let text = Redactor::new(&response_secrets)
                        .redact_bounded(&text, prepared.config.limits.answer_bytes)
                        .ok_or(LocalAgentError::OutputTooLarge)?;
                    Ok(LocalAgentReply {
                        text: Zeroizing::new(text),
                        version: probe.version,
                        frames,
                    })
                }
                RunOutput::Text(_) => Err(LocalAgentError::InvalidProtocol),
                RunOutput::Incomplete(error) => Err(error),
            }
        }
        .await;
        observe(progress.as_ref(), LocalAskStage::Finalizing);
        scratch.finish(result).await
    }
}

// An interrupted command must keep its working directory alive until the
// original process group or Job has been reaped, including on task abortion.
struct ActiveChild {
    child: OwnedChild,
    cleanup: crate::task_tracker::CleanupScope,
}

struct Scratch {
    active: Option<ActiveChild>,
    reviewed_directory: Option<super::ValidatedLocalAgentDirectory>,
    tree: Option<TempDir>,
    home: PathBuf,
    workspace: PathBuf,
    temporary: PathBuf,
    diagnostics: DiagnosticSink,
}

impl Scratch {
    async fn create(
        config: &LocalAgentConfig,
        diagnostics: DiagnosticSink,
    ) -> Result<Self, LocalAgentError> {
        let executable = config.executable.clone();
        let metadata = crate::task_tracker::spawn_blocking(move || std::fs::metadata(executable))
            .await
            .map_err(|_| LocalAgentError::SpawnFailed)?
            .map_err(|_| LocalAgentError::SpawnFailed)?;
        if !metadata.is_file() {
            return Err(LocalAgentError::InvalidConfiguration);
        }
        let parent = config.scratch_parent.clone();
        let worker_diagnostics = diagnostics.clone();
        let model = (config.kind == LocalAgentKind::Codex).then(|| config.model.clone());
        crate::task_tracker::spawn_blocking(move || {
            let scratch = Self::create_in(parent, worker_diagnostics)?;
            if let Some(model) = model {
                codex::create(&scratch.home, &model).map_err(|error| {
                    scratch
                        .diagnostics
                        .scratch_io(LocalAskOperation::ScratchCatalogWrite, &error)
                })?;
            }
            Ok(scratch)
        })
        .await
        .map_err(|error| diagnostics.scratch_join(LocalAskOperation::ScratchCreateWorker, &error))?
    }

    fn create_in(parent: PathBuf, diagnostics: DiagnosticSink) -> Result<Self, LocalAgentError> {
        let mut builder = tempfile::Builder::new();
        builder.prefix("keelshell-agent-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // The CLI may write its own logs/config to this disposable home.
            // Explicit 0700 avoids relying on the user's inherited umask.
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let tree = builder
            .tempdir_in(parent)
            .map_err(|error| diagnostics.scratch_io(LocalAskOperation::ScratchCreate, &error))?;
        Self::populate(tree, diagnostics)
    }

    fn populate(tree: TempDir, diagnostics: DiagnosticSink) -> Result<Self, LocalAgentError> {
        let home = tree.path().join("home");
        let workspace = tree.path().join("workspace");
        let temporary = tree.path().join("tmp");
        for (directory, operation) in [
            (home.clone(), LocalAskOperation::ScratchHomeCreate),
            (
                home.join("codex"),
                LocalAskOperation::ScratchCodexHomeCreate,
            ),
            (
                home.join("claude"),
                LocalAskOperation::ScratchClaudeHomeCreate,
            ),
            (
                home.join("appdata"),
                LocalAskOperation::ScratchAppDataCreate,
            ),
            (
                home.join("localappdata"),
                LocalAskOperation::ScratchLocalAppDataCreate,
            ),
            (home.join("cache"), LocalAskOperation::ScratchCacheCreate),
            (home.join("config"), LocalAskOperation::ScratchConfigCreate),
            (workspace.clone(), LocalAskOperation::ScratchWorkspaceCreate),
            (temporary.clone(), LocalAskOperation::ScratchTemporaryCreate),
        ] {
            std::fs::create_dir(&directory)
                .map_err(|error| diagnostics.scratch_io(operation, &error))?;
        }
        // Stop ancestor project/config discovery at this owned empty root.
        Self::write_marker(&workspace, &diagnostics)?;
        Ok(Self {
            active: None,
            reviewed_directory: None,
            tree: Some(tree),
            home,
            workspace,
            temporary,
            diagnostics,
        })
    }

    fn write_marker(
        workspace: &std::path::Path,
        diagnostics: &DiagnosticSink,
    ) -> Result<(), LocalAgentError> {
        std::fs::write(workspace.join(".keelshell-isolated-workspace"), [])
            .map_err(|error| diagnostics.scratch_io(LocalAskOperation::ScratchMarkerWrite, &error))
    }

    fn start(
        &mut self,
        command: Command,
        deadline: Instant,
        cancellation: &RequestCancellation,
    ) -> Result<&mut OwnedChild, LocalAgentError> {
        check_cancelled(cancellation)?;
        if Instant::now() >= deadline {
            return Err(LocalAgentError::Timeout);
        }
        if self
            .active
            .as_ref()
            .is_some_and(|active| !matches!(active.child.cleanup_state, CleanupState::Complete))
        {
            return Err(LocalAgentError::CleanupFailed);
        }
        drop(self.active.take());
        let cleanup =
            crate::task_tracker::CleanupScope::capture().ok_or(LocalAgentError::SpawnFailed)?;
        let child = OwnedChild::spawn(command)?;
        Ok(&mut self.active.insert(ActiveChild { child, cleanup }).child)
    }

    async fn verify_catalog(
        &self,
        model: &str,
        deadline: Instant,
        cancellation: &RequestCancellation,
    ) -> Result<(), LocalAgentError> {
        check_cancelled(cancellation)?;
        if Instant::now() >= deadline {
            return Err(LocalAgentError::Timeout);
        }
        let home = self.home.clone();
        let model = model.to_owned();
        // A late read-only worker keeps its task reservation. Its result cannot
        // re-admit a cancelled or expired probe.
        let checked = crate::task_tracker::spawn_blocking(move || codex::check_file(&home, &model));
        tokio::select! {
            biased;
            _ = cancellation.wait_cancelled() => Err(LocalAgentError::Cancelled),
            _ = tokio::time::sleep_until(deadline) => Err(LocalAgentError::Timeout),
            result = checked => result.map_err(|error| self.diagnostics.scratch_join(
                LocalAskOperation::ScratchCatalogCheckWorker, &error
            ))?,
        }
    }

    async fn finish<T>(self, result: Result<T, LocalAgentError>) -> Result<T, LocalAgentError> {
        self.diagnostics.result_before_close(&result);
        // Preserve the original precedence: scratch close failure overrides the
        // earlier request result, including an otherwise successful reply.
        self.close().await?;
        result
    }

    async fn close(mut self) -> Result<(), LocalAgentError> {
        // run_command has already completed its bounded cleanup on every
        // ordinary return path, including typed cancellation and timeout.
        drop(self.active.take());
        let tree = self.tree.take().ok_or(LocalAgentError::ScratchFailed)?;
        Self::close_tree(tree, self.diagnostics.clone()).await
    }

    async fn close_tree(tree: TempDir, diagnostics: DiagnosticSink) -> Result<(), LocalAgentError> {
        let result = crate::task_tracker::spawn_blocking(move || tree.close())
            .await
            .map_err(|error| {
                diagnostics.scratch_join(LocalAskOperation::ScratchCloseWorker, &error)
            })
            .and_then(|result| {
                result.map_err(|error| {
                    diagnostics.scratch_io(LocalAskOperation::ScratchClose, &error)
                })
            });
        diagnostics.close_result(&result);
        result
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let Some(ActiveChild { mut child, cleanup }) = self.active.take() else {
            return;
        };
        // Initiate termination before yielding ownership. If a previous wait
        // was interrupted, keep its deadline and never signal the group again.
        // Runtime shutdown still has the synchronous best-effort fallback.
        let _ = child.begin_cleanup(|child| child.start_kill());
        let Some(tree) = self.tree.take() else {
            return;
        };
        let directory = self.reviewed_directory.take();
        let diagnostics = self.diagnostics.clone();
        cleanup.spawn(async move {
            let result = child
                .cleanup()
                .await
                .and(Err::<(), _>(LocalAgentError::Cancelled));
            drop(child);
            drop(directory);
            diagnostics.result_before_close(&result);
            let _ = Self::close_tree(tree, diagnostics).await;
        });
    }
}

fn base_command(config: &LocalAgentConfig, scratch: &Scratch) -> Command {
    owned_command(
        config,
        &scratch.home,
        &scratch.workspace,
        &scratch.temporary,
    )
}

pub(super) fn owned_command(
    config: &LocalAgentConfig,
    home: &std::path::Path,
    workspace: &std::path::Path,
    temporary: &std::path::Path,
) -> Command {
    let mut command = Command::new(&config.executable);
    command
        .env_clear()
        .current_dir(workspace)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CODEX_HOME", home.join("codex"))
        .env("CLAUDE_CONFIG_DIR", home.join("claude"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("APPDATA", home.join("appdata"))
        .env("LOCALAPPDATA", home.join("localappdata"))
        .env("TMPDIR", temporary)
        .env("TEMP", temporary)
        .env("TMP", temporary)
        .env("LANG", "en_US.UTF-8")
        .env("LC_ALL", "en_US.UTF-8")
        .env("TERM", "dumb")
        .env("NO_COLOR", "1")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env("CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY", "1")
        .env("CLAUDE_CODE_DISABLE_OFFICIAL_MARKETPLACE_AUTOINSTALL", "1")
        .env("DISABLE_TELEMETRY", "1")
        .env("DISABLE_ERROR_REPORTING", "1")
        .env("DISABLE_UPDATES", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        let base_path = "/usr/bin:/bin:/usr/sbin:/sbin";
        let path = std::env::var_os("KEELSHELL_LOCAL_AGENT_PATH")
            .and_then(|value| value.into_string().ok())
            .filter(|value| value.len() <= 4096 && !value.is_empty() && !value.contains('\0'))
            .map(|extra| format!("{extra}:{base_path}"))
            .unwrap_or_else(|| base_path.to_owned());
        command.env("PATH", path);
    }
    #[cfg(windows)]
    if let Some(system_root) = std::env::var_os("SystemRoot") {
        let system_root = PathBuf::from(system_root);
        command.env("SystemRoot", &system_root);
        command.env("WINDIR", &system_root);
        if let Ok(path) = std::env::join_paths([system_root.join("System32"), system_root]) {
            command.env("PATH", path);
        }
    }
    command
}

pub(super) fn configure_ask_command(
    command: &mut Command,
    config: &LocalAgentConfig,
    home: &std::path::Path,
    directory: Option<&super::ValidatedLocalAgentDirectory>,
    credential: &str,
    partial_messages: bool,
) -> Result<(), LocalAgentError> {
    match config.kind {
        LocalAgentKind::Codex => {
            codex_policy(command, config, home, directory, &config.endpoint)?;
            command.args([
                "exec",
                "--json",
                "--ephemeral",
                "--ignore-user-config",
                "--ignore-rules",
                "--skip-git-repo-check",
                "--color",
                "never",
                "--model",
                &config.model,
                "-",
            ]);
            command.env("KEELSHELL_LOCAL_AGENT_TOKEN", credential);
        }
        LocalAgentKind::ClaudeCode => {
            command.args([
                "--print",
                "--bare",
                "--output-format",
                "stream-json",
                "--verbose",
                "--tools",
                "",
                "--disallowedTools",
                "*",
                "--strict-mcp-config",
                "--mcp-config",
                "{\"mcpServers\":{}}",
                "--disable-slash-commands",
                "--setting-sources",
                "",
                "--settings",
                "{\"disableAllHooks\":true,\"analyticsDisabled\":true,\"productFeedbackDisabled\":true}",
                "--permission-mode",
                "default",
                "--permission-prompts",
                "none",
                "--no-session-persistence",
                "--max-turns",
                "1",
                "--model",
                &config.model,
            ]);
            if partial_messages {
                command.arg("--include-partial-messages");
            }
            command.env("ANTHROPIC_API_KEY", credential);
            command.env("ANTHROPIC_BASE_URL", &config.endpoint);
        }
    }
    Ok(())
}

fn config_arg(command: &mut Command, value: &str) {
    command.args(["-c", value]);
}

#[cfg(target_os = "macos")]
async fn verify_signed_bundle(
    binary: &super::bootstrap::ExecutableReview,
    scratch: &mut Scratch,
    deadline: Instant,
    cancellation: &RequestCancellation,
) -> Result<(), LocalAgentError> {
    let Some(path) = binary.signed_bundle_path() else {
        return Ok(());
    };
    let mut command = Command::new("/usr/bin/codesign");
    command
        .env_clear()
        .current_dir(&scratch.workspace)
        .args(["--verify", "--strict"])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let verification_deadline = deadline.min(Instant::now() + std::time::Duration::from_secs(5));
    match capture(command, scratch, verification_deadline, cancellation).await {
        Ok(_) => Ok(()),
        Err(error @ (LocalAgentError::Cancelled | LocalAgentError::Timeout)) => Err(error),
        Err(_) => Err(LocalAgentError::UnsupportedExecutable),
    }
}

fn codex_policy(
    command: &mut Command,
    config: &LocalAgentConfig,
    home: &std::path::Path,
    directory: Option<&super::ValidatedLocalAgentDirectory>,
    endpoint: &str,
) -> Result<(), LocalAgentError> {
    for feature in DISABLED_CODEX_FEATURES {
        command.args(["--disable", feature]);
    }
    // Checked Codex patches may still attempt to launch a sibling code-mode
    // helper even when code_mode is disabled. With PATH restricted to system
    // directories this adapter cannot supply that helper, so disable the host
    // explicitly on every Ask path to avoid unrelated startup warnings.
    command.args(["--disable", "code_mode_host"]);
    command.args(["--enable", "skip_host_skill_discovery"]);
    let catalog = serde_json::to_string(&codex::path(home))
        .map_err(|_| LocalAgentError::InvalidConfiguration)?;
    config_arg(command, &format!("model_catalog_json={catalog}"));
    for value in [
        "tools.experimental_request_user_input.enabled=false",
        "skills.include_instructions=false",
        "skills.bundled.enabled=false",
        "cloud.skills.enabled=false",
        "suppress_unstable_features_warning=true",
        "default_permissions=\"keelshell_ask\"",
        "permissions.keelshell_ask.filesystem={\":root\"=\"deny\",\":minimal\"=\"read\",\":workspace_roots\"=\"read\"}",
        "permissions.keelshell_ask.network.enabled=false",
        "approval_policy=\"on-request\"",
        "approvals_reviewer=\"user\"",
        "web_search=\"disabled\"",
        "mcp_servers={}",
        "plugins={}",
        "analytics.enabled=false",
        "feedback.enabled=false",
        "history.persistence=\"none\"",
        "project_doc_max_bytes=0",
        "model_provider=\"keelshell_ask\"",
    ] {
        config_arg(command, value);
    }
    match &config.working_directory {
        super::LocalAgentWorkingDirectory::Isolated => {
            config_arg(
                command,
                "project_root_markers=[\".keelshell-isolated-workspace\"]",
            );
        }
        super::LocalAgentWorkingDirectory::Selected(path) => {
            // Disabled project layers are parsed but excluded from effective_config.
            // No marker/config is written into the explicitly selected directory.
            config_arg(command, "project_root_markers=[]");
            let path = directory.map_or(path.as_path(), |directory| directory.canonical_path());
            let quoted_path = serde_json::json!(path).to_string();
            config_arg(
                command,
                &format!("projects={{{quoted_path}={{trust_level=\"untrusted\"}}}}"),
            );
        }
    }
    // Url::as_str() has already removed controls and encoded quotes. JSON string
    // escapes are valid TOML string escapes here, and this is one argv element.
    let endpoint = serde_json::json!(endpoint).to_string();
    config_arg(
        command,
        &format!(
            "model_providers.keelshell_ask={{name=\"KeelShell Ask\",base_url={endpoint},env_key=\"KEELSHELL_LOCAL_AGENT_TOKEN\",wire_api=\"responses\",requires_openai_auth=false,supports_websockets=false}}"
        ),
    );
    Ok(())
}

async fn probe_in(
    config: &LocalAgentConfig,
    scratch: &mut Scratch,
    deadline: Instant,
    cancellation: &RequestCancellation,
    directory: Option<&super::ValidatedLocalAgentDirectory>,
) -> Result<LocalAgentProbe, LocalAgentError> {
    let mut version_command = base_command(config, scratch);
    version_command.arg("--version");
    let version_bytes = capture(version_command, scratch, deadline, cancellation).await?;
    recheck_directory(directory, deadline, cancellation).await?;
    let version = parse_version(config.kind, &version_bytes)?;
    let mut help_command = base_command(config, scratch);
    if config.kind == LocalAgentKind::Codex {
        help_command.arg("exec");
    }
    help_command.arg("--help");
    let help = capture(help_command, scratch, deadline, cancellation).await?;
    recheck_directory(directory, deadline, cancellation).await?;
    let help = std::str::from_utf8(&help).map_err(|_| LocalAgentError::InvalidProtocol)?;
    let required: &[&str] = match config.kind {
        LocalAgentKind::Codex => &[
            "--json",
            "--ephemeral",
            "--ignore-user-config",
            "--ignore-rules",
            "--skip-git-repo-check",
        ],
        LocalAgentKind::ClaudeCode => &[
            "--bare",
            "--output-format",
            "--tools",
            "--disallowedTools",
            "--strict-mcp-config",
            "--mcp-config",
            "--disable-slash-commands",
            "--setting-sources",
            "--settings",
            "--permission-mode",
            "--permission-prompts",
            "--no-session-persistence",
        ],
    };
    if required.iter().any(|required| !help.contains(required)) {
        return Err(LocalAgentError::IsolationUnsupported);
    }
    if config.kind == LocalAgentKind::Codex {
        // Detection has no credential and never receives the reviewed service URL.
        // The catalog is supplied locally and API-key model discovery must be off.
        let probe_command = |scratch: &Scratch, args: [&str; 2]| {
            let mut command = base_command(config, scratch);
            codex_policy(
                &mut command,
                config,
                &scratch.home,
                directory,
                "http://127.0.0.1:0/v1",
            )?;
            command.args(args);
            Ok::<_, LocalAgentError>(command)
        };
        let features = capture(
            probe_command(scratch, ["features", "list"])?,
            scratch,
            deadline,
            cancellation,
        )
        .await?;
        recheck_directory(directory, deadline, cancellation).await?;
        check_codex_features(&features)?;
        check_codex_host_and_discovery(&features)?;
        let report = capture(
            probe_command(scratch, ["debug", "models"])?,
            scratch,
            deadline,
            cancellation,
        )
        .await?;
        codex::check_report(&report, &config.model)?;
        scratch
            .verify_catalog(&config.model, deadline, cancellation)
            .await?;
        recheck_directory(directory, deadline, cancellation).await?;
    }
    check_cancelled(cancellation)?;
    if Instant::now() >= deadline {
        return Err(LocalAgentError::Timeout);
    }
    Ok(LocalAgentProbe {
        kind: config.kind,
        version,
        partial_messages: config.kind == LocalAgentKind::ClaudeCode
            && help
                .split_whitespace()
                .any(|arg| arg == "--include-partial-messages"),
    })
}

async fn recheck_directory(
    directory: Option<&super::ValidatedLocalAgentDirectory>,
    deadline: Instant,
    cancellation: &RequestCancellation,
) -> Result<(), LocalAgentError> {
    check_cancelled(cancellation)?;
    if let Some(directory) = directory {
        tokio::time::timeout_at(deadline, directory.recheck(cancellation))
            .await
            .map_err(|_| LocalAgentError::Timeout)??;
    }
    check_cancelled(cancellation)
}

fn require_codex_feature(text: &str, name: &str, enabled: bool) -> Result<(), LocalAgentError> {
    let mut rows = text.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        (fields.next() == Some(name)).then_some(fields)
    });
    let mut fields = rows.next().ok_or(LocalAgentError::IsolationUnsupported)?;
    // A maturity label may span words. Only the final column may be a boolean,
    // and a second row for the same switch is ambiguous even if it looks broken.
    let expected = if enabled { "true" } else { "false" };
    if rows.next().is_some()
        || fields.next_back() != Some(expected)
        || fields
            .any(|word| word.eq_ignore_ascii_case("true") || word.eq_ignore_ascii_case("false"))
    {
        return Err(LocalAgentError::IsolationUnsupported);
    }
    Ok(())
}

fn check_codex_host_and_discovery(bytes: &[u8]) -> Result<(), LocalAgentError> {
    let text = std::str::from_utf8(bytes).map_err(|_| LocalAgentError::IsolationUnsupported)?;
    require_codex_feature(text, "skip_host_skill_discovery", true)?;
    check_codex_host_disabled(bytes)
}

fn check_codex_host_disabled(bytes: &[u8]) -> Result<(), LocalAgentError> {
    let text = std::str::from_utf8(bytes).map_err(|_| LocalAgentError::IsolationUnsupported)?;
    require_codex_feature(text, "code_mode_host", false)
}

fn parse_version(kind: LocalAgentKind, bytes: &[u8]) -> Result<LocalAgentVersion, LocalAgentError> {
    let text = std::str::from_utf8(bytes).map_err(|_| LocalAgentError::InvalidProtocol)?;
    let version = match kind {
        LocalAgentKind::Codex => text.trim().strip_prefix("codex-cli "),
        LocalAgentKind::ClaudeCode => text.trim().strip_suffix(" (Claude Code)"),
    }
    .ok_or(LocalAgentError::UnsupportedVersion)?;
    LocalAgentVersion::parse(version).ok_or(LocalAgentError::UnsupportedVersion)
}

fn check_codex_features(bytes: &[u8]) -> Result<(), LocalAgentError> {
    let text = std::str::from_utf8(bytes).map_err(|_| LocalAgentError::IsolationUnsupported)?;
    for required in DISABLED_CODEX_FEATURES {
        require_codex_feature(text, required, false)?;
    }
    Ok(())
}

async fn capture(
    command: Command,
    scratch: &mut Scratch,
    deadline: Instant,
    cancellation: &RequestCancellation,
) -> Result<Zeroizing<Vec<u8>>, LocalAgentError> {
    let limits = LocalAgentLimits {
        timeout: PROBE_DEADLINE,
        output_bytes: PROBE_BYTES,
        line_bytes: PROBE_BYTES,
        answer_bytes: PROBE_BYTES,
        frames: 1,
    };
    match run_command(
        scratch.start(command, deadline, cancellation)?,
        &[],
        OutputMode::Text,
        limits,
        deadline,
        cancellation,
        None,
    )
    .await?
    {
        RunOutput::Text(bytes) => Ok(bytes),
        RunOutput::Answer(_, _) => Err(LocalAgentError::InvalidProtocol),
        RunOutput::Incomplete(error) => Err(error),
    }
}

#[derive(Clone, Copy)]
pub(super) enum OutputMode {
    Text,
    Protocol(LocalAgentKind, LocalAgentVersion, bool),
    GuardedProtocol(LocalAgentKind, LocalAgentVersion, bool),
}

enum RunOutput {
    Text(Zeroizing<Vec<u8>>),
    Answer(Zeroizing<String>, usize),
    Incomplete(LocalAgentError),
}

struct OwnedChild {
    child: Box<dyn ChildWrapper>,
    #[cfg(all(unix, test))]
    cleaned: bool,
    #[cfg(unix)]
    observed_group: Option<UnixProcessGroup>,
    cleanup_state: CleanupState,
    #[cfg(all(unix, test))]
    cleanup_signal_attempts: std::sync::Arc<AtomicUsize>,
    #[cfg(windows)]
    observed_job: std::sync::Arc<win32job::Job>,
}

// Signal ownership is consumed before any fallible/suspending cleanup work.
// Re-entry resumes observation under the original deadline; failure never
// re-arms a numeric group ID, renews a Job deadline or becomes success.
#[derive(Clone, Copy, Debug)]
enum CleanupState {
    Ready,
    Waiting { deadline: Instant },
    Observing { deadline: Instant },
    Failed,
    Complete,
}

#[cfg(unix)]
#[derive(Clone, Copy)]
struct UnixProcessGroup(nix::unistd::Pid);

#[cfg(unix)]
impl UnixProcessGroup {
    fn capture(child: &dyn ChildWrapper) -> Result<Self, LocalAgentError> {
        // The installed ProcessGroupChild retains the PGID established at
        // spawn. A native child's id() becomes None after leader wait/reap.
        let group = (child as &dyn std::any::Any)
            .downcast_ref::<process_wrap::tokio::ProcessGroupChild>()
            .ok_or(LocalAgentError::SpawnFailed)?
            .pgid();
        let group = i32::try_from(group).map_err(|_| LocalAgentError::SpawnFailed)?;
        if group <= 1 {
            return Err(LocalAgentError::SpawnFailed);
        }
        Ok(Self(nix::unistd::Pid::from_raw(group)))
    }

    #[cfg(test)]
    async fn wait_until_absent(self, deadline: Instant) -> Result<(), LocalAgentError> {
        self.wait_until_absent_observed(deadline, |group| nix::sys::signal::killpg(group, None))
            .await
    }

    async fn wait_until_absent_observed(
        self,
        deadline: Instant,
        mut observe: impl FnMut(nix::unistd::Pid) -> Result<(), nix::errno::Errno>,
    ) -> Result<(), LocalAgentError> {
        loop {
            if Instant::now() >= deadline {
                #[cfg(test)]
                eprintln!(
                    "unix-cleanup-failure {}",
                    serde_json::json!({"stage":"before_group_observation","saved_group":self.0.as_raw(),"deadline_expired":true})
                );
                return Err(LocalAgentError::CleanupFailed);
            }
            // Signal zero only observes. EPERM leaves membership unknown and
            // may reflect an exiting group, so keep observing under this same
            // deadline without another termination. ECHILD from wrapper wait
            // cannot establish non-child absence; only timely ESRCH does.
            let absent = match observe(self.0) {
                Ok(()) | Err(nix::errno::Errno::EPERM) => false,
                Err(nix::errno::Errno::ESRCH) => true,
                Err(error) => {
                    #[cfg(test)]
                    eprintln!(
                        "unix-cleanup-failure {}",
                        serde_json::json!({"stage":"group_observation_errno","saved_group":self.0.as_raw(),"errno":error as i32,"deadline_expired":Instant::now() >= deadline})
                    );
                    #[cfg(not(test))]
                    let _ = error;
                    return Err(LocalAgentError::CleanupFailed);
                }
            };
            if Instant::now() >= deadline {
                #[cfg(test)]
                eprintln!(
                    "unix-cleanup-failure {}",
                    serde_json::json!({"stage":"after_group_observation","saved_group":self.0.as_raw(),"deadline_expired":true})
                );
                return Err(LocalAgentError::CleanupFailed);
            }
            if absent {
                return Ok(());
            }
            tokio::time::sleep_until((Instant::now() + Duration::from_millis(10)).min(deadline))
                .await;
        }
    }
}

impl OwnedChild {
    fn spawn(command: Command) -> Result<Self, LocalAgentError> {
        let mut command = CommandWrap::from(command);
        command.wrap(KillOnDrop);
        #[cfg(unix)]
        command.wrap(process_wrap::tokio::ProcessGroup::leader());
        #[cfg(windows)]
        let observed_job = {
            let mut limits = win32job::ExtendedLimitInfo::default();
            // No BREAKAWAY_OK, SILENT_BREAKAWAY_OK or UI restrictions.
            limits.limit_kill_on_job_close();
            let job = std::sync::Arc::new(
                win32job::Job::create_with_limit_info(&limits)
                    .map_err(|_| LocalAgentError::SpawnFailed)?,
            );
            // All pre_spawn hooks run before creation. JobObject suspends the
            // child, then ordered wrap_child hooks assign outer -> inner jobs,
            // and only the inner JobObject hook resumes it.
            command.wrap(WindowsExitObserver(job.clone()));
            command.wrap(process_wrap::tokio::JobObject);
            job
        };
        let child = command.spawn().map_err(|_| LocalAgentError::SpawnFailed)?;
        let owned = Self {
            child,
            #[cfg(all(unix, test))]
            cleaned: false,
            #[cfg(unix)]
            observed_group: None,
            cleanup_state: CleanupState::Ready,
            #[cfg(all(unix, test))]
            cleanup_signal_attempts: std::sync::Arc::new(AtomicUsize::new(0)),
            #[cfg(windows)]
            observed_job,
        };
        #[cfg(unix)]
        let owned = {
            let mut owned = owned;
            // Construct the Drop owner before a fallible identity capture so
            // refusal retains the original best-effort group cleanup.
            owned.observed_group = Some(UnixProcessGroup::capture(owned.child.as_ref())?);
            owned
        };
        Ok(owned)
    }

    async fn cleanup(&mut self) -> Result<(), LocalAgentError> {
        self.cleanup_with(
            |child| child.start_kill(),
            #[cfg(unix)]
            |group| nix::sys::signal::killpg(group, None),
        )
        .await
    }

    fn begin_cleanup(
        &mut self,
        mut signal: impl FnMut(&mut dyn ChildWrapper) -> std::io::Result<()>,
    ) -> Result<(), LocalAgentError> {
        match self.cleanup_state {
            CleanupState::Complete => return Ok(()),
            CleanupState::Failed => return Err(LocalAgentError::CleanupFailed),
            CleanupState::Ready => {
                let deadline = Instant::now() + CLEANUP_DEADLINE;
                // This transition must precede try_wait and the signal call.
                // Cancelling a later wait cannot grant another action to the
                // outer cleanup or Drop, even if the group number is reused.
                self.cleanup_state = CleanupState::Waiting { deadline };
                if self.child.inner_mut().try_wait().is_err() || Instant::now() >= deadline {
                    self.cleanup_state = CleanupState::Failed;
                    return Err(LocalAgentError::CleanupFailed);
                }
                #[cfg(all(test, unix))]
                self.cleanup_signal_attempts.fetch_add(1, Ordering::Relaxed);
                if let Err(error) = signal(self.child.as_mut()) {
                    // EPERM can describe a zombie-only group on macOS. Reap
                    // and observe under the same deadline, never re-signal a
                    // numeric identity after an await. ESRCH remains absence.
                    if !can_observe_after_signal(&error) {
                        self.cleanup_state = CleanupState::Failed;
                        return Err(LocalAgentError::CleanupFailed);
                    }
                }
            }
            CleanupState::Waiting { .. } | CleanupState::Observing { .. } => {}
        }
        Ok(())
    }

    async fn cleanup_with(
        &mut self,
        signal: impl FnMut(&mut dyn ChildWrapper) -> std::io::Result<()>,
        #[cfg(unix)] observe: impl FnMut(nix::unistd::Pid) -> Result<(), nix::errno::Errno>,
    ) -> Result<(), LocalAgentError> {
        self.begin_cleanup(signal)?;
        if matches!(self.cleanup_state, CleanupState::Complete) {
            return Ok(());
        }
        if let CleanupState::Waiting { deadline } = self.cleanup_state {
            if Instant::now() >= deadline {
                self.cleanup_state = CleanupState::Failed;
                return Err(LocalAgentError::CleanupFailed);
            }
            let reaped = tokio::time::timeout_at(deadline, self.child.wait()).await;
            if !matches!(reaped, Ok(Ok(_))) {
                // Unit-only failure metadata is emitted after the original
                // result is decided; it cannot replace a wait or observation.
                #[cfg(all(test, unix))]
                eprintln!(
                    "unix-cleanup-failure {}",
                    serde_json::json!({"stage":"wrapper_wait","timeout":reaped.is_err(),"wait_errno":reaped.as_ref().ok().and_then(|result|result.as_ref().err()).and_then(std::io::Error::raw_os_error),"native_id":self.child.id(),"saved_group":self.observed_group.map(|group|group.0.as_raw()),"deadline_expired":Instant::now() >= deadline})
                );
                self.cleanup_state = CleanupState::Failed;
                return Err(LocalAgentError::CleanupFailed);
            }
            self.cleanup_state = CleanupState::Observing { deadline };
        }
        let CleanupState::Observing { deadline } = self.cleanup_state else {
            self.cleanup_state = CleanupState::Failed;
            return Err(LocalAgentError::CleanupFailed);
        };
        #[cfg(unix)]
        let absent = match self.observed_group {
            Some(group) => group.wait_until_absent_observed(deadline, observe).await,
            None => Err(LocalAgentError::CleanupFailed),
        };
        #[cfg(windows)]
        let absent = wait_for_empty_job(&self.observed_job, deadline).await;
        #[cfg(not(any(unix, windows)))]
        let absent = Ok::<_, LocalAgentError>(());
        if absent.is_err() || Instant::now() >= deadline {
            self.cleanup_state = CleanupState::Failed;
            return Err(LocalAgentError::CleanupFailed);
        }
        self.cleanup_state = CleanupState::Complete;
        #[cfg(all(test, unix))]
        {
            self.cleaned = true;
        }
        Ok(())
    }
}

#[cfg(windows)]
async fn wait_for_empty_job(job: &win32job::Job, deadline: Instant) -> Result<(), LocalAgentError> {
    // The inner job's wait verifies its own membership. Independently
    // confirm that the outer job also has no remaining process IDs.
    while Instant::now() < deadline {
        if job
            .query_process_id_list()
            .map_err(|_| LocalAgentError::CleanupFailed)?
            .is_empty()
        {
            return Ok(());
        }
        tokio::time::sleep_until((Instant::now() + Duration::from_millis(10)).min(deadline)).await;
    }
    Err(LocalAgentError::CleanupFailed)
}

#[cfg(windows)]
#[derive(Debug)]
struct WindowsExitObserver(std::sync::Arc<win32job::Job>);

#[cfg(windows)]
impl process_wrap::tokio::CommandWrapper for WindowsExitObserver {
    fn wrap_child(
        &mut self,
        child: Box<dyn ChildWrapper>,
        _core: &CommandWrap,
    ) -> std::io::Result<Box<dyn ChildWrapper>> {
        use std::os::windows::io::AsRawHandle;
        let handle = child
            .process_handle()
            .ok_or_else(|| std::io::Error::from(ErrorKind::Unsupported))?;
        self.0
            .assign_process(handle.as_raw_handle() as isize)
            .map_err(std::io::Error::other)?;
        Ok(child)
    }
}

fn can_observe_after_signal(error: &std::io::Error) -> bool {
    #[cfg(unix)]
    if error.raw_os_error().is_some_and(|code| {
        code == nix::errno::Errno::ESRCH as i32 || code == nix::errno::Errno::EPERM as i32
    }) {
        return true;
    }
    error.kind() == ErrorKind::NotFound
}

impl Drop for OwnedChild {
    fn drop(&mut self) {
        if matches!(self.cleanup_state, CleanupState::Ready) {
            self.cleanup_state = CleanupState::Failed;
            #[cfg(all(test, unix))]
            self.cleanup_signal_attempts.fetch_add(1, Ordering::Relaxed);
            let _ = self.child.start_kill();
        }
    }
}

async fn run_command(
    child: &mut OwnedChild,
    input: &[u8],
    mode: OutputMode,
    limits: LocalAgentLimits,
    deadline: Instant,
    cancellation: &RequestCancellation,
    progress: Option<&LocalAskProgress>,
) -> Result<RunOutput, LocalAgentError> {
    observe(progress, LocalAskStage::ProcessStarted);
    let pipes = (
        child.child.stdin().take(),
        child.child.stdout().take(),
        child.child.stderr().take(),
    );
    let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
        // Even setup failures own a live process group or Job. Close the
        // remaining handles before the bounded cleanup and preserve failures.
        drop(pipes);
        observe(progress, LocalAskStage::Finalizing);
        child.cleanup().await?;
        return Err(LocalAgentError::PipeFailed);
    };
    let budget = AtomicUsize::new(0);
    let result = {
        let operation = async {
            let write = async {
                let mut stdin = stdin;
                stdin
                    .write_all(input)
                    .await
                    .map_err(|_| LocalAgentError::PipeFailed)?;
                if !input.is_empty() {
                    stdin
                        .write_all(b"\n")
                        .await
                        .map_err(|_| LocalAgentError::PipeFailed)?;
                }
                stdin
                    .shutdown()
                    .await
                    .map_err(|_| LocalAgentError::PipeFailed)?;
                drop(stdin);
                observe(progress, LocalAskStage::InputDelivered);
                Ok::<_, LocalAgentError>(())
            };
            let pipes = async {
                let (_, output, _) = tokio::try_join!(
                    write,
                    read_stdout(stdout, mode, limits, &budget, progress),
                    discard_stderr(stderr, limits.output_bytes, &budget),
                )?;
                Ok::<_, LocalAgentError>(output)
            };
            tokio::pin!(pipes);
            // Wait for the leader concurrently with pipe draining. Descendants
            // may inherit those pipes; leader exit must trigger their stop
            // instead of waiting for EOF until the request deadline.
            let (status, output) = {
                let leader = child.child.inner_mut().wait();
                tokio::pin!(leader);
                tokio::select! {
                    biased;
                    status = &mut leader => (status.map_err(|_| LocalAgentError::ProcessFailed)?, None),
                    output = &mut pipes => {
                        let output=match output {
                            Ok(output)=>output,
                            Err(error)=> {
                                #[cfg(unix)] if matches!(mode,OutputMode::GuardedProtocol(..)) && error==LocalAgentError::PipeFailed {
                                    // A rejecting launcher may close stdin before a large
                                    // reviewed payload is delivered. Preserve its typed
                                    // refusal; the outer deadline/cancel still owns cleanup.
                                    let status=leader.await.map_err(|_|LocalAgentError::ProcessFailed)?;
                                    if let Some(refusal)=super::bootstrap::exit_error(status.code()) {return Err(refusal);}
                                }
                                return Err(error);
                            }
                        };
                        (leader.await.map_err(|_| LocalAgentError::ProcessFailed)?, Some(output))
                    },
                }
            };
            observe(progress, LocalAskStage::Finalizing);
            child.cleanup().await?;
            let stdout = match output {
                Some(output) => output,
                None => tokio::time::timeout(CLEANUP_DEADLINE, pipes)
                    .await
                    .map_err(|_| LocalAgentError::CleanupFailed)??,
            };
            if !status.success() {
                #[cfg(unix)]
                if matches!(mode, OutputMode::GuardedProtocol(..))
                    && let Some(error) = super::bootstrap::exit_error(status.code())
                {
                    return Err(error);
                }
                return Err(LocalAgentError::ProcessFailed);
            }
            match stdout {
                RunOutput::Incomplete(error) => Err(error),
                output => {
                    // A leader can exit with unread bytes still in the pipe.
                    // Never release a held credential prefix before the last
                    // frame, the exit status and process cleanup are verified.
                    if let Some(progress) = progress {
                        progress.flush_delta()?;
                    }
                    Ok(output)
                }
            }
        };
        tokio::select! {
            biased;
            _ = cancellation.wait_cancelled() => Err(LocalAgentError::Cancelled),
            _ = tokio::time::sleep_until(deadline) => Err(LocalAgentError::Timeout),
            result = operation => result,
        }
    };
    // Cleanup also runs after a successful leader exit: a child may have closed
    // its pipes and kept running. Never preserve those contained descendants.
    observe(progress, LocalAskStage::Finalizing);
    child.cleanup().await?;
    result
}

fn observe(progress: Option<&LocalAskProgress>, stage: LocalAskStage) {
    if let Some(progress) = progress {
        progress.observe(stage);
    }
}

fn add_bytes(budget: &AtomicUsize, bytes: usize, limit: usize) -> Result<(), LocalAgentError> {
    if budget
        .fetch_add(bytes, Ordering::Relaxed)
        .saturating_add(bytes)
        > limit
    {
        return Err(LocalAgentError::OutputTooLarge);
    }
    Ok(())
}

async fn read_stdout(
    mut reader: impl AsyncRead + Unpin,
    mode: OutputMode,
    limits: LocalAgentLimits,
    budget: &AtomicUsize,
    progress: Option<&LocalAskProgress>,
) -> Result<RunOutput, LocalAgentError> {
    let mut bytes = Zeroizing::new(Vec::new());
    // This buffer spans await points and would otherwise be copied through
    // nested join/select state machines on the caller's native thread stack.
    let mut chunk = vec![0_u8; 8192];
    let mut protocol = match mode {
        OutputMode::Text => None,
        OutputMode::Protocol(kind, version, partial)
        | OutputMode::GuardedProtocol(kind, version, partial) => Some(
            AnswerStream::new(kind, limits)
                .with_probed_version(version)
                .with_partial_messages(partial),
        ),
    };
    loop {
        let count = reader
            .read(chunk.as_mut_slice())
            .await
            .map_err(|_| LocalAgentError::PipeFailed)?;
        if count == 0 {
            break;
        }
        add_bytes(budget, count, limits.output_bytes)?;
        for byte in &chunk[..count] {
            if let Some(protocol) = &mut protocol {
                if *byte == b'\n' {
                    if bytes.last() == Some(&b'\r') {
                        bytes.pop();
                    }
                    protocol.frame(&bytes)?;
                    // A complete frame must pass every adapter invariant before
                    // its receipt becomes visible. This is still not an answer.
                    if let Some(delta) = protocol.take_delta()
                        && let Some(progress) = progress
                        && progress.wants_text()
                    {
                        progress.observe_delta(delta)?;
                        // Multiple answer and terminal frames may share a
                        // single pipe read. Give cancellation and consumers a
                        // scheduling point between those validated fragments.
                        tokio::task::yield_now().await;
                    }
                    if protocol.started() {
                        observe(progress, LocalAskStage::ProtocolStarted);
                    }
                    if protocol.completed() {
                        observe(progress, LocalAskStage::ProtocolCompleted);
                    }
                    bytes.clear();
                } else {
                    if bytes.len() >= limits.line_bytes {
                        return Err(LocalAgentError::OutputTooLarge);
                    }
                    bytes.push(*byte);
                }
            } else {
                bytes.push(*byte);
            }
        }
    }
    match protocol {
        Some(protocol) => {
            // Newline termination distinguishes complete JSONL from a truncated
            // final write, even when that write happens to be valid JSON.
            if !bytes.is_empty() {
                return Ok(RunOutput::Incomplete(LocalAgentError::InvalidProtocol));
            }
            Ok(match protocol.finish() {
                Ok((answer, frames)) => RunOutput::Answer(answer, frames),
                Err(error) => RunOutput::Incomplete(error),
            })
        }
        None => Ok(RunOutput::Text(bytes)),
    }
}

async fn discard_stderr(
    mut reader: impl AsyncRead + Unpin,
    output_limit: usize,
    budget: &AtomicUsize,
) -> Result<(), LocalAgentError> {
    let mut discarded = 0usize;
    let mut chunk = vec![0_u8; 8192];
    loop {
        let count = reader
            .read(chunk.as_mut_slice())
            .await
            .map_err(|_| LocalAgentError::PipeFailed)?;
        if count == 0 {
            return Ok(());
        }
        add_bytes(budget, count, output_limit)?;
        discarded = discarded.saturating_add(count);
        if discarded > STDERR_BYTES {
            return Err(LocalAgentError::OutputTooLarge);
        }
    }
}

fn check_cancelled(cancellation: &RequestCancellation) -> Result<(), LocalAgentError> {
    if cancellation.is_cancelled() {
        Err(LocalAgentError::Cancelled)
    } else {
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod unix_cleanup_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::{ContextDraft, LocalAskDiagnostic, LocalAskDiagnostics, LocalAskErrorKind};

    fn owned_test_command() -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "no_matching_fixture", "--list"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        command
    }

    #[tokio::test]
    async fn interrupted_wait_keeps_its_deadline_and_single_signal() {
        let mut child = OwnedChild::spawn(owned_test_command()).unwrap();
        child.begin_cleanup(|child| child.start_kill()).unwrap();
        let CleanupState::Waiting { deadline } = child.cleanup_state else {
            panic!("missing original deadline");
        };
        child
            .begin_cleanup(|_| panic!("second termination"))
            .unwrap();
        assert!(matches!(
            child.cleanup_state,
            CleanupState::Waiting { deadline: resumed } if resumed == deadline
        ));
        // Simulate expiry while the original caller is being dropped.
        child.cleanup_state = CleanupState::Waiting {
            deadline: Instant::now(),
        };
        for _ in 0..2 {
            assert_eq!(
                child
                    .cleanup_with(
                        |_| panic!("rearmed termination after expiry"),
                        #[cfg(unix)]
                        |_| panic!("observation after expiry"),
                    )
                    .await,
                Err(LocalAgentError::CleanupFailed)
            );
        }
        // The fixture owns the underlying wait even after injected expiry.
        tokio::time::timeout(CLEANUP_DEADLINE, child.child.wait())
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn aborted_scratch_retains_the_original_close_owner() {
        let parent = tempfile::tempdir().unwrap();
        for (tracked, interrupted_wait) in [(false, false), (true, false), (true, true)] {
            let tasks = crate::AiTaskTracker::default();
            let (diagnostics, receipt) = LocalAskDiagnostics::channel();
            let launch = async {
                let mut scratch =
                    Scratch::create_in(parent.path().to_owned(), diagnostics.into_sink()).unwrap();
                let mut command = owned_test_command();
                command.current_dir(&scratch.workspace);
                let child = scratch
                    .start(
                        command,
                        Instant::now() + CLEANUP_DEADLINE,
                        &RequestCancellation::new(),
                    )
                    .unwrap();
                if interrupted_wait {
                    child.begin_cleanup(|child| child.start_kill()).unwrap();
                }
                scratch
            };
            let scratch = if tracked {
                tasks.track(launch).await
            } else {
                launch.await
            };
            let path = scratch.tree.as_ref().unwrap().path().to_owned();
            #[cfg(unix)]
            let attempts = scratch
                .active
                .as_ref()
                .unwrap()
                .child
                .cleanup_signal_attempts
                .clone();
            // Drop outside the task-local scope. On this current-thread runtime
            // no asynchronous cleanup can run until the test yields.
            drop(scratch);
            assert!(path.is_dir());
            assert_eq!(tasks.pending(), usize::from(tracked));
            #[cfg(unix)]
            assert_eq!(attempts.load(Ordering::Relaxed), 1);
            let facts = tokio::time::timeout(Duration::from_secs(5), async {
                let mut facts = Vec::new();
                loop {
                    match receipt.try_recv() {
                        Ok(fact) => facts.push(fact),
                        Err(std::sync::mpsc::TryRecvError::Disconnected)
                            if tasks.pending() == 0 =>
                        {
                            break facts;
                        }
                        Err(_) => tokio::time::sleep(Duration::from_millis(2)).await,
                    }
                }
            })
            .await
            .unwrap();
            assert_eq!(
                facts,
                [
                    LocalAskDiagnostic::ResultBeforeClose {
                        result: Err(LocalAskErrorKind::Cancelled)
                    },
                    LocalAskDiagnostic::CloseResult { result: Ok(()) },
                ]
            );
            assert_eq!(tasks.revision(), u64::from(tracked));
            assert!(!path.exists());
            #[cfg(unix)]
            assert_eq!(attempts.load(Ordering::Relaxed), 1);
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn abort_holds_reviewed_directory_until_job_cleanup() {
        let parent = tempfile::tempdir().unwrap();
        let selected = parent.path().join("selected");
        let moved = parent.path().join("moved");
        std::fs::create_dir(&selected).unwrap();
        let tasks = crate::AiTaskTracker::default();
        let cancel = RequestCancellation::new();
        let scratch = tasks
            .track(async {
                let mut scratch =
                    Scratch::create_in(parent.path().to_owned(), DiagnosticSink::default())
                        .unwrap();
                scratch.reviewed_directory =
                    crate::LocalAgentWorkingDirectory::Selected(selected.clone())
                        .validate_directory(LocalAgentKind::ClaudeCode, &cancel)
                        .await
                        .unwrap();
                // Use a different cwd so only the review holds the selected path.
                let mut command = owned_test_command();
                command.current_dir(&scratch.workspace);
                scratch
                    .start(command, Instant::now() + CLEANUP_DEADLINE, &cancel)
                    .unwrap();
                scratch
            })
            .await;
        drop(scratch);
        assert_eq!(tasks.pending(), 1);
        // Current-thread Tokio cannot poll the handoff until this test yields.
        assert!(std::fs::rename(&selected, &moved).is_err());
        tokio::time::timeout(Duration::from_secs(5), async {
            while tasks.pending() != 0 {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .unwrap();
        std::fs::rename(&selected, &moved).unwrap();
        assert_eq!(tasks.revision(), 1);
    }

    #[tokio::test]
    async fn process_cleanup_success_and_failure_never_rearm_termination() {
        for inject_failure in [false, true] {
            let mut owned = OwnedChild::spawn(owned_test_command()).unwrap();
            let mut attempts = 0;
            for _ in 0..2 {
                let result = owned
                    .cleanup_with(
                        |child| {
                            attempts += 1;
                            let result = child.start_kill();
                            if inject_failure {
                                Err(std::io::Error::other("fixture signal failure"))
                            } else {
                                result
                            }
                        },
                        #[cfg(unix)]
                        |group| nix::sys::signal::killpg(group, None),
                    )
                    .await;
                assert_eq!(
                    result,
                    if inject_failure {
                        Err(LocalAgentError::CleanupFailed)
                    } else {
                        Ok(())
                    }
                );
            }
            assert_eq!(attempts, 1);
            if inject_failure {
                // The deliberately failed observation is sticky, but the
                // test still owns the underlying child's native wait.
                tokio::time::timeout(CLEANUP_DEADLINE, owned.child.wait())
                    .await
                    .unwrap()
                    .unwrap();
            }
        }
    }

    #[tokio::test]
    async fn setup_without_piped_stdio_still_observes_finalization_and_reaps() {
        let (progress, receiver) = LocalAskProgress::channel();
        let mut child = OwnedChild::spawn(owned_test_command()).unwrap();
        let result = run_command(
            &mut child,
            b"",
            OutputMode::Text,
            LocalAgentLimits::default(),
            Instant::now() + Duration::from_secs(5),
            &RequestCancellation::new(),
            Some(&progress),
        )
        .await;
        assert!(matches!(result, Err(LocalAgentError::PipeFailed)));
        assert_eq!(receiver.try_recv(), Ok(LocalAskStage::ProcessStarted));
        assert_eq!(receiver.try_recv(), Ok(LocalAskStage::Finalizing));
        assert!(receiver.try_recv().is_err());
    }

    #[tokio::test]
    async fn ask_reports_real_scratch_creation_failure_without_starting_a_cli() {
        let root = tempfile::tempdir().unwrap();
        let executable = root.path().join("private-executable");
        std::fs::write(&executable, b"not an executable and must never be spawned").unwrap();
        let config = LocalAgentConfig::new(
            LocalAgentKind::Codex,
            executable,
            root.path().join("missing-private-parent"),
            "test-model",
        )
        .unwrap();
        let review = config
            .prepare(ContextDraft::new("synthetic private context"), &[], 4096)
            .unwrap();
        let (diagnostics, receiver) = LocalAskDiagnostics::channel();
        let (progress, stages) = LocalAskProgress::channel();
        let signal = RequestCancellation::new();
        let result = tokio::time::timeout(
            Duration::from_secs(5),
            LocalAgentClient.ask_with_progress(
                review.approve(),
                LocalAgentCredential::new("synthetic-private-credential").unwrap(),
                &signal,
                progress.with_diagnostics(diagnostics),
            ),
        )
        .await
        .unwrap();
        assert!(matches!(result, Err(LocalAgentError::ScratchFailed)));
        let event = receiver.try_recv().unwrap();
        assert!(matches!(
            event,
            LocalAskDiagnostic::Io {
                operation: LocalAskOperation::ScratchCreate,
                kind: ErrorKind::NotFound,
                // tempfile's private path wrapper does not expose OS errno.
                raw_os_error: None,
            }
        ));
        let debug = format!("{event:?}");
        for private in [
            root.path().to_str().unwrap(),
            "private-executable",
            "missing-private-parent",
            "synthetic private context",
            "synthetic-private-credential",
        ] {
            assert!(!debug.contains(private));
        }
        assert_eq!(
            stages.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        );
        assert_eq!(
            receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        );
    }

    #[test]
    fn existing_home_object_reports_the_subdirectory_failure() {
        let tree = tempfile::tempdir().unwrap();
        std::fs::write(tree.path().join("home"), b"owned obstruction").unwrap();
        let (diagnostics, receiver) = LocalAskDiagnostics::channel();
        assert!(matches!(
            Scratch::populate(tree, diagnostics.into_sink()),
            Err(LocalAgentError::ScratchFailed)
        ));
        assert!(matches!(
            receiver.try_recv(),
            Ok(LocalAskDiagnostic::Io {
                operation: LocalAskOperation::ScratchHomeCreate,
                kind: ErrorKind::AlreadyExists,
                raw_os_error: Some(_),
            })
        ));
    }

    #[test]
    fn directory_at_marker_location_reports_marker_io_failure() {
        let workspace = tempfile::tempdir().unwrap();
        std::fs::create_dir(workspace.path().join(".keelshell-isolated-workspace")).unwrap();
        let (diagnostics, receiver) = LocalAskDiagnostics::channel();
        assert_eq!(
            Scratch::write_marker(workspace.path(), &diagnostics.into_sink()),
            Err(LocalAgentError::ScratchFailed)
        );
        // Windows and Unix categorize writing over a directory differently.
        assert!(matches!(
            receiver.try_recv(),
            Ok(LocalAskDiagnostic::Io {
                operation: LocalAskOperation::ScratchMarkerWrite,
                raw_os_error: Some(_),
                ..
            })
        ));
    }

    #[tokio::test]
    async fn successful_close_preserves_the_original_reply_or_nested_error() {
        for original in [
            Ok("synthetic private answer"),
            Err(LocalAgentError::Timeout),
            Err(LocalAgentError::CleanupFailed),
            Err(LocalAgentError::Context(crate::AiError::HttpStatus(599))),
        ] {
            let parent = tempfile::tempdir().unwrap();
            let (diagnostics, receiver) = LocalAskDiagnostics::channel();
            let scratch =
                Scratch::create_in(parent.path().to_owned(), diagnostics.into_sink()).unwrap();
            let tree_path = scratch.tree.as_ref().unwrap().path().to_owned();
            let before = original
                .as_ref()
                .map(|_| ())
                .map_err(LocalAskErrorKind::from);
            let result = tokio::time::timeout(Duration::from_secs(5), scratch.finish(original))
                .await
                .unwrap();
            assert_eq!(
                result.as_ref().map(|_| ()).map_err(LocalAskErrorKind::from),
                before
            );
            if before.is_ok() {
                assert_eq!(result.unwrap(), "synthetic private answer");
            } else if before == Err(LocalAskErrorKind::Context) {
                assert_eq!(
                    result,
                    Err(LocalAgentError::Context(crate::AiError::HttpStatus(599)))
                );
            }
            assert!(!tree_path.exists());
            let events: Vec<_> = std::iter::from_fn(|| receiver.try_recv().ok()).collect();
            assert_eq!(
                events,
                [
                    LocalAskDiagnostic::ResultBeforeClose { result: before },
                    LocalAskDiagnostic::CloseResult { result: Ok(()) },
                ]
            );
        }
    }

    #[tokio::test]
    async fn real_close_failure_keeps_the_preclose_result_and_original_override() {
        for original in [
            Ok("synthetic private answer"),
            Err(LocalAgentError::Timeout),
            Err(LocalAgentError::CleanupFailed),
            Err(LocalAgentError::DirectoryUnsupported),
        ] {
            let parent = tempfile::tempdir().unwrap();
            let (diagnostics, receiver) = LocalAskDiagnostics::channel();
            let scratch =
                Scratch::create_in(parent.path().to_owned(), diagnostics.into_sink()).unwrap();
            let tree_path = scratch.tree.as_ref().unwrap().path().to_owned();
            // An actual filesystem type change makes TempDir::close fail without
            // permissions assumptions (including privileged CI users) or races.
            std::fs::remove_dir_all(&tree_path).unwrap();
            std::fs::write(&tree_path, b"owned replacement, removed with parent").unwrap();
            let before = original
                .as_ref()
                .map(|_| ())
                .map_err(LocalAskErrorKind::from);
            assert_eq!(
                tokio::time::timeout(Duration::from_secs(5), scratch.finish(original))
                    .await
                    .unwrap(),
                Err(LocalAgentError::ScratchFailed)
            );
            let events: Vec<_> = std::iter::from_fn(|| receiver.try_recv().ok()).collect();
            assert!(matches!(
                events.as_slice(),
                [
                    LocalAskDiagnostic::ResultBeforeClose { result },
                    LocalAskDiagnostic::Io {
                        operation: LocalAskOperation::ScratchClose,
                        raw_os_error: None,
                        ..
                    },
                    LocalAskDiagnostic::CloseResult {
                        result: Err(LocalAskErrorKind::ScratchFailed),
                    },
                ] if *result == before
            ));
        }
    }

    #[tokio::test]
    async fn dropped_diagnostics_do_not_change_scratch_cleanup_or_error_precedence() {
        for obstruct_close in [false, true] {
            let parent = tempfile::tempdir().unwrap();
            let (diagnostics, receiver) = LocalAskDiagnostics::channel();
            drop(receiver);
            let scratch =
                Scratch::create_in(parent.path().to_owned(), diagnostics.into_sink()).unwrap();
            let tree_path = scratch.tree.as_ref().unwrap().path().to_owned();
            if obstruct_close {
                std::fs::remove_dir_all(&tree_path).unwrap();
                std::fs::write(&tree_path, b"owned obstruction").unwrap();
            }
            assert_eq!(
                tokio::time::timeout(
                    Duration::from_secs(5),
                    scratch.finish(Err::<(), _>(LocalAgentError::Cancelled)),
                )
                .await
                .unwrap(),
                Err(if obstruct_close {
                    LocalAgentError::ScratchFailed
                } else {
                    LocalAgentError::Cancelled
                })
            );
            assert_eq!(tree_path.exists(), obstruct_close);
        }
    }

    #[test]
    fn local_agent_futures_keep_pipe_buffers_on_the_heap() {
        fn pipe_size<F>(_: impl FnOnce(tokio::io::Empty, &'static AtomicUsize) -> F) -> usize {
            std::mem::size_of::<F>()
        }
        fn probe_size<F>(
            _: impl FnOnce(
                &'static LocalAgentClient,
                &'static LocalAgentConfig,
                &'static RequestCancellation,
            ) -> F,
        ) -> usize {
            std::mem::size_of::<F>()
        }
        fn ask_size<F>(
            _: impl FnOnce(
                &'static LocalAgentClient,
                ApprovedLocalAsk,
                LocalAgentCredential,
                &'static RequestCancellation,
            ) -> F,
        ) -> usize {
            std::mem::size_of::<F>()
        }
        // Measure the unpolled state machines without spawning a CLI or using
        // credentials. Nested select/join futures must not embed pipe buffers.
        let sizes = [
            (
                "stdout",
                pipe_size(|reader, budget| {
                    read_stdout(
                        reader,
                        OutputMode::Text,
                        LocalAgentLimits::default(),
                        budget,
                        None,
                    )
                }),
                4 * 1024,
            ),
            (
                "stderr",
                pipe_size(|reader, budget| discard_stderr(reader, 1024 * 1024, budget)),
                4 * 1024,
            ),
            (
                "probe",
                probe_size(|client, config, cancellation| client.probe(config, cancellation)),
                16 * 1024,
            ),
            (
                "ask",
                ask_size(|client, approved, credential, cancellation| {
                    client.ask(approved, credential, cancellation)
                }),
                16 * 1024,
            ),
        ];
        for (name, size, _) in sizes {
            eprintln!("local agent {name} future: {size} bytes");
        }
        for (name, size, limit) in sizes {
            assert!(size < limit, "local agent {name} future uses {size} bytes");
        }
    }

    #[test]
    fn version_parser_requires_canonical_three_component_supplier_output() {
        assert_eq!(
            parse_version(LocalAgentKind::Codex, b"codex-cli 0.160.0\n").unwrap(),
            LocalAgentVersion(0, 160, 0)
        );
        assert_eq!(
            parse_version(LocalAgentKind::ClaudeCode, b"2.1.285 (Claude Code)\n").unwrap(),
            LocalAgentVersion(2, 1, 285)
        );
        for bytes in [
            b"codex-cli 0.160.0-private-data".as_slice(),
            b"0.160.0",
            b"codex-cli 0.160.0.1",
            b"codex-cli 0.160.01",
            b"codex-cli 00.160.1",
        ] {
            assert_eq!(
                parse_version(LocalAgentKind::Codex, bytes),
                Err(LocalAgentError::UnsupportedVersion)
            );
        }
    }

    #[test]
    fn version_parser_admits_any_strict_three_component_release() {
        for version in [(0, 160, 0), (0, 175, 0), (9, 8, 7), (99, 123, 456)] {
            let expected = LocalAgentVersion(version.0, version.1, version.2);
            let text = format!("{}.{}.{}", version.0, version.1, version.2);
            assert_eq!(LocalAgentVersion::parse(&text), Some(expected));
            assert_eq!(
                parse_version(
                    LocalAgentKind::Codex,
                    format!("codex-cli {text}\n").as_bytes()
                ),
                Ok(expected)
            );
            assert_eq!(
                parse_version(
                    LocalAgentKind::ClaudeCode,
                    format!("{text} (Claude Code)\n").as_bytes()
                ),
                Ok(expected)
            );
        }
        for version in ["0.160", "0.160.1-private", "0.160.01", "0.160.1\n"] {
            assert_eq!(LocalAgentVersion::parse(version), None);
        }
        assert_eq!(
            parse_version(LocalAgentKind::ClaudeCode, b"2.1.286 (Claude Code)\n"),
            Ok(LocalAgentVersion(2, 1, 286))
        );
    }

    #[test]
    fn effective_features_must_all_be_known_false_without_duplicates() {
        let features = DISABLED_CODEX_FEATURES
            .iter()
            .map(|name| format!("{name} stable false\n"))
            .collect::<String>();
        assert!(check_codex_features(features.as_bytes()).is_ok());
        assert_eq!(
            check_codex_features(
                features
                    .replace("hooks stable false", "hooks stable true")
                    .as_bytes()
            ),
            Err(LocalAgentError::IsolationUnsupported)
        );
        assert_eq!(
            check_codex_features(format!("{features}hooks stable false\n").as_bytes()),
            Err(LocalAgentError::IsolationUnsupported)
        );
    }

    #[test]
    fn codex_feature_rows_require_one_unambiguous_final_boolean() {
        let mut features = DISABLED_CODEX_FEATURES
            .iter()
            .map(|name| format!("{name}\tunder development\tfalse\r\n"))
            .collect::<String>();
        features.push_str("unrelated_future_flag beta true false\n");
        assert_eq!(check_codex_features(features.as_bytes()), Ok(()));
        for name in DISABLED_CODEX_FEATURES {
            let original = format!("{name}\tunder development\tfalse");
            for row in [
                format!("{name} stable true false"),
                format!("{name} false under development false"),
                format!("{name} under TRUE development false"),
                format!("{name} stable false trailing"),
                format!("{name} stable FALSE"),
                format!("{name}\n{original}"),
            ] {
                let invalid = features.replacen(&original, &row, 1);
                assert_eq!(
                    check_codex_features(invalid.as_bytes()),
                    Err(LocalAgentError::IsolationUnsupported),
                    "{row}"
                );
            }
        }
    }

    #[test]
    fn codex_host_and_discovery_reject_competing_boolean_columns() {
        let host = "code_mode_host under development false";
        let discovery = "skip_host_skill_discovery under development true";
        let valid = format!("{host}\r\n{discovery}\r\n");
        assert_eq!(check_codex_host_and_discovery(valid.as_bytes()), Ok(()));
        for invalid in [
            format!("code_mode_host stable true false\n{discovery}"),
            format!("code_mode_host stable false false\n{discovery}"),
            format!("{host}\nskip_host_skill_discovery stable false true"),
            format!("{host}\nskip_host_skill_discovery stable true true"),
            format!("{host}\nskip_host_skill_discovery False experimental true"),
            format!("{valid}skip_host_skill_discovery"),
            format!("{valid}code_mode_host"),
        ] {
            assert_eq!(
                check_codex_host_and_discovery(invalid.as_bytes()),
                Err(LocalAgentError::IsolationUnsupported),
                "{invalid}"
            );
        }
    }

    #[tokio::test]
    async fn expired_or_cancelled_catalog_check_cannot_enable_ask() {
        let root = tempfile::tempdir().unwrap();
        let scratch =
            Scratch::create_in(root.path().to_owned(), DiagnosticSink::default()).unwrap();
        codex::create(&scratch.home, "test").unwrap();
        let cancel = RequestCancellation::new();
        assert_eq!(
            scratch
                .verify_catalog("test", Instant::now(), &cancel)
                .await,
            Err(LocalAgentError::Timeout)
        );
        cancel.cancel();
        assert_eq!(
            scratch
                .verify_catalog("test", Instant::now() + PROBE_DEADLINE, &cancel)
                .await,
            Err(LocalAgentError::Cancelled)
        );
        scratch.close().await.unwrap();
    }

    #[test]
    fn selected_codex_requires_one_disabled_host_and_one_skip_discovery() {
        let features = "skip_host_skill_discovery under_development true\ncode_mode_host under_development false\n";
        assert!(check_codex_host_and_discovery(features.as_bytes()).is_ok());
        for invalid in [
            features.replace(
                "host under_development false",
                "host under_development true",
            ),
            features.replace(
                "discovery under_development true",
                "discovery under_development false",
            ),
            "skip_host_skill_discovery under_development true\n".to_owned(),
            "code_mode_host under_development false\n".to_owned(),
            format!("{features}code_mode_host under_development false\n"),
            format!("{features}skip_host_skill_discovery under_development true\n"),
        ] {
            assert_eq!(
                check_codex_host_and_discovery(invalid.as_bytes()),
                Err(LocalAgentError::IsolationUnsupported)
            );
        }
    }

    #[test]
    fn codex_host_must_be_effectively_disabled_on_every_path() {
        assert!(check_codex_host_disabled(b"code_mode_host stable false\n").is_ok());
        for invalid in [
            "code_mode_host stable true\n",
            "",
            "code_mode_host stable false\ncode_mode_host stable false\n",
        ] {
            assert_eq!(
                check_codex_host_disabled(invalid.as_bytes()),
                Err(LocalAgentError::IsolationUnsupported)
            );
        }
    }

    #[tokio::test]
    async fn jsonl_reader_handles_split_utf8_and_requires_final_newline() {
        use tokio::io::AsyncWriteExt;
        let (mut writer, reader) = tokio::io::duplex(64);
        let frames = "{\"type\":\"thread.started\",\"thread_id\":\"t\"}\n{\"type\":\"turn.started\"}\n{\"type\":\"item.completed\",\"item\":{\"id\":\"a\",\"type\":\"agent_message\",\"text\":\"中文完整\"}}\n{\"type\":\"turn.completed\",\"usage\":{}}\n";
        let write = tokio::spawn(async move {
            for byte in frames.as_bytes() {
                writer.write_all(&[*byte]).await.unwrap();
            }
        });
        let budget = AtomicUsize::new(0);
        let output = read_stdout(
            reader,
            OutputMode::Protocol(LocalAgentKind::Codex, LocalAgentVersion(0, 160, 0), false),
            LocalAgentLimits::default(),
            &budget,
            None,
        )
        .await
        .unwrap();
        write.await.unwrap();
        let RunOutput::Answer(answer, _) = output else {
            panic!("expected answer")
        };
        assert_eq!(answer.as_str(), "中文完整");
        let bytes = frames.trim_end().as_bytes();
        assert!(matches!(
            read_stdout(
                bytes,
                OutputMode::Protocol(LocalAgentKind::Codex, LocalAgentVersion(0, 160, 0), false),
                LocalAgentLimits::default(),
                &AtomicUsize::new(0),
                None,
            )
            .await
            .unwrap(),
            RunOutput::Incomplete(LocalAgentError::InvalidProtocol)
        ));
    }

    #[tokio::test]
    async fn jsonl_reader_forwards_typed_text_events_without_authority() {
        let frames = b"{\"type\":\"thread.started\",\"thread_id\":\"t\"}\n{\"type\":\"turn.started\"}\n{\"type\":\"item.completed\",\"item\":{\"id\":\"a\",\"type\":\"agent_message\",\"text\":\"review this command\"}}\n{\"type\":\"turn.completed\",\"usage\":{}}\n";
        let (progress, receiver) = LocalAskProgress::channel_with_events();
        let output = read_stdout(
            frames.as_slice(),
            OutputMode::Protocol(LocalAgentKind::Codex, LocalAgentVersion(0, 160, 0), false),
            LocalAgentLimits::default(),
            &AtomicUsize::new(0),
            Some(&progress),
        )
        .await
        .unwrap();
        assert!(matches!(output, RunOutput::Answer(_, _)));
        assert_eq!(
            receiver.try_recv_text().unwrap(),
            super::super::LocalAskTextEvent::Delta("review this command".to_owned())
        );
    }
}
