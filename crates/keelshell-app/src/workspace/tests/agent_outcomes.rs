//! Only approved actions reach the in-process SSH peers. Neither peer runs a shell.
use super::*;
use crate::workspace::{tests::batch_peer, window_lifecycle::CloseIntent};
use keelshell_ai::{AgentOutcome, RequestCancellation};
use keelshell_session::SshSession;

const NO_STATUS: &str = "fixture-agent-close-without-status";

fn bind(f: &Fixture, session: &SshSession, cx: &mut TestAppContext) -> Vec<RemotePane> {
    let panes = attach_remote_panes(f, cx);
    f.workspace.update(cx, |w, cx| {
        w.remote_sessions
            .insert(panes[0].terminal.entity_id(), session.clone());
        w.active = 0;
        cx.notify();
    });
    panes
}

fn grant(f: &Fixture, cx: &mut TestAppContext) -> RequestCancellation {
    f.workspace.read_with(cx, |w, _| {
        assert!(w.agent_pending_for_test().is_some());
        assert!(w.agent_backend_current_for_test());
        w.agent_cancellation_for_test().checked("captured grant")
    })
}

fn assert_retired(f: &Fixture, grant: &RequestCancellation, cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.update_window(f.window, |_, window, cx| {
        window.render_frame(cx);
        for id in [
            "assistant-stop-agent",
            "agent-approve-action",
            "agent-prepare-next",
            "send-approved-request",
        ] {
            assert!(window.try_find(id).is_none(), "stale control {id}");
        }
        f.workspace.update(cx, |w, cx| {
            assert!(w.agent_pending_for_test().is_none());
            assert!(
                !w.window_agent_busy(cx),
                "a finished observer still owns its job"
            );
            assert!(w.agent.is_none() && grant.is_cancelled());
            assert!(w.window_maintenance_idle(cx) && w.profile_sync_maintenance_idle(cx));
            for intent in [CloseIntent::Window, CloseIntent::Quit] {
                w.request_window_close(intent, window, cx);
                assert!(w.close_review.is_some() && w.closing.is_none());
                w.cancel_window_close(window, cx);
            }
        });
    })
    .checked("the user can review closing after a terminal receipt");
}

fn assert_unknown(f: &Fixture, p: &Entity<AssistantPanel>, cx: &mut TestAppContext) {
    for (language, expected, stale) in [
        (
            Language::ZhCn,
            ["结果未知", "核对", "不会自动重试"],
            "下一回合",
        ),
        (
            Language::En,
            ["unknown", "verify", "not be retried"],
            "next round",
        ),
    ] {
        cx.update_window(f.window, |_, window, cx| {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            let status = p.read(cx).agent_status_for_test(cx);
            assert_eq!(
                p.read(cx).status_tone(cx),
                crate::design::palette(cx).warning
            );
            assert!(
                expected.iter().all(|part| status.contains(*part)),
                "{status}"
            );
            assert!(!status.contains(stale));
            assert!(
                window
                    .find("assistant-status-card")
                    .label()
                    .is_some_and(|label| label.contains(&status))
            );
            assert!(window.try_find(("agent-result", 0_usize)).is_some());
            assert_eq!(
                p.read(cx).agent_last_outcome_for_test(),
                Some(AgentOutcome::Unknown)
            );
        })
        .checked("both languages warn about remote effects without offering continuation");
    }
}

#[gpui_kit::test]
async fn approved_exec_without_exit_status_stops_and_keeps_unknown_across_late_receipts(
    cx: &mut TestAppContext,
) {
    let f = mount_sized(cx, Vec::new(), 1440., 900.);
    let runtime = f.workspace.read_with(cx, |w, _| w.runtime.clone());
    let peer = batch_peer::Server::new(&runtime, 0);
    let panes = bind(&f, &peer.session, cx);
    let model = Model::new(vec![
        json!({"kind":"command","command":NO_STATUS}),
        json!({"kind":"command","command":"separate approved operation"}),
    ]);
    let p = panel(&f, &model, cx);
    request(&f, &p, cx).await;
    let token = grant(&f, cx);
    let (run, action) = f
        .workspace
        .read_with(cx, |w, _| w.agent_pending_for_test())
        .checked("first action");
    assert!(peer.requests().is_empty());
    click(&f, "agent-approve-action", cx);
    wait_phase(&f, &p, AgentPhase::OutcomeUnknown, cx).await;
    assert!(!peer.session.is_closed());
    assert_eq!(peer.requests(), vec![NO_STATUS.as_bytes().to_vec()]);
    assert_unknown(&f, &p, cx);
    assert_retired(&f, &token, cx);
    let replay = |cx: &mut TestAppContext| {
        p.update(cx, |panel, cx| {
            panel.agent_action_finished(
                run,
                action,
                AgentOutcome::Completed {
                    exit_status: Some(0),
                    output: "late success".into(),
                },
                cx,
            );
            panel.agent_target_lost(run, cx);
            cx.emit(crate::assistant::AssistantEvent::AgentStop { run_id: run });
        });
        cx.run_until_parked();
    };
    replay(cx);
    assert_unknown(&f, &p, cx);
    assert_eq!(model.count(), 1);
    request(&f, &p, cx).await;
    let next = grant(&f, cx);
    replay(cx);
    assert!(!next.is_cancelled());
    assert_eq!(phase(&p, cx), AgentPhase::AwaitingAction);
    assert_eq!(peer.request_count(), 1);
    click(&f, "agent-approve-action", cx);
    wait_phase(&f, &p, AgentPhase::Ready, cx).await;
    assert_eq!(
        peer.requests(),
        vec![
            NO_STATUS.as_bytes().to_vec(),
            b"separate approved operation".to_vec()
        ]
    );
    assert_eq!(model.count(), 2);
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
async fn completed_action_cannot_be_recreated_by_replaying_its_proposal_and_execution(
    cx: &mut TestAppContext,
) {
    use crate::assistant::AssistantEvent;

    let f = mount_sized(cx, Vec::new(), 1440., 900.);
    let runtime = f.workspace.read_with(cx, |w, _| w.runtime.clone());
    let peer = batch_peer::Server::new(&runtime, 0);
    let panes = bind(&f, &peer.session, cx);
    let command = "fixture single reviewed operation";
    let action = AgentAction::Command {
        command: command.into(),
    };
    let model = Model::new(vec![
        serde_json::to_value(&action).checked("exact command proposal"),
        json!({"kind":"command","command":"separate review"}),
    ]);
    let p = panel(&f, &model, cx);
    request(&f, &p, cx).await;
    let token = grant(&f, cx);
    let (run_id, action_id) = f
        .workspace
        .read_with(cx, |w, _| w.agent_pending_for_test())
        .checked("first approval");
    assert!(peer.requests().is_empty());
    click(&f, "agent-approve-action", cx);
    wait_phase(&f, &p, AgentPhase::Ready, cx).await;
    let receipt = p.read_with(cx, |panel, _| panel.agent_last_outcome_for_test());
    assert!(matches!(
        receipt,
        Some(AgentOutcome::Completed {
            exit_status: Some(0),
            ..
        })
    ));
    let tasks = p.read_with(cx, |panel, _| panel.ai_tasks.clone());
    let revision = tasks.revision();
    assert_eq!(tasks.pending(), 0);
    assert_eq!(peer.request_count(), 1);
    // Both messages are byte-for-byte the approved decision. The step has
    // already completed, but this run still owns a live session grant.
    p.update(cx, |_, cx| {
        cx.emit(AssistantEvent::AgentProposed {
            run_id,
            action_id,
            action: action.clone(),
        });
        cx.emit(AssistantEvent::AgentExecute {
            run_id,
            action_id,
            action,
        });
    });
    cx.run_until_parked();
    cx.wait_for(f.window, Duration::from_secs(5), |_, _| {
        tasks.pending() == 0
    })
    .await;
    assert_eq!(peer.requests(), vec![command.as_bytes().to_vec()]);
    assert_eq!(
        tasks.revision(),
        revision,
        "a completed step started new work"
    );
    assert_eq!(phase(&p, cx), AgentPhase::Ready);
    assert_eq!(
        p.read_with(cx, |panel, _| panel.agent_last_outcome_for_test()),
        receipt
    );
    f.workspace.read_with(cx, |w, cx| {
        assert!(w.agent_pending_for_test().is_none() && !w.window_agent_busy(cx));
        assert!(w.agent_backend_current_for_test() && !token.is_cancelled());
    });
    click(&f, "agent-prepare-next", cx);
    assert_eq!(model.count(), 1);
    click(&f, "send-approved-request", cx);
    wait_phase(&f, &p, AgentPhase::AwaitingAction, cx).await;
    let (next_run, next_action) = f
        .workspace
        .read_with(cx, |w, _| w.agent_pending_for_test())
        .checked("the next proposal still owns its review slot");
    assert_eq!(next_run, run_id);
    assert_ne!(next_action, action_id);
    click(&f, "agent-reject-action", cx);
    assert_eq!(phase(&p, cx), AgentPhase::Ready);
    assert_eq!(model.count(), 2);
    assert_eq!(peer.requests(), vec![command.as_bytes().to_vec()]);
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
async fn approved_exec_transport_timeout_releases_only_the_completed_observer(
    cx: &mut TestAppContext,
) {
    let f = mount_sized(cx, Vec::new(), 1440., 900.);
    let runtime = f.workspace.read_with(cx, |w, _| w.runtime.clone());
    let peer = batch_peer::Server::new(&runtime, 0);
    let panes = bind(&f, &peer.session, cx);
    let model = Model::new(vec![json!({"kind":"command","command":"hold"})]);
    let p = panel(&f, &model, cx);
    request(&f, &p, cx).await;
    let token = grant(&f, cx);
    assert!(peer.requests().is_empty());
    click(&f, "agent-approve-action", cx);
    cx.wait_for(f.window, Duration::from_secs(4), |_, _| {
        peer.request_count() == 1
    })
    .await;
    assert_eq!(phase(&p, cx), AgentPhase::ActionRunning);
    f.workspace.read_with(cx, |w, cx| {
        assert!(w.window_agent_busy(cx) && !w.window_maintenance_idle(cx));
    });
    // The SSH connection's five-second deadline uses real time. The accelerated
    // GPUI timer only yields to the foreground observer.
    let deadline = Instant::now() + Duration::from_secs(15);
    while phase(&p, cx) != AgentPhase::OutcomeUnknown {
        assert!(
            Instant::now() < deadline,
            "SSH deadline did not retire the action"
        );
        cx.executor().timer(Duration::from_millis(16)).await;
    }
    assert!(!peer.session.is_closed());
    assert_retired(&f, &token, cx);
    assert_unknown(&f, &p, cx);
    assert_eq!(peer.requests(), vec![b"hold".to_vec()]);
    assert_eq!(model.count(), 1);
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
async fn approved_exec_error_keeps_unknown_and_allows_reviewed_recovery_after_tab_close(
    cx: &mut TestAppContext,
) {
    let f = mount_sized(cx, Vec::new(), 1440., 900.);
    let runtime = f.workspace.read_with(cx, |w, _| w.runtime.clone());
    let peer = crate::files::test_server::Server::new(&runtime);
    let session = peer.connect(&runtime);
    let panes = bind(&f, &session, cx);
    let model = Model::new(vec![
        json!({"kind":"command","command":"fixture exec rejected"}),
    ]);
    let p = panel(&f, &model, cx);
    request(&f, &p, cx).await;
    let token = grant(&f, cx);
    assert_eq!(peer.exec_request_count(), 0);
    click(&f, "agent-approve-action", cx);
    wait_phase(&f, &p, AgentPhase::OutcomeUnknown, cx).await;
    assert!(!session.is_closed());
    assert_retired(&f, &token, cx);
    assert_unknown(&f, &p, cx);
    cx.update_window(f.window, |_, window, cx| {
        f.workspace.update(cx, |w, cx| {
            w.open_configuration_recovery(window, cx);
            assert!(w.configuration_recovery.is_none());
            for pane in &panes {
                w.close_session_tab(pane.terminal.entity_id(), window, cx);
            }
            assert!(w.tabs.is_empty() && w.remote_sessions.is_empty());
            w.open_configuration_recovery(window, cx);
            assert!(w.configuration_recovery.is_some());
        });
    })
    .checked("recovery still requires all SSH tabs to close");
    cx.wait_for(f.window, Duration::from_secs(5), |_, cx| {
        f.workspace
            .read(cx)
            .configuration_recovery
            .as_ref()
            .is_some_and(|panel| !panel.read(cx).pending_for_test())
    })
    .await;
    click(&f, "configuration-recovery-close", cx);
    assert_eq!(peer.exec_request_count(), 1);
    assert_eq!(model.count(), 1);
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
async fn approved_read_with_oversized_redacted_result_retires_a_failed_run(
    cx: &mut TestAppContext,
) {
    let f = mount_sized(cx, Vec::new(), 1440., 900.);
    let runtime = f.workspace.read_with(cx, |w, _| w.runtime.clone());
    let peer = crate::files::test_server::Server::new(&runtime);
    let session = peer.connect(&runtime);
    let panes = bind(&f, &session, cx);
    // Empty marker lines expand under masking. The file fits; its redacted
    // result exceeds AgentRun's limit and must fail terminal admission.
    let content = "pwd:\n".repeat(3200);
    assert!(content.len() < 32 * 1024);
    assert!(keelshell_ai::Redactor::new(&[]).redact(&content).0.len() > 32 * 1024);
    runtime.block_on(async {
        let sftp = session.sftp().await.checked("seed synthetic markers");
        sftp.write("/markers", content.as_bytes())
            .await
            .checked("seed small file");
        sftp.close().await.checked("finish seed");
    });
    let initial = peer.filesystem.mutation_requests();
    let model = Model::new(vec![json!({"kind":"read_file","path":"/markers"})]);
    let p = panel(&f, &model, cx);
    request(&f, &p, cx).await;
    let token = grant(&f, cx);
    click(&f, "agent-approve-action", cx);
    wait_phase(&f, &p, AgentPhase::Failed, cx).await;
    assert!(!session.is_closed());
    assert_retired(&f, &token, cx);
    p.read_with(cx, |panel, cx| {
        assert_eq!(
            panel
                .agent_snapshot_for_test()
                .checked("retained failed step")
                .2,
            1
        );
        assert!(panel.agent_last_outcome_for_test().is_none());
        assert!(panel.agent_status_for_test(cx).contains("已停止"));
        assert_eq!(panel.status_tone(cx), crate::design::palette(cx).warning);
    });
    assert_eq!(model.count(), 1);
    assert_eq!(peer.filesystem.mutation_requests(), initial);
    assert_eq!(peer.exec_request_count(), 0);
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
async fn known_read_and_preparation_failures_release_the_job_but_keep_review_required(
    cx: &mut TestAppContext,
) {
    for action in [
        json!({"kind":"read_file","path":"/missing"}),
        json!({"kind":"write_file","path":"/missing","replacement":"not approved"}),
    ] {
        let f = mount_sized(cx, Vec::new(), 1440., 900.);
        let runtime = f.workspace.read_with(cx, |w, _| w.runtime.clone());
        let peer = crate::files::test_server::Server::new(&runtime);
        let session = peer.connect(&runtime);
        let initial = peer.filesystem.mutation_requests();
        let panes = bind(&f, &session, cx);
        let model = Model::new(vec![action]);
        let p = panel(&f, &model, cx);
        request(&f, &p, cx).await;
        let token = grant(&f, cx);
        // For replacement this first approval permits only reading the original.
        click(&f, "agent-approve-action", cx);
        wait_phase(&f, &p, AgentPhase::Ready, cx).await;
        assert!(!session.is_closed() && !token.is_cancelled());
        assert!(matches!(
            p.read_with(cx, |panel, _| panel.agent_last_outcome_for_test()),
            Some(AgentOutcome::Failed { .. })
        ));
        f.workspace.read_with(cx, |w, cx| {
            assert!(!w.window_agent_busy(cx));
            assert!(
                !w.window_maintenance_idle(cx),
                "the run still needs a decision"
            );
        });
        click(&f, "agent-prepare-next", cx);
        assert!(p.read_with(cx, |panel, _| {
            panel
                .agent_preview_for_test()
                .is_some_and(|text| text.contains("failed"))
        }));
        assert_eq!(model.count(), 1);
        click(&f, "assistant-stop-agent", cx);
        assert_eq!(phase(&p, cx), AgentPhase::Stopped);
        assert_retired(&f, &token, cx);
        assert_eq!(peer.filesystem.mutation_requests(), initial);
        assert_eq!(peer.exec_request_count(), 0);
        assert!(panes.iter().all(|pane| writes(pane).is_empty()));
    }
}

#[gpui_kit::test]
async fn approved_original_snapshot_cannot_be_replaced_by_a_replayed_preparation(
    cx: &mut TestAppContext,
) {
    let f = mount_sized(cx, Vec::new(), 1440., 900.);
    let runtime = f.workspace.read_with(cx, |w, _| w.runtime.clone());
    let peer = crate::files::test_server::Server::new(&runtime);
    let session = peer.connect(&runtime);
    let panes = bind(&f, &session, cx);
    runtime.block_on(async {
        let sftp = session.sftp().await.checked("owned preparation seed");
        sftp.write("/reviewed", b"original\n")
            .await
            .checked("original bytes");
        sftp.close().await.checked("close the seed channel");
    });
    let before = peer.filesystem.mutation_requests();
    let action = AgentAction::WriteFile {
        path: "/reviewed".into(),
        replacement: "never approved for writing".into(),
    };
    let model = Model::new(vec![serde_json::to_value(&action).checked("file proposal")]);
    let p = panel(&f, &model, cx);
    request(&f, &p, cx).await;
    let (run_id, action_id) = f
        .workspace
        .read_with(cx, |w, _| w.agent_pending_for_test())
        .checked("original approval target");
    click(&f, "agent-approve-action", cx);
    cx.wait_for(f.window, Duration::from_secs(8), |_, cx| {
        p.read(cx).agent_file_review_ready_for_test()
    })
    .await;
    let tasks = p.read_with(cx, |panel, _| panel.ai_tasks.clone());
    let revision = tasks.revision();
    assert_eq!(tasks.pending(), 0);
    p.update(cx, |_, cx| {
        cx.emit(crate::assistant::AssistantEvent::AgentPrepareFile {
            run_id,
            action_id,
            action,
        });
    });
    cx.run_until_parked();
    // Even a second read that finishes before this assertion must be detected.
    assert_eq!(
        tasks.revision(),
        revision,
        "duplicate preparation started another read"
    );
    p.update(cx, |panel, cx| {
        panel.agent_file_prepared(run_id, action_id, Err(()), cx)
    });
    assert_eq!(phase(&p, cx), AgentPhase::AwaitingAction);
    assert!(p.read_with(cx, |panel, _| panel.agent_file_review_ready_for_test()));
    click(&f, "agent-reject-action", cx);
    assert_eq!(phase(&p, cx), AgentPhase::Ready);
    assert_eq!(
        p.read_with(cx, |panel, _| panel.agent_last_outcome_for_test()),
        Some(AgentOutcome::Rejected)
    );
    assert!(!f.workspace.read_with(cx, |w, cx| w.window_agent_busy(cx)));
    assert_eq!(model.count(), 1);
    assert_eq!(peer.exec_request_count(), 0);
    assert_eq!(peer.filesystem.mutation_requests(), before);
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
async fn original_read_listener_cannot_approve_or_reject_the_later_write_review(
    cx: &mut TestAppContext,
) {
    let f = mount_sized(cx, Vec::new(), 1440., 900.);
    let runtime = f.workspace.read_with(cx, |w, _| w.runtime.clone());
    let peer = crate::files::test_server::Server::new(&runtime);
    let session = peer.connect(&runtime);
    let panes = bind(&f, &session, cx);
    let path = "/listener";
    runtime.block_on(async {
        let sftp = session.sftp().await.checked("seed original");
        sftp.write(path, b"owned original\n")
            .await
            .checked("existing bounded file");
        sftp.close().await.checked("close seed");
    });
    let before = peer.filesystem.mutation_requests();
    let proposal = json!({"kind":"write_file","path":path,"replacement":"never approved"});
    let model = Model::new(vec![proposal.clone(), proposal]);
    let p = panel(&f, &model, cx);
    request(&f, &p, cx).await;
    let listeners = p.read_with(cx, |panel, _| {
        [
            panel.agent_review_listener(true),
            panel.agent_review_listener(false),
        ]
    });
    let tasks = p.read_with(cx, |panel, _| panel.ai_tasks.clone());
    let deliver_old_input = |cx: &mut TestAppContext| {
        let pending = f.workspace.read_with(cx, |w, _| w.agent_pending_for_test());
        assert!(pending.is_some());
        let revision = tasks.revision();
        // Even the unfixed listener cannot start I/O on this unpolled runtime.
        let parked = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .checked("unpolled operation runtime");
        f.workspace.update(cx, |w, _| w.runtime = Arc::new(parked));
        for listener in &listeners {
            cx.update_window(f.window, |_, window, cx| {
                p.update(cx, |panel, cx| {
                    listener(panel, &Default::default(), window, cx)
                });
            })
            .checked("deliver the prior GPUI listener after the stage changed");
            cx.run_until_parked();
            assert_eq!(phase(&p, cx), AgentPhase::AwaitingAction);
            assert_eq!(tasks.revision(), revision);
            assert_eq!(tasks.pending(), 0);
            assert_eq!(
                f.workspace.read_with(cx, |w, _| w.agent_pending_for_test()),
                pending
            );
        }
        f.workspace.update(cx, |w, _| w.runtime = runtime.clone());
    };
    click(&f, "agent-approve-action", cx);
    cx.wait_for(f.window, Duration::from_secs(8), |_, cx| {
        p.read(cx).agent_file_review_ready_for_test()
    })
    .await;
    deliver_old_input(cx);
    assert!(p.read_with(cx, |panel, _| panel.agent_file_review_ready_for_test()));
    click(&f, "agent-reject-action", cx);
    assert_eq!(phase(&p, cx), AgentPhase::Ready);
    click(&f, "agent-prepare-next", cx);
    assert_eq!(model.count(), 1);
    click(&f, "send-approved-request", cx);
    wait_phase(&f, &p, AgentPhase::AwaitingAction, cx).await;
    // Identical decision, same run and review stage, different step.
    deliver_old_input(cx);
    assert!(!p.read_with(cx, |panel, _| panel.agent_file_review_ready_for_test()));
    click(&f, "agent-reject-action", cx);
    assert_eq!(phase(&p, cx), AgentPhase::Ready);
    assert_eq!(peer.filesystem.mutation_requests(), before);
    assert_eq!(peer.exec_request_count(), 0);
    assert_eq!(model.count(), 2);
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
async fn expired_original_read_is_refused_on_delivery_without_reopening_write_review(
    cx: &mut TestAppContext,
) {
    let f = mount_sized(cx, Vec::new(), 1440., 900.);
    let runtime = f.workspace.read_with(cx, |w, _| w.runtime.clone());
    let peer = crate::files::test_server::Server::new(&runtime);
    let session = peer.connect(&runtime);
    let panes = bind(&f, &session, cx);
    let path = "/expires-during-review";
    runtime.block_on(async {
        let sftp = session.sftp().await.checked("seed expiring proposal");
        sftp.write(path, b"existing file\n")
            .await
            .checked("seed original");
        sftp.close().await.checked("close seed channel");
    });
    let before = peer.filesystem.mutation_requests();
    let model = Model::new(vec![json!({
        "kind":"write_file","path":path,"replacement":"no write permission"
    })]);
    let p = panel(&f, &model, cx);
    request(&f, &p, cx).await;
    let token = grant(&f, cx);
    let hold = peer
        .filesystem
        .hold_canonical_path(path)
        .checked("hold REALPATH");
    click(&f, "agent-approve-action", cx);
    cx.wait_for(f.window, Duration::from_secs(5), |_, _| hold.entered() == 1)
        .await;
    cx.update_window(f.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("agent-approve-action").disabled(), Some(true));
        assert_eq!(window.find("agent-reject-action").disabled(), Some(true));
        f.workspace.update(cx, |w, cx| {
            // Expire the exact review, then leave delivery to the real callback.
            // A later timer tick must not be required to retire the proposal.
            w._reconnect_poll = gpui_kit::Task::ready(());
            w.expire_agent_review_for_test();
            w.maintain_agent(cx);
            assert!(w.window_agent_busy(cx));
            assert_eq!(p.read(cx).ai_tasks.pending(), 1);
        });
    })
    .checked("keep ownership and disable both decisions during preparation");
    assert!(!hold.expired());
    hold.release();
    cx.wait_for(f.window, Duration::from_secs(8), |_, cx| {
        let panel = p.read(cx);
        assert!(
            !panel.agent_file_review_ready_for_test(),
            "expired original became reviewable"
        );
        panel
            .agent_snapshot_for_test()
            .is_some_and(|s| s.1 == AgentPhase::Ready)
    })
    .await;
    assert_eq!(
        p.read_with(cx, |panel, _| panel.agent_last_outcome_for_test()),
        Some(AgentOutcome::Failed {
            reason: "Action review expired before dispatch".into()
        })
    );
    for (language, expected) in [
        (Language::ZhCn, "操作审核已到期，未发起操作"),
        (Language::En, "Action review expired before dispatch"),
    ] {
        cx.update_window(f.window, |_, window, cx| {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            assert!(
                window
                    .find("assistant-status-card")
                    .label()
                    .is_some_and(|text| text.contains(expected))
            );
            assert!(window.try_find("agent-approve-action").is_none());
            assert!(window.find("agent-prepare-next").visible());
        })
        .checked("explain expiry without offering the stale write");
    }
    f.workspace.read_with(cx, |w, cx| {
        assert!(w.agent_pending_for_test().is_none() && !w.window_agent_busy(cx));
        assert_eq!(p.read(cx).ai_tasks.pending(), 0);
        assert!(w.agent_backend_current_for_test() && !token.is_cancelled());
        assert!(!w.window_maintenance_idle(cx));
    });
    click(&f, "assistant-stop-agent", cx);
    assert_retired(&f, &token, cx);
    assert_eq!(peer.filesystem.mutation_requests(), before);
    assert_eq!(peer.exec_request_count(), 0);
    assert_eq!(model.count(), 1);
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
async fn stopped_approved_agent_work_stays_counted_until_its_unpolled_future_drops(
    cx: &mut TestAppContext,
) {
    for action in [
        json!({"kind":"command","command":"parked approved command"}),
        json!({"kind":"write_file","path":"/missing","replacement":"not approved"}),
    ] {
        let f = mount_sized(cx, Vec::new(), 1440., 900.);
        let runtime = f.workspace.read_with(cx, |w, _| w.runtime.clone());
        let peer = crate::files::test_server::Server::new(&runtime);
        let session = peer.connect(&runtime);
        let panes = bind(&f, &session, cx);
        let approved: AgentAction =
            serde_json::from_value(action.clone()).checked("exact proposal");
        let model = Model::new(vec![action]);
        let p = panel(&f, &model, cx);
        request(&f, &p, cx).await;
        let token = grant(&f, cx);
        let (run_id, action_id) = f
            .workspace
            .read_with(cx, |w, _| w.agent_pending_for_test())
            .checked("the single pending action");
        let tasks = p.read_with(cx, |panel, _| panel.ai_tasks.clone());
        assert_eq!(tasks.pending(), 0);
        let parked = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .checked("isolated unpolled transport runtime");
        f.workspace.update(cx, |w, _| w.runtime = Arc::new(parked));
        click(&f, "agent-approve-action", cx);
        // Replay the exact already-approved event while its transport cannot
        // run. Preparation grants permission to read the original only.
        use crate::assistant::AssistantEvent;
        let (expected, event) = if matches!(approved, AgentAction::WriteFile { .. }) {
            (
                AgentPhase::AwaitingAction,
                AssistantEvent::AgentPrepareFile {
                    run_id,
                    action_id,
                    action: approved,
                },
            )
        } else {
            (
                AgentPhase::ActionRunning,
                AssistantEvent::AgentExecute {
                    run_id,
                    action_id,
                    action: approved,
                },
            )
        };
        assert_eq!(phase(&p, cx), expected);
        assert_eq!(tasks.pending(), 1);
        p.update(cx, |_, cx| cx.emit(event));
        cx.run_until_parked();
        assert_eq!(phase(&p, cx), expected);
        assert_eq!(tasks.pending(), 1);
        assert_eq!(
            f.workspace.read_with(cx, |w, _| w.agent_pending_for_test()),
            Some((run_id, action_id))
        );
        let parked = f
            .workspace
            .update(cx, |w, _| std::mem::replace(&mut w.runtime, runtime));
        click(&f, "assistant-stop-agent", cx);
        assert!(token.is_cancelled());
        assert_eq!(tasks.pending(), 1);
        if expected == AgentPhase::ActionRunning {
            assert_eq!(phase(&p, cx), AgentPhase::OutcomeUnknown);
            assert_unknown(&f, &p, cx);
        } else {
            assert_eq!(phase(&p, cx), AgentPhase::Stopped);
            assert!(
                p.read_with(cx, |panel, _| panel.agent_last_outcome_for_test())
                    .is_none()
            );
            for (language, stale) in [
                (Language::ZhCn, "已发送操作"),
                (Language::En, "Dispatched operations"),
            ] {
                cx.update(|cx| {
                    i18n::set_language(language, cx);
                    assert!(!p.read(cx).agent_status_for_test(cx).contains(stale));
                });
            }
        }
        cx.update_window(f.window, |_, window, cx| {
            f.workspace.update(cx, |w, cx| {
                assert!(w.agent.is_none() && !w.window_maintenance_idle(cx));
                w.request_window_close(CloseIntent::Window, window, cx);
                assert!(w.close_review.is_none() && w.closing.is_none());
            });
        })
        .checked("stopping the observer must not imply transport cleanup");
        drop(parked);
        assert_eq!(tasks.pending(), 0);
        assert_retired(&f, &token, cx);
        assert_eq!(model.count(), 1);
        assert_eq!(peer.exec_request_count(), 0);
        assert_eq!(peer.active.load(Ordering::Acquire), 0);
        assert!(panes.iter().all(|pane| writes(pane).is_empty()));
    }
}
