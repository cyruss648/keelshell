use super::*;

impl Workspace {
    pub(super) fn mcp_capture_selection(&mut self, cx: &mut Context<Self>) {
        if self.mcp.busy {
            return;
        }
        let text = self
            .tabs
            .iter()
            .find(|tab| Some(tab.entity_id()) == self.mcp.draft_entity)
            .map(|tab| tab.read(cx).selected_text())
            .unwrap_or_default();
        if text.is_empty() || text.len() > 16 * 1024 {
            self.mcp.status.feedback(
                PanelFeedback::Capture,
                "请选择不超过 16 KiB 的非空终端文本。草案片段未更新，不会共享整屏或历史。",
                "Select nonempty terminal text up to 16 KiB. The draft fragment is unchanged. The screen and history are not shared.",
            );
        } else {
            self.mcp.draft_selection = Some((uuid::Uuid::new_v4(), text));
            self.mcp.status.feedback(
                PanelFeedback::Capture,
                "已捕获所选文本。仅在授予“读取明确选区”权限后共享此快照。",
                "Selection captured. Grant “Read selected fragment” to share this snapshot.",
            );
        }
        cx.notify();
    }

    pub(super) fn grant_mcp(&mut self, cx: &mut Context<Self>) {
        if self.mcp.busy || self.retire_failed_mcp_listener(cx) {
            return;
        }
        let Some(entity) = self
            .mcp
            .draft_entity
            .filter(|entity| self.mcp_target_current(*entity, cx))
        else {
            self.mcp.status = self.mcp.grant_failure(
                "需要一个已就绪的真实 SSH 会话。",
                "A ready SSH session is required.",
            );
            cx.notify();
            return;
        };
        if self.mcp.targets.len() >= 32
            && !self
                .mcp
                .targets
                .iter()
                .any(|target| target.entity == entity)
        {
            self.mcp.status = self.mcp.grant_failure(
                "最多授权 32 个会话；请先撤销一个现有授权。",
                "At most 32 sessions may be granted; revoke an existing grant first.",
            );
            cx.notify();
            return;
        }
        if self.mcp.draft_tools.is_empty() {
            return;
        }
        let roots = if self.mcp.draft_tools.contains(&ToolKind::SftpList)
            || self.mcp.draft_tools.contains(&ToolKind::SftpRead)
            || self.mcp.draft_tools.contains(&ToolKind::ProposeFileChange)
        {
            vec![self.mcp.root.read(cx).value().to_string()]
        } else {
            Vec::new()
        };
        let selection = self
            .mcp
            .draft_tools
            .contains(&ToolKind::ReadSelection)
            .then(|| self.mcp.draft_selection.clone())
            .flatten();
        if self.mcp.draft_tools.contains(&ToolKind::ReadSelection) && selection.is_none() {
            self.mcp.status = self.mcp.grant_failure(
                "读取所选文本需要先明确捕获一个片段。",
                "Reading a selection requires explicitly capturing a fragment first.",
            );
            cx.notify();
            return;
        }
        let identity = SessionIdentity {
            connection_id: self
                .batch_profile_id(entity)
                .unwrap_or_else(uuid::Uuid::new_v4),
            session_id: uuid::Uuid::new_v4(),
            route_revision: uuid::Uuid::new_v4(),
        };
        if SessionGrant::new(
            identity,
            self.mcp.draft_tools.iter().copied(),
            roots.clone(),
            selection.iter().map(|(id, _)| *id),
        )
        .is_err()
        {
            self.mcp.status = self.mcp.grant_failure(
                "远程根目录必须是绝对 canonical POSIX 路径。",
                "The remote root must be an absolute canonical POSIX path.",
            );
            cx.notify();
            return;
        }
        let label = self
            .tabs
            .iter()
            .find(|tab| tab.entity_id() == entity)
            .map(|tab| tab.read(cx).title.clone())
            .unwrap_or_default();
        let Some(session) = self.remote_sessions.get(&entity).cloned() else {
            return;
        };
        let target = Target {
            entity,
            identity,
            label,
            roots,
            tools: self.mcp.draft_tools.clone(),
            selection,
            session: session.clone(),
            lifecycle: self
                .tabs
                .iter()
                .find(|tab| tab.entity_id() == entity)
                .and_then(|tab| tab.read(cx).subscribe_lifecycle()),
        };
        let root = target.roots.first().cloned();
        let lifecycle = target.lifecycle.clone();
        self.mcp.status = if self.mcp.host.is_some() {
            self.mcp.status.same_listener(
                "正在核验授权变更，原有授权仍有效。",
                "Checking the grant change. Existing grants remain active.",
            )
        } else {
            McpStatus::grant("正在核验授权草案。", "Checking the draft grant.")
        };
        self.mcp.pending_grant = Some(target);
        self.mcp.busy = true;
        self.mcp.revision = uuid::Uuid::new_v4();
        let revision = self.mcp.revision;
        let sender = self.mcp.result_sender.clone();
        self.mcp.workers.push(self.runtime.spawn(async move {
            let result = if let Some(path) = root {
                tokio::time::timeout(
                    Duration::from_secs(5),
                    async {
                        tokio::select! {
                            biased;
                            _ = crate::mcp_bridge::lifecycle_lost(lifecycle.clone()) => Err(McpFailure::StaleSession),
                            result = crate::mcp_bridge::validate_root(session, &path, &lifecycle) => result,
                        }
                    },
                )
                .await
                .unwrap_or(Err(McpFailure::Timeout))
            } else {
                Ok(())
            };
            let _ = sender
                .send(Completion::Granted { revision, result })
                .await;
        }));
        cx.notify();
    }

    pub(super) fn apply_mcp_grants(&mut self, cx: &mut Context<Self>) {
        // Synchronously cancel the old transport before installing replacement
        // authority. Its capability must never admit a request to the new scope.
        self.mcp.host = None;
        self.mcp.reviewing = None;
        self.mcp.set_companion(None);
        self.mcp.clear_file_preparations();
        let grants = self
            .mcp
            .targets
            .iter()
            .map(|target| {
                SessionGrant::new(
                    target.identity,
                    target.tools.iter().copied(),
                    target.roots.clone(),
                    target.selection.iter().map(|(id, _)| *id),
                )
            })
            .collect::<Result<Vec<_>, _>>();
        let result = grants
            .and_then(AccessPolicy::enabled)
            .and_then(|policy| self.mcp.authority.replace(policy));
        if result.is_err() {
            self.mcp.stop();
            return;
        }
        // Replacing any grant invalidates all previous review leases. A new
        // listener/secret also prevents an old client from using replacement scope.
        for action in &mut self.mcp.actions {
            action.state = match action.state {
                ActionState::PendingReview => ActionState::Cancelled,
                ActionState::Running => ActionState::OutcomeUnknown,
                state => state,
            };
            if action.lease.check().is_err() {
                action.output.clear();
            }
        }
        match KeelShellMcpServer::new(
            self.mcp.backend.clone(),
            self.mcp.authority.clone(),
            8,
            Duration::from_secs(5),
        ) {
            Ok(server) => {
                self.mcp.busy = true;
                self.mcp.revision = uuid::Uuid::new_v4();
                let revision = self.mcp.revision;
                let sender = self.mcp.result_sender.clone();
                self.mcp.status = McpStatus::grant(
                    "正在为当前会话启动 MCP 服务。",
                    "Starting MCP for the current grants.",
                );
                let binding = self.mcp.ipc_activity.bind(server);
                self.mcp.workers.push(self.runtime.spawn(async move {
                    // Register before dispatch and keep ownership through the
                    // filesystem check, even if the async observer is dropped.
                    // Listen only after the companion lookup has finished.
                    let lookup =
                        tokio::task::spawn_blocking(move || (binding, companion_path())).await;
                    let (result, executable) = match lookup {
                        Ok((binding, path)) => {
                            (binding.await.map_err(|_| McpFailure::BackendFailure), path)
                        }
                        Err(_) => (Err(McpFailure::BackendFailure), None),
                    };
                    let _ = sender
                        .send(Completion::Started {
                            revision,
                            result,
                            executable,
                        })
                        .await;
                }));
            }
            Err(_) => self.mcp.stop(),
        }
        cx.notify();
    }
}

fn companion_path() -> Option<std::path::PathBuf> {
    let current = std::env::current_exe().ok()?;
    let path = current.parent()?.join(if cfg!(windows) {
        "keelshell-mcp.exe"
    } else {
        "keelshell-mcp"
    });
    usable_companion(path)
}

// Only inspect the bundled file on the existing background lookup. This
// filters obvious packaging mistakes without trying to execute the program.
pub(super) fn usable_companion(path: std::path::PathBuf) -> Option<std::path::PathBuf> {
    let metadata = std::fs::symlink_metadata(&path).ok()?;
    if !metadata.is_file() || path.to_str().is_none_or(str::is_empty) {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    Some(path)
}
