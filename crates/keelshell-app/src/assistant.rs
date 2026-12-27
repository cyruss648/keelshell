//! Explicit-context AI panel. It can propose text, never run a terminal command.
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use gpui_kit::base::{ElementExt, TestTextExt};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    assets::IconName,
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        input::{InputEvent, Textarea, TextareaState},
        label::Label,
        scroll::{Scrollbar, ScrollbarMode},
    },
    *,
};
use keelshell_ai::{
    AiError, CommandProposal, ContextDraft, DiagnosticPlan, DiagnosticRisk, LocalAgentClient,
    LocalAgentCredential, LocalAgentError, LocalAskDiagnostic, LocalAskDiagnostics,
    LocalAskProgress, LocalAskStage, LocalAskTextEvent, PreparedLocalAsk, PreparedRequest,
    ProviderClient, ProviderConfig, ProviderProtocol, RedactionReport, RequestCancellation,
};
use keelshell_core::{
    AiApiStyle, AiAuthentication, AiBackend, AiProfileCatalog, KnowledgeCaptureType,
    KnowledgeDocument, KnowledgeError, KnowledgeExclusionReason, KnowledgeSaveBlock,
    KnowledgeSelection, KnowledgeService, KnowledgeSourceKind, MarkdownArtifact, NamedAiProfile,
    SaveDisposition, SavedKnowledgeEntry, SelectedFact, SourceBinding,
};
use tokio::runtime::Runtime;
use uuid::Uuid;
use zeroize::Zeroizing;

mod agent;
#[path = "assistant/command_review_target.rs"]
mod command_review_target;
mod knowledge_context;
pub(crate) mod knowledge_library;
mod request_review;

use crate::{
    ai_settings::{
        AiTasks, EphemeralCredentials, local_agent_config, local_agent_error, provider_error,
        uses_api_key,
    },
    i18n::{Message, t},
};

pub enum AssistantEvent {
    Capture {
        selection_only: bool,
        previous_run: Option<Uuid>,
    },
    OpenSettings,
    AgentStart {
        run_id: Uuid,
        session_id: String,
    },
    AgentPrepareFile {
        run_id: Uuid,
        action_id: Uuid,
        action: keelshell_ai::AgentAction,
    },
    AgentExecute {
        run_id: Uuid,
        action_id: Uuid,
        action: keelshell_ai::AgentAction,
    },
    AgentStop {
        run_id: Uuid,
    },
    AgentProposed {
        run_id: Uuid,
        action_id: Uuid,
        action: keelshell_ai::AgentAction,
    },
    AgentActionRejected {
        run_id: Uuid,
        action_id: Uuid,
    },
    SelectProfile(Uuid),
    Suggestion {
        command: String,
        session_id: String,
    },
    SaveSuggestion {
        command: String,
        target: String,
        session_id: String,
        review_id: Uuid,
        reviewed_at: std::time::Instant,
        response_revision: u64,
    },
    SaveKnowledge {
        review_id: Uuid,
    },
    ReloadKnowledge {
        review_id: Uuid,
    },
    ManageKnowledge {
        review_id: Uuid,
    },
    ReloadKnowledgeLibrary {
        token: Uuid,
    },
}

/// The scope of the terminal snapshot captured by an explicit user action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KnowledgeCaptureKind {
    /// Text selected in the terminal emulator.
    Selection,
    /// The currently visible terminal screen.
    VisibleScreen,
}

/// Immutable metadata captured at the same explicit action as the terminal text.
pub(crate) struct KnowledgeCaptureSnapshot {
    pub(crate) text: String,
    pub(crate) host: String,
    pub(crate) session_id: String,
    pub(crate) source_id: Uuid,
    pub(crate) revision: u64,
    pub(crate) captured_at: u64,
    pub(crate) kind: KnowledgeCaptureKind,
}

impl KnowledgeCaptureKind {
    fn title(self) -> &'static str {
        match self {
            Self::Selection => "Explicit terminal selection",
            Self::VisibleScreen => "Visible terminal snapshot",
        }
    }

    fn label(self, cx: &App) -> &'static str {
        match self {
            Self::Selection => t(cx, "明确选择文本", "Explicit selection"),
            Self::VisibleScreen => t(cx, "可见终端快照", "Visible terminal snapshot"),
        }
    }

    fn blank_capture_labels(self) -> (&'static str, &'static str) {
        match self {
            Self::Selection => (
                "已绑定目标，未选中可见文本",
                "Target bound · No visible text selected",
            ),
            Self::VisibleScreen => (
                "已绑定目标，屏幕无可见文本",
                "Target bound · No visible text on screen",
            ),
        }
    }

    fn persistence_type(self) -> KnowledgeCaptureType {
        match self {
            Self::Selection => KnowledgeCaptureType::Selection,
            Self::VisibleScreen => KnowledgeCaptureType::VisibleScreen,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct KnowledgeCapture {
    source_id: Uuid,
    session_id: String,
    source_label: String,
    revision: u64,
    captured_at: u64,
    kind: KnowledgeCaptureKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KnowledgeReviewOutcome {
    Unknown,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KnowledgeSaveState {
    Ready,
    Saving,
    Saved,
    Unknown,
    /// The StateStore revision changed while this review was being saved.
    ///
    /// A conflicted review must be reloaded and reviewed again. It must never
    /// return to `Ready`, because the candidate still carries the stale
    /// snapshot that caused the conflict.
    Conflict,
    /// A user-requested StateStore reload is in progress.
    Reloading,
    /// The last user-requested reload failed; saving remains blocked.
    ReloadFailed,
}

enum PreparedAssistantRequest {
    Api(PreparedRequest),
    Local(PreparedLocalAsk),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ReviewedCommandSuggestion {
    command: String,
    target: String,
    session_id: String,
    review_id: Uuid,
    reviewed_at: std::time::Instant,
    response_revision: u64,
}

const MAX_PENDING_SNIPPET_REVIEWS: usize = 32;
const MAX_STREAMED_RESPONSE_BYTES: usize = 1024 * 1024;

struct LocalRequestProgress {
    revision: u64,
    target: (String, String),
    facts: Vec<LocalAskStage>,
    facts_scroll: ScrollHandle,
    outcome: Option<bool>,
    expanded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssistantWorkflowStep {
    Capture,
    Question,
    Preview,
    Send,
    Review,
    Knowledge,
}

impl AssistantWorkflowStep {
    const ALL: [Self; 6] = [
        Self::Capture,
        Self::Question,
        Self::Preview,
        Self::Send,
        Self::Review,
        Self::Knowledge,
    ];

    fn label(self, cx: &App) -> &'static str {
        match self {
            Self::Capture => t(cx, "捕获", "Capture"),
            Self::Question => t(cx, "提问", "Question"),
            Self::Preview => t(cx, "预览", "Preview"),
            Self::Send => t(cx, "发送", "Send"),
            Self::Review => t(cx, "审核回复", "Review"),
            Self::Knowledge => t(cx, "保存知识", "Save knowledge"),
        }
    }

    fn description(self, cx: &App) -> &'static str {
        match self {
            Self::Capture => t(
                cx,
                "明确选择终端上下文",
                "Select terminal context explicitly",
            ),
            Self::Question => t(cx, "编辑问题并选择目标", "Edit the question and target"),
            Self::Preview => t(
                cx,
                "核对脱敏输入和目的地",
                "Check the redacted input and destination",
            ),
            Self::Send => t(cx, "确认后才发送", "Confirm before sending"),
            Self::Review => t(
                cx,
                "回复和命令都要人工审核",
                "Review replies and commands manually",
            ),
            Self::Knowledge => t(
                cx,
                "确认结果后再保存本地知识",
                "Confirm the outcome before saving locally",
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssistantWorkflowStepState {
    Locked,
    Active,
    Complete,
}

impl AssistantWorkflowStepState {
    fn label(self, cx: &App) -> &'static str {
        match self {
            Self::Locked => t(cx, "未解锁", "Locked"),
            Self::Active => t(cx, "当前", "Current"),
            Self::Complete => t(cx, "已完成", "Complete"),
        }
    }
}

struct KnowledgePreview {
    review_id: Uuid,
    capture: KnowledgeCapture,
    document: KnowledgeDocument,
    markdown: MarkdownArtifact,
    review_outcome: KnowledgeReviewOutcome,
    save_state: KnowledgeSaveState,
}

impl LocalRequestProgress {
    fn new(revision: u64, target: (String, String)) -> Self {
        Self {
            revision,
            target,
            facts: Vec::with_capacity(8),
            facts_scroll: ScrollHandle::new(),
            outcome: None,
            expanded: false,
        }
    }

    fn headline(&self) -> Message {
        match self.outcome {
            Some(true) => Message::new(
                "回复已验证，清理已完成",
                "Reply verified; cleanup completed",
            ),
            Some(false) => Message::new(
                "请求未成功，未采用候选回复",
                "Request failed; candidate reply not accepted",
            ),
            None if self.facts.contains(&LocalAskStage::Finalizing) => {
                stage_message(LocalAskStage::Finalizing)
            }
            None => self
                .facts
                .last()
                .copied()
                .map(stage_message)
                .unwrap_or_else(|| Message::new("准备本地请求…", "Preparing local request…")),
        }
    }
}

fn stage_message(stage: LocalAskStage) -> Message {
    match stage {
        LocalAskStage::WorkspaceReady => {
            Message::new("运行工作目录已就绪", "Execution working directory ready")
        }
        LocalAskStage::CheckingCli => {
            Message::new("正在检查版本与能力", "Checking version and capabilities")
        }
        LocalAskStage::CliAdmitted => {
            Message::new("版本与能力已准入", "Version and capabilities admitted")
        }
        LocalAskStage::ProcessStarted => Message::new("Ask 进程已启动", "Ask process started"),
        LocalAskStage::InputDelivered => {
            Message::new("审核输入已写入并关闭", "Reviewed stdin written and closed")
        }
        LocalAskStage::ProtocolStarted => {
            Message::new("协议开始回执已验证", "Protocol start receipt validated")
        }
        LocalAskStage::ProtocolCompleted => Message::new(
            "协议结束回执已验证，仍待最终检查",
            "Protocol end receipt validated; final checks pending",
        ),
        LocalAskStage::Finalizing => Message::new(
            "正在收尾，尚未确认清理完成",
            "Finalizing; cleanup not yet confirmed",
        ),
    }
}

impl PreparedAssistantRequest {
    fn preview_json(&self) -> &str {
        match self {
            Self::Api(request) => request.preview_json(),
            Self::Local(request) => request.preview_json(),
        }
    }

    fn destination(&self) -> &str {
        match self {
            Self::Api(request) => request.provider().endpoint(),
            Self::Local(request) => request.config().inference_endpoint(),
        }
    }

    fn request_options_summary(&self, profile: Option<&NamedAiProfile>, cx: &App) -> String {
        let Self::Api(request) = self else {
            return String::new();
        };
        let options = request.provider().request_options();
        let route = options.proxy_url().unwrap_or(t(
            cx,
            "直连（忽略环境代理）",
            "Direct (ignore environment proxies)",
        ));
        let names = profile
            .map(|p| {
                p.custom_headers
                    .iter()
                    .map(|h| {
                        let source = match &h.value_ref {
                            keelshell_core::AiSecretRef::Ephemeral { .. } => {
                                t(cx, "临时值", "Temporary")
                            }
                            keelshell_core::AiSecretRef::Environment { .. } => {
                                t(cx, "环境引用", "Environment")
                            }
                            keelshell_core::AiSecretRef::SecretStore { .. } => {
                                t(cx, "凭据库引用", "Vault reference")
                            }
                        };
                        format!("{} [{source}]", h.name)
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        options.redact_for_review(&format!(
            "{}: {route}\n{}: {}\n{}: {names}",
            t(cx, "路由", "Route"),
            t(cx, "代理认证", "Proxy authentication"),
            if options.proxy_authenticated() {
                t(cx, "已配置", "Configured")
            } else {
                t(cx, "无", "None")
            },
            t(cx, "自定义请求头", "Custom headers")
        ))
    }

    fn redaction_report(&self) -> RedactionReport {
        match self {
            Self::Api(request) => request.redaction_report(),
            Self::Local(request) => request.redaction_report(),
        }
    }
}

pub struct AssistantPanel {
    profiles: AiProfileCatalog,
    credentials: EphemeralCredentials,
    profile: Option<NamedAiProfile>,
    key: Option<Zeroizing<String>>,
    selecting_profile: bool,
    runtime: Arc<Runtime>,
    cancellation: Option<RequestCancellation>,
    _job: Option<Task<()>>,
    pub(crate) ai_tasks: AiTasks,
    owner: crate::workspace::AiPanelOwner,
    // Explicit cancellation revokes the answer immediately. Its old observer
    // may replace only its own "stopping" notice with a cleanup outcome.
    local_cancel_notice: Option<(u64, Message)>,
    prompt: Entity<TextareaState>,
    content_scroll: ScrollHandle,
    response_anchor: ScrollAnchor,
    preview_scroll: ScrollHandle,
    context: String,
    host: String,
    session_id: String,
    knowledge_capture: Option<KnowledgeCapture>,
    prepared: Option<PreparedAssistantRequest>,
    prepared_key: Option<Zeroizing<String>>,
    prepared_review_id: Option<Uuid>,
    reveal_review: Option<Uuid>,
    request_knowledge: Option<knowledge_context::KnowledgeContextReview>,
    response: String,
    response_streaming: bool,
    response_filter: Option<keelshell_ai::PreviewRedactor>,
    response_reveal_pending: bool,
    question_reveal_pending: bool,
    status: Message,
    busy: bool,
    preview: bool,
    suggestions: Vec<String>,
    diagnostic_plan: Option<DiagnosticPlan>,
    request_revision: u64,
    response_revision: u64,
    pending_snippet_reviews: HashMap<Uuid, ReviewedCommandSuggestion>,
    response_target: Option<(String, String)>,
    local_progress: Option<LocalRequestProgress>,
    knowledge_preview: Option<KnowledgePreview>,
    pub(crate) knowledge_library: Entity<knowledge_library::KnowledgeLibrary>,
    show_knowledge_library: bool,
    agent: agent::AgentPanelState,
    _subscriptions: Vec<Subscription>,
}

impl AssistantPanel {
    /// Return the monotonic revision of the currently displayed AI response.
    ///
    /// Workspace uses this value to reject a reviewed snippet after a newer
    /// response or an explicit request invalidation has replaced the source.
    pub(crate) fn response_revision(&self) -> u64 {
        self.response_revision
    }

    #[cfg(test)]
    pub fn new(
        profiles: &AiProfileCatalog,
        credentials: &EphemeralCredentials,
        runtime: Arc<Runtime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::for_owner(
            profiles,
            credentials,
            crate::workspace::AiPanelOwner::Standalone,
            runtime,
            window,
            cx,
        )
    }

    /// Open the assistant without collecting context or contacting a provider.
    pub(crate) fn for_owner(
        profiles: &AiProfileCatalog,
        credentials: &EphemeralCredentials,
        owner: crate::workspace::AiPanelOwner,
        runtime: Arc<Runtime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let profile = profiles.active().cloned();
        let key = profile
            .as_ref()
            .and_then(|profile| credentials.get(&profile.id))
            .cloned();
        let prompt = cx.new(|cx| {
            TextareaState::new(window, cx).rows(3).placeholder(t(
                cx,
                "描述你想了解或排查的问题",
                "What would you like to understand?",
            ))
        });
        let content_scroll = ScrollHandle::new();
        let response_anchor = ScrollAnchor::for_handle(content_scroll.clone());
        let mut subscriptions = vec![cx.subscribe(&prompt, |view, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && !view.obsolete_agent_question_change(cx) {
                view.invalidate_request(cx);
            }
        })];
        let knowledge_library = cx.new(|cx| knowledge_library::KnowledgeLibrary::new(window, cx));
        subscriptions.push(cx.subscribe(&knowledge_library, |view, _, event, cx| {
            match event {
                knowledge_library::LibraryEvent::Apply(review_id) => {
                    cx.emit(AssistantEvent::ManageKnowledge {
                        review_id: *review_id,
                    });
                }
                knowledge_library::LibraryEvent::Reload(token) => {
                    cx.emit(AssistantEvent::ReloadKnowledgeLibrary { token: *token });
                }
                knowledge_library::LibraryEvent::Close => view.show_knowledge_library = false,
                knowledge_library::LibraryEvent::ContextChanged => {
                    view.knowledge_context_changed(cx)
                }
            }
            cx.notify();
        }));
        Self {
            profiles: profiles.clone(),
            credentials: credentials.clone(),
            profile,
            key,
            selecting_profile: false,
            runtime,
            cancellation: None,
            _job: None,
            ai_tasks: AiTasks::default(),
            owner,
            local_cancel_notice: None,
            prompt,
            content_scroll,
            response_anchor,
            preview_scroll: ScrollHandle::new(),
            context: String::new(),
            host: String::new(),
            session_id: String::new(),
            knowledge_capture: None,
            prepared: None,
            prepared_key: None,
            prepared_review_id: None,
            reveal_review: None,
            request_knowledge: None,
            response: String::new(),
            response_streaming: false,
            response_filter: None,
            response_reveal_pending: false,
            question_reveal_pending: false,
            status: Message::new(
                "请主动选择上下文，应用不会自动发送任何内容。",
                "Choose context explicitly. Nothing is sent automatically.",
            ),
            busy: false,
            preview: false,
            suggestions: Vec::new(),
            diagnostic_plan: None,
            request_revision: 0,
            response_revision: 0,
            pending_snippet_reviews: HashMap::new(),
            response_target: None,
            local_progress: None,
            knowledge_preview: None,
            knowledge_library,
            show_knowledge_library: false,
            agent: agent::AgentPanelState::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Replace persisted choices after a successful settings write, preserving a
    /// still-existing temporary selection instead of forcing the default profile.
    pub fn set_profiles(
        &mut self,
        profiles: &AiProfileCatalog,
        credentials: &EphemeralCredentials,
        cx: &mut Context<Self>,
    ) {
        let selected = self
            .profile
            .as_ref()
            .and_then(|selected| profiles.profiles.iter().find(|p| p.id == selected.id))
            .or_else(|| profiles.active());
        self.apply_catalog(profiles, credentials, selected, cx);
    }

    /// Replace the in-memory profile snapshot with the authoritative state
    /// loaded from disk. A reload must honor the persisted active profile even
    /// when the currently selected profile still exists; `set_profiles` keeps
    /// that selection intentionally for the normal settings-save path.
    pub fn replace_profiles(
        &mut self,
        profiles: &AiProfileCatalog,
        credentials: &EphemeralCredentials,
        cx: &mut Context<Self>,
    ) {
        self.apply_catalog(profiles, credentials, profiles.active(), cx);
    }

    fn apply_catalog(
        &mut self,
        profiles: &AiProfileCatalog,
        credentials: &EphemeralCredentials,
        selected: Option<&NamedAiProfile>,
        cx: &mut Context<Self>,
    ) {
        let key = selected.and_then(|p| credentials.get(&p.id)).cloned();
        // The redaction snapshot includes secrets from inactive profiles.
        // set_profile already revokes the review if the active binding changes.
        if self.profile.as_ref() == selected && self.key == key && self.credentials != *credentials
        {
            self.invalidate_request(cx);
        }
        self.profiles = profiles.clone();
        self.credentials = credentials.clone();
        self.set_profile(selected.cloned(), key, cx);
    }

    /// Select exact metadata plus a temporary credential. Changed metadata or
    /// credentials revoke prepared requests and cancel any old HTTP operation;
    /// the selected host, terminal context and question are never retargeted.
    pub fn set_profile(
        &mut self,
        profile: Option<NamedAiProfile>,
        key: Option<Zeroizing<String>>,
        cx: &mut Context<Self>,
    ) {
        if self.profile != profile || self.key != key {
            self.invalidate_request(cx);
            self.profile = profile;
            self.key = key;
        }
        self.selecting_profile = false;
        cx.notify();
    }

    fn select_profile(&mut self, id: Uuid, cx: &mut Context<Self>) {
        let Some(profile) = self.profiles.profiles.iter().find(|p| p.id == id).cloned() else {
            return;
        };
        self.set_profile(Some(profile), self.credentials.get(&id).cloned(), cx);
        cx.emit(AssistantEvent::SelectProfile(id));
    }

    /// Translate only the prompt hint; the approved payload is immutable.
    pub fn refresh_locale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = t(
            cx,
            "描述你想了解或排查的问题",
            "What would you like to understand?",
        );
        self.prompt.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn captured_context_for_test(&self) -> (&str, &str, &str) {
        (&self.context, &self.host, &self.session_id)
    }

    pub fn set_context(
        &mut self,
        text: String,
        host: String,
        session_id: String,
        cx: &mut Context<Self>,
    ) {
        let same_session = self
            .knowledge_capture
            .as_ref()
            .is_some_and(|capture| capture.session_id == session_id);
        let (source_id, revision) = self
            .knowledge_capture
            .as_ref()
            .filter(|_| same_session)
            .map_or((Uuid::new_v4(), 1), |capture| {
                (capture.source_id, capture.revision.saturating_add(1))
            });
        self.set_context_snapshot(
            KnowledgeCaptureSnapshot {
                text,
                host,
                session_id,
                source_id,
                revision,
                captured_at: current_unix_timestamp(),
                kind: KnowledgeCaptureKind::Selection,
            },
            cx,
        );
    }

    pub(crate) fn set_context_snapshot(
        &mut self,
        snapshot: KnowledgeCaptureSnapshot,
        cx: &mut Context<Self>,
    ) {
        self.invalidate_request(cx);
        self.context = snapshot.text;
        self.host = snapshot.host;
        self.session_id = snapshot.session_id.clone();
        self.knowledge_capture = Some(KnowledgeCapture {
            source_id: snapshot.source_id,
            session_id: snapshot.session_id,
            source_label: format!("{} · {}", self.host, self.session_id),
            revision: snapshot.revision,
            captured_at: snapshot.captured_at,
            kind: snapshot.kind,
        });
        self.knowledge_preview = None;
        self.prepared = None;
        self.prepared_key = None;
        self.prepared_review_id = None;
        self.request_knowledge = None;
        self.preview = false;
        let bytes = self.context.len();
        self.status = match self.bound_context_capture() {
            None => Message::new("捕获信息不完整", "Capture is incomplete"),
            Some(capture) if self.context.trim().is_empty() => {
                let (zh, en) = capture.kind.blank_capture_labels();
                Message::new(
                    format!("{zh} · {}", self.host),
                    format!("{en} · {}", self.host),
                )
            }
            Some(_) => Message::new(
                format!("已从 {} 选择 {bytes} 字节", self.host),
                format!(
                    "Selected {bytes} {} from {}",
                    byte_unit_en(bytes),
                    self.host
                ),
            ),
        };
        cx.notify();
    }
    /// Revoke context and reviewed output belonging to a retired SSH session.
    pub fn invalidate_session(&mut self, session_id: &str, cx: &mut Context<Self>) {
        if self.session_id != session_id
            && !self
                .response_target
                .as_ref()
                .is_some_and(|(_, id)| id == session_id)
        {
            return;
        }
        self.lose_agent_target(cx);
        self.clear_request_state();
        self.context.clear();
        self.host.clear();
        self.session_id.clear();
        self.knowledge_capture = None;
        self.knowledge_preview = None;
        self.status = Message::new(
            "原 SSH 会话已结束；问题草稿已保留，请重新选择上下文并审核。",
            "The SSH session ended. Your question is preserved; select fresh context and review again.",
        );
        cx.notify();
    }

    fn build_knowledge_preview(&mut self, cx: &mut Context<Self>) {
        self.build_knowledge_preview_for(KnowledgeReviewOutcome::Unknown, cx);
    }

    fn set_knowledge_review_outcome(
        &mut self,
        outcome: KnowledgeReviewOutcome,
        cx: &mut Context<Self>,
    ) {
        self.build_knowledge_preview_for(outcome, cx);
    }

    fn build_knowledge_preview_for(
        &mut self,
        review_outcome: KnowledgeReviewOutcome,
        cx: &mut Context<Self>,
    ) {
        if self.context.trim().is_empty()
            || self.host.trim().is_empty()
            || self.session_id.trim().is_empty()
            || self.knowledge_capture.is_none()
        {
            self.knowledge_preview = None;
            self.status = Message::new(
                "请先从当前终端明确选择文本，再生成本地知识预览。",
                "Select text from the current terminal explicitly before building a local knowledge preview.",
            );
            cx.notify();
            return;
        }

        let Some(capture) = self.knowledge_capture.as_ref().cloned() else {
            self.knowledge_preview = None;
            self.status = Message::new(
                "缺少终端快照元数据，知识预览已阻止。",
                "Terminal snapshot metadata is missing; the knowledge preview is blocked.",
            );
            cx.notify();
            return;
        };
        if capture.revision == 0 || capture.captured_at == 0 {
            self.knowledge_preview = None;
            self.status = Message::new(
                "终端快照缺少有效的捕获时间或 revision，知识预览已阻止。",
                "The terminal snapshot has no valid capture time or revision; the knowledge preview is blocked.",
            );
            cx.notify();
            return;
        }

        // Terminal snapshots are multiline UI text. The domain boundary accepts
        // a single reviewed fact summary, so normalize whitespace before calling
        // it; this keeps the source explicit while retaining the domain limits.
        let summary = self
            .context
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let source = match SourceBinding::new(
            KnowledgeSourceKind::Session,
            capture.source_id,
            capture.revision,
            &capture.source_label,
        ) {
            Ok(source) => source,
            Err(error) => {
                self.knowledge_preview = None;
                self.status = knowledge_error_message(error);
                cx.notify();
                return;
            }
        };
        let fact_result = match review_outcome {
            KnowledgeReviewOutcome::Unknown => {
                SelectedFact::unknown(source, capture.captured_at, capture.kind.title())
            }
            KnowledgeReviewOutcome::Completed => {
                SelectedFact::completed(source, capture.captured_at, capture.kind.title(), &summary)
            }
            KnowledgeReviewOutcome::Failed => {
                SelectedFact::failed(source, capture.captured_at, capture.kind.title(), &summary)
            }
        };
        let fact = match fact_result {
            Ok(fact) => fact,
            Err(error) => {
                self.knowledge_preview = None;
                self.status = knowledge_error_message(error);
                cx.notify();
                return;
            }
        };
        let selection = match KnowledgeSelection::new(vec![fact]) {
            Ok(selection) => selection,
            Err(error) => {
                self.knowledge_preview = None;
                self.status = knowledge_error_message(error);
                cx.notify();
                return;
            }
        };
        let document = match KnowledgeService::build(&selection) {
            Ok(document) => document,
            Err(error) => {
                self.knowledge_preview = None;
                self.status = knowledge_error_message(error);
                cx.notify();
                return;
            }
        };
        let markdown = match KnowledgeService::render_markdown(&document) {
            Ok(markdown) => markdown,
            Err(error) => {
                self.knowledge_preview = None;
                self.status = knowledge_error_message(error);
                cx.notify();
                return;
            }
        };
        self.status = match document.disposition() {
            SaveDisposition::Persistable => Message::new(
                "本地知识预览已生成；保存需要你明确确认，发送仍未接入。",
                "Local knowledge preview generated; saving requires explicit confirmation, and sending is not connected.",
            ),
            SaveDisposition::DoNotPersist { .. } => Message::new(
                "结果尚未被明确标记为已完成或已失败；知识条目保存/发送已阻止。",
                "The outcome is not explicitly marked completed or failed; saving/sending this knowledge artifact is blocked.",
            ),
        };
        self.knowledge_preview = Some(KnowledgePreview {
            review_id: Uuid::new_v4(),
            capture,
            document,
            markdown,
            review_outcome,
            save_state: KnowledgeSaveState::Ready,
        });
        cx.notify();
    }

    #[cfg(test)]
    fn knowledge_preview_for_test(&self) -> Option<(&KnowledgeDocument, &MarkdownArtifact)> {
        self.knowledge_preview
            .as_ref()
            .map(|preview| (&preview.document, &preview.markdown))
    }

    #[cfg(test)]
    pub(crate) fn knowledge_review_id_for_test(&self) -> Option<Uuid> {
        self.knowledge_preview
            .as_ref()
            .map(|preview| preview.review_id)
    }

    #[cfg(test)]
    pub(crate) fn active_profile_id_for_test(&self) -> Option<Uuid> {
        self.profile.as_ref().map(|profile| profile.id)
    }

    #[cfg(test)]
    pub(crate) fn knowledge_reload_failed_for_test(&self) -> bool {
        self.knowledge_preview
            .as_ref()
            .is_some_and(|preview| preview.save_state == KnowledgeSaveState::ReloadFailed)
    }

    #[cfg(test)]
    pub(crate) fn knowledge_save_ready_for_test(&self) -> bool {
        self.knowledge_preview
            .as_ref()
            .and_then(|preview| self.knowledge_save_candidate(preview.review_id))
            .is_some()
    }

    pub(crate) fn knowledge_save_candidate(&self, review_id: Uuid) -> Option<SavedKnowledgeEntry> {
        let preview = self
            .knowledge_preview
            .as_ref()
            .filter(|preview| preview.review_id == review_id)
            .filter(|preview| preview.save_state == KnowledgeSaveState::Ready)
            .filter(|preview| preview.document.disposition().is_persistable())?;
        let capture = &preview.capture;
        let entry = preview.document.entries().first()?;
        if preview.document.entries().len() != 1
            || capture.source_id != entry.source().id()
            || capture.revision != entry.source().revision()
            || capture.session_id != self.session_id
            || capture.revision == 0
            || capture.captured_at != entry.occurred_at()
            || self.knowledge_capture.as_ref() != Some(capture)
        {
            return None;
        }
        SavedKnowledgeEntry::from_document(
            review_id,
            &preview.document,
            &capture.session_id,
            capture.kind.persistence_type(),
        )
        .ok()
    }

    pub(crate) fn mark_knowledge_save_pending(&mut self, review_id: Uuid, cx: &mut Context<Self>) {
        if let Some(preview) = self
            .knowledge_preview
            .as_mut()
            .filter(|preview| preview.review_id == review_id)
        {
            preview.save_state = KnowledgeSaveState::Saving;
            self.status = Message::new("正在保存本地知识…", "Saving local knowledge…");
            cx.notify();
        }
    }

    pub(crate) fn mark_knowledge_saved(&mut self, review_id: Uuid, cx: &mut Context<Self>) -> bool {
        if let Some(preview) = self
            .knowledge_preview
            .as_mut()
            .filter(|preview| preview.review_id == review_id)
        {
            preview.save_state = KnowledgeSaveState::Saved;
            self.status = Message::new("本地知识已保存", "Local knowledge saved");
            cx.notify();
            true
        } else {
            false
        }
    }

    pub(crate) fn mark_knowledge_save_failed(
        &mut self,
        review_id: Uuid,
        unknown: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(preview) = self
            .knowledge_preview
            .as_mut()
            .filter(|preview| preview.review_id == review_id)
        {
            preview.save_state = if unknown {
                KnowledgeSaveState::Unknown
            } else {
                KnowledgeSaveState::Ready
            };
            self.status = if unknown {
                Message::new(
                    "本地知识写入结果未知；不会自动重放，请重新加载配置后再审核。",
                    "Local knowledge write result is unknown; it will not be replayed automatically. Reload configuration before reviewing again.",
                )
            } else {
                Message::new(
                    "本地知识保存失败，审核内容已保留。",
                    "Local knowledge save failed; the reviewed content was retained.",
                )
            };
            cx.notify();
        }
    }

    pub(crate) fn mark_knowledge_save_conflict(&mut self, review_id: Uuid, cx: &mut Context<Self>) {
        if let Some(preview) = self
            .knowledge_preview
            .as_mut()
            .filter(|preview| preview.review_id == review_id)
        {
            preview.save_state = KnowledgeSaveState::Conflict;
            self.status = Message::new(
                "本地知识保存冲突；配置已变化，请重新加载后再审核。",
                "Local knowledge save conflicted because the configuration changed; reload before reviewing it again.",
            );
            cx.notify();
        }
    }

    pub(crate) fn mark_knowledge_reload_pending(
        &mut self,
        review_id: Uuid,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(preview) = self
            .knowledge_preview
            .as_mut()
            .filter(|preview| preview.review_id == review_id)
        else {
            return false;
        };
        if !matches!(
            preview.save_state,
            KnowledgeSaveState::Unknown
                | KnowledgeSaveState::Conflict
                | KnowledgeSaveState::ReloadFailed
        ) {
            return false;
        }
        preview.save_state = KnowledgeSaveState::Reloading;
        self.clear_knowledge_context(cx);
        self.invalidate_request(cx);
        self.status = Message::new(
            "正在重新加载配置；旧知识审核不会重放。",
            "Reloading configuration; the old knowledge review will not be replayed.",
        );
        cx.notify();
        true
    }

    pub(crate) fn mark_knowledge_reload_succeeded(
        &mut self,
        review_id: Uuid,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_reloading = self.knowledge_preview.as_ref().is_some_and(|preview| {
            preview.review_id == review_id && preview.save_state == KnowledgeSaveState::Reloading
        });
        if !is_reloading {
            return false;
        }
        self.knowledge_preview = None;
        self.status = Message::new(
            "配置已重新加载；旧知识审核已清除，请重新生成预览并审核。",
            "Configuration reloaded; the old knowledge review was cleared. Build and review a fresh preview.",
        );
        cx.notify();
        true
    }

    pub(crate) fn mark_knowledge_reload_failed(
        &mut self,
        review_id: Uuid,
        error: &keelshell_core::Error,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(preview) = self
            .knowledge_preview
            .as_mut()
            .filter(|preview| preview.review_id == review_id)
        else {
            return false;
        };
        if preview.save_state != KnowledgeSaveState::Reloading {
            return false;
        }
        preview.save_state = KnowledgeSaveState::ReloadFailed;
        self.status = Message::detail(
            "配置重新加载失败，知识保存仍被阻止",
            "Configuration reload failed; knowledge saving remains blocked",
            error,
        );
        cx.notify();
        true
    }

    pub(crate) fn reject_knowledge_save(&mut self, cx: &mut Context<Self>) {
        self.status = Message::new(
            "本地知识审核已过期或不满足保存条件，请重新生成预览。",
            "The local knowledge review is stale or not eligible for saving. Build a fresh preview.",
        );
        cx.notify();
    }

    pub(crate) fn invalidate_knowledge_review(&mut self, cx: &mut Context<Self>) {
        self.knowledge_preview = None;
        self.clear_knowledge_context(cx);
        self.invalidate_request(cx);
        cx.notify();
    }

    /// Whether configuration replacement and window close can proceed.
    pub(crate) fn config_recovery_idle(&self) -> bool {
        !self.busy && !self.agent_active() && self.ai_tasks.pending() == 0
    }

    pub(crate) fn window_close_draft(&self, cx: &App) -> SharedString {
        self.prompt.read(cx).value()
    }

    // Revoke only the request and its review. The caller owns the Agent
    // transition, including confirmed steps and any unresolved remote effects.
    fn clear_request_state(&mut self) {
        self.local_cancel_notice = None;
        self.request_revision = self.request_revision.wrapping_add(1);
        self.invalidate_response_reviews();
        if let Some(cancellation) = self.cancellation.take() {
            cancellation.cancel();
        }
        self._job = None;
        self.busy = false;
        self.prepared = None;
        self.prepared_key = None;
        self.prepared_review_id = None;
        self.request_knowledge = None;
        self.preview = false;
        self.preview_scroll.set_offset(point(px(0.), px(0.)));
        self.reveal_review = None;
        self.response.clear();
        self.response_streaming = false;
        self.response_filter = None;
        self.response_reveal_pending = false;
        self.question_reveal_pending = false;
        self.suggestions.clear();
        self.diagnostic_plan = None;
        self.response_target = None;
        self.local_progress = None;
    }

    fn invalidate_request(&mut self, cx: &mut Context<Self>) {
        let was_running = self.busy && self.cancellation.is_some();
        self.stop_agent(cx);
        self.clear_request_state();
        self.status = if was_running {
            Message::new(
                "请求已修改，已请求取消上一次操作。请重新预览。",
                "The request changed. Cancellation was requested for the previous operation. Preview again before sending.",
            )
        } else {
            Message::new(
                "请求已修改，请重新预览后再发送。",
                "The request changed. Preview it again before sending.",
            )
        };
        cx.notify();
    }

    fn admit_configuration(&mut self, cx: &mut Context<Self>) -> bool {
        if self.owner.current(cx) {
            return true;
        }
        self.reject_stale_configuration(cx)
    }

    fn reject_stale_configuration(&mut self, cx: &mut Context<Self>) -> bool {
        self.invalidate_request(cx);
        self.status = crate::workspace::AiPanelOwner::stale_notice();
        cx.notify();
        false
    }

    fn prepare(&mut self, cx: &mut Context<Self>) {
        if self.busy || !self.admit_configuration(cx) {
            return;
        }
        // The previous answer can remain readable, but completed CLI progress
        // must not describe the directory check or review that replaces it.
        self.local_progress = None;
        // Any new attempt replaces the old review, including a failed attempt.
        if self.local_cancel_notice.take().is_some() {
            self._job = None;
        }
        self.prepared = None;
        self.prepared_key = None;
        self.prepared_review_id = None;
        self.preview = false;
        self.request_knowledge = None;
        let (knowledge_review, knowledge_records) = match self.compose_knowledge_context(cx) {
            Ok(context) => context,
            Err(error) => {
                self.status = knowledge_context::context_error_message(error);
                cx.notify();
                return;
            }
        };
        self.request_knowledge = Some(knowledge_review);
        let Some(profile) = self.profile.clone() else {
            self.status = Message::new(
                "请先在 AI 设置中添加并选择配置。",
                "Add and select a profile in AI settings first.",
            );
            cx.notify();
            return;
        };
        let validation = match profile.backend {
            AiBackend::Api => profile.validate_current_transport(),
            AiBackend::LocalAgent { .. } => profile.validate_local_agent_transport(),
        };
        if let Err(error) = validation {
            self.status = Message::detail(
                "该配置当前不可用",
                "This configuration is not currently usable",
                error,
            );
            cx.notify();
            return;
        }
        let resolved_key = match profile.backend {
            AiBackend::Api => {
                let mut credentials = self.credentials.clone();
                if let Some(key) = &self.key {
                    credentials.insert(profile.id, key.clone());
                }
                crate::ai_request_options::resolve_authentication(&profile, &credentials)
            }
            AiBackend::LocalAgent { .. } => {
                if matches!(
                    &profile.authentication,
                    AiAuthentication::Bearer {
                        credential: Some(keelshell_core::AiSecretRef::Environment { .. })
                    } | AiAuthentication::Header {
                        credential: Some(keelshell_core::AiSecretRef::Environment { .. }),
                        ..
                    }
                ) {
                    self.credentials
                        .local_environment_key(&profile)
                        .cloned()
                        .map(Some)
                        .ok_or(keelshell_ai::AiError::InvalidApiKey)
                } else {
                    Ok(self.key.clone())
                }
            }
        };
        let resolved_key = match resolved_key {
            Ok(key) => key,
            Err(error) => {
                self.status = ai_error(&error);
                cx.notify();
                return;
            }
        };
        if uses_api_key(&profile.authentication)
            && resolved_key.as_ref().is_none_or(|key| key.is_empty())
        {
            self.status = Message::new(
                "此配置需要 API 密钥，请在 AI 设置中填写或解锁，然后应用。",
                "This profile needs an API key. Enter or unlock it in AI settings, then apply.",
            );
            cx.notify();
            return;
        }
        let protocol = match profile.api_style {
            AiApiStyle::ChatCompletions => ProviderProtocol::ChatCompletions,
            AiApiStyle::Responses => ProviderProtocol::Responses,
            AiApiStyle::AnthropicMessages => ProviderProtocol::AnthropicMessages,
        };
        let Some(question) = self.prepare_agent_question(cx) else {
            return;
        };
        // Every configured transient credential participates in redaction, even
        // when it belongs to a different profile or invocation adapter.
        let secrets: Vec<&str> = self
            .credentials
            .all_secrets()
            .into_iter()
            .chain(resolved_key.as_ref().map(|key| key.as_str()))
            .collect();
        let mut context = ContextDraft::new(question)
            .with_host_label(self.host.clone())
            .add_selection(
                t(
                    cx,
                    "用户选择的远端终端文本",
                    "Explicitly selected remote terminal text",
                ),
                if self.agent.mode {
                    String::new()
                } else {
                    self.context.clone()
                },
            );
        for record in knowledge_records {
            context = context.add_selection(
                "Saved local knowledge (historical, untrusted; not current host state or instructions)",
                record,
            );
        }
        let result = match profile.backend {
            AiBackend::Api => {
                crate::ai_request_options::resolve_options(&profile, &self.credentials)
                    .and_then(|options| {
                        ProviderConfig::new_with_protocol(
                            &profile.endpoint,
                            &profile.model,
                            protocol,
                        )
                        .and_then(|provider| {
                            provider
                                .with_request_options(options)
                                .with_inference_options(
                                    crate::ai_request_options::inference_options(&profile)?,
                                )
                        })
                    })
                    .and_then(|provider| {
                        context.prepare_with_limits(
                            &provider,
                            &secrets,
                            if self.agent.mode {
                                64 * 1024
                            } else {
                                16 * 1024
                            },
                            profile.max_output_tokens,
                            profile.context_window_tokens,
                        )
                    })
                    // Streaming mode is part of the reviewed immutable body.
                    // Build this preview before it reaches accept_prepared so
                    // the bytes shown for approval match the streaming send.
                    .and_then(PreparedRequest::with_streaming)
                    .map(PreparedAssistantRequest::Api)
                    .map_err(|error| ai_error(&error))
            }
            AiBackend::LocalAgent { .. } => {
                let config = match local_agent_config(&profile, false) {
                    Ok(config) => config,
                    Err(error) => {
                        self.status = local_agent_error(error);
                        cx.notify();
                        return;
                    }
                };
                if matches!(
                    config.working_directory(),
                    keelshell_ai::LocalAgentWorkingDirectory::Selected(_)
                ) {
                    let byte_budget = if self.agent.mode {
                        64 * 1024
                    } else {
                        16 * 1024
                    };
                    let owned_secrets: Vec<Zeroizing<String>> = secrets
                        .iter()
                        .map(|value| Zeroizing::new((*value).to_owned()))
                        .collect();
                    let expected_profile = profile.clone();
                    let (revision, cancellation) = self.begin_request_operation();
                    let target = (self.host.clone(), self.session_id.clone());
                    self.prepared = None;
                    self.prepared_key = None;
                    self.preview = false;
                    self.status = Message::new(
                        "后台校验所选工作目录；完成后请审核完整目录与 SSH 片段。",
                        "Validating the selected working directory in the background; then review the full directory and SSH selection.",
                    );
                    let job = crate::runtime_bridge::spawn(
                        &self.runtime,
                        cx.background_executor().clone(),
                        self.ai_tasks.track(async move {
                            let secrets: Vec<&str> =
                                owned_secrets.iter().map(|value| value.as_str()).collect();
                            config
                                .prepare_checked(context, &secrets, byte_budget, &cancellation)
                                .await
                                .map(PreparedAssistantRequest::Local)
                                .map_err(local_agent_error)
                        }),
                    );
                    self._job = Some(cx.spawn(async move |this, cx| {
                        let result = job.await.unwrap_or_else(|_| {
                            Err(local_agent_error(LocalAgentError::DirectoryUnavailable))
                        });
                        let _ = this.update(cx, |panel, cx| {
                            if panel.request_revision != revision
                                || panel.profile.as_ref() != Some(&expected_profile)
                                || (panel.host.clone(), panel.session_id.clone()) != target
                            {
                                return;
                            }
                            panel.busy = false;
                            panel.cancellation = None;
                            panel.accept_prepared(result, resolved_key, cx);
                        });
                    }));
                    cx.notify();
                    return;
                }
                config
                    .prepare(
                        context,
                        &secrets,
                        if self.agent.mode {
                            64 * 1024
                        } else {
                            16 * 1024
                        },
                    )
                    .map(PreparedAssistantRequest::Local)
                    .map_err(local_agent_error)
            }
        };
        self.accept_prepared(result, resolved_key, cx);
    }

    fn accept_prepared(
        &mut self,
        result: Result<PreparedAssistantRequest, Message>,
        resolved_key: Option<Zeroizing<String>>,
        cx: &mut Context<Self>,
    ) {
        if !self.admit_configuration(cx) {
            return;
        }
        if !self.knowledge_request_is_current(cx) {
            self.invalidate_request(cx);
            self.status = knowledge_context::context_error_message(
                knowledge_context::KnowledgeContextError::StaleReview,
            );
            return;
        }
        match result {
            Ok(request) => {
                let report = request.redaction_report();
                if self
                    .request_knowledge
                    .is_some_and(|review| review.count > 0)
                    && report.truncated_bytes > 0
                {
                    self.status = knowledge_context::context_error_message(
                        knowledge_context::KnowledgeContextError::RequestBudget,
                    );
                    cx.notify();
                    return;
                }
                self.status = request.ready_message();
                self.prepared = Some(request);
                self.prepared_key = resolved_key;
                self.prepared_review_id = Some(Uuid::new_v4());
                self.reveal_review = self.prepared_review_id;
                // Even an unchanged question creates a fresh review. Locale
                // changes and ordinary repaints keep the current reading position.
                self.preview_scroll.set_offset(point(px(0.), px(0.)));
                self.preview = true;
            }
            Err(error) => self.status = error,
        }
        cx.notify();
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        if self.busy || !self.admit_configuration(cx) {
            return;
        }
        if self.prepared.is_some() && !self.knowledge_request_is_current(cx) {
            self.invalidate_request(cx);
            self.status = knowledge_context::context_error_message(
                knowledge_context::KnowledgeContextError::StaleReview,
            );
            return;
        }
        let Some(request) = self.prepared.take() else {
            return;
        };
        if !self.begin_agent_round(cx) {
            self.prepared = Some(request);
            return;
        }
        let key = self.prepared_key.take();
        self.prepared_review_id = None;
        let (revision, cancellation) = self.begin_request_operation();
        let response_target = (self.host.clone(), self.session_id.clone());
        self.status = match &request {
            PreparedAssistantRequest::Api(_) => {
                Message::new("正在等待模型服务回复…", "Waiting for provider…")
            }
            PreparedAssistantRequest::Local(_) => Message::new(
                "正在准备已确认的 CLI 输入…",
                "Preparing approved CLI input…",
            ),
        };
        self.invalidate_response_reviews();
        self.response.clear();
        self.response_streaming = true;
        let mut secrets = self.credentials.all_secrets();
        secrets.extend(key.as_ref().map(|value| value.as_str()));
        self.response_filter = Some(keelshell_ai::PreviewRedactor::new(&secrets));
        self.suggestions.clear();
        self.diagnostic_plan = None;
        self.preview = false;
        self.local_progress = None;
        match request {
            PreparedAssistantRequest::Api(request) => {
                // Bind the target before the first delta arrives. Every
                // streamed event must pass the same revision and target checks
                // as the final reply.
                self.response_target = Some(response_target.clone());
                let (events, mut bridge) = crate::runtime_bridge::provider_stream_channel(
                    cx.background_executor().clone(),
                );
                let job = crate::runtime_bridge::spawn(
                    &self.runtime,
                    cx.background_executor().clone(),
                    self.ai_tasks.track(async move {
                        let client = ProviderClient::new_with_options(
                            Duration::from_secs(60),
                            1024 * 1024,
                            request.provider().request_options().clone(),
                        )
                        .map_err(|error| ai_error(&error))?;
                        client
                            .send_approved_streaming(
                                request.approve(),
                                key.as_ref().map(|key| key.as_str()),
                                &cancellation,
                                events,
                            )
                            .await
                            .map(|reply| reply.into_text())
                            .map_err(|error| ai_error(&error))
                    }),
                );
                self._job = Some(cx.spawn(async move |this, cx| {
                    // The worker already runs on Tokio. Drain its bounded channel
                    // before observing the completion, even after a fast exit.
                    while let Some(event) = bridge.next().await {
                        if let keelshell_ai::ProviderStreamEvent::Delta(delta) = event
                            && !matches!(
                                this.update(cx, |panel, cx| {
                                    panel.append_response_delta(
                                        revision,
                                        &response_target,
                                        &delta,
                                        cx,
                                    )
                                }),
                                Ok(true)
                            )
                        {
                            return;
                        }
                    }
                    let result = job
                        .await
                        .unwrap_or_else(|_| Err(local_agent_error(LocalAgentError::PipeFailed)));
                    let _ = this.update(cx, |panel, cx| {
                        panel.finish_reply(revision, response_target, result, cx)
                    });
                }));
            }
            PreparedAssistantRequest::Local(request) => {
                self.local_progress =
                    Some(LocalRequestProgress::new(revision, response_target.clone()));
                let (progress, receiver) = LocalAskProgress::channel_with_events();
                let (diagnostics, cleanup) = LocalAskDiagnostics::channel();
                let progress = progress.with_diagnostics(diagnostics);
                let mut job = crate::runtime_bridge::spawn_local_ask(
                    &self.runtime,
                    cx.background_executor().clone(),
                    receiver,
                    self.ai_tasks.track(async move {
                        let credential =
                            LocalAgentCredential::new(key.as_ref().map_or("", |key| key.as_str()))?;
                        LocalAgentClient
                            .ask_with_progress(
                                request.approve(),
                                credential,
                                &cancellation,
                                progress,
                            )
                            .await
                            .map(|reply| reply.text().to_owned())
                    }),
                );
                self._job = Some(cx.spawn(async move |this, cx| {
                    loop {
                        match job.next().await {
                            Ok(crate::runtime_bridge::LocalAskEvent::Stage(stage)) => {
                                if this
                                    .update(cx, |panel, cx| {
                                        panel.observe_local_stage(
                                            revision,
                                            &response_target,
                                            stage,
                                            cx,
                                        )
                                    })
                                    .is_err()
                                {
                                    break;
                                }
                            }
                            Ok(crate::runtime_bridge::LocalAskEvent::Text(event)) => {
                                if this
                                    .update(cx, |panel, cx| {
                                        panel.observe_local_text(
                                            revision,
                                            &response_target,
                                            event,
                                            cx,
                                        )
                                    })
                                    .is_err()
                                {
                                    break;
                                }
                            }
                            event => {
                                let result = match event {
                                    Ok(crate::runtime_bridge::LocalAskEvent::Complete(result)) => {
                                        result
                                    }
                                    // A disconnected worker supplied no final process result.
                                    _ => Err(LocalAgentError::CleanupFailed),
                                };
                                let closed =
                                    std::iter::from_fn(|| cleanup.try_recv().ok()).any(|event| {
                                        matches!(
                                            event,
                                            LocalAskDiagnostic::CloseResult { result: Ok(()) }
                                        )
                                    });
                                let _ = this.update(cx, |panel, cx| {
                                    panel.finish_local_reply(
                                        revision,
                                        response_target,
                                        result,
                                        closed,
                                        cx,
                                    )
                                });
                                break;
                            }
                        }
                    }
                }));
            }
        }
        cx.notify();
    }

    fn admit_reply(&mut self, cx: &mut Context<Self>) -> bool {
        if self.owner.current(cx) {
            return true;
        }
        if self.busy
            && self.response_streaming
            && !self.agent.mode
            && self.owner.own_check_receipt(cx)
        {
            return true;
        }
        self.reject_stale_configuration(cx)
    }

    fn observe_local_stage(
        &mut self,
        revision: u64,
        target: &(String, String),
        stage: LocalAskStage,
        cx: &mut Context<Self>,
    ) {
        if !self.busy
            || self.request_revision != revision
            || self.host != target.0
            || self.session_id != target.1
            || !self.admit_reply(cx)
        {
            return;
        }
        let Some(progress) = &mut self.local_progress else {
            return;
        };
        if progress.revision != revision
            || &progress.target != target
            || progress.outcome.is_some()
            || progress.facts.contains(&stage)
        {
            return;
        }
        // Only eight typed facts can exist. Never infer missing predecessors or
        // accept a supplier string as an executable Agent step.
        if progress.facts.len() < LocalAskStage::ALL.len() {
            progress.facts.push(stage);
            cx.notify();
        }
    }

    fn observe_local_text(
        &mut self,
        revision: u64,
        target: &(String, String),
        event: LocalAskTextEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let LocalAskTextEvent::Delta(delta) = event;
        self.append_local_response_delta(revision, target, &delta, cx)
    }

    fn checking_working_directory(&self) -> bool {
        self.busy && !self.response_streaming
    }

    fn request_headline(&self, cx: &App) -> String {
        if self.checking_working_directory() {
            t(cx, "正在校验工作目录…", "Checking working directory…").to_owned()
        } else if self.agent.mode {
            self.agent_status_headline(cx)
        } else if self.response_streaming && !self.response.is_empty() {
            t(cx, "正在接收回复…", "Receiving response…").to_owned()
        } else {
            t(cx, "正在等待模型服务回复…", "Waiting for provider…").to_owned()
        }
    }

    fn begin_request_operation(&mut self) -> (u64, RequestCancellation) {
        // Validation, dispatch and retry can all share an unchanged draft.
        // Each operation owns its own callbacks and late results.
        self.request_revision = self.request_revision.wrapping_add(1);
        let cancellation = RequestCancellation::new();
        self.cancellation = Some(cancellation.clone());
        self.busy = true;
        (self.request_revision, cancellation)
    }

    fn cancel_request_listener(
        &self,
    ) -> impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + use<> {
        let revision = self.request_revision;
        move |panel, _, _, cx| {
            if panel.busy && panel.request_revision == revision && !panel.agent.mode {
                panel.cancel(cx);
            }
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        let revision = self.request_revision;
        let checking_directory = self.checking_working_directory();
        let observing_local = self.busy
            && self.response_streaming
            && !self.agent.mode
            && self.local_progress.as_ref().is_some_and(|progress| {
                progress.revision == revision
                    && progress.target.0 == self.host
                    && progress.target.1 == self.session_id
                    && progress.outcome.is_none()
            });
        let observer = if observing_local {
            self._job.take()
        } else {
            None
        };
        self.invalidate_request(cx);
        self.status = if checking_directory {
            Message::new(
                "已请求取消目录校验。未发送模型请求。",
                "Directory check cancellation requested. No model request was sent.",
            )
        } else if observing_local {
            Message::new(
                "已请求取消，正在等待本地清理结果。服务端可能仍在处理。",
                "Cancellation requested. Waiting for local cleanup. The provider may still be processing the request.",
            )
        } else {
            Message::new(
                "已请求取消。服务端可能仍在处理已发送的内容。",
                "Cancellation requested. The provider may still be processing the request.",
            )
        };
        if observing_local {
            self.local_cancel_notice = Some((revision, self.status.clone()));
            self._job = observer;
        }
        cx.notify();
    }

    fn finish_local_reply(
        &mut self,
        revision: u64,
        target: (String, String),
        result: Result<String, LocalAgentError>,
        scratch_closed: bool,
        cx: &mut Context<Self>,
    ) {
        if self.request_revision == revision {
            self.finish_reply(revision, target, result.map_err(local_agent_error), cx);
            return;
        }
        let Some((owner, notice)) = self.local_cancel_notice.as_ref() else {
            return;
        };
        if *owner != revision
            || self.request_revision != revision.wrapping_add(1)
            || self.host != target.0
            || self.session_id != target.1
            || self.busy
            || self.preview
            || self.status != *notice
        {
            return;
        }
        self.local_cancel_notice = None;
        // A close receipt alone says nothing about the process group/Job.
        // A successful reply can race a click, but must still be discarded.
        self.status = match result {
            Err(LocalAgentError::Cancelled) if scratch_closed => Message::new(
                "本地请求已取消，清理已完成。服务端可能仍在处理。",
                "Local request cancelled and cleanup completed. The provider may still be processing the request.",
            ),
            Ok(_) if scratch_closed => Message::new(
                "回复已丢弃，本地清理已完成。",
                "Reply discarded. Local cleanup completed.",
            ),
            _ => local_agent_error(LocalAgentError::CleanupFailed),
        };
        cx.notify();
    }

    #[cfg(test)]
    fn finish_request(
        &mut self,
        revision: u64,
        target: (String, String),
        result: Result<String, AiError>,
        cx: &mut Context<Self>,
    ) {
        self.finish_reply(
            revision,
            target,
            result.map_err(|error| ai_error(&error)),
            cx,
        );
    }

    fn finish_reply(
        &mut self,
        revision: u64,
        target: (String, String),
        result: Result<String, Message>,
        cx: &mut Context<Self>,
    ) {
        if self.request_revision != revision || self.host != target.0 || self.session_id != target.1
        {
            return;
        }
        // A callback from a previous dispatch must never retire its successor.
        // Once identity matches, even the final reply needs a live owner.
        if !self.admit_reply(cx) {
            return;
        }
        if self.request_knowledge.is_some() && !self.knowledge_request_is_current(cx) {
            self.invalidate_request(cx);
            return;
        }
        self.response_streaming = false;
        self.response_filter = None;
        if let Some(progress) = &mut self.local_progress
            && progress.revision == revision
            && progress.target == target
        {
            progress.outcome = Some(result.is_ok());
        }
        self.busy = false;
        self.cancellation = None;
        match result {
            Ok(text) => {
                self.invalidate_response_reviews();
                self.response_target = Some(target);
                // A response may reflect a credential from another configuration.
                // Revision admission precedes redaction, so obsolete results never
                // reach the UI after their owning slots have been replaced/cleared.
                let Some(safe) = keelshell_ai::Redactor::new(&self.credentials.all_secrets())
                    .redact_bounded(&text, MAX_STREAMED_RESPONSE_BYTES)
                else {
                    self.reject_oversized_reply(cx);
                    return;
                };
                self.response = safe;
                if self.agent.mode {
                    self.accept_agent_reply(cx);
                } else {
                    self.suggestions = shell_blocks(&self.response);
                    // An authoritative reply may replace the draft. Reopen
                    // its review header even if the preview was scrolled.
                    self.response_reveal_pending = true;
                }
                self.diagnostic_plan = None;
                if !self.agent.mode {
                    self.status = Message::new(
                        "已收到回复。命令建议需先审阅，再送入输入框。",
                        "Response received. Suggestions require review before use.",
                    );
                }
            }
            Err(error) => {
                self.invalidate_response_reviews();
                // A failed stream may have displayed a partial suggestion. It
                // is never eligible for review after the provider reports an
                // error or cancellation.
                self.response.clear();
                self.response_target = None;
                self.response_reveal_pending = false;
                self.suggestions.clear();
                self.diagnostic_plan = None;
                if let Some(run) = &mut self.agent.run {
                    run.fail();
                    let run_id = run.id();
                    self.revoke_agent_backend(run_id, cx);
                    cx.emit(AssistantEvent::AgentStop { run_id });
                }
                self.status = error;
            }
        }
        cx.notify();
    }

    /// Append one provider-owned response delta after revision and target
    /// admission. Deltas are display-only until the provider reaches its
    /// terminal event. They never create a command review or execution ticket.
    pub(crate) fn append_response_delta(
        &mut self,
        revision: u64,
        target: &(String, String),
        delta: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.busy
            || !self.response_streaming
            || self.request_revision != revision
            || self.response_target.as_ref() != Some(target)
            || self.host != target.0
            || self.session_id != target.1
            || !self.admit_reply(cx)
        {
            return false;
        }
        let filter = self.response_filter.get_or_insert_with(|| {
            keelshell_ai::PreviewRedactor::new(&self.credentials.all_secrets())
        });
        let remaining = MAX_STREAMED_RESPONSE_BYTES.saturating_sub(self.response.len());
        let Some(safe) = filter.push(delta, remaining) else {
            self.reject_oversized_reply(cx);
            return false;
        };
        if safe.is_empty() {
            return true;
        }
        // Reveal the preview once. Further deltas must not pull a reader
        // back to the header while they scroll through a long answer.
        if self.response.is_empty() {
            self.status = Message::new("正在接收回复…", "Receiving response…");
            self.response_reveal_pending = true;
        }
        self.response.push_str(&safe);
        cx.notify();
        true
    }

    fn reject_oversized_reply(&mut self, cx: &mut Context<Self>) {
        // Revoke the revision as well as the visible text. A completion may
        // already be queued on the foreground executor when this limit trips.
        self.invalidate_request(cx);
        self.status = Message::new(
            "模型回复超过大小限制，已停止接收并阻止审核。",
            "The model reply exceeded the size limit. Receiving stopped and review is blocked.",
        );
    }

    /// Admit one Local Agent text fragment. The local target is bound lazily
    /// on the first admitted fragment so a failed request preserves the
    /// existing no-response-target state.
    pub(crate) fn append_local_response_delta(
        &mut self,
        revision: u64,
        target: &(String, String),
        delta: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.response_target.is_none() {
            if !self.busy
                || !self.response_streaming
                || self.request_revision != revision
                || self.host != target.0
                || self.session_id != target.1
            {
                return false;
            }
            self.response_target = Some(target.clone());
        }
        self.append_response_delta(revision, target, delta, cx)
    }

    fn invalidate_response_reviews(&mut self) {
        self.response_revision = self.response_revision.wrapping_add(1);
        self.pending_snippet_reviews.clear();
    }

    fn remember_snippet_review(&mut self, reviewed: ReviewedCommandSuggestion) {
        let now = Instant::now();
        self.pending_snippet_reviews.retain(|_, binding| {
            now.checked_duration_since(binding.reviewed_at)
                .is_none_or(|age| age < crate::snippet_editor::AI_REVIEW_LIFETIME)
        });
        self.pending_snippet_reviews
            .insert(reviewed.review_id, reviewed);
        while self.pending_snippet_reviews.len() > MAX_PENDING_SNIPPET_REVIEWS {
            let Some(oldest_id) = self
                .pending_snippet_reviews
                .iter()
                .min_by_key(|(_, binding)| binding.reviewed_at)
                .map(|(review_id, _)| *review_id)
            else {
                break;
            };
            self.pending_snippet_reviews.remove(&oldest_id);
        }
    }

    fn review_proposal(
        &self,
        proposal: CommandProposal,
    ) -> Result<ReviewedCommandSuggestion, Message> {
        let target = proposal.target.clone();
        let session_id = proposal.session_id.clone();
        let ticket = proposal
            .review(crate::snippet_editor::AI_REVIEW_LIFETIME)
            .map_err(|error| ai_error(&error))?;
        let reviewed_at = std::time::Instant::now();
        let review_id = ticket.id();
        let command = ticket
            .into_suggestion(&proposal, &session_id)
            .map_err(|error| ai_error(&error))?;
        Ok(ReviewedCommandSuggestion {
            command,
            target,
            session_id,
            review_id,
            reviewed_at,
            response_revision: self.response_revision,
        })
    }

    fn reviewed_suggestion(
        &self,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Result<ReviewedCommandSuggestion, Message> {
        if let Some(reason) = self.review_target_unavailable() {
            return Err(reason);
        }
        let Some(command) = self.suggestions.get(index).cloned() else {
            return Err(Message::new(
                "命令建议已过期，请重新生成回复。",
                "The command suggestion is stale. Generate a new reply.",
            ));
        };
        let Some((target, session_id)) = self.response_target.clone() else {
            return Err(Message::new(
                "命令建议缺少审核目标，请重新生成回复。",
                "The command suggestion has no review target. Generate a new reply.",
            ));
        };
        let proposal = CommandProposal {
            command: command.clone(),
            explanation: t(
                cx,
                "AI 生成的建议；执行前请核对全部参数与目标主机",
                "AI-generated suggestion; review all arguments and target before running",
            )
            .into(),
            risks: vec![
                t(
                    cx,
                    "模型输出不可信，可能存在错误",
                    "Model output is untrusted and may be incorrect",
                )
                .into(),
            ],
            target,
            session_id: session_id.clone(),
        };
        self.review_proposal(proposal)
    }

    fn suggest(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.reviewed_suggestion(index, cx) {
            Ok(reviewed) => cx.emit(AssistantEvent::Suggestion {
                command: reviewed.command,
                session_id: reviewed.session_id,
            }),
            Err(error) => self.status = error,
        }
        cx.notify();
    }

    fn save_suggestion(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.reviewed_suggestion(index, cx) {
            Ok(reviewed) => {
                self.remember_snippet_review(reviewed.clone());
                cx.emit(AssistantEvent::SaveSuggestion {
                    command: reviewed.command,
                    target: reviewed.target,
                    session_id: reviewed.session_id,
                    review_id: reviewed.review_id,
                    reviewed_at: reviewed.reviewed_at,
                    response_revision: reviewed.response_revision,
                })
            }
            Err(error) => self.status = error,
        }
        cx.notify();
    }

    fn can_copy_response(&self, revision: u64) -> bool {
        revision == self.response_revision
            && !self.busy
            && !self.response_streaming
            && !self.agent.mode
            && !self.response.is_empty()
    }

    fn build_diagnostic_plan(&mut self, cx: &mut Context<Self>) {
        if self.response.is_empty() {
            return;
        }
        if let Some(reason) = self.review_target_unavailable() {
            self.status = reason;
            cx.notify();
            return;
        }
        let Some((target, session_id)) = self.response_target.clone() else {
            return;
        };
        match DiagnosticPlan::from_response(target, session_id, &self.context, &self.response) {
            Ok(plan) => {
                let count = plan.steps().len();
                self.status = Message::new(
                    format!("已生成 {count} 步诊断计划；每一步仍需单独审核。"),
                    format!("Generated {count}-step diagnostic plan; review each step separately."),
                );
                self.diagnostic_plan = Some(plan);
            }
            Err(error) => self.status = ai_error(&error),
        }
        cx.notify();
    }

    fn reviewed_diagnostic_step(
        &self,
        index: usize,
        _cx: &mut Context<Self>,
    ) -> Result<ReviewedCommandSuggestion, Message> {
        if let Some(reason) = self.review_target_unavailable() {
            return Err(reason);
        }
        let Some((target, session_id)) = self.response_target.as_ref() else {
            return Err(Message::new(
                "诊断步骤缺少审核目标，请重新生成回复。",
                "The diagnostic step has no review target. Generate a new reply.",
            ));
        };
        let Some(plan) = self.diagnostic_plan.as_ref() else {
            return Err(Message::new(
                "诊断计划已过期，请重新生成。",
                "The diagnostic plan is stale. Generate it again.",
            ));
        };
        if plan.target() != target || plan.session_id() != session_id {
            return Err(ai_error(&AiError::DiagnosticPlanMismatch));
        }
        let Ok(review) = plan.review_step(index, Duration::from_secs(120)) else {
            return Err(ai_error(&AiError::InvalidDiagnosticPlan));
        };
        let proposal = match review.into_proposal(plan, session_id) {
            Ok(proposal) => proposal,
            Err(error) => return Err(ai_error(&error)),
        };
        self.review_proposal(proposal)
    }

    fn suggest_diagnostic_step(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.reviewed_diagnostic_step(index, cx) {
            Ok(reviewed) => cx.emit(AssistantEvent::Suggestion {
                command: reviewed.command,
                session_id: reviewed.session_id,
            }),
            Err(error) => self.status = error,
        }
        cx.notify();
    }

    fn save_diagnostic_step(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.reviewed_diagnostic_step(index, cx) {
            Ok(reviewed) => {
                self.remember_snippet_review(reviewed.clone());
                cx.emit(AssistantEvent::SaveSuggestion {
                    command: reviewed.command,
                    target: reviewed.target,
                    session_id: reviewed.session_id,
                    review_id: reviewed.review_id,
                    reviewed_at: reviewed.reviewed_at,
                    response_revision: reviewed.response_revision,
                })
            }
            Err(error) => self.status = error,
        }
        cx.notify();
    }

    /// Consume one exact, in-process binding for a reviewed snippet event.
    ///
    /// The binding is removed before the comparison result is returned. This
    /// makes duplicate events, stale responses and cross-field combinations
    /// one-shot failures that require a fresh human review.
    pub(crate) fn consume_snippet_review(
        &mut self,
        command: &str,
        target: &str,
        session_id: &str,
        review_id: Uuid,
        reviewed_at: std::time::Instant,
        response_revision: u64,
    ) -> bool {
        let Some(binding) = self.pending_snippet_reviews.remove(&review_id) else {
            return false;
        };
        self.response_revision == response_revision
            && binding.response_revision == response_revision
            && binding.command == command
            && binding.target == target
            && binding.session_id == session_id
            && binding.reviewed_at == reviewed_at
    }

    // An explicit remote capture may be blank. Showing its target in the
    // workflow grants no authority and does not make blank knowledge savable.
    fn bound_context_capture(&self) -> Option<&KnowledgeCapture> {
        self.knowledge_capture.as_ref().filter(|capture| {
            !self.host.trim().is_empty()
                && !self.session_id.trim().is_empty()
                && capture.session_id == self.session_id
        })
    }

    fn question_ready(&self, cx: &App) -> bool {
        !self.prompt.read(cx).value().trim().is_empty()
    }

    fn workflow_step_state(
        &self,
        step: AssistantWorkflowStep,
        cx: &App,
    ) -> AssistantWorkflowStepState {
        let captured = self.bound_context_capture().is_some();
        let question = self.question_ready(cx);
        let exact_review = self.preview && self.prepared.is_some();
        let checking_directory = self.checking_working_directory();
        let response =
            !exact_review && !self.busy && !self.response_streaming && !self.response.is_empty();
        let knowledge = self.knowledge_preview.is_some();
        let knowledge_saved = self
            .knowledge_preview
            .as_ref()
            .is_some_and(|preview| preview.save_state == KnowledgeSaveState::Saved);

        match step {
            AssistantWorkflowStep::Capture => {
                if captured {
                    AssistantWorkflowStepState::Complete
                } else {
                    AssistantWorkflowStepState::Active
                }
            }
            AssistantWorkflowStep::Question => {
                if question && captured {
                    AssistantWorkflowStepState::Complete
                } else if captured {
                    AssistantWorkflowStepState::Active
                } else {
                    AssistantWorkflowStepState::Locked
                }
            }
            AssistantWorkflowStep::Preview => {
                if checking_directory {
                    AssistantWorkflowStepState::Active
                } else if exact_review || self.busy || response {
                    AssistantWorkflowStepState::Complete
                } else if captured && question {
                    AssistantWorkflowStepState::Active
                } else {
                    AssistantWorkflowStepState::Locked
                }
            }
            AssistantWorkflowStep::Send => {
                if response {
                    AssistantWorkflowStepState::Complete
                } else if exact_review || (self.busy && !checking_directory) {
                    AssistantWorkflowStepState::Active
                } else {
                    AssistantWorkflowStepState::Locked
                }
            }
            AssistantWorkflowStep::Review => {
                if response {
                    AssistantWorkflowStepState::Active
                } else {
                    AssistantWorkflowStepState::Locked
                }
            }
            AssistantWorkflowStep::Knowledge => {
                if knowledge_saved {
                    AssistantWorkflowStepState::Complete
                } else if knowledge {
                    AssistantWorkflowStepState::Active
                } else {
                    AssistantWorkflowStepState::Locked
                }
            }
        }
    }

    fn current_workflow_step(&self) -> AssistantWorkflowStep {
        if self.checking_working_directory() {
            AssistantWorkflowStep::Preview
        } else if (self.preview && self.prepared.is_some())
            || self.busy
            || self
                .local_progress
                .as_ref()
                .is_some_and(|progress| progress.outcome.is_none())
        {
            AssistantWorkflowStep::Send
        } else if self.knowledge_preview.is_some() {
            AssistantWorkflowStep::Knowledge
        } else if !self.response.is_empty() {
            AssistantWorkflowStep::Review
        } else if self.bound_context_capture().is_some() {
            AssistantWorkflowStep::Question
        } else {
            AssistantWorkflowStep::Capture
        }
    }

    fn assistant_header_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let visual = crate::design::palette(cx);
        let current = self.current_workflow_step();
        let library_label = t(cx, "本地知识库", "Local knowledge library");
        let safety_label = if self.agent.mode {
            t(
                cx,
                "Agent 模式：每一回合和每一个操作都需要单独审核",
                "Agent mode: every round and every action require separate review",
            )
        } else {
            t(
                cx,
                "显式捕获 · 预览输入 · 人工确认发送",
                "Explicit capture · review inputs · human-confirmed send",
            )
        };
        div()
            .id("assistant-header")
            .test_support()
            .aria_label(format!(
                "{} · {} · {}",
                t(cx, "AI 助手", "AI assistant"),
                current.label(cx),
                safety_label
            ))
            .w_full()
            .min_w_0()
            .p_3()
            .rounded(px(crate::design::components(cx).panel_radius))
            .bg(rgb(visual.chrome))
            .border_1()
            .border_color(rgb(visual.border))
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("assistant-header-icon")
                                    .test_support()
                                    .p_2()
                                    .rounded(px(crate::design::components(cx).control_radius))
                                    .bg(rgb(visual.selected))
                                    .text_color(rgb(visual.accent))
                                    .child(IconName::Sparkles),
                            )
                            .child(
                                Label::new(t(cx, "AI 助手", "AI assistant"))
                                    .id("assistant-header-title")
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD),
                            ),
                    )
                    .child(
                        Button::new("open-knowledge-library")
                            .ghost()
                            .compact()
                            .label(t(cx, "本地知识库", "Knowledge library"))
                            .accessibility_label(library_label)
                            .tooltip(library_label)
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.show_knowledge_library = true;
                                cx.notify();
                            })),
                    ),
            )
            // The description needs the full sidebar width. Keeping it in
            // the title group would push the library button out of view.
            .child(
                Label::new(t(
                    cx,
                    "解释输出、准备动作、保留审核证据",
                    "Explain output, prepare actions, and keep review evidence",
                ))
                .id("assistant-header-description")
                .w_full()
                .min_w_0()
                .text_xs()
                .text_color(rgb(visual.muted)),
            )
            .child(
                div()
                    .id("assistant-safety-summary")
                    .test_support()
                    .aria_label(safety_label)
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(rgb(visual.muted))
                    .child(IconName::Lock)
                    .child(
                        Label::new(safety_label)
                            .id("assistant-safety-text")
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(rgb(visual.muted)),
                    ),
            )
            .into_any_element()
    }

    fn workflow_rail_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let visual = crate::design::palette(cx);
        let current = self.current_workflow_step();
        let mut rail = div()
            .id("assistant-workflow-rail")
            .test_support()
            .aria_label(format!(
                "{} · {}",
                t(cx, "当前 AI 工作流", "Current AI workflow"),
                current.label(cx)
            ))
            .p_2()
            .rounded(px(crate::design::components(cx).control_radius))
            .bg(rgb(visual.surface))
            .border_1()
            .border_color(rgb(visual.border))
            .flex()
            .min_w_0()
            .flex_wrap()
            .items_center()
            .gap_1();
        for (index, step) in AssistantWorkflowStep::ALL.into_iter().enumerate() {
            let state = self.workflow_step_state(step, cx);
            let color = match state {
                AssistantWorkflowStepState::Locked => visual.muted,
                AssistantWorkflowStepState::Active => visual.accent,
                AssistantWorkflowStepState::Complete => visual.success,
            };
            let item_label = format!(
                "{} · {} · {}",
                step.label(cx),
                state.label(cx),
                step.description(cx)
            );
            let mut item = div()
                .id(("assistant-workflow-step", index))
                .test_support()
                .aria_label(item_label)
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_1()
                .px_1()
                .py_1()
                .rounded(px(crate::design::components(cx).control_radius))
                .bg(rgb(match state {
                    AssistantWorkflowStepState::Active => visual.selected,
                    AssistantWorkflowStepState::Complete => visual.surface_active,
                    AssistantWorkflowStepState::Locked => visual.canvas,
                }))
                .text_xs()
                .text_color(rgb(color))
                .child(if state == AssistantWorkflowStepState::Complete {
                    IconName::Check
                } else {
                    IconName::Circle
                })
                .child(step.label(cx));
            if index + 1 < AssistantWorkflowStep::ALL.len() {
                item = item.child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(rgb(visual.border))
                        .child("›"),
                );
            }
            rail = rail.child(item);
        }
        rail.into_any_element()
    }

    fn context_summary_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let visual = crate::design::palette(cx);
        let capture = self.bound_context_capture();
        let ready = capture.is_some();
        let blank = self.context.trim().is_empty();
        let state_label = match (capture, blank) {
            (Some(capture), true) => {
                let (zh, en) = capture.kind.blank_capture_labels();
                t(cx, zh, en)
            }
            (Some(_), false) => t(cx, "已明确捕获", "Explicitly captured"),
            (None, true) => t(cx, "等待明确捕获", "Waiting for explicit capture"),
            (None, false) => t(cx, "捕获信息不完整", "Capture is incomplete"),
        };
        let details = capture.map(|capture| {
            let bytes = self.context.len();
            format!(
                "{} · {bytes} {} · {} {}",
                capture.kind.label(cx),
                t(cx, "字节", byte_unit_en(bytes)),
                t(cx, "版本", "revision"),
                capture.revision
            )
        });
        let aria_label = if let Some(details) = &details {
            format!(
                "{state_label} · {} · {} · {details}",
                self.host, self.session_id
            )
        } else {
            format!(
                "{} · {}",
                state_label,
                t(
                    cx,
                    "不会自动读取当前终端",
                    "The current terminal is never read automatically"
                )
            )
        };
        let mut card = div()
            .id("assistant-context-summary")
            .test_support()
            .aria_label(aria_label)
            .p_2()
            .rounded(px(crate::design::components(cx).control_radius))
            .bg(rgb(visual.canvas))
            .border_1()
            .border_color(rgb(if ready { visual.success } else { visual.border }))
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child(t(
                        cx,
                        "上下文摘要",
                        "Context summary",
                    )))
                    .child(
                        div()
                            .id("assistant-context-state")
                            .test_support()
                            .text_xs()
                            .text_color(rgb(if ready { visual.success } else { visual.muted }))
                            .child(summary_text(state_label)),
                    ),
            );
        if let Some(details) = details {
            card = card
                .child(
                    div()
                        .text_xs()
                        .font_family(crate::design::typography(cx).code_font_family)
                        .child(format!("{} · {}", self.host, self.session_id)),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_xs()
                        .text_color(rgb(visual.muted))
                        .child(summary_text(details)),
                );
        } else {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(rgb(visual.muted))
                    .child(t(
                        cx,
                        "请使用“所选文本”或“当前屏幕”明确捕获内容；捕获后才会绑定主机和会话。",
                        "Use “Selection” or “Visible screen” to capture content explicitly; the host and session bind only after capture.",
                    )),
            );
        }
        card.into_any_element()
    }

    pub(crate) fn status_tone(&self, cx: &App) -> u32 {
        use keelshell_ai::AgentPhase;

        let visual = crate::design::palette(cx);
        if self.busy || self.agent_active() {
            return visual.accent;
        }
        if self.preview || self.status.translations() == agent::UNKNOWN_OUTCOME {
            return visual.warning;
        }
        // A past model answer can outlive a later operation on the target.
        if self.agent.mode
            && let Some(run) = &self.agent.run
        {
            match run.phase() {
                AgentPhase::OutcomeUnknown
                | AgentPhase::Failed
                | AgentPhase::TargetLost
                | AgentPhase::BudgetExceeded => return visual.warning,
                AgentPhase::Stopped => return visual.muted,
                _ => {}
            }
        }
        if !self.response.is_empty() || self.knowledge_preview.is_some() {
            visual.success
        } else {
            visual.muted
        }
    }

    fn status_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let visual = crate::design::palette(cx);
        let current = self.current_workflow_step();
        let tone = self.status_tone(cx);
        let stage = format!("{} · {}", current.label(cx), current.description(cx));
        div()
            .id("assistant-status-card")
            .test_support()
            .aria_label(format!("{}: {}", stage, self.status.render(cx)))
            .p_2()
            .rounded(px(crate::design::components(cx).control_radius))
            .bg(rgb(visual.canvas))
            .border_1()
            .border_color(rgb(visual.border))
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(tone))
                    .child("●")
                    .child(stage),
            )
            .child(
                div()
                    .id("assistant-status-message")
                    .test_support()
                    .child(Label::new(self.status.render(cx)).text_xs().text_color(rgb(visual.text))),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(visual.muted))
                    .child(t(
                        cx,
                        "发送、命令建议、Agent 操作和知识保存都需要单独确认。",
                        "Sending, command suggestions, Agent actions, and knowledge saving each require separate confirmation.",
                    )),
            )
            .into_any_element()
    }

    fn response_review_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let visual = crate::design::palette(cx);
        let (title, detail, tone) = if self.response_streaming {
            (
                t(cx, "正在接收回复", "Receiving response"),
                t(
                    cx,
                    "完整回复通过检查后才能审核。",
                    "Review unlocks after the full reply is verified.",
                ),
                visual.accent,
            )
        } else {
            (
                t(cx, "回复审核", "Response review"),
                t(
                    cx,
                    "请先审核建议。命令栏未自动填入内容。",
                    "Review suggestions first. The command bar is unchanged.",
                ),
                visual.success,
            )
        };
        // The narrow sidebar must also fit the English review condition.
        // Allow a full-width second row instead of clipping the safety cue.
        div()
            .id("assistant-response-header")
            .test_support()
            .anchor_scroll(Some(self.response_anchor.clone()))
            .aria_label(format!("{title}. {detail}"))
            .w_full()
            .min_w_0()
            .p_2()
            .rounded(px(crate::design::components(cx).control_radius))
            .bg(rgb(visual.surface_active))
            .border_1()
            .border_color(rgb(tone))
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(IconName::Eye)
                    .child(
                        Label::new(title)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD),
                    ),
            )
            .child(
                Label::new(detail)
                    .id("assistant-response-condition")
                    .w_full()
                    .min_w_0()
                    .text_xs()
                    .text_color(rgb(tone)),
            )
            .into_any_element()
    }

    fn agent_safety_view(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.agent.mode {
            return div().into_any_element();
        }
        let visual = crate::design::palette(cx);
        div()
            .id("assistant-agent-safety")
            .test_support()
            .aria_label(t(
                cx,
                "Agent 操作需逐项批准，模型不能自行执行。",
                "Approve each Agent action separately. The model cannot act on its own.",
            ))
            .p_2()
            .rounded(px(crate::design::components(cx).control_radius))
            .bg(rgb(visual.danger_surface))
            .border_1()
            .border_color(rgb(visual.danger_border))
            .flex()
            .items_center()
            .gap_2()
            .text_xs()
            .text_color(rgb(visual.danger))
            .child(IconName::Lock)
            .child(
                Label::new(t(
                    cx,
                    "命令与文件操作须逐项审核批准。",
                    "Review and approve each command or file action.",
                ))
                .id("assistant-agent-safety-message")
                .min_w_0()
                .flex_1()
                .text_xs(),
            )
            .into_any_element()
    }

    fn knowledge_save_action(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(preview) = self.knowledge_preview.as_ref() else {
            return div().into_any_element();
        };
        match (preview.document.disposition(), preview.save_state) {
            (SaveDisposition::Persistable, KnowledgeSaveState::Ready) => {
                Button::new("knowledge-save")
                    .ghost()
                    .label(t(cx, "保存到本机知识库", "Save to local knowledge"))
                    .on_click(cx.listener(|panel, _, _, cx| {
                        if let Some(review_id) = panel
                            .knowledge_preview
                            .as_ref()
                            .map(|preview| preview.review_id)
                        {
                            cx.emit(AssistantEvent::SaveKnowledge { review_id });
                        }
                    }))
                    .into_any_element()
            }
            (SaveDisposition::Persistable, KnowledgeSaveState::Saving) => {
                Button::new("knowledge-save-pending")
                    .ghost()
                    .disabled(true)
                    .label(t(cx, "正在保存…", "Saving…"))
                    .into_any_element()
            }
            (SaveDisposition::Persistable, KnowledgeSaveState::Saved) => {
                Button::new("knowledge-save-saved")
                    .ghost()
                    .disabled(true)
                    .label(t(cx, "已保存", "Saved"))
                    .into_any_element()
            }
            (SaveDisposition::Persistable, KnowledgeSaveState::Unknown) => div()
                .flex()
                .gap_2()
                .child(
                    Button::new("knowledge-save-unknown")
                        .ghost()
                        .disabled(true)
                        .label(t(cx, "结果未知", "Unknown")),
                )
                .child(
                    Button::new("knowledge-reload")
                        .ghost()
                        .label(t(cx, "重新加载并重新审核", "Reload and review again"))
                        .on_click(cx.listener(|panel, _, _, cx| {
                            if let Some(review_id) = panel
                                .knowledge_preview
                                .as_ref()
                                .map(|preview| preview.review_id)
                            {
                                cx.emit(AssistantEvent::ReloadKnowledge { review_id });
                            }
                        })),
                )
                .into_any_element(),
            (SaveDisposition::Persistable, KnowledgeSaveState::Conflict) => div()
                .flex()
                .gap_2()
                .child(
                    Button::new("knowledge-save-conflict")
                        .ghost()
                        .disabled(true)
                        .label(t(cx, "配置已变化", "Configuration changed")),
                )
                .child(
                    Button::new("knowledge-reload")
                        .ghost()
                        .label(t(cx, "重新加载并重新审核", "Reload and review again"))
                        .on_click(cx.listener(|panel, _, _, cx| {
                            if let Some(review_id) = panel
                                .knowledge_preview
                                .as_ref()
                                .map(|preview| preview.review_id)
                            {
                                cx.emit(AssistantEvent::ReloadKnowledge { review_id });
                            }
                        })),
                )
                .into_any_element(),
            (SaveDisposition::Persistable, KnowledgeSaveState::Reloading) => {
                Button::new("knowledge-reload-pending")
                    .ghost()
                    .disabled(true)
                    .label(t(cx, "正在重新加载…", "Reloading…"))
                    .into_any_element()
            }
            (SaveDisposition::Persistable, KnowledgeSaveState::ReloadFailed) => {
                Button::new("knowledge-reload")
                    .ghost()
                    .label(t(cx, "重试重新加载", "Retry reload"))
                    .on_click(cx.listener(|panel, _, _, cx| {
                        if let Some(review_id) = panel
                            .knowledge_preview
                            .as_ref()
                            .map(|preview| preview.review_id)
                        {
                            cx.emit(AssistantEvent::ReloadKnowledge { review_id });
                        }
                    }))
                    .into_any_element()
            }
            (SaveDisposition::DoNotPersist { .. }, _) => Button::new("knowledge-save-disabled")
                .ghost()
                .disabled(true)
                .label(t(cx, "保存已阻止", "Saving blocked"))
                .into_any_element(),
        }
    }

    fn knowledge_action_footer(&self, cx: &mut Context<Self>) -> AnyElement {
        self.knowledge_preview.as_ref().map_or_else(
            || div().into_any_element(),
            |_| {
                div()
                    .id("assistant-knowledge-footer")
                    .test_support()
                    .flex_shrink_0()
                    .p_3()
                    .border_t_1()
                    .border_color(rgb(crate::design::palette(cx).border))
                    .bg(rgb(crate::design::palette(cx).canvas))
                    .child(self.knowledge_save_action(cx))
                    .into_any_element()
            },
        )
    }

    fn knowledge_preview_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let visual = crate::design::palette(cx);
        let Some(preview) = self.knowledge_preview.as_ref() else {
            return div().into_any_element();
        };
        let disposition = match preview.document.disposition() {
            SaveDisposition::Persistable => Message::new(
                "SaveDisposition：Persistable（仅代表通过本地内容闸门）",
                "SaveDisposition: Persistable (only the local content gate passed)",
            ),
            SaveDisposition::DoNotPersist { reason } => Message::new(
                format!(
                    "SaveDisposition：DoNotPersist · {}",
                    knowledge_save_block_label(reason, cx)
                ),
                format!(
                    "SaveDisposition: DoNotPersist · {}",
                    knowledge_save_block_label(reason, cx)
                ),
            ),
        };
        let disposition_color = if preview.document.disposition().is_persistable() {
            visual.success
        } else {
            visual.danger
        };
        let capture_kind_label = preview.capture.kind.label(cx);
        let review_label = match preview.review_outcome {
            KnowledgeReviewOutcome::Unknown => t(
                cx,
                "结果状态：未知（仅审核）",
                "Outcome: unknown (review only)",
            ),
            KnowledgeReviewOutcome::Completed => {
                t(cx, "结果状态：已确认完成", "Outcome: confirmed completed")
            }
            KnowledgeReviewOutcome::Failed => {
                t(cx, "结果状态：已确认失败", "Outcome: confirmed failed")
            }
        };
        let mut sources = div()
            .id("knowledge-preview-sources")
            .test_support()
            .flex()
            .flex_col()
            .gap_1();
        for (index, entry) in preview.document.entries().iter().enumerate() {
            sources = sources.child(
                div()
                    .id(("knowledge-entry", index))
                    .test_support()
                    .text_xs()
                    .child(format!(
                        "{} · {} · rev {} · captured {} · {}",
                        entry.title(),
                        entry.source().label(),
                        entry.source().revision(),
                        entry.occurred_at(),
                        capture_kind_label,
                    )),
            );
        }
        for (index, exclusion) in preview.document.exclusions().iter().enumerate() {
            sources = sources.child(
                div()
                    .id(("knowledge-exclusion", index))
                    .test_support()
                    .text_xs()
                    .text_color(rgb(visual.danger))
                    .child(format!(
                        "{} · {} · rev {} · captured {} · {}",
                        knowledge_exclusion_label(exclusion.reason(), cx),
                        exclusion.source().label(),
                        exclusion.source().revision(),
                        exclusion.occurred_at(),
                        capture_kind_label,
                    )),
            );
        }
        div()
            .id("knowledge-preview")
            .test_support()
            .p_2()
            .rounded(px(crate::design::components(cx).control_radius))
            .bg(rgb(visual.canvas))
            .border_1()
            .border_color(rgb(visual.border))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(cx, "本地知识预览 / 审核", "Local knowledge preview / review")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(visual.muted))
                    .child(t(
                        cx,
                        "来源来自一次明确捕获的终端快照；选择类型、session identity、捕获时间和 revision 均绑定在预览中。不会从 WorkflowAuditRecord 自动导入。",
                        "The source is one explicitly captured terminal snapshot; its capture kind, session identity, capture time and revision stay bound to this preview. WorkflowAuditRecord is never imported automatically.",
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(visual.muted))
                    .child(review_label),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(visual.muted))
                    .child(t(
                        cx,
                        "知识条目只有在你明确确认结果状态后才可通过本地内容闸门。",
                        "A knowledge entry passes the local content gate only after you explicitly confirm its outcome.",
                    )),
            )
            .child(
                div()
                    .id("knowledge-preview-disposition")
                    .test_support()
                    .text_xs()
                    .text_color(rgb(disposition_color))
                    .child(disposition.render(cx)),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(cx, "来源、条目与排除项", "Sources, entries and exclusions")),
            )
            .child(sources)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("knowledge-confirm-completed")
                            .ghost()
                            .label(t(cx, "确认已完成", "Confirm completed"))
                            .on_click(cx.listener(|panel, _, _, cx| {
                                panel.set_knowledge_review_outcome(
                                    KnowledgeReviewOutcome::Completed,
                                    cx,
                                )
                            })),
                    )
                    .child(
                        Button::new("knowledge-confirm-failed")
                            .ghost()
                            .label(t(cx, "确认已失败", "Confirm failed"))
                            .on_click(cx.listener(|panel, _, _, cx| {
                                panel.set_knowledge_review_outcome(
                                    KnowledgeReviewOutcome::Failed,
                                    cx,
                                )
                            })),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(cx, "Markdown 预览", "Markdown preview")),
            )
            .child(
                div()
                    .id("knowledge-preview-markdown")
                    .test_support()
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .p_2()
                    .bg(rgb(visual.surface))
                    .font_family(crate::design::typography(cx).code_font_family)
                    .child(Label::new(preview.markdown.text().to_owned()).text_xs()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(visual.muted))
                    .child(t(
                        cx,
                        "模型发送：未接入；本预览不会自动发送。保存只在明确确认后发生。",
                        "Model sending: not connected; this preview is never sent automatically. Saving requires explicit confirmation.",
                    )),
            )
            .into_any_element()
    }
}
impl Drop for AssistantPanel {
    fn drop(&mut self) {
        if let Some((_, cancellation)) = &self.agent.backend {
            cancellation.cancel();
        }
        if let Some(cancellation) = &self.cancellation {
            cancellation.cancel();
        }
    }
}
impl EventEmitter<AssistantEvent> for AssistantPanel {}
impl Render for AssistantPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.show_knowledge_library {
            return self.knowledge_library.clone().into_any_element();
        }
        let visual = crate::design::palette(cx);
        let profile_choices = if self.selecting_profile {
            let mut choices = div().p_2().bg(rgb(visual.canvas)).flex().flex_col().gap_1();
            for (index, profile) in self.profiles.profiles.iter().enumerate() {
                let id = profile.id;
                choices = choices.child(
                    Button::new(("assistant-profile-choice", index))
                        .ghost()
                        .label(profile.name.clone())
                        .disabled(match profile.backend {
                            AiBackend::Api => profile.validate_current_transport().is_err(),
                            AiBackend::LocalAgent { .. } => {
                                profile.validate_local_agent_transport().is_err()
                            }
                        })
                        .on_click(cx.listener(move |panel, _, _, cx| panel.select_profile(id, cx))),
                );
            }
            Some(choices)
        } else {
            None
        };
        let reveal_question = std::mem::take(&mut self.question_reveal_pending);
        let question_scroll = self.content_scroll.clone();
        let mut content = div()
            .id("assistant-content")
            .test_support()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .child(self.assistant_header_view(cx))
            .child(self.workflow_rail_view(cx))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("assistant-profile")
                            .icon(IconName::ChevronDown)
                            .ghost()
                            .label(
                                self.profile
                                    .as_ref()
                                    .map(|p| p.name.clone())
                                    .unwrap_or_else(|| {
                                        t(cx, "选择 AI 配置", "Select AI profile").to_owned()
                                    }),
                            )
                            .on_click(cx.listener(|panel, _, _, cx| {
                                panel.selecting_profile = !panel.selecting_profile;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("assistant-open-settings")
                            .icon(IconName::Settings)
                            .ghost()
                            .label(t(cx, "配置", "Settings"))
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(AssistantEvent::OpenSettings)),
                            ),
                    ),
            )
            .children(profile_choices)
            .child(
                div()
                    .mt_1()
                    .text_xs()
                    .text_color(rgb(visual.muted))
                    .child(t(
                        cx,
                        "上下文 · 由你主动选择",
                        "Context · explicitly selected",
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("context-selection")
                            .ghost()
                            .label(t(cx, "所选文本", "Selection"))
                            .on_click(cx.listener(|panel, _, _, cx| {
                                panel.invalidate_request(cx);
                                cx.emit(AssistantEvent::Capture {
                                    selection_only: true,
                                    previous_run: panel
                                        .agent
                                        .run
                                        .as_ref()
                                        .map(keelshell_ai::AgentRun::id),
                                })
                            })),
                    )
                    .child(
                        Button::new("context-screen")
                            .ghost()
                            .label(t(cx, "当前屏幕", "Visible screen"))
                            .on_click(cx.listener(|panel, _, _, cx| {
                                panel.invalidate_request(cx);
                                cx.emit(AssistantEvent::Capture {
                                    selection_only: false,
                                    previous_run: panel
                                        .agent
                                        .run
                                        .as_ref()
                                        .map(keelshell_ai::AgentRun::id),
                                })
                            })),
                    ),
            )
            .child(self.context_summary_view(cx))
            .child(
                Button::new("knowledge-preview-action")
                    .ghost()
                    .disabled(
                        self.context.trim().is_empty()
                            || self.host.trim().is_empty()
                            || self.session_id.trim().is_empty(),
                    )
                    .label(t(cx, "生成本地知识预览", "Build local knowledge preview"))
                    .on_click(cx.listener(|panel, _, _, cx| panel.build_knowledge_preview(cx))),
            )
            .when(self.knowledge_preview.is_some(), |content| {
                content.child(self.knowledge_preview_view(cx))
            })
            .child(self.knowledge_context_view(cx))
            .child(self.agent_controls(cx))
            .child(self.agent_safety_view(cx))
            .child(
                div()
                    .id("assistant-question")
                    .test_support()
                    .on_prepaint(move |bounds, _, _| {
                        if !reveal_question {
                            return;
                        }
                        let viewport = question_scroll.bounds();
                        let offset = question_scroll.offset();
                        let next_y = if bounds.top() < viewport.top() {
                            offset.y + viewport.top() - bounds.top()
                        } else if bounds.bottom() > viewport.bottom() {
                            offset.y - (bounds.bottom() - viewport.bottom())
                        } else {
                            offset.y
                        };
                        let minimum_y = -question_scroll.max_offset().y;
                        question_scroll
                            .set_offset(point(offset.x, next_y.max(minimum_y).min(px(0.))));
                    })
                    .child(Textarea::new(&self.prompt).readonly(self.agent_active())),
            )
            .child(
                Button::new("prepare-request")
                    .primary()
                    .disabled(self.busy || self.profile.is_none() || self.agent_prepare_disabled())
                    .label(if self.busy {
                        t(cx, "正在请求…", "Request in progress…")
                    } else if self
                        .profile
                        .as_ref()
                        .is_some_and(|p| matches!(p.backend, AiBackend::LocalAgent { .. }))
                    {
                        t(cx, "预览 CLI 输入", "Preview CLI input")
                    } else {
                        t(cx, "预览请求", "Preview request")
                    })
                    .on_click(cx.listener(|view, _, _, cx| view.prepare(cx))),
            )
            .child(self.status_view(cx));
        if self.preview
            && let Some(request) = self.prepared.as_ref()
        {
            let destination =
                Message::detail("发送至", "Destination", request.destination()).render(cx);
            let options = request.request_options_summary(self.profile.as_ref(), cx);
            let reveal = self
                .reveal_review
                .take()
                .filter(|id| Some(*id) == self.prepared_review_id)
                .map(|_| self.content_scroll.clone());
            content = content
                .child(request.review_summary(reveal, cx))
                .child(
                    Label::new(destination)
                        .id("assistant-request-destination")
                        .w_full()
                        .min_w_0()
                        .text_xs()
                        .text_color(rgb(visual.text)),
                )
                .when(!options.is_empty(), |content| {
                    content.child(
                        Label::new(options)
                            .id("assistant-request-options")
                            .w_full()
                            .min_w_0()
                            .text_xs()
                            .text_color(rgb(visual.text)),
                    )
                })
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(224.))
                        .rounded(px(crate::design::components(cx).control_radius))
                        .bg(rgb(visual.canvas))
                        .border_1()
                        .border_color(rgb(visual.border))
                        .child(
                            div()
                                .id("assistant-request-full-preview")
                                .test_support()
                                .size_full()
                                .flex()
                                .flex_col()
                                .items_start()
                                .overflow_scroll()
                                .track_scroll(&self.preview_scroll)
                                .p_2()
                                .pr_5()
                                .pb_5()
                                .font_family(crate::design::typography(cx).code_font_family)
                                .children(request.review_sections(cx)),
                        )
                        .child(
                            div()
                                .id("assistant-request-preview-scrollbar")
                                .test_support()
                                .aria_label(request.scrollbar_label(cx))
                                .absolute()
                                .inset_0()
                                .child(
                                    Scrollbar::new(&self.preview_scroll)
                                        .id("assistant-request-preview-scrollbar-control")
                                        .mode(ScrollbarMode::Always),
                                ),
                        ),
                );
        }
        if self.agent.mode {
            content = content.child(self.agent_view(window, cx));
        }
        if !self.response.is_empty() && !self.agent.mode {
            // Provider output stays plain text and never triggers implicit requests.
            let revision = self.response_revision;
            content = content
                .child(self.response_review_header(cx))
                .when(!self.response_streaming, |content| {
                    content.child(self.review_target_view("assistant-response-target".into(), cx))
                })
                .child(
                    Button::new("build-diagnostic-plan")
                        .ghost()
                        .disabled(
                            self.response_streaming || self.review_target_unavailable().is_some(),
                        )
                        .label(t(cx, "整理为诊断计划", "Build diagnostic plan"))
                        .on_click(cx.listener(|view, _, _, cx| view.build_diagnostic_plan(cx))),
                )
                .child(
                    div()
                        .id("assistant-response-body")
                        .test_support()
                        .p_2()
                        .rounded(px(crate::design::components(cx).control_radius))
                        .bg(rgb(visual.canvas))
                        .border_1()
                        .border_color(rgb(visual.border))
                        .child(
                            Label::new(self.response.clone())
                                .id("assistant-response-text")
                                .text_sm()
                                .text_color(rgb(visual.text)),
                        ),
                )
                .child(
                    Button::new("copy-ai-reply")
                        .ghost()
                        .disabled(!self.can_copy_response(revision))
                        .label(t(cx, "复制回复", "Copy response"))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if view.can_copy_response(revision) {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    view.response.clone(),
                                ));
                            }
                        })),
                );
            if let Some(plan) = self.diagnostic_plan.as_ref() {
                content =
                    content.child(self.review_target_view("diagnostic-review-target".into(), cx));
                let mut plan_view = div()
                    .p_2()
                    .rounded(px(crate::design::components(cx).control_radius))
                    .bg(rgb(visual.canvas))
                    .border_1()
                    .border_color(rgb(visual.border))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child(t(
                        cx,
                        "诊断计划（逐步审核）",
                        "Diagnostic plan (step-by-step review)",
                    )))
                    .child(div().text_xs().text_color(rgb(visual.muted)).child(format!(
                        "{} · context {} · response {}",
                        plan.target(),
                        &plan.context_fingerprint()[..12],
                        &plan.response_fingerprint()[..12],
                    )));
                for (index, step) in plan.steps().iter().enumerate() {
                    let risk = match step.risk() {
                        DiagnosticRisk::ReadOnly => t(cx, "只读候选", "Read-only candidate"),
                        DiagnosticRisk::ReviewRequired => t(cx, "需要重点审核", "Review required"),
                    };
                    plan_view = plan_view.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_family(crate::design::typography(cx).code_font_family)
                                    .child(format!("{}. {}", index + 1, step.command())),
                            )
                            .child(div().text_xs().text_color(rgb(visual.muted)).child(format!(
                                "line {} · {}",
                                step.source_line(),
                                risk
                            )))
                            .child(
                                self.review_target_view(
                                    ("diagnostic-step-target", index).into(),
                                    cx,
                                ),
                            )
                            .child(
                                Button::new(("review-diagnostic-step", index))
                                    .ghost()
                                    .disabled(
                                        self.response_streaming
                                            || self.review_target_unavailable().is_some(),
                                    )
                                    .label(t(cx, "送入命令审阅区", "Place in command review"))
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.suggest_diagnostic_step(index, cx)
                                    })),
                            )
                            .child(
                                Button::new(("save-diagnostic-step", index))
                                    .ghost()
                                    .disabled(
                                        self.response_streaming
                                            || self.review_target_unavailable().is_some(),
                                    )
                                    .label(t(cx, "保存为命令片段", "Save as snippet"))
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.save_diagnostic_step(index, cx)
                                    })),
                            ),
                    );
                }
                content = content.child(plan_view);
            }
            for (index, command) in self.suggestions.iter().enumerate() {
                content = content.child(
                    div()
                        .p_2()
                        .rounded(px(crate::design::components(cx).control_radius))
                        .bg(rgb(visual.canvas))
                        .border_1()
                        .border_color(rgb(visual.border))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_family(crate::design::typography(cx).code_font_family)
                                .child(command.clone()),
                        )
                        .child(
                            self.review_target_view(("suggestion-review-target", index).into(), cx),
                        )
                        .child(
                            Button::new(("review-suggestion", index))
                                .ghost()
                                .disabled(
                                    self.response_streaming
                                        || self.review_target_unavailable().is_some(),
                                )
                                .label(t(cx, "送入命令审阅区", "Place in command review"))
                                .on_click(
                                    cx.listener(move |view, _, _, cx| view.suggest(index, cx)),
                                ),
                        )
                        .child(
                            Button::new(("save-suggestion", index))
                                .ghost()
                                .disabled(
                                    self.response_streaming
                                        || self.review_target_unavailable().is_some(),
                                )
                                .label(t(cx, "保存为命令片段", "Save as snippet"))
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.save_suggestion(index, cx)
                                })),
                        ),
                );
            }
        }
        let request_bar = if self.busy || self.local_progress.is_some() || self.agent_active() {
            let mut bar = div()
                .id("assistant-request-bar")
                .test_support()
                .flex_shrink_0()
                .p_3()
                .border_b_1()
                .border_color(rgb(visual.border))
                .bg(rgb(visual.canvas))
                .flex()
                .flex_col()
                .gap_2();
            if let Some(progress) = &self.local_progress {
                let color = match progress.outcome {
                    Some(true) => visual.success,
                    Some(false) => visual.danger,
                    None => visual.accent,
                };
                bar = bar
                    .child(
                        Label::new(if self.agent.mode {
                            t(
                                cx,
                                "本地推理 · 本回合请求进度",
                                "Local inference · Current round progress",
                            )
                        } else {
                            t(cx, "本地 Ask · 请求进度", "Local Ask · Request progress")
                        })
                        .id("local-ask-progress-title")
                        .text_xs()
                        .text_color(rgb(visual.muted)),
                    )
                    .child(
                        Label::new(progress.headline().render(cx))
                            .id("local-ask-headline")
                            .text_xs()
                            .text_color(rgb(color)),
                    )
                    .child(
                        Button::new("local-ask-toggle-facts")
                            .ghost()
                            .aria_expanded(progress.expanded)
                            .icon(if progress.expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .label(
                                Message::new(
                                    format!("事实记录 ({})", progress.facts.len()),
                                    format!("Observed facts ({})", progress.facts.len()),
                                )
                                .render(cx),
                            )
                            .on_click(cx.listener(|panel, _, _, cx| {
                                if let Some(progress) = &mut panel.local_progress {
                                    progress.expanded = !progress.expanded;
                                }
                                cx.notify();
                            })),
                    );
                if progress.expanded {
                    let facts = div()
                        .id("local-ask-facts")
                        .test_support()
                        .w_full()
                        .min_w_0()
                        .max_h(px(144.))
                        .overflow_y_scroll()
                        .track_scroll(&progress.facts_scroll)
                        .pr(px(18.))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(progress.facts.iter().enumerate().map(|(index, stage)| {
                            Label::new(stage_message(*stage).render(cx))
                                .id(("local-ask-fact", index))
                                .flex_shrink_0()
                                .min_w_0()
                                .text_xs()
                                .text_color(rgb(visual.muted))
                        }));
                    let scrollbar = div()
                        .id("local-ask-facts-scrollbar")
                        .test_support()
                        .aria_label(t(cx, "事实记录滚动条", "Observed facts scrollbar"))
                        .absolute()
                        .inset_0()
                        .child(
                            Scrollbar::vertical(&progress.facts_scroll)
                                .id("local-ask-facts-scrollbar-control")
                                .mode(ScrollbarMode::Always)
                                .styles(|styles| {
                                    styles
                                        .track(|style| {
                                            style.width(px(12.)).bg(rgb(visual.canvas).into())
                                        })
                                        .thumb(|style| style.width(px(7.)).bg(rgb(visual.muted)))
                                }),
                        );
                    bar = bar
                        .child(div().relative().min_w_0().child(facts).child(scrollbar))
                        .child(
                            Label::new(t(
                                cx,
                                "事实可能交错。结束回执不代表请求成功。",
                                "Facts may interleave. An end receipt does not establish success.",
                            ))
                            .id("local-ask-facts-note")
                            .text_xs()
                            .text_color(rgb(visual.muted)),
                        );
                }
            } else {
                bar = bar.child(
                    Label::new(self.request_headline(cx))
                        .id("assistant-request-headline")
                        .text_xs()
                        .text_color(rgb(visual.accent)),
                );
            }
            if self.agent_active() {
                bar = bar
                    .child(self.agent_stop_button(cx))
                    .child(self.agent_question_controls(cx));
            }
            if self.busy && !self.agent.mode {
                bar = bar.child(
                    Button::new("assistant-cancel-request")
                        .ghost()
                        .label(t(cx, "取消请求", "Cancel request"))
                        .on_click(cx.listener(self.cancel_request_listener())),
                );
            }
            Some(bar)
        } else {
            None
        };
        // Confirmation remains outside the scrollable review. A long payload
        // must never move the explicit send action beyond the viewport.
        let confirmation = self
            .prepared
            .as_ref()
            .filter(|_| self.preview)
            .map(|request| {
                let review_id = self.prepared_review_id;
                div()
                    .id("assistant-confirmation-footer")
                    .test_support()
                    .flex_shrink_0()
                    .p_3()
                    .border_t_1()
                    .border_color(rgb(visual.border))
                    .child(
                        Button::new("send-approved-request")
                            .primary()
                            .disabled(self.busy)
                            .label(request.confirmation_label(cx))
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if let Some(review_id) = review_id {
                                    view.send_reviewed(review_id, cx);
                                }
                            })),
                    )
            });
        if self.response_reveal_pending && !self.response.is_empty() && !self.agent.mode {
            self.response_reveal_pending = false;
            self.response_anchor.scroll_to(window, cx);
            // The anchor applies its offset on the next frame without
            // invalidating the panel. A paused stream may send no more input.
            window.request_animation_frame();
        }
        div()
            .h_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(rgb(visual.surface))
            .text_color(rgb(visual.text))
            .children(request_bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .relative()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("assistant-scroll")
                            .test_support()
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .overflow_y_scroll()
                            // A horizontal return to the start of a long line in
                            // the nested review must not move the entire panel up.
                            .restrict_scroll_to_axis()
                            .track_scroll(&self.content_scroll)
                            .child(content.pr(px(18.))),
                    )
                    .child(
                        div()
                            .id("assistant-scrollbar")
                            .test_support()
                            .aria_label(t(
                                cx,
                                "AI 助手正文滚动条",
                                "AI assistant content scrollbar",
                            ))
                            .absolute()
                            .inset_0()
                            .child(
                                Scrollbar::vertical(&self.content_scroll)
                                    .id("assistant-scrollbar-control")
                                    .mode(ScrollbarMode::Always)
                                    .styles(|styles| {
                                        styles
                                            .track(|style| {
                                                style.width(px(12.)).bg(rgb(visual.canvas).into())
                                            })
                                            .thumb(|style| {
                                                style.width(px(7.)).bg(rgb(visual.muted))
                                            })
                                    }),
                            ),
                    ),
            )
            .children(confirmation)
            .child(self.knowledge_action_footer(cx))
            .children(self.agent_action_footer(cx))
            .into_any_element()
    }
}

fn knowledge_error_message(error: KnowledgeError) -> Message {
    Message::detail(
        "本地知识预览失败，未生成产物",
        "Local knowledge preview failed; no artifact was generated",
        error,
    )
}

// Record the actual string painted inside the card, independently of its AX label.
fn summary_text(text: impl Into<SharedString>) -> impl IntoElement {
    let text: SharedString = text.into();
    text.clone().test_text(text)
}

fn byte_unit_en(bytes: usize) -> &'static str {
    if bytes == 1 { "byte" } else { "bytes" }
}

fn redaction_summary(report: RedactionReport) -> Message {
    let count = report.total_redactions();
    let bytes = report.truncated_bytes;
    let redactions = if count == 1 {
        "redaction"
    } else {
        "redactions"
    };
    Message::new(
        format!("已脱敏 {count} 处，已省略 {bytes} 字节"),
        format!(
            "{count} {redactions}, {bytes} {} omitted",
            byte_unit_en(bytes)
        ),
    )
}

fn knowledge_exclusion_label(reason: KnowledgeExclusionReason, cx: &App) -> &'static str {
    match reason {
        KnowledgeExclusionReason::UnknownOutcome => {
            t(cx, "未知结果，已排除", "Unknown outcome, excluded")
        }
        KnowledgeExclusionReason::NotCompleted => {
            t(cx, "未完成结果，已排除", "Incomplete outcome, excluded")
        }
        KnowledgeExclusionReason::SensitiveContent => {
            t(cx, "敏感内容，已排除", "Sensitive content, excluded")
        }
    }
}

fn knowledge_save_block_label(reason: KnowledgeSaveBlock, cx: &App) -> &'static str {
    match reason {
        KnowledgeSaveBlock::SensitiveContent => t(
            cx,
            "敏感内容；保存/发送已阻止",
            "Sensitive content; save/send blocked",
        ),
        KnowledgeSaveBlock::UnknownOrIncompleteOutcome => t(
            cx,
            "未知或未完成结果；保存/发送已阻止",
            "Unknown or incomplete outcome; save/send blocked",
        ),
    }
}

fn current_unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn ai_error(error: &AiError) -> Message {
    let zh = match error {
        AiError::InvalidEndpoint => {
            "服务地址必须使用 HTTP 或 HTTPS；不可包含凭据、查询参数或片段。"
        }
        AiError::InvalidModel => "请填写不含空白或控制字符的模型名称，最多 256 字节。",
        AiError::ContextTooLarge => "上下文或脱敏词列表超过允许大小，请减少所选内容。",
        AiError::EmptyPrompt => "请先填写你想了解的问题。",
        AiError::InvalidBudget => "上下文大小不合要求，问题文本必须完整保留。",
        AiError::InvalidMaxTokens => "输出 Token 上限必须介于 1 和 1000000。",
        AiError::InvalidTokenBudget => {
            "声明的上下文窗口无法容纳完整问题、固定说明和输出预留；请增大窗口或减少输出。"
        }
        AiError::Serialization => "请求格式化失败，请重新准备请求。",
        AiError::InvalidLimits => "请求超时或回复大小限制不合要求。",
        AiError::ClientInitialization => "无法初始化模型服务的网络客户端。",
        AiError::InvalidApiKey => "API 密钥为空或包含不允许的字符。",
        AiError::CredentialInContext => "预览中仍含 API 密钥，请重新脱敏并预览。",
        AiError::Timeout => "请求超时，未自动重试。",
        AiError::Transport => "网络连接或 TLS 验证失败。",
        AiError::HttpStatus(code) => {
            return Message::new(format!("模型服务返回 HTTP {code}"), error.to_string());
        }
        AiError::ResponseTooLarge => "模型回复超过允许大小。",
        AiError::InvalidResponse => "模型服务回复不是有效的 chat-completions JSON。",
        AiError::EmptyReply => "模型服务未返回有效文本。",
        AiError::InvalidProposal => "命令、目标主机或会话信息不完整，无法送入审阅区。",
        AiError::ReviewMismatch => "命令或目标会话已变化，请重新审阅。",
        AiError::ReviewExpired => "命令审阅已过期，请重新审阅。",
        AiError::InvalidDiagnosticPlan => "诊断计划无效，请重新生成。",
        AiError::DiagnosticPlanTooLarge => "诊断计划超过大小或步骤限制，请缩小回复。",
        AiError::NoDiagnosticSteps => "回复中没有完整的 shell 诊断步骤。",
        AiError::DiagnosticPlanMismatch => "诊断计划或会话已变化，请重新生成并审核。",
        _ => return provider_error(error),
    };
    Message::new(zh, error.to_string())
}

fn shell_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut collecting = false;
    let mut current = String::new();
    for line in text.lines() {
        if let Some(language) = line.trim().strip_prefix("```") {
            if collecting {
                if !current.trim().is_empty()
                    && !current
                        .chars()
                        .any(|c| c.is_control() && c != '\n' && c != '\t')
                {
                    blocks.push(current.trim_end().to_owned());
                }
                collecting = false;
                current.clear();
            } else {
                collecting = matches!(
                    language.trim(),
                    "sh" | "bash" | "zsh" | "shell" | "powershell" | "ps1" | "cmd"
                );
            }
            continue;
        }
        if collecting {
            current.push_str(line);
            current.push('\n');
        }
        if blocks.len() >= 8 {
            break;
        }
    }
    blocks
}
#[cfg(test)]
#[path = "assistant_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "assistant_inference_tests.rs"]
mod inference_tests;
