//! An aborted operation still owns its cleanup until the task finishes.
use super::*;
use crate::workspace::{tests::windows::open_empty, window_lifecycle::CloseIntent};
use gpui_kit::{App, Window};

const LIMIT: Duration = Duration::from_secs(7);

// The parked future reports entry into cancellation cleanup, then holds
// that exact state until the observer permits Drop to finish. It runs on
// its own executor so a replacement grant can use the normal runtime.
struct Cleanup {
    entered: SyncSender<()>,
    resume: Receiver<()>,
    finished: SyncSender<bool>,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = self.entered.try_send(());
        let released = self.resume.recv_timeout(Duration::from_secs(25)).is_ok();
        let _ = self.finished.try_send(released);
    }
}

struct HeldWorker {
    revision: uuid::Uuid,
    abort: tokio::task::AbortHandle,
    entered: Receiver<()>,
    resume: SyncSender<()>,
    finished: Receiver<bool>,
    _executor: tokio::runtime::Runtime,
}

impl Drop for HeldWorker {
    fn drop(&mut self) {
        // Failure paths must also release a task blocked in its destructor.
        self.abort.abort();
        let _ = self.resume.try_send(());
    }
}

impl HeldWorker {
    fn attach(fixture: &Fixture, cx: &mut TestAppContext) -> Self {
        let executor = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .checked("isolated MCP worker");
        let (armed, waiting) = mpsc::sync_channel(1);
        let (started, entered) = mpsc::sync_channel(1);
        let (resume, gate) = mpsc::sync_channel(1);
        let (stopped, finished) = mpsc::sync_channel(1);
        let cleanup = Cleanup {
            entered: started,
            resume: gate,
            finished: stopped,
        };
        let worker = executor.spawn(async move {
            let _ = armed.try_send(());
            std::future::pending::<()>().await;
            drop(cleanup);
        });
        let abort = worker.abort_handle();
        let revision = fixture
            .workspace
            .update(cx, |view, _| view.mcp_test_track_worker(worker));
        let held = Self {
            revision,
            abort,
            entered,
            resume,
            finished,
            _executor: executor,
        };
        waiting.recv_timeout(LIMIT).checked("worker parked");
        fixture.workspace.read_with(cx, |view, _| {
            assert!(!view.mcp_test_workers_finished());
        });
        held
    }

    fn observe_abort(&self) {
        self.entered
            .recv_timeout(LIMIT)
            .checked("abort reached the task destructor");
        assert!(!self.abort.is_finished());
    }

    async fn release(self, fixture: &Fixture, cx: &mut TestAppContext) {
        self.resume.try_send(()).checked("release this worker");
        assert!(
            self.finished
                .recv_timeout(LIMIT)
                .checked("completion barrier")
        );
        cx.wait_for(fixture.window, LIMIT, |_, _| self.abort.is_finished())
            .await;
        fixture
            .workspace
            .update(cx, |view, cx| view.maintain_mcp(cx));
    }
}

fn assert_retiring(fixture: &Fixture, cx: &mut TestAppContext) {
    fixture.workspace.update(cx, |view, cx| {
        view.maintain_mcp(cx);
        assert!(!view.mcp_test_enabled() && !view.mcp.busy);
        assert!(!view.mcp_test_workers_finished());
        assert!(!view.mcp.window_close_idle());
        assert!(!view.mcp.config_recovery_idle());
        assert!(!view.window_maintenance_idle(cx));
        assert!(!view.profile_sync_maintenance_idle(cx));
    });
}

async fn await_retirement(fixture: &Fixture, cx: &mut TestAppContext) {
    cx.wait_for(fixture.window, LIMIT, |_, cx| {
        fixture.workspace.update(cx, |view, cx| {
            view.maintain_mcp(cx);
            !view.mcp_test_enabled()
                && view.mcp_test_workers_finished()
                && view.mcp.window_close_idle()
                && view.mcp.config_recovery_idle()
        })
    })
    .await;
}

fn review_ticket(fixture: &Fixture, intent: CloseIntent, cx: &mut TestAppContext) -> uuid::Uuid {
    cx.update_window(fixture.window, |_, window, cx| {
        fixture.workspace.update(cx, |view, cx| {
            view.request_window_close(intent, window, cx);
            view.close_review
                .as_ref()
                .map(|review| review.id)
                .checked_option("new close review")
        })
    })
    .checked("ask the current owner for a fresh review")
}

#[gpui_kit::test]
fn mcp_unpolled_bind_alone_blocks_maintenance_and_close(cx: &mut TestAppContext) {
    let fixture = mount(cx, Vec::new());
    let binding = fixture.workspace.update(cx, |view, cx| {
        let binding = view.mcp_test_pending_bind();
        view.mcp_test_disable();
        view.maintain_mcp(cx);
        assert!(view.mcp_test_workers_finished());
        assert!(!view.mcp_test_transport_idle());
        assert!(!view.mcp.window_close_idle() && !view.mcp.config_recovery_idle());
        assert!(!view.window_maintenance_idle(cx) && !view.profile_sync_maintenance_idle(cx));
        binding
    });
    cx.update_window(fixture.window, |_, window, cx| {
        fixture.workspace.update(cx, |view, cx| {
            view.request_window_close(CloseIntent::Window, window, cx);
            assert!(view.close_review.is_none() && view.closing.is_none());
            assert!(view.status.render(cx).contains("MCP"));
        });
    })
    .checked("no worker is needed to hold the IPC reservation");
    drop(binding);
    fixture.workspace.read_with(cx, |view, cx| {
        assert!(view.mcp_test_transport_idle());
        assert!(view.mcp.window_close_idle() && view.mcp.config_recovery_idle());
        assert!(view.window_maintenance_idle(cx) && view.profile_sync_maintenance_idle(cx));
        assert!(view.close_review.is_none());
    });
    review_ticket(&fixture, CloseIntent::Window, cx);
}

#[gpui_kit::test]
async fn mcp_disable_and_repeat_stop_hold_local_close_and_configuration_recovery(
    cx: &mut TestAppContext,
) {
    let fixture = mount(cx, Vec::new());
    let before = std::fs::read(fixture.store.path()).checked("initial local state");
    let held = HeldWorker::attach(&fixture, cx);
    cx.update_window(fixture.window, |_, window, cx| {
        fixture
            .workspace
            .update(cx, |view, cx| view.open_mcp(window, cx));
        window.render_frame(cx);
        window.click("mcp-disable", cx);
    })
    .checked("disable MCP through its actual footer");
    held.observe_abort();
    assert_retiring(&fixture, cx);
    cx.update_window(fixture.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("mcp-disable", cx);
        window.render_frame(cx);
        window.click("mcp-close", cx);
    })
    .checked("stop again and dismiss the settings");
    assert_retiring(&fixture, cx);
    cx.update_window(fixture.window, |_, window, cx| {
        fixture.workspace.update(cx, |view, cx| {
            assert!(view.active_modal().is_none());
            for intent in [CloseIntent::Window, CloseIntent::Quit, CloseIntent::Install] {
                view.request_window_close(intent, window, cx);
                assert!(view.close_review.is_none() && view.closing.is_none());
                assert!(view.status.render(cx).contains("MCP"));
            }
            view.open_configuration_recovery(window, cx);
            assert!(view.configuration_recovery.is_none());
            assert!(view.status.render(cx).contains("MCP"));
            assert!(!view.window_maintenance_current(cx));
            assert!(view.app_windows.read(cx).cleanup_attempts.is_empty());
        });
    })
    .checked("settings dismissal cannot discard a running cancellation");
    held.release(&fixture, cx).await;
    await_retirement(&fixture, cx).await;
    let _ = review_ticket(&fixture, CloseIntent::Window, cx);
    cx.update_window(fixture.window, |_, window, cx| {
        fixture.workspace.update(cx, |view, cx| {
            view.cancel_window_close(window, cx);
            assert!(view.window_maintenance_idle(cx));
            assert!(view.profile_sync_maintenance_idle(cx));
            view.open_configuration_recovery(window, cx);
            assert!(view.configuration_recovery.is_some());
        });
    })
    .checked("fresh local review and maintenance become available after retirement");
    cx.wait_for(fixture.window, LIMIT, |_, cx| {
        fixture
            .workspace
            .read(cx)
            .configuration_recovery
            .as_ref()
            .is_some_and(|panel| !panel.read(cx).pending_for_test())
    })
    .await;
    cx.update_window(fixture.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("configuration-recovery-close", cx);
    })
    .checked("dismiss the recovery preview without applying a backup");
    cx.wait_for(fixture.window, LIMIT, |_, cx| {
        fixture.workspace.read(cx).configuration_recovery.is_none()
    })
    .await;
    assert_eq!(
        std::fs::read(fixture.store.path()).checked("current local state"),
        before
    );
}

#[gpui_kit::test]
async fn mcp_quit_consent_rechecks_each_retiring_peer_worker(cx: &mut TestAppContext) {
    let owner = mount(cx, Vec::new());
    let peer = open_empty(&owner, cx);
    let stale = review_ticket(&owner, CloseIntent::Quit, cx);
    let old = HeldWorker::attach(&peer, cx);
    peer.workspace.update(cx, |view, _| view.mcp_test_disable());
    old.observe_abort();
    let recent = HeldWorker::attach(&peer, cx);
    peer.workspace.update(cx, |view, _| view.mcp_test_disable());
    recent.observe_abort();
    assert_retiring(&peer, cx);
    cx.update_window(owner.window, |_, window, cx| {
        owner.workspace.update(cx, |view, cx| {
            view.confirm_window_close(stale, window, cx);
            assert!(view.close_review.is_none() && view.closing.is_none());
            let group = view.app_windows.read(cx);
            assert!(!group.quitting && group.cleanup_attempts.is_empty());
            assert!(peer.workspace.read(cx).closing.is_none());
        });
    })
    .checked("a peer can invalidate an existing aggregate review");
    recent.release(&peer, cx).await;
    assert_retiring(&peer, cx);
    cx.update_window(owner.window, |_, window, cx| {
        owner.workspace.update(cx, |view, cx| {
            for intent in [CloseIntent::Quit, CloseIntent::Install] {
                view.request_window_close(intent, window, cx);
                assert!(view.close_review.is_none() && view.closing.is_none());
                assert!(view.status.render(cx).contains("MCP"));
            }
            view.request_window_close(CloseIntent::Window, window, cx);
            assert!(view.close_review.is_some());
            view.cancel_window_close(window, cx);
        });
    })
    .checked("only the unrelated individual close is eligible");
    old.release(&peer, cx).await;
    await_retirement(&peer, cx).await;
    let fresh = review_ticket(&owner, CloseIntent::Quit, cx);
    assert_ne!(fresh, stale);
    cx.update_window(owner.window, |_, window, cx| {
        owner.workspace.update(cx, |view, cx| {
            view.confirm_window_close(stale, window, cx);
            assert_eq!(
                view.close_review.as_ref().map(|review| review.id),
                Some(fresh)
            );
            assert!(!view.app_windows.read(cx).quitting);
            view.cancel_window_close(window, cx);
        });
    })
    .checked("retirement does not revive earlier consent");
}

#[gpui_kit::test]
async fn mcp_last_grant_removal_replaces_enabled_and_copied_status_in_both_languages(
    cx: &mut TestAppContext,
) {
    let h = Harness::new(cx);
    let entity = h.panes[0].terminal.entity_id();
    for language in [Language::ZhCn, Language::En] {
        cx.update(|cx| i18n::set_language(language, cx));
        let zh = language == Language::ZhCn;
        for copied in [false, true] {
            h.grant(0, &[ToolKind::ListSessions], "", cx).await;
            let _ = h.target(cx).await;
            let held = HeldWorker::attach(&h.fixture, cx);
            cx.update_window(h.fixture.window, |_, window, cx| {
                // Only the GPUI test clipboard receives this ephemeral value.
                // The placeholder companion path is never created or started.
                h.fixture.workspace.update(cx, |view, _| {
                    view.mcp_test_set_companion(h.fixture._state_directory.0.join(
                        if cfg!(windows) {
                            "keelshell-mcp.exe"
                        } else {
                            "keelshell-mcp"
                        },
                    ));
                });
                window.render_frame(cx);
                let enabled = if zh {
                    "授权已启用"
                } else {
                    "Grant enabled"
                };
                let copied_notice = if zh {
                    "此前已申请复制临时凭据"
                } else {
                    "A copy of temporary credentials was requested"
                };
                assert!(
                    window
                        .find("mcp-status")
                        .label()
                        .is_some_and(|s| s.contains(enabled) && !s.contains(copied_notice))
                );
                if copied {
                    window.click("mcp-copy-launch", cx);
                    cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                    window.render_frame(cx);
                    assert!(
                        window
                            .find("mcp-status")
                            .label()
                            .is_some_and(|s| s.contains(copied_notice))
                    );
                }
                let row = ("mcp-remove-grant", entity);
                let viewport = window.find("mcp-scroll").bounds();
                let button = window.find(row).bounds();
                if button.bottom() > viewport.bottom() || button.origin.y < viewport.origin.y {
                    // Status is fixed below the viewport. Bring the actual revoke row into view.
                    window.scroll(
                        "mcp-scroll",
                        ScrollDelta::Pixels(point(px(0.), viewport.center().y - button.center().y)),
                        cx,
                    );
                    window.render_frame(cx);
                }
                assert!(window.find(row).visible());
                let revealed = window.find(row).bounds();
                assert!(
                    revealed.origin.y >= viewport.origin.y
                        && revealed.bottom() <= viewport.bottom()
                );
                assert_eq!(
                    window.find(row).label(),
                    Some(if zh {
                        "撤销此会话"
                    } else {
                        "Revoke session"
                    })
                );
                window.click(row, cx);
                window.render_frame(cx);
                assert!(window.try_find(row).is_none());
                assert_eq!(window.find("mcp-copy-launch").disabled(), Some(true));
                assert_eq!(
                    window.find("mcp-copy-client-template").disabled(),
                    Some(true)
                );
                let status = window.find("mcp-status");
                assert!(status.visible());
                let text = status.label().checked_option("visible MCP status");
                assert!(text.contains(if zh { "撤销" } else { "revoked" }));
                assert!(!text.contains(enabled) && !text.contains(copied_notice));
            })
            .checked("activate the only session's actual revoke button");
            held.observe_abort();
            assert_retiring(&h.fixture, cx);
            assert_eq!(
                h.call("keelshell_list_sessions", json!({}), cx).await,
                Err(McpFailure::Disabled)
            );
            held.release(&h.fixture, cx).await;
            await_retirement(&h.fixture, cx).await;
        }
    }
    assert!(h.command.requests().is_empty());
    assert_eq!(
        h.files.filesystem.transfer_writes_started(),
        h.initial_writes
    );
    assert_eq!(h.files.filesystem.mutation_requests(), h.initial_mutations);
}

#[gpui_kit::test]
async fn mcp_listener_stopped_before_publication_never_enables_a_grant(cx: &mut TestAppContext) {
    let h = Harness::new(cx);
    cx.update(|cx| i18n::set_language(Language::En, cx));
    h.grant(0, &[ToolKind::ListSessions], "", cx).await;
    h.fixture.workspace.update(cx, |view, cx| {
        let executor = view.mcp_test_queue_listener(cx);
        executor.shutdown_timeout(LIMIT);
        view.maintain_mcp(cx);
        assert!(!view.mcp.busy && !view.mcp_test_enabled());
        assert!(view.mcp_test_client().is_err());
        assert!(
            view.mcp
                .status
                .render(cx)
                .contains("Listener did not start")
        );
    });
    assert_eq!(
        h.call("keelshell_list_sessions", json!({}), cx).await,
        Err(McpFailure::Disabled)
    );
    await_retirement(&h.fixture, cx).await;
}

#[gpui_kit::test]
async fn mcp_listener_loss_revokes_copied_access_and_keeps_cleanup_visible(
    cx: &mut TestAppContext,
) {
    let h = Harness::new(cx);
    let entity = h.panes[0].terminal.entity_id();
    for language in [Language::ZhCn, Language::En] {
        cx.update(|cx| i18n::set_language(language, cx));
        let zh = language == Language::ZhCn;
        h.grant(
            0,
            &[ToolKind::ListSessions, ToolKind::ProposeCommand],
            "",
            cx,
        )
        .await;
        let executor = h.fixture.workspace.update(cx, |view, cx| {
            let executor = view.mcp_test_queue_listener(cx);
            view.maintain_mcp(cx);
            assert!(view.mcp_test_enabled());
            view.mcp_test_set_companion(h.fixture._state_directory.0.join("keelshell-mcp"));
            executor
        });
        let target = h.target(cx).await;
        let pending = h.propose(target, "not-dispatched", cx).await;
        let held = HeldWorker::attach(&h.fixture, cx);
        cx.update_window(h.fixture.window, |_, window, cx| {
            window.render_frame(cx);
            window.click("mcp-copy-launch", cx);
            // Only the in-memory GPUI clipboard is used.
            cx.write_to_clipboard(ClipboardItem::new_string("unchanged".into()));
            window.render_frame(cx);
            let copied = if zh {
                "此前已申请复制临时凭据"
            } else {
                "A copy of temporary credentials was requested"
            };
            assert!(
                window
                    .find("mcp-status")
                    .label()
                    .is_some_and(|s| s.contains(copied))
            );
            executor.shutdown_timeout(LIMIT);
            if zh {
                // A previously painted command button can arrive before the timer.
                h.fixture.workspace.update(cx, |view, cx| {
                    view.review_mcp_action(pending, true, cx);
                });
            } else {
                window.click("mcp-copy-launch", cx);
            }
            h.fixture.workspace.update(cx, |view, cx| {
                view.maintain_mcp(cx);
                assert!(!view.mcp_test_action_authorized(pending));
                assert!(matches!(
                    view.mcp_test_state(pending),
                    Some(ActionState::Cancelled)
                ));
                assert!(view.mcp_test_client().is_err());
            });
            window.render_frame(cx);
            assert!(window.try_find(("mcp-remove-grant", entity)).is_none());
            assert_eq!(window.find("mcp-copy-launch").disabled(), Some(true));
            assert_eq!(
                window.find("mcp-copy-client-template").disabled(),
                Some(true)
            );
            let status = window.find("mcp-status");
            let text = status.label().checked_option("status");
            assert!(text.contains(if zh {
                "监听意外停止"
            } else {
                "listener stopped unexpectedly"
            }));
            assert!(!text.contains(copied));
            let clipboard = cx.read_from_clipboard().and_then(|item| item.text());
            assert!(clipboard.as_deref() == Some("unchanged"));
        })
        .checked("the terminated listener no longer allows copies or execution");
        held.observe_abort();
        assert_retiring(&h.fixture, cx);
        assert_eq!(
            h.call("keelshell_list_sessions", json!({}), cx).await,
            Err(McpFailure::Disabled)
        );
        held.release(&h.fixture, cx).await;
        await_retirement(&h.fixture, cx).await;
    }
    assert!(h.command.requests().is_empty());
}

#[gpui_kit::test]
async fn mcp_listener_loss_discards_queued_regrant_and_execution_receipt(cx: &mut TestAppContext) {
    let h = Harness::new(cx);
    cx.update(|cx| i18n::set_language(Language::En, cx));
    h.grant(
        0,
        &[ToolKind::ListSessions, ToolKind::ProposeCommand],
        "",
        cx,
    )
    .await;
    let executor = h.fixture.workspace.update(cx, |view, cx| {
        let executor = view.mcp_test_queue_listener(cx);
        view.maintain_mcp(cx);
        assert!(view.mcp_test_enabled());
        executor
    });
    let target = h.target(cx).await;
    let id = h.propose(target, "fixture-queued-success", cx).await;
    let old = h
        .fixture
        .workspace
        .read_with(cx, |view, _| view.mcp.revision());
    let interrupted = h.fixture.workspace.update(cx, |view, cx| {
        view.review_mcp_action(id, true, cx);
        view.mcp_test_wait_latest_delivery();
        view.mcp_test_assert_actual_success_packet_and_return(id);
        view.mcp_test_queue_regrant(cx);
        let revision = view.mcp.revision();
        assert_ne!(old, revision);
        // Poll through the real backend's synchronous queue admission,
        // without allowing a foreground tick to release any receipts.
        let server = view.mcp_test_server();
        let mut queued = Box::pin(server.invoke(
            "keelshell_propose_command",
            json!({"target":target, "command":"queued-before-stop"}),
            CancellationToken::new(),
        ));
        h.runtime.block_on(async {
            tokio::select! {
                biased;
                early = &mut queued => panic!("unexpected early admission result: {:?}", early.err()),
                () = std::future::ready(()) => {}
            }
        });
        assert_eq!(view.mcp_test_queued_requests(), 1);
        executor.shutdown_timeout(LIMIT);
        view.maintain_mcp(cx);
        assert!(!view.mcp.busy && !view.mcp_test_enabled());
        assert_ne!(view.mcp.revision(), revision);
        assert!(
            view.mcp
                .status
                .render(cx)
                .contains("listener stopped unexpectedly")
        );
        let refused = h.runtime.block_on(async {
            tokio::time::timeout(LIMIT, queued)
                .await
                .checked("retired request")
        });
        assert!(matches!(refused, Err(McpFailure::Revoked)));
        assert_eq!(view.mcp_test_action_count(), 1);
        assert!(matches!(
            view.mcp_test_state(id),
            Some(ActionState::OutcomeUnknown)
        ));
        assert_eq!(view.mcp_test_output(id), Some(""));
        assert!(!view.mcp_test_action_authorized(id));
        revision
    });
    h.wait_for_disabled_cleanup(cx).await;
    assert_eq!(
        h.call("keelshell_list_sessions", json!({}), cx).await,
        Err(McpFailure::Disabled)
    );
    h.grant(0, &[ToolKind::ListSessions], "", cx).await;
    assert_ne!(target.session_id, h.target(cx).await.session_id);
    h.fixture.workspace.update(cx, |view, cx| {
        view.mcp_test_set_companion(h.fixture._state_directory.0.join("keelshell-mcp"));
        for revision in [old, interrupted] {
            view.mcp_test_replay_start_failure(revision);
            view.maintain_mcp(cx);
        }
        assert!(view.mcp_test_enabled());
        assert!(view.mcp.status.render(cx).contains("Grant enabled"));
        assert!(!view.mcp.window_close_idle());
        view.mcp_test_disable();
        view.maintain_mcp(cx);
        assert!(view.mcp.status.render(cx).contains("MCP is off"));
    });
    h.wait_for_disabled_cleanup(cx).await;
    assert!(
        !h.fixture
            .workspace
            .read_with(cx, |view, _| view.mcp.window_close_idle())
    );
    cx.update_window(h.fixture.window, |_, window, cx| {
        h.fixture.workspace.update(cx, |view, cx| {
            view.open_mcp_unknown_review(id, cx);
            let acknowledge = view.mcp_unknown_listener(id, true);
            let close = view.mcp_unknown_listener(id, false);
            close(view, &Default::default(), window, cx);
            assert!(view.mcp.unknown_reviewing.is_none());
            view.open_mcp_unknown_review(id, cx);
            acknowledge(view, &Default::default(), window, cx);
            close(view, &Default::default(), window, cx);
            assert_eq!(view.mcp.unknown_reviewing, Some(id));
            assert_eq!(view.mcp_test_unknown_acknowledged(id), Some(false));
            assert!(!view.mcp.window_close_idle());
            let current = view.mcp_unknown_listener(id, false);
            current(view, &Default::default(), window, cx);
            assert!(view.mcp.unknown_reviewing.is_none());
            assert!(!view.mcp.window_close_idle());
        });
    })
    .checked("stale history buttons cannot release the close hold");
    assert_eq!(
        h.command.requests(),
        vec![b"fixture-queued-success".to_vec()]
    );
}

#[gpui_kit::test]
async fn mcp_listener_loss_while_hidden_closes_an_active_bridge_and_requires_fresh_access(
    cx: &mut TestAppContext,
) {
    let h = Harness::new(cx);
    cx.update(|cx| i18n::set_language(Language::En, cx));
    h.grant(0, &[ToolKind::ListSessions], "", cx).await;
    let (executor, prior) = h.fixture.workspace.update(cx, |view, cx| {
        let executor = view.mcp_test_queue_listener(cx);
        view.maintain_mcp(cx);
        let prior = view.mcp_test_client().checked("initial desktop capability");
        (executor, prior)
    });
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("mcp-close", cx);
    })
    .checked("hide the panel without revoking the grant");
    // Losing one authenticated peer must leave the listener available.
    drop(h.runtime.block_on(prior.connect()).checked("first peer"));
    h.fixture.workspace.update(cx, |view, cx| {
        view.maintain_mcp(cx);
        assert!(!view.mcp.show && view.mcp_test_enabled());
    });
    let mut client = StdioClient::new(&h, cx);
    client.initialize(&h, cx).await;
    let granted = client
        .call(2, "keelshell_list_sessions", json!({}), &h, cx)
        .await;
    assert_eq!(
        granted["sessions"]
            .as_array()
            .checked_option("one grant")
            .len(),
        1
    );
    // Leave client stdin open. Only the private listener's executor stops.
    executor.shutdown_timeout(LIMIT);
    h.runtime.block_on(async {
        let result = tokio::time::timeout(LIMIT, &mut client.bridge)
            .await
            .checked("bridge returned after listener loss")
            .checked("bridge worker exited");
        assert!(
            result.is_err(),
            "an interrupted service cannot finish cleanly"
        );
        assert!(prior.connect().await.is_err());
    });
    // No test-driven maintenance or panel reopening before this predicate.
    cx.wait_for(h.fixture.window, LIMIT, |_, cx| {
        let view = h.fixture.workspace.read(cx);
        !view.mcp.show && !view.mcp_test_enabled() && view.mcp.window_close_idle()
    })
    .await;
    cx.update_window(h.fixture.window, |_, window, cx| {
        h.fixture.workspace.update(cx, |view, cx| {
            assert!(!view.mcp.show);
            view.open_mcp(window, cx);
        });
        window.render_frame(cx);
        assert!(
            window
                .find("mcp-status")
                .label()
                .is_some_and(|text| text.contains("listener stopped unexpectedly"))
        );
        assert_eq!(window.find("mcp-copy-launch").disabled(), Some(true));
        assert_eq!(
            window.find("mcp-copy-client-template").disabled(),
            Some(true)
        );
    })
    .checked("reopening retains the failure notice");
    h.grant(0, &[ToolKind::ListSessions], "", cx).await;
    let fresh = h.target(cx).await;
    assert_ne!(json!(fresh), granted["sessions"][0]["target"]);
    h.fixture
        .workspace
        .update(cx, |view, _| view.mcp_test_disable());
    await_retirement(&h.fixture, cx).await;
}

#[gpui_kit::test]
async fn mcp_listener_stale_copy_handlers_cannot_publish_after_loss_or_regrant(
    cx: &mut TestAppContext,
) {
    let h = Harness::new(cx);
    cx.update(|cx| i18n::set_language(Language::En, cx));
    for template_first in [true, false] {
        h.grant(0, &[ToolKind::ListSessions], "", cx).await;
        let (executor, template, launch) = h.fixture.workspace.update(cx, |view, cx| {
            let executor = view.mcp_test_queue_listener(cx);
            view.maintain_mcp(cx);
            view.mcp_test_set_companion(h.fixture._state_directory.0.join("keelshell-mcp"));
            (
                executor,
                view.mcp_template_listener(),
                view.mcp_launch_listener(),
            )
        });
        let replay = |window: &mut Window, cx: &mut App, failed: bool| {
            h.fixture.workspace.update(cx, |view, cx| {
                let revision = view.mcp.revision();
                let status = view.mcp.status.render(cx);
                cx.write_to_clipboard(ClipboardItem::new_string("sentinel".into()));
                if template_first {
                    template(view, &Default::default(), window, cx);
                } else {
                    launch(view, &Default::default(), window, cx);
                }
                // Neither a re-render nor a maintenance call may be needed to
                // protect the clipboard or report a newly stopped listener.
                if failed {
                    assert_ne!(revision, view.mcp.revision());
                    assert!(!view.mcp_test_enabled());
                    assert!(
                        view.mcp
                            .status
                            .render(cx)
                            .contains("listener stopped unexpectedly")
                    );
                } else {
                    assert_eq!(revision, view.mcp.revision());
                    assert!(view.mcp_test_enabled());
                    assert_eq!(view.mcp.status.render(cx), status);
                }
                let clipboard = cx.read_from_clipboard().and_then(|item| item.text());
                assert!(clipboard.as_deref() == Some("sentinel"));
            });
        };
        cx.update_window(h.fixture.window, |_, window, cx| {
            executor.shutdown_timeout(LIMIT);
            replay(window, cx, true);
        })
        .checked("copy button detects listener loss immediately");
        await_retirement(&h.fixture, cx).await;
        h.grant(0, &[ToolKind::ListSessions], "", cx).await;
        h.fixture.workspace.update(cx, |view, _| {
            view.mcp_test_set_companion(h.fixture._state_directory.0.join("keelshell-mcp"));
        });
        cx.update_window(h.fixture.window, |_, window, cx| {
            replay(window, cx, false);
        })
        .checked("old copy event cannot export another launch configuration");
        h.fixture
            .workspace
            .update(cx, |view, _| view.mcp_test_disable());
        await_retirement(&h.fixture, cx).await;
    }
}

async fn reviewed_fragment(h: &Harness, cx: &mut TestAppContext) -> (SessionIdentity, uuid::Uuid) {
    let metadata = h
        .call("keelshell_list_sessions", json!({}), cx)
        .await
        .checked("discover the reviewed root and selection");
    let sessions = metadata["sessions"]
        .as_array()
        .checked_option("granted sessions");
    assert_eq!(sessions.len(), 1);
    let session = &sessions[0];
    assert_eq!(session["granted_roots"], json!(["/approved"]));
    let target: SessionIdentity =
        serde_json::from_value(session["target"].clone()).checked("reviewed session");
    let fragment: uuid::Uuid =
        serde_json::from_value(session["selection_ids"][0].clone()).checked("reviewed selection");
    assert_eq!(session["selection_ids"], json!([fragment]));
    let selected = h
        .call(
            "keelshell_read_selection",
            json!({"target":target,"selection_id":fragment}),
            cx,
        )
        .await
        .checked("read the immutable selection");
    assert_eq!(selected["text"], "reviewed");
    (target, fragment)
}

#[gpui_kit::test]
async fn mcp_listener_hidden_or_reopened_panel_cannot_submit_an_older_grant(
    cx: &mut TestAppContext,
) {
    let h = Harness::new(cx);
    cx.update(|cx| i18n::set_language(Language::En, cx));
    h.grant(1, &[ToolKind::ListSessions], "", cx).await;
    let id = h.target(cx).await;
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        let grant = h
            .fixture
            .workspace
            .read_with(cx, |view, cx| view.mcp_grant_listener(cx));
        window.click("mcp-close", cx);
        h.fixture.workspace.update(cx, |view, cx| {
            assert!(!view.mcp.show);
            let revision = view.mcp.revision();
            grant(view, &Default::default(), window, cx);
            assert_eq!(revision, view.mcp.revision(), "a hidden panel cannot grant");
            assert!(!view.mcp.busy);
            view.open_mcp(window, cx);
            assert!(view.mcp.show);
            grant(view, &Default::default(), window, cx);
            assert_eq!(
                revision,
                view.mcp.revision(),
                "a reopened panel has a new grant button"
            );
            assert!(!view.mcp.busy);
        });
    })
    .checked("deliver a previous panel's grant button");
    assert_eq!(id, h.target(cx).await);
    // The first layout may resize the SFTP pane and clear its selection.
    h.panes[1].terminal.update(cx, |terminal, _| {
        terminal.emulator.feed(b"\x1b[2J\x1b[Hreviewed unshared");
        terminal.emulator.start_selection(0, 0);
        terminal.emulator.update_selection(0, 7);
        assert_eq!(terminal.selected_text(), "reviewed");
    });
    let held = h
        .files
        .filesystem
        .hold_canonical_path("/approved")
        .checked("pause only this grant's REALPATH");
    let (pending, submitted) = cx
        .update_window(h.fixture.window, |_, window, cx| {
            window.render_frame(cx);
            let before_edit = h
                .fixture
                .workspace
                .read_with(cx, |view, cx| view.mcp_grant_listener(cx));
            window.click(ToolKind::GetActionStatus.name(), cx);
            h.fixture.workspace.update(cx, |view, cx| {
                assert!(view.mcp_test_draft_contains(ToolKind::GetActionStatus));
                let revision = view.mcp.revision();
                before_edit(view, &Default::default(), window, cx);
                assert!(!view.mcp.busy);
                assert_eq!(view.mcp.revision(), revision);
                view.mcp
                    .root
                    .update(cx, |input, cx| input.set_value("/", window, cx));
            });
            window.click(ToolKind::SftpRead.name(), cx);
            window.click(ToolKind::ReadSelection.name(), cx);
            window.click("mcp-capture-selection", cx);
            h.fixture.workspace.update(cx, |view, cx| {
                assert!(view.mcp.status.render(cx).contains("Selection captured"));
                let before_root = view.mcp_grant_listener(cx);
                let revision = view.mcp.revision();
                view.mcp
                    .root
                    .update(cx, |input, cx| input.set_value("/approved", window, cx));
                before_root(view, &Default::default(), window, cx);
                assert!(!view.mcp.busy);
                assert_eq!(view.mcp.revision(), revision);
            });
            // Recapturing identical bytes changes only the fragment UUID.
            let (before_capture, first) = h.fixture.workspace.read_with(cx, |view, cx| {
                let (id, text) = view
                    .mcp_test_draft_fragment()
                    .checked_option("initial selection");
                assert_eq!(text, "reviewed");
                (view.mcp_grant_listener(cx), id)
            });
            window.click("mcp-capture-selection", cx);
            h.fixture.workspace.update(cx, |view, cx| {
                let (submitted, text) = view
                    .mcp_test_draft_fragment()
                    .checked_option("new selection");
                assert_ne!(first, submitted);
                assert_eq!(text, "reviewed");
                let revision = view.mcp.revision();
                before_capture(view, &Default::default(), window, cx);
                assert!(!view.mcp.busy);
                assert_eq!(view.mcp.revision(), revision);
                let current = view.mcp_grant_listener(cx);
                current(view, &Default::default(), window, cx);
                assert!(view.mcp.busy);
                let pending = view.mcp.revision();
                assert_ne!(pending, revision);
                (pending, submitted)
            })
        })
        .checked("bind the grant to the reviewed draft");
    cx.wait_for(h.fixture.window, LIMIT, |_, _| held.entered() == 1)
        .await;
    h.panes[1].terminal.update(cx, |terminal, _| {
        terminal.emulator.start_selection(0, 9);
        terminal.emulator.update_selection(0, 16);
        assert_eq!(terminal.selected_text(), "unshared");
    });
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("mcp-close", cx);
        h.fixture.workspace.update(cx, |view, cx| {
            assert!(!view.mcp.show && view.mcp.busy);
            view.open_mcp(window, cx);
            assert_eq!(view.mcp.root.read(cx).value(), "/approved");
            assert_eq!(
                view.mcp_test_draft_fragment(),
                Some((submitted, "reviewed"))
            );
            view.mcp.show = false;
            view.active = 0;
            view.open_mcp(window, cx);
            assert_eq!(view.mcp.root.read(cx).value(), "");
            assert_eq!(view.mcp_test_draft_fragment(), None);
            assert!(!view.mcp_test_draft_contains(ToolKind::ReadSelection));
            view.mcp.show = false;
            view.active = 1;
            view.open_mcp(window, cx);
            assert!(view.mcp.busy && view.mcp.show);
            assert_eq!(view.mcp.revision(), pending);
            assert_eq!(view.mcp.root.read(cx).value(), "/approved");
            assert_eq!(
                view.mcp_test_draft_fragment(),
                Some((submitted, "reviewed"))
            );
            assert!(view.mcp_test_draft_contains(ToolKind::SftpRead));
            assert!(view.mcp_test_draft_contains(ToolKind::ReadSelection));
            assert!(view.mcp_test_draft_contains(ToolKind::GetActionStatus));
        });
    })
    .checked("reopen the submitted draft while its actual path validation is in flight");
    assert!(!held.expired());
    assert_eq!(held.entered(), 1);
    held.release();
    cx.wait_for(h.fixture.window, LIMIT, |_, cx| {
        h.fixture
            .workspace
            .update(cx, |view, cx| view.maintain_mcp(cx));
        h.fixture.workspace.read(cx).mcp_test_enabled()
    })
    .await;
    let (expanded, captured) = reviewed_fragment(&h, cx).await;
    assert_eq!(captured, submitted);
    assert_ne!(id.session_id, expanded.session_id);
    assert!(h.fixture.workspace.read_with(cx, |view, _| {
        view.mcp_test_draft_contains(ToolKind::GetActionStatus)
    }));
    // Submit the restored draft without recapturing or retyping. The new
    // session must expose the same fragment UUID and bytes as the first.
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        window.click(ToolKind::GetActionStatus.name(), cx);
        h.fixture.workspace.update(cx, |view, cx| {
            assert!(!view.mcp_test_draft_contains(ToolKind::GetActionStatus));
            let current = view.mcp_grant_listener(cx);
            current(view, &Default::default(), window, cx);
            assert!(view.mcp.busy);
            view.mcp.show = false;
            view.open_mcp(window, cx);
            assert!(view.mcp_test_draft_contains(ToolKind::ListSessions));
            assert!(!view.mcp_test_draft_contains(ToolKind::GetActionStatus));
            assert_eq!(view.mcp.root.read(cx).value(), "/approved");
            assert_eq!(
                view.mcp_test_draft_fragment(),
                Some((submitted, "reviewed"))
            );
            view.mcp.show = false;
            view.active = 0;
            view.open_mcp(window, cx);
            assert!(!view.mcp_test_draft_contains(ToolKind::ListSessions));
            assert_eq!(view.mcp_test_draft_fragment(), None);
            assert_eq!(view.mcp.root.read(cx).value(), "");
        });
    })
    .checked("reopen a narrower grant and switch to an unrelated connection");
    cx.wait_for(h.fixture.window, LIMIT, |_, cx| {
        h.fixture
            .workspace
            .update(cx, |view, cx| view.maintain_mcp(cx));
        h.fixture.workspace.read(cx).mcp_test_enabled()
    })
    .await;
    let (narrowed, restored) = reviewed_fragment(&h, cx).await;
    assert_ne!(expanded.session_id, narrowed.session_id);
    assert_eq!(captured, restored);
    assert_eq!(
        h.call(
            "keelshell_read_selection",
            json!({"target":expanded,"selection_id":captured}),
            cx,
        )
        .await,
        Err(McpFailure::Forbidden)
    );
    assert!(h.fixture.workspace.read_with(cx, |view, _| {
        !view.mcp_test_draft_contains(ToolKind::ListSessions)
            && !view.mcp_test_draft_contains(ToolKind::GetActionStatus)
    }));
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        let view = h.fixture.workspace.read(cx);
        assert_eq!(view.mcp.root.read(cx).value(), "");
        assert!(!view.mcp_test_draft_contains(ToolKind::ReadSelection));
        assert!(!view.mcp_test_draft_contains(ToolKind::SftpRead));
        let revision = view.mcp.revision();
        window.click(ToolKind::ReadSelection.name(), cx);
        window.render_frame(cx);
        window.click("mcp-grant-session", cx);
        h.fixture.workspace.read_with(cx, |view, cx| {
            assert!(view.mcp_test_draft_contains(ToolKind::ReadSelection));
            assert!(!view.mcp.busy);
            assert_eq!(view.mcp.revision(), revision);
            assert!(
                view.mcp
                    .status
                    .render(cx)
                    .contains("explicitly capturing a fragment")
            );
        });
    })
    .checked("an unrelated connection cannot grant the first connection's captured fragment");
    assert_eq!(narrowed, h.target(cx).await);
    h.fixture
        .workspace
        .update(cx, |view, _| view.mcp_test_disable());
    await_retirement(&h.fixture, cx).await;
}

#[gpui_kit::test]
async fn mcp_explicit_regrant_survives_an_old_completion_and_worker_exit(cx: &mut TestAppContext) {
    let h = Harness::new(cx);
    h.grant(0, &[ToolKind::ListSessions], "", cx).await;
    let old_identity = h.target(cx).await;
    let old = HeldWorker::attach(&h.fixture, cx);
    let revision = old.revision;
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("mcp-disable", cx);
    })
    .checked("revoke the initial grant");
    old.observe_abort();
    assert_retiring(&h.fixture, cx);
    assert_eq!(
        h.call("keelshell_list_sessions", json!({}), cx).await,
        Err(McpFailure::Disabled)
    );
    h.grant(0, &[ToolKind::ListSessions], "", cx).await;
    let replacement = h.target(cx).await;
    assert_ne!(old_identity.session_id, replacement.session_id);
    h.fixture.workspace.update(cx, |view, cx| {
        assert!(view.mcp_test_enabled());
        assert!(!view.mcp_test_workers_finished());
        view.mcp_test_replay_start_failure(revision);
        view.maintain_mcp(cx);
        assert!(view.mcp_test_enabled());
        assert!(!view.mcp_test_workers_finished());
    });
    assert_eq!(h.target(cx).await, replacement);
    old.release(&h.fixture, cx).await;
    cx.wait_for(h.fixture.window, LIMIT, |_, cx| {
        h.fixture.workspace.update(cx, |view, cx| {
            view.maintain_mcp(cx);
            view.mcp_test_workers_finished()
        })
    })
    .await;
    h.fixture.workspace.update(cx, |view, cx| {
        view.mcp_test_replay_start_failure(revision);
        view.maintain_mcp(cx);
        assert!(view.mcp_test_enabled());
        assert!(!view.mcp.window_close_idle() && !view.mcp.config_recovery_idle());
    });
    assert_eq!(h.target(cx).await, replacement);
    h.fixture
        .workspace
        .update(cx, |view, _| view.mcp_test_disable());
    await_retirement(&h.fixture, cx).await;
    assert!(h.command.requests().is_empty());
    assert_eq!(
        h.files.filesystem.transfer_writes_started(),
        h.initial_writes
    );
    assert_eq!(h.files.filesystem.mutation_requests(), h.initial_mutations);
}
