use super::*;
use gpui_kit::component::{
    Selectable,
    scroll::{Scrollbar, ScrollbarMode},
    tooltip::Tooltip,
};

fn review_scrollbar(
    id: &'static str,
    handle: &ScrollHandle,
    label: &'static str,
    cx: &App,
) -> AnyElement {
    let visual = crate::design::palette(cx);
    div()
        .id(id)
        .test_support()
        .absolute()
        .inset_0()
        .aria_label(label)
        .child(
            Scrollbar::vertical(handle)
                .id(format!("{id}-control"))
                .mode(ScrollbarMode::Always)
                .styles(|styles| {
                    styles
                        .track(|style| style.width(px(12.)).bg(rgb(visual.canvas).into()))
                        .thumb(|style| style.width(px(7.)).bg(rgb(visual.muted)))
                }),
        )
        .into_any_element()
}

fn action_label(state: ActionState, cx: &App) -> &'static str {
    match state {
        ActionState::PendingReview => t(cx, "待人工审阅", "Awaiting human review"),
        ActionState::Rejected => t(cx, "已拒绝", "Rejected"),
        ActionState::Expired => t(cx, "已到期", "Expired"),
        ActionState::Cancelled => t(cx, "授权已撤销", "Grant revoked"),
        ActionState::Running => t(cx, "执行中", "Running"),
        ActionState::Succeeded => t(cx, "已成功", "Succeeded"),
        ActionState::Failed => t(cx, "失败", "Failed"),
        ActionState::OutcomeUnknown => t(cx, "远端结果未知", "Remote outcome unknown"),
    }
}

fn ending(bytes: &[u8], cx: &App) -> &'static str {
    match bytes {
        [] => t(cx, "内容为空", "empty"),
        [.., b'\r', b'\n'] => "CRLF",
        [.., b'\n'] => "LF",
        [.., b'\r'] => t(cx, "仅 CR", "CR only"),
        _ => t(cx, "无末尾换行", "no final newline"),
    }
}

// Render separately from the scrollable proposal. Neither source text nor
// any character it contains can append or suppress the two ending labels.
pub(super) fn proposal_note(
    id: impl Into<ElementId>,
    proposal: &ReviewedProposal,
    cx: &App,
) -> AnyElement {
    let status = match proposal {
        ReviewedProposal::Command(command) => format!(
            "{} · {}",
            t(cx, "命令末尾", "Command ending"),
            ending(command.command.as_bytes(), cx)
        ),
        ReviewedProposal::File {
            proposal, baseline, ..
        } => format!(
            "- {} · {}    + {} · {}",
            t(cx, "原文末尾", "Original ending"),
            ending(&baseline.content, cx),
            t(cx, "替换后末尾", "Replacement ending"),
            ending(proposal.replacement.as_bytes(), cx)
        ),
    };
    let key = t(
        cx,
        r"LF 换行，其他控制字符和部分不可见字符显示为 \u{…}。字面量 u{ 前的反斜杠显示为 \u{005c}。",
        r"LF starts a new line. Other control characters and some invisible characters use \u{…}. A literal backslash before u{ appears as \u{005c}.",
    );
    let note = SharedString::from(format!("{status}\n{key}"));
    div()
        .id(id)
        .test_support()
        .role(accesskit::Role::Label)
        .aria_label(note.clone())
        .flex_shrink_0()
        .min_w_0()
        .whitespace_normal()
        .text_xs()
        .text_color(rgb(crate::design::palette(cx).muted))
        .child(note)
        .into_any_element()
}

impl Workspace {
    fn can_approve_mcp(&self, action: &Action, cx: &App) -> bool {
        matches!(action.state, ActionState::PendingReview)
            && !self.mcp.busy
            && self
                .mcp
                .host
                .as_ref()
                .is_some_and(|host| !host.listener_stopped())
            && Instant::now() < action.deadline
            && action.lease.check().is_ok()
            && self.mcp_target_current(action.entity, cx)
            && !self
                .mcp
                .actions
                .iter()
                .any(|item| matches!(item.state, ActionState::Running))
    }

    pub(in crate::workspace) fn mcp_grant_listener(
        &self,
        cx: &App,
    ) -> impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + use<> {
        let painted = self.mcp.controls();
        let entity = self.mcp.draft_entity;
        let session = entity.and_then(|id| self.remote_sessions.get(&id)).cloned();
        let tools = self.mcp.draft_tools.clone();
        let selection = self.mcp.draft_selection.as_ref().map(|(id, _)| *id);
        let root = self.mcp.root.read(cx).value().to_string();
        move |view, _, _, cx| {
            if !view.mcp.panel_current(painted)
                || view.mcp.draft_entity != entity
                || view.mcp.draft_tools != tools
                || view.mcp.draft_selection.as_ref().map(|(id, _)| *id) != selection
                || view.mcp.root.read(cx).value().as_ref() != root.as_str()
            {
                return;
            }
            let current = entity.and_then(|id| view.remote_sessions.get(&id));
            match (session.as_ref(), current) {
                (Some(previous), Some(active)) if previous.same_connection(active) => {
                    view.grant_mcp(cx)
                }
                // Keep the existing guidance for a tab without a ready SSH connection.
                (None, None) => view.grant_mcp(cx),
                _ => {}
            }
        }
    }

    pub(in crate::workspace) fn mcp_proposal_listener(
        &self,
        id: uuid::Uuid,
    ) -> impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + use<> {
        let painted = self.mcp.controls();
        move |view, _, _, cx| {
            // A retired proposal can remain in history after a grant change.
            // Opening the diff requires the same live review as the painted card.
            if !view.mcp.panel_current(painted) || view.retire_failed_mcp_listener(cx) {
                return;
            }
            let Some(action) = view.mcp.actions.iter().find(|a| a.proposal.id() == id) else {
                return;
            };
            if !view.can_approve_mcp(action, cx) {
                return;
            }
            if action.proposal.kind() == ActionKind::FileChange {
                view.mcp.begin_file_review(id);
                cx.notify();
            } else {
                view.review_mcp_action(id, true, cx);
            }
        }
    }

    pub(in crate::workspace) fn mcp_file_decision_listener(
        &self,
        id: uuid::Uuid,
        decision: FileReviewDecision,
    ) -> impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + use<> {
        let painted = self.mcp.controls();
        move |view, _, _, cx| {
            if view.mcp.controls() != painted || !view.mcp.show || view.mcp.reviewing != Some(id) {
                return;
            }
            match decision {
                FileReviewDecision::Approve => view.review_mcp_action(id, true, cx),
                FileReviewDecision::KeepPending | FileReviewDecision::Reject => {
                    if matches!(decision, FileReviewDecision::Reject) {
                        view.review_mcp_action(id, false, cx);
                    }
                    view.mcp.reviewing = None;
                    cx.notify();
                }
            }
        }
    }

    pub(in crate::workspace) fn mcp_file_review_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(action) = self.mcp.reviewing.and_then(|id| {
            self.mcp
                .actions
                .iter()
                .find(|action| action.proposal.id() == id)
        }) else {
            return div().into_any_element();
        };
        let ReviewedProposal::File { proposal, diff, .. } = &action.proposal else {
            return div().into_any_element();
        };
        let diff = SharedString::from(diff.clone());
        let id = proposal.id;
        let visual = crate::design::palette(cx);
        let chrome = crate::design::chrome(cx);
        let typography = crate::design::typography(cx);
        let target_label = review::visible_command(&action.label);
        let path = review::visible_command(&proposal.path);
        let state = action_label(action.state, cx);
        let can_approve = self.can_approve_mcp(action, cx);
        let header = div()
            .id("mcp-file-review-header")
            .test_support()
            .flex_shrink_0()
            .min_w_0()
            .p_3()
            .border_b_1()
            .border_color(rgb(visual.border))
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .id("mcp-file-review-title")
                    .test_support()
                    .font_weight(FontWeight::SEMIBOLD)
                    .truncate()
                    .line_clamp(1)
                    .child(t(
                        cx,
                        "审阅远程文件完整替换",
                        "Review complete remote file replacement",
                    )),
            )
            .child(
                div()
                    .h(px(chrome.pane_header_height))
                    .flex_shrink_0()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("mcp-file-review-target")
                            .test_support()
                            .role(accesskit::Role::Label)
                            .aria_label(target_label.clone())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .line_clamp(1)
                            .child(target_label.clone())
                            .tooltip(move |window, cx| {
                                Tooltip::new(target_label.clone()).build(window, cx)
                            }),
                    )
                    .child(
                        div()
                            .id("mcp-file-review-state")
                            .test_support()
                            .role(accesskit::Role::Label)
                            .aria_label(state)
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_sm()
                            .text_color(rgb(visual.muted))
                            .child(state),
                    ),
            )
            .child(
                div()
                    .id("mcp-file-review-path")
                    .test_support()
                    .role(accesskit::Role::Label)
                    .aria_label(path.clone())
                    .h(px(chrome.pane_header_height))
                    .flex_shrink_0()
                    .min_w_0()
                    .overflow_hidden()
                    .overflow_x_scroll()
                    .whitespace_nowrap()
                    .font_family(typography.code_font_family)
                    .font_weight(typography.code_font_weight)
                    .text_sm()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .id("mcp-file-review-path-text")
                            .test_support()
                            .flex_shrink_0()
                            .child(path),
                    ),
            );
        div().absolute().inset_0().occlude().bg(rgba(visual.overlay)).flex().items_center().justify_center()
            .child(div().id("mcp-file-review-dialog").test_support().track_focus(&self.overlay_focus)
                .w(px(850.)).h(px(660.)).max_w(relative(0.96)).max_h(relative(0.94)).min_w_0().min_h_0()
                .bg(rgb(visual.surface)).text_color(rgb(visual.text)).border_1().border_color(rgb(visual.border)).rounded_lg().shadow_lg().flex().flex_col().overflow_hidden()
                .child(header)
                .child(div().flex_1().min_h_0().relative().flex().flex_col()
                    .child(div().id("mcp-file-review-scroll").test_support().flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.mcp.file_review_scroll).p_3().pr(px(24.))
                    .child(div().id("mcp-file-review-content").test_support().flex().flex_col().gap_2()
                    .child(div().text_xs().child(review::visible_command(&action.route)))
                    .child(div().text_xs().child(format!("connection: {}\nsession: {}\nroute: {}\naction: {}\ndigest: {}", proposal.target.connection_id, proposal.target.session_id, proposal.target.route_revision, id, proposal.digest)))
                    .child(div().text_xs().child(format!("SHA-256: {}\n→ {}", proposal.expected_sha256, proposal.replacement_sha256)))
                    .child(div().text_sm().text_color(rgb(visual.muted)).child(t(cx,
                        "下面显示原文全部删除、替换正文全部加入。写入前再次核对内容、大小、权限及时间；并发远端修改仍无法获得 SFTP 原子比较锁。关闭审阅保留待审提案；拒绝、到期或撤权不会写入。",
                        "The diff shows every original line removed and every replacement line added. Content, size, permissions and time are checked again before writing; SFTP cannot atomically lock out concurrent remote changes. Closing keeps the pending proposal. Rejection, expiry or revocation does not write.")))
                    .child(proposal_note("mcp-file-review-note", &action.proposal, cx))
                    .child(div().id("mcp-file-review-diff").test_support().role(accesskit::Role::Label).aria_label(diff.clone()).flex_shrink_0().overflow_x_scroll().font_family("monospace").text_sm().whitespace_normal().bg(rgb(visual.canvas)).p_2().child(diff))))
                    .child(review_scrollbar("mcp-file-review-scrollbar", &self.mcp.file_review_scroll, t(cx, "完整文件审阅正文滚动条", "Complete file review scrollbar"), cx)))
                .child(div().id("mcp-file-review-footer").test_support().flex_shrink_0().p_3().border_t_1().border_color(rgb(visual.border)).flex().flex_wrap().justify_end().gap_2()
                    .child(Button::new("mcp-file-review-close").ghost().label(t(cx, "暂不处理", "Keep pending"))
                        .on_click(cx.listener(self.mcp_file_decision_listener(id, FileReviewDecision::KeepPending))))
                    .child(Button::new("mcp-file-review-reject").ghost().label(t(cx, "拒绝修改", "Reject change"))
                        .on_click(cx.listener(self.mcp_file_decision_listener(id, FileReviewDecision::Reject))))
                    .child(Button::new("mcp-file-review-approve").primary().label(t(cx, "确认完整目标并替换文件", "Confirm exact target and replace file")).disabled(!can_approve)
                        .on_click(cx.listener(self.mcp_file_decision_listener(id, FileReviewDecision::Approve)))))
            ).into_any_element()
    }

    fn mcp_tool_label(tool: ToolKind, cx: &App) -> &'static str {
        match tool {
            ToolKind::ListSessions => t(cx, "枚举此会话", "List this session"),
            ToolKind::ReadSelection => t(cx, "读取明确选区", "Read selected fragment"),
            ToolKind::SftpList => t(cx, "列出授权目录", "List granted directory"),
            ToolKind::SftpRead => t(cx, "读取常规 UTF-8 文件", "Read regular UTF-8 files"),
            ToolKind::MonitorSnapshot => t(cx, "读取监控缓存", "Read monitor cache"),
            ToolKind::ProposeCommand => t(cx, "提交待审命令", "Propose commands"),
            ToolKind::ProposeFileChange => t(cx, "提交待审文件修改", "Propose file changes"),
            ToolKind::GetActionStatus => t(cx, "查询提案状态", "Read proposal status"),
        }
    }

    fn mcp_fragment_label(label: &str, id: uuid::Uuid, bytes: usize, cx: &App) -> String {
        format!("{label} · {id} · {bytes} {}", t(cx, "字节", "bytes"))
    }

    pub(in crate::workspace) fn mcp_modal(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.mcp.show {
            return div().into_any_element();
        }
        let painted = self.mcp.controls();
        let visual = crate::design::palette(cx);
        let target = self
            .mcp
            .draft_entity
            .and_then(|id| self.tabs.iter().find(|tab| tab.entity_id() == id));
        let target_name = target
            .map(|tab| review::visible_command(&tab.read(cx).title))
            .unwrap_or_else(|| t(cx, "无活动 SSH 会话", "No active SSH session").into());
        let endpoint = self
            .mcp
            .draft_entity
            .and_then(|id| {
                self.batch_route_description(id)
                    .map(|(_, route)| route)
                    .or_else(|| self.remote_hosts.get(&id).cloned())
            })
            .unwrap_or_default();
        let pending = self
            .mcp
            .actions
            .iter()
            .filter(|action| matches!(action.state, ActionState::PendingReview))
            .count();
        // Editable input keeps its exact value. Show any escaped characters
        // alongside it so a path never silently changes meaning on submission.
        let root = self.mcp.root.read(cx).value().to_string();
        let escaped = review::visible_command(&root);
        let root_note = (escaped != root).then(|| {
            format!(
                "{} · {escaped}",
                t(cx, "草案路径（转义显示）", "Draft path with escapes")
            )
        });
        let draft_heading = format!("{} · {target_name}", t(cx, "授权草案", "Draft grant"));
        let unlisted_draft = !self.mcp.draft_tools.is_empty()
            && !self.mcp.draft_tools.contains(&ToolKind::ListSessions);
        let mut tools = div().flex().flex_wrap().gap_2();
        for tool in [
            ToolKind::ListSessions,
            ToolKind::ReadSelection,
            ToolKind::SftpList,
            ToolKind::SftpRead,
            ToolKind::MonitorSnapshot,
            ToolKind::ProposeCommand,
            ToolKind::ProposeFileChange,
            ToolKind::GetActionStatus,
        ] {
            tools = tools.child(
                Button::new(tool.name())
                    .ghost()
                    .label(Self::mcp_tool_label(tool, cx))
                    .selected(self.mcp.draft_tools.contains(&tool))
                    .disabled(self.mcp.busy || target.is_none())
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if !view.mcp.panel_current(painted) || view.mcp.busy {
                            return;
                        }
                        if !view.mcp.draft_tools.remove(&tool) {
                            view.mcp.draft_tools.insert(tool);
                        }
                        cx.notify();
                    })),
            );
        }
        // During a pending regrant the old listener still serves these tools.
        // After replacement the new scope has no client access until bind succeeds.
        let active = self
            .mcp
            .host
            .as_ref()
            .is_some_and(|host| !host.listener_stopped());
        let (scope, fragment) = if active {
            (
                t(cx, "当前有效工具", "Active tools"),
                t(cx, "当前授权片段", "Shared fragment"),
            )
        } else if self.mcp.host.is_none() && self.mcp.busy {
            (
                t(cx, "待启用工具", "Tools pending activation"),
                t(cx, "待启用片段", "Fragment pending activation"),
            )
        } else {
            (
                t(cx, "未启用工具", "Inactive tools"),
                t(cx, "未启用片段", "Inactive fragment"),
            )
        };
        // Capturing even identical bytes creates a fresh, unshared identifier.
        let draft_fragment = self.mcp.draft_selection.as_ref().map(|(id, text)| {
            let shared = active
                && self.mcp.targets.iter().any(|item| {
                    Some(item.entity) == self.mcp.draft_entity
                        && item
                            .selection
                            .as_ref()
                            .is_some_and(|(shared_id, _)| shared_id == id)
                });
            let label = if shared {
                t(cx, "草案片段（此编号已生效）", "Draft fragment (ID active)")
            } else {
                t(
                    cx,
                    "草案片段（此编号未生效）",
                    "Draft fragment (ID not active)",
                )
            };
            let preview = review::visible_command(text);
            let note = (preview.as_str() != text.as_str()).then(|| {
                t(
                    cx,
                    r"仅预览使用 \u{…} 转义。授予片段读取权限后，客户端可读取原文。",
                    r"\u{…} escapes are for preview only. Granting read access shares the original text.",
                )
            });
            (
                Self::mcp_fragment_label(label, *id, text.len(), cx),
                SharedString::from(preview),
                note,
            )
        });
        let mut grants = div().flex().flex_col().gap_2();
        for target in &self.mcp.targets {
            let entity = target.entity;
            let names = target
                .tools
                .iter()
                .map(|&tool| Self::mcp_tool_label(tool, cx))
                .collect::<Vec<_>>()
                .join(" · ");
            let mut summary = format!("{scope} · {names}");
            if !target.tools.contains(&ToolKind::ListSessions) {
                summary.push_str(t(
                    cx,
                    "（不会出现在会话列表中）",
                    " (not in the session list)",
                ));
            }
            grants = grants.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(review::visible_command(&target.label))
                            .child(div().text_xs().text_color(rgb(visual.muted)).child(format!(
                                "{} · {}",
                                target.identity.session_id,
                                review::visible_command(&target.roots.join(", "))
                            )))
                            .child(
                                div()
                                    .id(("mcp-grant-tools", entity))
                                    .test_support()
                                    .role(accesskit::Role::Label)
                                    .aria_label(summary.clone())
                                    .text_sm()
                                    .whitespace_normal()
                                    .child(summary),
                            )
                            .when_some(target.selection.as_ref(), |row, (id, text)| {
                                let label = Self::mcp_fragment_label(fragment, *id, text.len(), cx);
                                row.child(
                                    div()
                                        .id(("mcp-grant-fragment", entity))
                                        .test_support()
                                        .role(accesskit::Role::Label)
                                        .aria_label(label.clone())
                                        .text_xs()
                                        .whitespace_normal()
                                        .child(label),
                                )
                            }),
                    )
                    .child(
                        Button::new(("mcp-remove-grant", entity))
                            .ghost()
                            .compact()
                            .label(t(cx, "撤销此会话", "Revoke session"))
                            .disabled(self.mcp.busy)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if !view.mcp.panel_current(painted)
                                    || view.mcp.busy
                                    || view.retire_failed_mcp_listener(cx)
                                {
                                    return;
                                }
                                view.mcp.targets.retain(|target| target.entity != entity);
                                if view.mcp.targets.is_empty() {
                                    view.mcp.stop();
                                } else {
                                    view.apply_mcp_grants(cx);
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        let mut actions = div().flex().flex_col().gap_3();
        for action in &self.mcp.actions {
            let id = action.proposal.id();
            let pending = matches!(action.state, ActionState::PendingReview);
            let can_approve = self.can_approve_mcp(action, cx);
            let preview = SharedString::from(match &action.proposal {
                ReviewedProposal::Command(proposal) => review::visible_command(&proposal.command),
                ReviewedProposal::File { proposal, .. } => format!(
                    "{}\n{} → {}",
                    review::visible_command(&proposal.path),
                    proposal.expected_sha256,
                    proposal.replacement_sha256
                ),
            });
            actions = actions.child(
                div()
                    .border_1()
                    .border_color(rgb(visual.border))
                    .rounded_md()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                        "{} · {}",
                        review::visible_command(&action.label),
                        action_label(action.state, cx)
                    )))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(visual.muted))
                            .child(review::visible_command(&action.route)),
                    )
                    .child(div().text_xs().text_color(rgb(visual.muted)).child(format!(
                        "{} · {}",
                        action.proposal.target().session_id,
                        action.proposal.digest()
                    )))
                    .child(proposal_note(
                        format!("mcp-review-note-{id}"),
                        &action.proposal,
                        cx,
                    ))
                    .child(
                        div()
                            .id(format!("mcp-command-preview-{id}"))
                            .test_support()
                            .role(accesskit::Role::Label)
                            .aria_label(preview.clone())
                            .flex_shrink_0()
                            .max_h(px(160.))
                            .overflow_x_scroll()
                            .overflow_y_scroll()
                            .bg(rgb(visual.canvas))
                            .p_2()
                            .font_family("monospace")
                            .whitespace_normal()
                            .child(preview),
                    )
                    .when(action.output.posix_rename_unavailable, |card| {
                        let notice = t(
                            cx,
                            "服务器未声明支持 OpenSSH POSIX rename 第 1 版。本次操作未发送写入请求，也未创建临时文件。",
                            "The server did not advertise OpenSSH POSIX rename version 1. This action sent no write request and created no temporary file.",
                        );
                        card.child(
                            div()
                                .id(format!("mcp-file-rename-unavailable-{id}"))
                                .test_support()
                                .role(accesskit::Role::Label)
                                .aria_label(notice)
                                .flex_shrink_0()
                                .whitespace_normal()
                                .text_sm()
                                .text_color(rgb(visual.warning))
                                .child(notice),
                        )
                    })
                    .when(action.output.truncated, |card| {
                        let notice = t(
                            cx,
                            "输出已截断，仅显示原文前 4096 个字符（按 Unicode 标量值计）。",
                            "Output truncated to 4096 Unicode scalar values before escaping.",
                        );
                        card.child(
                            div()
                                .id(format!("mcp-output-truncated-{id}"))
                                .test_support()
                                .role(accesskit::Role::Label)
                                .aria_label(notice)
                                .flex_shrink_0()
                                .whitespace_normal()
                                .text_xs()
                                .text_color(rgb(visual.warning))
                                .child(notice),
                        )
                    })
                    .when(!action.output.visible.is_empty(), |card| {
                        let output = SharedString::from(action.output.visible.clone());
                        card.child(
                            div()
                                .id(format!("mcp-output-{id}"))
                                .test_support()
                                .role(accesskit::Role::Label)
                                .aria_label(output.clone())
                                .flex_shrink_0()
                                .min_w_0()
                                .max_h(px(100.))
                                .overflow_x_scroll()
                                .overflow_y_scroll()
                                .font_family("monospace")
                                .text_xs()
                                .child(output),
                        )
                    })
                    .when(
                        matches!(action.state, ActionState::OutcomeUnknown),
                        |card| {
                            card.child(self.mcp_unknown_action_controls(
                                id,
                                action.unknown_acknowledged,
                                cx,
                            ))
                        },
                    )
                    .when(pending, |card| {
                        card.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_end()
                                .gap_2()
                                .child(
                                    Button::new(format!("mcp-reject-{id}"))
                                        .ghost()
                                        .label(t(cx, "拒绝", "Reject"))
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            if view.mcp.panel_current(painted) {
                                                view.review_mcp_action(id, false, cx);
                                            }
                                        })),
                                )
                                .child(
                                    Button::new(format!("mcp-execute-{id}"))
                                        .primary()
                                        .label(t(
                                            cx,
                                            if action.proposal.kind() == ActionKind::FileChange {
                                                "打开完整文件审阅"
                                            } else {
                                                "确认目标并执行此命令"
                                            },
                                            if action.proposal.kind() == ActionKind::FileChange {
                                                "Open full file review"
                                            } else {
                                                "Confirm target and run this command"
                                            },
                                        ))
                                        .disabled(!can_approve)
                                        .on_click(cx.listener(self.mcp_proposal_listener(id))),
                                ),
                        )
                    }),
            );
        }
        div().absolute().inset_0().occlude().bg(rgba(visual.overlay)).flex().items_center().justify_center()
            .child(div().id("mcp-dialog").test_support().track_focus(&self.overlay_focus)
                // Keep a short first proposal and both decisions above the
                // fixed feedback row. Smaller windows retain the scroll area.
                .w(px(960.)).h(px(760.)).max_w(relative(0.96)).max_h(relative(0.94)).min_w_0().min_h_0()
                .bg(rgb(visual.surface)).text_color(rgb(visual.text)).border_1().border_color(rgb(visual.border)).rounded_lg().shadow_lg().flex().flex_col().overflow_hidden()
                .child(div().p_3().flex_shrink_0().flex().items_center().justify_between()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(t(cx, "对外 MCP 授权与审阅", "External MCP grants and review")))
                    .child(Button::new("mcp-close").ghost().compact().label("×").accessibility_label(t(cx, "关闭 MCP 设置", "Close MCP settings"))
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if view.mcp.panel_current(painted) {
                                view.mcp.show = false;
                                view.focus_current_surface(window, cx);
                                cx.notify();
                            }
                        }))))
                // Keep a stable viewport and an explicit drag route to every
                // review, even when wheel input is unavailable.
                .child(div().flex_1().min_h_0().relative().flex().flex_col()
                    .child(div().id("mcp-scroll").test_support().flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.mcp.content_scroll).px_4().pr(px(24.)).pb_4()
                    .child(div().id("mcp-scroll-content").test_support().flex().flex_col().gap_3()
                    .child(div().text_sm().text_color(rgb(visual.muted)).child(t(cx,
                        "修改草案不会改变当前授权。外部智能体只能按授权读取或提交待审提案，不能直接执行、代登录或解锁凭据。临时配置可供多个客户端使用，授权变更后需重新复制，撤销或退出后失效。授权不保存。",
                        "Editing the draft does not change access. Agents can only read granted data or submit proposals for review. They cannot execute, log in or unlock credentials. Multiple clients can share temporary settings. Copy again after a grant change. Revoking access or quitting invalidates the settings. Grants are not saved.")))
                    .child(div().id("mcp-grant-draft").test_support().role(accesskit::Role::Label)
                        .aria_label(draft_heading.clone()).font_weight(FontWeight::SEMIBOLD).child(draft_heading))
                    .child(div().text_xs().text_color(rgb(visual.muted)).child(review::visible_command(&endpoint)))
                    .child(tools)
                    .when(unlisted_draft, |body| {
                        let hint = t(cx,
                            "草案未勾选“枚举此会话”。按此草案授权后，客户端无法通过会话列表发现此会话。",
                            "List this session is unchecked. With this draft, clients cannot discover this session through the session list.");
                        body.child(div().id("mcp-draft-unlisted").test_support().role(accesskit::Role::Label)
                            .aria_label(hint).text_sm().text_color(rgb(visual.warning)).whitespace_normal().child(hint))
                    })
                    .child(crate::input_guard::exact(Input::new(&self.mcp.root)).id("mcp-remote-root").aria_label(t(cx, "草案中的规范远程目录", "Canonical remote directory in the draft")).disabled(self.mcp.busy))
                    .when_some(root_note, |body,label| body.child(div().id("mcp-draft-root-note").test_support()
                        .role(accesskit::Role::Label).aria_label(label.clone()).text_xs().whitespace_normal().child(label)))
                    .child(div().flex().flex_wrap().items_center().gap_2()
                        .child(Button::new("mcp-capture-selection").ghost().label(t(cx, "捕获当前所选文本", "Capture selected terminal text"))
                            .disabled(self.mcp.busy || target.is_none())
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if view.mcp.panel_current(painted) { view.mcp_capture_selection(cx); }
                            })))
                        .when(draft_fragment.is_none(), |row| row.child(div().text_xs().child(t(cx, "未选择片段", "No selected fragment")))))
                    .when_some(draft_fragment, |body, (label, preview, note)| body.child(div().flex().flex_col()
                        .child(div().id("mcp-draft-fragment").test_support().role(accesskit::Role::Label)
                            .aria_label(label.clone()).text_xs().text_color(rgb(visual.muted)).whitespace_normal().child(label))
                        .when_some(note, |row, hint| row.child(div().id("mcp-draft-fragment-note").test_support()
                            .role(accesskit::Role::Label).aria_label(hint).text_xs().whitespace_normal().child(hint)))
                        .child(div().id("mcp-selection-preview").test_support().role(accesskit::Role::Label).aria_label(preview.clone())
                            .max_h(px(110.)).overflow_y_scroll().overflow_x_scroll().bg(rgb(visual.canvas)).p_2().text_xs().font_family("monospace").child(preview))))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(t(cx, "已授权会话", "Granted sessions")))
                    .child(grants)
                    .child(div().flex().items_center().justify_between()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} ({pending})", t(cx, "操作提案", "Action proposals"))))
                        .child(Button::new("mcp-clear-actions").ghost().compact().label(t(cx, "清除已处理记录", "Clear finished records"))
                            .disabled(!self.mcp.has_clearable_actions())
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if view.mcp.panel_current(painted) { view.mcp.clear_finished_actions(); cx.notify(); }
                            }))))
                    .child(actions)
                    .child(self.mcp_client_settings(cx))))
                    .child(review_scrollbar("mcp-scrollbar", &self.mcp.content_scroll, t(cx, "MCP 授权与提案正文滚动条", "MCP grants and proposals scrollbar"), cx)))
                // Keep feedback visible when the client export controls are at the scroll end.
                .child(div().id("mcp-status").test_support().role(accesskit::Role::Label)
                    .aria_label(self.mcp.status.render(cx)).flex_shrink_0().min_w_0().px_3().py_1()
                    .text_sm().whitespace_normal().child(self.mcp.status.render(cx)))
                .child(div().p_3().flex_shrink_0().border_t_1().border_color(rgb(visual.border)).flex().flex_wrap().justify_end().gap_2()
                    .child(Button::new("mcp-disable").ghost().label(t(cx, "关闭并撤销全部授权", "Disable and revoke all"))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if view.mcp.panel_current(painted) { view.mcp.stop(); cx.notify(); }
                        })))
                    .child(Button::new("mcp-copy-launch").ghost().label(t(cx, "复制临时启动配置", "Copy temporary launch settings"))
                        .disabled(!self.mcp.can_copy())
                        .on_click(cx.listener(self.mcp_launch_listener())))
                    .child(Button::new("mcp-grant-session").primary().label(t(cx, "授权此会话", "Grant this session"))
                        .disabled(self.mcp.busy || target.is_none() || self.mcp.draft_tools.is_empty())
                        .on_click(cx.listener(self.mcp_grant_listener(cx))))))
            .into_any_element()
    }
}
