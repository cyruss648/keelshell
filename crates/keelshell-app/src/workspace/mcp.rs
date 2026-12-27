//! Explicit desktop grants and single-use native review for external agents.
use super::*;
use crate::mcp_bridge::{
    LifecycleSource, QueueBackend, QueuedRequest, SessionAuthorization, lifecycle_current,
};
use keelshell_mcp::{
    AccessPolicy, ActionKind, ActionState, BackendReply, CommandProposal, FileChangeProposal,
    KeelShellMcpServer, McpFailure, Operation, PolicyController, SessionGrant, SessionIdentity,
    SessionMetadata, ToolKind,
};
use std::{collections::BTreeSet, time::Instant};

pub(super) struct Target {
    entity: EntityId,
    identity: SessionIdentity,
    label: String,
    roots: Vec<String>,
    tools: BTreeSet<ToolKind>,
    selection: Option<(uuid::Uuid, String)>,
    session: keelshell_session::SshSession,
    lifecycle: LifecycleSource,
}

impl Target {
    fn bound_to(&self, session: Option<&keelshell_session::SshSession>) -> bool {
        session.is_some_and(|session| !session.is_closed() && self.session.same_connection(session))
            && lifecycle_current(self.lifecycle.as_ref())
    }
}

#[derive(Default)]
struct ActionOutput {
    visible: String,
    truncated: bool,
    posix_rename_unavailable: bool,
}

impl ActionOutput {
    fn clear(&mut self) {
        *self = Self::default();
    }
}

struct Action {
    proposal: ReviewedProposal,
    lease: SessionAuthorization,
    entity: EntityId,
    route: String,
    label: String,
    deadline: Instant,
    state: ActionState,
    // A human may release the close hold after checking the remote outcome.
    // This never upgrades OutcomeUnknown or authorizes a retry.
    unknown_acknowledged: bool,
    output: ActionOutput,
    session: keelshell_session::SshSession,
}

enum ReviewedProposal {
    Command(CommandProposal),
    File {
        proposal: Box<FileChangeProposal>,
        baseline: keelshell_session::sftp::RegularFileSnapshot,
        diff: String,
    },
}
impl ReviewedProposal {
    fn id(&self) -> uuid::Uuid {
        match self {
            Self::Command(p) => p.id,
            Self::File { proposal, .. } => proposal.id,
        }
    }
    fn target(&self) -> SessionIdentity {
        match self {
            Self::Command(p) => p.target,
            Self::File { proposal, .. } => proposal.target,
        }
    }
    fn digest(&self) -> &str {
        match self {
            Self::Command(p) => &p.digest,
            Self::File { proposal, .. } => &proposal.digest,
        }
    }
    fn kind(&self) -> ActionKind {
        match self {
            Self::Command(_) => ActionKind::Command,
            Self::File { .. } => ActionKind::FileChange,
        }
    }
}

enum Completion {
    FilePrepared {
        revision: uuid::Uuid,
        preparation_id: uuid::Uuid,
        entity: EntityId,
        label: String,
        route: String,
        proposal: Box<FileChangeProposal>,
        lease: SessionAuthorization,
        session: keelshell_session::SshSession,
        reply: tokio::sync::oneshot::Sender<Result<BackendReply, McpFailure>>,
        result: Result<Box<(keelshell_session::sftp::RegularFileSnapshot, String)>, McpFailure>,
    },
    Granted {
        revision: uuid::Uuid,
        result: Result<(), McpFailure>,
    },
    Started {
        revision: uuid::Uuid,
        result: Result<keelshell_mcp::DesktopIpcHost, McpFailure>,
        executable: Option<std::path::PathBuf>,
    },
    Executed {
        id: uuid::Uuid,
        state: ActionState,
        output: ActionOutput,
    },
}

#[cfg(test)]
pub(in crate::workspace) struct HeldFilePreparation(Completion);

// UI lifetimes are independent of async grant revisions. Reopening a
// panel or review must not invalidate a valid in-flight grant check.
#[derive(Clone, Copy, Eq, PartialEq)]
struct McpControls {
    opening: uuid::Uuid,
    revision: uuid::Uuid,
}

#[derive(Clone, Copy)]
pub(super) enum FileReviewDecision {
    KeepPending,
    Reject,
    Approve,
}

#[derive(Clone, Copy)]
enum PanelFeedback {
    Capture,
    Template,
    Launch,
}

// A clipboard write has no delivery acknowledgement. Remember the request
// until the originating listener is retired, even after another write. Never
// retain the capability or query the system clipboard to infer success.
#[derive(Clone)]
pub(super) struct McpStatus {
    grant: Message,
    panel: Option<(PanelFeedback, Message)>,
    launch_copy_requested: bool,
    companion_missing: bool,
}

impl McpStatus {
    fn grant(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            grant: Message::new(zh, en),
            panel: None,
            launch_copy_requested: false,
            companion_missing: false,
        }
    }

    fn same_listener(&self, zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            launch_copy_requested: self.launch_copy_requested,
            companion_missing: self.companion_missing,
            ..Self::grant(zh, en)
        }
    }

    fn feedback(&mut self, kind: PanelFeedback, zh: &str, en: &str) {
        self.panel = Some((kind, Message::new(zh, en)));
    }

    pub(super) fn render(&self, cx: &App) -> String {
        let mut text = self.grant.render(cx);
        if self.companion_missing {
            text.push(' ');
            text.push_str(t(
                cx,
                "无法复制配置。请检查同目录 MCP 程序、执行权限和 UTF-8 路径。",
                "Copy unavailable. Check the bundled MCP program, its execute permissions and its UTF-8 path.",
            ));
        }
        if self.launch_copy_requested {
            text.push(' ');
            text.push_str(t(
                cx,
                "此前已申请复制临时凭据。粘贴前请核对内容，仅交给可信启动器。",
                "A copy of temporary credentials was requested. Check the contents before pasting into a trusted launcher.",
            ));
        }
        if let Some((_, result)) = &self.panel {
            text.push(' ');
            text.push_str(&result.render(cx));
        }
        text
    }
}

pub(super) struct McpState {
    opening: uuid::Uuid,
    pub(super) show: bool,
    pub(super) root: Entity<InputState>,
    draft_entity: Option<EntityId>,
    draft_tools: BTreeSet<ToolKind>,
    draft_selection: Option<(uuid::Uuid, String)>,
    // The submitted draft survives panel reopen. Only validated targets
    // participate in access policy, client configuration or requests.
    pending_grant: Option<Target>,
    targets: Vec<Target>,
    actions: Vec<Action>,
    content_scroll: ScrollHandle,
    file_review_scroll: ScrollHandle,
    pub(super) reviewing: Option<uuid::Uuid>,
    pub(super) unknown_reviewing: Option<uuid::Uuid>,
    client_kind: keelshell_mcp::McpClientKind,
    preparing_files: usize,
    // Each completion releases only its own reservation, including after a
    // failed regrant changes the UI revision without replacing authority.
    preparing_file_ids: BTreeSet<(uuid::Uuid, uuid::Uuid)>,
    #[cfg(test)]
    defer_file_completions: bool,
    #[cfg(test)]
    held_file_completions: Vec<Completion>,
    // Record only an admitted validation. Stale or duplicate packets never reach this slot.
    #[cfg(test)]
    pub(super) last_grant_validation: Option<(uuid::Uuid, Result<(), McpFailure>)>,
    authority: PolicyController,
    backend: Arc<QueueBackend>,
    requests: mpsc::Receiver<QueuedRequest>,
    results: mpsc::Receiver<Completion>,
    result_sender: mpsc::Sender<Completion>,
    workers: Vec<tokio::task::JoinHandle<()>>,
    ipc_activity: keelshell_mcp::DesktopIpcActivity,
    revision: uuid::Uuid,
    pub(super) busy: bool,
    pub(super) status: McpStatus,
    // Listener and temporary capability die with this desktop grant scope.
    // A policy never confers execution authority on the external client.
    host: Option<keelshell_mcp::DesktopIpcHost>,
    executable: Option<std::path::PathBuf>,
}

impl McpState {
    fn controls(&self) -> McpControls {
        McpControls {
            opening: self.opening,
            revision: self.revision,
        }
    }

    fn panel_current(&self, painted: McpControls) -> bool {
        self.show
            && self.controls() == painted
            && self.reviewing.is_none()
            && self.unknown_reviewing.is_none()
    }

    fn begin_file_review(&mut self, id: uuid::Uuid) {
        self.opening = uuid::Uuid::new_v4();
        self.reviewing = Some(id);
        self.file_review_scroll.set_offset(Point::default());
    }

    pub(super) fn revision(&self) -> uuid::Uuid {
        self.revision
    }

    pub(super) fn window_close_idle(&self) -> bool {
        self.config_recovery_idle()
            && self.actions.iter().all(|action| {
                !matches!(action.state, ActionState::OutcomeUnknown) || action.unknown_acknowledged
            })
    }
    fn local_resources_idle(&self) -> bool {
        self.ipc_activity.is_idle()
            && self
                .workers
                .iter()
                .all(tokio::task::JoinHandle::is_finished)
    }

    pub(super) fn waiting_for_cleanup(&self) -> bool {
        self.host.is_none() && !self.busy && !self.local_resources_idle()
    }

    pub(super) fn config_recovery_idle(&self) -> bool {
        self.host.is_none()
            && !self.busy
            && self.preparing_files == 0
            && self.local_resources_idle()
            && self
                .actions
                .iter()
                .all(|action| !matches!(&action.state, ActionState::Running))
    }

    pub(super) fn new(root: Entity<InputState>) -> Self {
        let (backend, requests) = QueueBackend::channel();
        let (result_sender, results) = mpsc::channel(8);
        Self {
            opening: uuid::Uuid::new_v4(),
            show: false,
            root,
            draft_entity: None,
            draft_tools: BTreeSet::new(),
            draft_selection: None,
            pending_grant: None,
            targets: Vec::new(),
            actions: Vec::new(),
            content_scroll: ScrollHandle::new(),
            file_review_scroll: ScrollHandle::new(),
            reviewing: None,
            unknown_reviewing: None,
            client_kind: keelshell_mcp::McpClientKind::CodexCli,
            preparing_files: 0,
            preparing_file_ids: BTreeSet::new(),
            #[cfg(test)]
            defer_file_completions: false,
            #[cfg(test)]
            held_file_completions: Vec::new(),
            #[cfg(test)]
            last_grant_validation: None,
            authority: PolicyController::default(),
            backend,
            requests,
            results,
            result_sender,
            workers: Vec::new(),
            ipc_activity: keelshell_mcp::DesktopIpcActivity::default(),
            revision: uuid::Uuid::new_v4(),
            busy: false,
            status: McpStatus::grant(
                "默认关闭；授权只在本次应用运行中有效。",
                "Off by default; grants last only for this application run.",
            ),
            host: None,
            executable: None,
        }
    }
    fn stop(&mut self) {
        self.revision = uuid::Uuid::new_v4();
        // Retire the old transport before invalidating its request leases.
        self.host = None;
        let _ = self.authority.disable();
        self.status = McpStatus::grant(
            "MCP 已停用，已撤销全部临时授权。",
            "MCP is off. All temporary grants have been revoked.",
        );
        self.set_companion(None);
        self.pending_grant = None;
        self.targets.clear();
        self.busy = false;
        self.reviewing = None;
        self.unknown_reviewing = None;
        self.clear_file_preparations();
        #[cfg(test)]
        {
            self.defer_file_completions = false;
            self.held_file_completions.clear();
        }
        // Abort only requests cancellation. Keep the handle through future
        // destruction so repeated stops and a fresh grant cannot erase it.
        for worker in &self.workers {
            worker.abort();
        }
        for action in &mut self.actions {
            action.state = match action.state {
                ActionState::PendingReview => ActionState::Cancelled,
                ActionState::Running => ActionState::OutcomeUnknown,
                state => state,
            };
        }
        while self.results.try_recv().is_ok() {}
        while let Ok(request) = self.requests.try_recv() {
            let _ = request.reply.send(Err(McpFailure::Disabled));
        }
    }

    // A rejected draft never changes the listener or the published permissions.
    fn grant_failure(&self, zh: &str, en: &str) -> McpStatus {
        if self
            .host
            .as_ref()
            .is_some_and(|host| !host.listener_stopped())
        {
            self.status.same_listener(
                format!(
                    "本次授权变更未生效，原有授权仍有效。持有原配置的客户端仍可使用原授权工具。{zh}"
                ),
                format!(
                    "Grant change failed. Existing grants remain active. Clients with the previous settings can still use the tools already granted. {en}"
                ),
            )
        } else {
            McpStatus::grant(
                format!("授权未启用。{zh}"),
                format!("Grant not enabled. {en}"),
            )
        }
    }

    // Keep the companion availability hint separate from the grant decision.
    // Changing the path must not discard a refusal or a credential warning.
    fn set_companion(&mut self, executable: Option<std::path::PathBuf>) {
        self.status.companion_missing = self.host.is_some() && executable.is_none();
        self.executable = executable;
    }

    fn can_copy(&self) -> bool {
        !self.busy
            && self.executable.is_some()
            && self
                .host
                .as_ref()
                .is_some_and(|host| !host.listener_stopped())
    }

    fn reserve_file_preparation(&mut self) -> uuid::Uuid {
        let id = uuid::Uuid::new_v4();
        self.preparing_file_ids.insert((self.revision, id));
        self.preparing_files = self.preparing_file_ids.len();
        id
    }
    fn release_file_preparation(&mut self, revision: uuid::Uuid, id: uuid::Uuid) -> bool {
        let owned = self.preparing_file_ids.remove(&(revision, id));
        self.preparing_files = self.preparing_file_ids.len();
        owned
    }
    fn clear_file_preparations(&mut self) {
        self.preparing_file_ids.clear();
        self.preparing_files = 0;
    }
}
impl Drop for McpState {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Workspace {
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_unknown_acknowledged(
        &self,
        id: uuid::Uuid,
    ) -> Option<bool> {
        self.mcp
            .actions
            .iter()
            .find(|action| action.proposal.id() == id)
            .map(|action| action.unknown_acknowledged)
    }
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_set_companion(&mut self, path: std::path::PathBuf) {
        self.mcp.set_companion(Some(path));
    }
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_preparing_count(&self) -> usize {
        assert_eq!(self.mcp.preparing_files, self.mcp.preparing_file_ids.len());
        self.mcp.preparing_files
    }
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_defer_file_prepared(&mut self) {
        self.mcp.defer_file_completions = true;
    }
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_hold_file_prepared(
        &mut self,
    ) -> Option<HeldFilePreparation> {
        self.mcp
            .held_file_completions
            .pop()
            .map(HeldFilePreparation)
    }
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_return_file_prepared(
        &mut self,
        held: HeldFilePreparation,
    ) {
        self.mcp.defer_file_completions = false;
        self.mcp
            .result_sender
            .try_send(held.0)
            .unwrap_or_else(|error| panic!("return owned file completion: {error}"));
    }
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_disable(&mut self) {
        self.mcp.stop();
    }
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_draft_contains(&self, tool: ToolKind) -> bool {
        self.mcp.draft_tools.contains(&tool)
    }
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_draft_fragment(&self) -> Option<(uuid::Uuid, &str)> {
        self.mcp
            .draft_selection
            .as_ref()
            .map(|(id, text)| (*id, text.as_str()))
    }
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_file_review(
        &self,
        id: uuid::Uuid,
    ) -> Option<(&str, &str)> {
        self.mcp
            .actions
            .iter()
            .find(|action| action.proposal.id() == id)
            .and_then(|action| match &action.proposal {
                ReviewedProposal::File { proposal, diff, .. } => {
                    Some((proposal.path.as_str(), diff.as_str()))
                }
                ReviewedProposal::Command(_) => None,
            })
    }
    pub(super) fn mcp_toolbar_label(&self) -> String {
        let pending = self
            .mcp
            .actions
            .iter()
            .filter(|action| matches!(action.state, ActionState::PendingReview))
            .count();
        if pending == 0 {
            "MCP".into()
        } else {
            format!("MCP ({pending})")
        }
    }
    pub(super) fn open_mcp(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.command_surface_blocked() {
            self.focus_current_surface(window, cx);
            return;
        }
        self.mcp.opening = uuid::Uuid::new_v4();
        self.mcp.status.panel = None;
        self.mcp.show = true;
        self.mcp.draft_entity = self.tabs.get(self.active).map(Entity::entity_id);
        let draft = self
            .mcp
            .pending_grant
            .iter()
            .chain(&self.mcp.targets)
            .find(|target| {
                Some(target.entity) == self.mcp.draft_entity
                    && target.bound_to(self.remote_sessions.get(&target.entity))
            });
        self.mcp.draft_tools = draft.map(|target| target.tools.clone()).unwrap_or_default();
        self.mcp.draft_selection = draft.and_then(|target| target.selection.clone());
        let path = draft
            .and_then(|target| target.roots.first())
            .cloned()
            .unwrap_or_default();
        self.mcp
            .root
            .update(cx, |input, cx| input.set_value(path, window, cx));
        self.overlay_focus.focus(window, cx);
        cx.notify();
    }

    fn mcp_target_current(&self, entity: EntityId, cx: &App) -> bool {
        self.configuration_current(cx)
            && self
                .tabs
                .iter()
                .find(|tab| tab.entity_id() == entity)
                .is_some_and(|tab| {
                    tab.read(cx).is_open()
                        && lifecycle_current(tab.read(cx).subscribe_lifecycle().as_ref())
                })
            && self.remote_sessions.get(&entity).is_some_and(|session| {
                !session.is_closed()
                    && self
                        .mcp
                        .targets
                        .iter()
                        .find(|target| target.entity == entity)
                        .is_none_or(|target| {
                            target.session.same_connection(session)
                                && lifecycle_current(target.lifecycle.as_ref())
                        })
            })
            && self
                .reconnect_bindings
                .get(&entity)
                .is_none_or(|binding| self.binding_current(binding))
    }

    fn retire_failed_mcp_listener(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(host) = &self.mcp.host else {
            return false;
        };
        if !host.listener_stopped() {
            return false;
        }
        // A pending grant check can still depend on the published scope.
        // Invalidate its revision and queued results before accepting any
        // more work. A listener already replaced is no longer observed here.
        self.mcp.stop();
        self.mcp.status = McpStatus::grant(
            "MCP 监听意外停止，已撤销全部临时授权。请重新授权。",
            "The MCP listener stopped unexpectedly. All temporary grants were revoked. Grant access again.",
        );
        cx.notify();
        true
    }

    fn mcp_copy_current(&mut self, painted: McpControls, cx: &mut Context<Self>) -> bool {
        self.mcp.panel_current(painted)
            && !self.retire_failed_mcp_listener(cx)
            && self.mcp.can_copy()
    }

    pub(super) fn maintain_mcp(&mut self, cx: &mut Context<Self>) {
        if self
            .mcp
            .targets
            .iter()
            .any(|target| !self.mcp_target_current(target.entity, cx))
        {
            self.mcp.stop();
            self.mcp.status = McpStatus::grant(
                "会话、路线或信任已变化；全部 MCP 授权已撤销。",
                "Session, route or trust changed; all MCP grants were revoked.",
            );
            cx.notify();
        }
        if self.retire_failed_mcp_listener(cx) {
            return;
        }
        self.mcp.workers.retain(|worker| !worker.is_finished());
        for action in &mut self.mcp.actions {
            if matches!(action.state, ActionState::PendingReview)
                && Instant::now() >= action.deadline
            {
                action.state = ActionState::Expired;
                cx.notify();
            }
        }
        for _ in 0..8 {
            let Ok(result) = self.mcp.results.try_recv() else {
                break;
            };
            if self.retire_failed_mcp_listener(cx) {
                return;
            }
            // Test support owns completed packets before admission so a real
            // background UI tick cannot race the deliberate generation change.
            #[cfg(test)]
            if self.mcp.defer_file_completions && matches!(result, Completion::FilePrepared { .. })
            {
                self.mcp.held_file_completions.push(result);
                continue;
            }
            match result {
                Completion::FilePrepared {
                    revision,
                    preparation_id,
                    entity,
                    label,
                    route,
                    proposal,
                    lease,
                    session,
                    reply,
                    result,
                } => {
                    // Release the precise reservation before rejecting a stale
                    // completion. Old callbacks cannot release a new grant's slot.
                    if !self.mcp.release_file_preparation(revision, preparation_id) {
                        continue;
                    }
                    if revision != self.mcp.revision {
                        continue;
                    }
                    if reply.is_closed() {
                        continue;
                    }
                    let result = result.and_then(|prepared| {
                        lease.check()?;
                        if !self.mcp_target_current(entity, cx) {
                            return Err(McpFailure::StaleSession);
                        }
                        if self.mcp.actions.len() >= 32 {
                            return Err(McpFailure::Busy);
                        }
                        let (baseline, diff) = *prepared;
                        let response = BackendReply::PendingFileChange {
                            target: proposal.target,
                            action_id: proposal.id,
                            digest: proposal.digest.clone(),
                        };
                        self.mcp.actions.push(Action {
                            proposal: ReviewedProposal::File {
                                proposal,
                                baseline,
                                diff,
                            },
                            lease,
                            entity,
                            route,
                            label,
                            deadline: Instant::now() + Duration::from_secs(300),
                            state: ActionState::PendingReview,
                            unknown_acknowledged: false,
                            output: ActionOutput::default(),
                            session,
                        });
                        Ok(response)
                    });
                    let _ = reply.send(result);
                    cx.notify();
                }
                Completion::Granted { revision, result } => {
                    if revision != self.mcp.revision {
                        continue;
                    }
                    let Some(target) = self.mcp.pending_grant.take() else {
                        continue;
                    };
                    #[cfg(test)]
                    {
                        self.mcp.last_grant_validation = Some((revision, result));
                    }
                    self.mcp.busy = false;
                    if result.is_ok()
                        && target.bound_to(self.remote_sessions.get(&target.entity))
                        && self.mcp_target_current(target.entity, cx)
                    {
                        self.mcp.targets.retain(|old| old.entity != target.entity);
                        self.mcp.targets.push(target);
                        self.apply_mcp_grants(cx);
                    } else {
                        self.mcp.status = self.mcp.grant_failure(
                            "请核对会话和远程目录的实际路径。",
                            "Check the session and canonical remote path.",
                        );
                    }
                    cx.notify();
                }
                Completion::Started {
                    revision,
                    result,
                    executable,
                } => {
                    if revision != self.mcp.revision {
                        continue;
                    }
                    self.mcp.busy = false;
                    match result {
                        Ok(host)
                            if !host.listener_stopped()
                                && self
                                    .mcp
                                    .targets
                                    .iter()
                                    .all(|target| self.mcp_target_current(target.entity, cx)) =>
                        {
                            self.mcp.host = Some(host);
                            self.mcp.status = McpStatus::grant("授权已启用。", "Grant enabled.");
                            self.mcp.set_companion(executable);
                        }
                        _ => {
                            self.mcp.stop();
                            self.mcp.status = McpStatus::grant(
                                "MCP 监听未启动，授权已关闭。请重新授权。",
                                "Listener did not start. MCP access is off. Grant access again.",
                            );
                        }
                    }
                    cx.notify();
                }
                Completion::Executed { id, state, output } => {
                    if let Some(action) = self.mcp.actions.iter_mut().find(|action| {
                        action.proposal.id() == id && matches!(action.state, ActionState::Running)
                    }) {
                        if action.lease.check().is_ok() {
                            action.state = state;
                            action.output = output;
                        } else {
                            // Authority may be replaced after the worker queued
                            // a success but before this UI completion is admitted.
                            action.state = ActionState::OutcomeUnknown;
                            action.output.clear();
                        }
                        cx.notify();
                    }
                }
            }
        }
        for _ in 0..8 {
            let Ok(request) = self.mcp.requests.try_recv() else {
                break;
            };
            if self.retire_failed_mcp_listener(cx) {
                let _ = request.reply.send(Err(McpFailure::Disabled));
                return;
            }
            self.admit_mcp_request(request, cx);
        }
    }
}

mod client_view;
#[cfg(test)]
mod grant_feedback_tests;
mod grants;
mod history;
mod history_view;
mod requests;
mod review;
mod view;

#[cfg(test)]
impl Workspace {
    pub(in crate::workspace) fn mcp_test_assert_actual_success_packet_and_return(
        &mut self,
        id: uuid::Uuid,
    ) {
        let packet = self
            .mcp
            .results
            .try_recv()
            .unwrap_or_else(|error| panic!("actual completed exec packet: {error}"));
        assert!(
            matches!(&packet, Completion::Executed { id: actual, state: ActionState::Succeeded, output } if *actual == id && !output.visible.is_empty())
        );
        self.mcp
            .result_sender
            .try_send(packet)
            .unwrap_or_else(|_| panic!("return owned exec packet"));
    }
    pub(in crate::workspace) fn mcp_test_server(&self) -> KeelShellMcpServer {
        KeelShellMcpServer::new(
            self.mcp.backend.clone(),
            self.mcp.authority.clone(),
            8,
            Duration::from_secs(5),
        )
        .unwrap_or_else(|error| panic!("MCP test server: {error}"))
    }
    pub(in crate::workspace) fn mcp_test_enabled(&self) -> bool {
        self.mcp.host.is_some() && !self.mcp.busy
    }
    pub(in crate::workspace) fn mcp_test_transport_idle(&self) -> bool {
        self.mcp.ipc_activity.is_idle()
    }
    pub(in crate::workspace) fn mcp_test_pending_bind(&self) -> impl Future + use<> {
        self.mcp.ipc_activity.bind(self.mcp_test_server())
    }
    pub(in crate::workspace) fn mcp_test_action_count(&self) -> usize {
        self.mcp.actions.len()
    }
    pub(in crate::workspace) fn mcp_test_client(
        &self,
    ) -> Result<keelshell_mcp::DesktopIpcClient, keelshell_mcp::IpcFailure> {
        use keelshell_mcp::IpcFailure;
        let settings: serde_json::Value = serde_json::from_str(
            &self
                .mcp
                .host
                .as_ref()
                .ok_or(IpcFailure::Unavailable)?
                .launch_environment(),
        )
        .map_err(|_| IpcFailure::InvalidConfiguration)?;
        keelshell_mcp::DesktopIpcClient::new(
            settings["env"][keelshell_mcp::MCP_ADDRESS_ENV]
                .as_str()
                .ok_or(IpcFailure::InvalidConfiguration)?,
            settings["env"][keelshell_mcp::MCP_SECRET_ENV]
                .as_str()
                .ok_or(IpcFailure::InvalidConfiguration)?,
        )
    }
    pub(in crate::workspace) fn mcp_test_state(&self, id: uuid::Uuid) -> Option<ActionState> {
        self.mcp
            .actions
            .iter()
            .find(|action| action.proposal.id() == id)
            .map(|action| action.state)
    }
    pub(in crate::workspace) fn mcp_test_action_authorized(&self, id: uuid::Uuid) -> bool {
        self.mcp
            .actions
            .iter()
            .find(|action| action.proposal.id() == id)
            .is_some_and(|action| action.lease.check().is_ok())
    }
    pub(in crate::workspace) fn mcp_test_track_worker(
        &mut self,
        worker: tokio::task::JoinHandle<()>,
    ) -> uuid::Uuid {
        self.mcp.workers.push(worker);
        self.mcp.revision
    }

    pub(in crate::workspace) fn mcp_test_replay_start_failure(&mut self, revision: uuid::Uuid) {
        self.mcp
            .result_sender
            .try_send(Completion::Started {
                revision,
                result: Err(McpFailure::BackendFailure),
                executable: None,
            })
            .unwrap_or_else(|_| panic!("queue the prior listener's completion"));
    }

    /// Bind via the real grant worker on a disposable executor. Its owner can
    /// end the listener before or after the UI consumes the queued result.
    pub(in crate::workspace) fn mcp_test_queue_listener(
        &mut self,
        cx: &mut Context<Self>,
    ) -> tokio::runtime::Runtime {
        let executor = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap_or_else(|error| panic!("private listener runtime: {error}"));
        let original = std::mem::replace(&mut self.runtime, Arc::new(executor));
        self.apply_mcp_grants(cx);
        let executor = std::mem::replace(&mut self.runtime, original);
        self.mcp_test_wait_latest_delivery();
        assert!(self.mcp.busy && self.mcp.host.is_none());
        let delivery = self
            .mcp
            .results
            .try_recv()
            .unwrap_or_else(|error| panic!("bound listener result: {error}"));
        assert!(
            matches!(&delivery, Completion::Started { revision, result: Ok(host), .. }
            if *revision == self.mcp.revision && !host.listener_stopped())
        );
        self.mcp
            .result_sender
            .try_send(delivery)
            .unwrap_or_else(|_| panic!("restore the bound listener"));
        Arc::into_inner(executor).unwrap_or_else(|| panic!("listener runtime still shared"))
    }

    pub(in crate::workspace) fn mcp_test_wait_latest_delivery(&mut self) {
        let worker = self
            .mcp
            .workers
            .last_mut()
            .unwrap_or_else(|| panic!("missing MCP worker"));
        self.runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), worker)
                .await
                .unwrap_or_else(|_| panic!("MCP delivery timed out"))
                .unwrap_or_else(|error| panic!("MCP worker failed: {error}"));
        });
    }

    // Keep the executor and grant receipts queued in the same foreground
    // update. A real click would allow a render and consume the first one.
    pub(in crate::workspace) fn mcp_test_queue_regrant(&mut self, cx: &mut Context<Self>) {
        assert_eq!(self.mcp.results.len(), 1);
        self.grant_mcp(cx);
        assert!(self.mcp.busy);
        self.mcp_test_wait_latest_delivery();
        assert_eq!(self.mcp.results.len(), 2);
        assert!(self.mcp.host.is_some());
    }

    pub(in crate::workspace) fn mcp_test_queued_requests(&self) -> usize {
        self.mcp.requests.len()
    }

    pub(in crate::workspace) fn mcp_test_workers_finished(&self) -> bool {
        self.mcp.workers.iter().all(|worker| worker.is_finished())
    }
    pub(in crate::workspace) fn mcp_test_expire(&mut self, id: uuid::Uuid) {
        if let Some(action) = self
            .mcp
            .actions
            .iter_mut()
            .find(|action| action.proposal.id() == id)
        {
            action.deadline = Instant::now() - Duration::from_secs(1);
        }
    }

    /// Keep a controlled UI fixture review pending while a long matrix renders.
    /// The production deadline check itself remains active.
    #[cfg(test)]
    pub(in crate::workspace) fn mcp_test_hold_review_deadlines(&mut self, ids: &[uuid::Uuid]) {
        for action in &mut self.mcp.actions {
            if ids.contains(&action.proposal.id()) {
                action.deadline = Instant::now() + Duration::from_secs(3600);
            }
        }
    }
    pub(in crate::workspace) fn mcp_test_late_success(
        &mut self,
        id: uuid::Uuid,
        cx: &mut Context<Self>,
    ) {
        if let Some(action) = self
            .mcp
            .actions
            .iter_mut()
            .find(|action| action.proposal.id() == id)
        {
            action.state = ActionState::Running;
            self.mcp
                .result_sender
                .try_send(Completion::Executed {
                    id,
                    state: ActionState::Succeeded,
                    output: ActionOutput::capture("must not publish after lease loss"),
                })
                .unwrap_or_else(|error| panic!("owned completion fixture: {error}"));
        }
        self.apply_mcp_grants(cx);
    }
    pub(in crate::workspace) fn mcp_test_output(&self, id: uuid::Uuid) -> Option<&str> {
        self.mcp
            .actions
            .iter()
            .find(|action| action.proposal.id() == id)
            .map(|action| action.output.visible.as_str())
    }
}
