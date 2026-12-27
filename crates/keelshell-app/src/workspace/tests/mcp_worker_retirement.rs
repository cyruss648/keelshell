//! An aborted operation still owns its cleanup until the task finishes.
use super::*;
use crate::workspace::{tests::windows::open_empty, window_lifecycle::CloseIntent};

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
                    "已复制"
                } else {
                    "credentials copied"
                };
                assert!(
                    window
                        .find("mcp-status")
                        .label()
                        .is_some_and(|s| s.contains(enabled))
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
                    let top = window.find("mcp-status").bounds().origin.y;
                    window.scroll(
                        "mcp-scroll",
                        ScrollDelta::Pixels(point(px(0.), viewport.origin.y + px(8.) - top)),
                        cx,
                    );
                    window.render_frame(cx);
                }
                assert!(window.find(row).visible());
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
