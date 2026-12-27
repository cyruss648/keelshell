//! Installation is reviewed twice and consumes one specific cleanup attempt.
use super::*;
use crate::updater::UpdatePanel;

mod preflight;

fn open_installer(owner: &Fixture, cx: &mut TestAppContext) -> Entity<UpdatePanel> {
    let panel = owner
        .workspace
        .read_with(cx, |view, _| view.update_service.clone());
    panel.update(cx, |panel, cx| {
        panel.prepare_install_fixture(&owner._state_directory.0, cx)
    });
    cx.update_window(owner.window, |_, window, cx| {
        owner
            .workspace
            .update(cx, |view, cx| view.open_updates(window, cx));
    })
    .checked("present the shared update service");
    panel
}

fn click_install(owner: &Fixture, cx: &mut TestAppContext) -> uuid::Uuid {
    cx.update_window(owner.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("install-update", cx);
    })
    .checked("request an installation review from the painted stage");
    cx.run_until_parked();
    owner.workspace.read_with(cx, |view, cx| {
        assert_eq!(view.active_modal(), Some(ModalKind::WindowClose));
        assert!(!view.app_windows.read(cx).quitting);
        view.close_review
            .as_ref()
            .map(|review| review.id)
            .unwrap_or_else(|| panic!("missing installation review"))
    })
}

fn assert_retained(first: &Fixture, second: &Fixture, cx: &mut TestAppContext) {
    cx.update(|cx| {
        let shared = first.workspace.read(cx).app_windows.read(cx);
        assert!(!shared.quitting && !shared.quit_install);
        assert_eq!(shared.windows.len(), 2);
        for fixture in [first, second] {
            let view = fixture.workspace.read(cx);
            assert!(shared.window_handle(view.window_id).is_some());
            assert!(view.closing.is_none() && view.closing_intent.is_none());
            assert!(view.close_review.is_none());
        }
    });
    assert!(!crate::terminal::application_is_quitting_for_test());
}

#[gpui_kit::test]
async fn failed_install_start_releases_both_owners_without_restoring_terminal_input(
    cx: &mut TestAppContext,
) {
    let first = mount(cx, Vec::new());
    let second = open_empty(&first, cx);
    let first_panes = attach_remote_panes(&first, cx);
    let second_panes = attach_remote_panes(&second, cx);
    let panel = open_installer(&first, cx);
    let ticket = click_install(&first, cx);
    let workers = [&first_panes[1], &second_panes[1]].map(|pane| {
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        crate::terminal::spawn_owned_transport_worker(
            pane.terminal.entity_id(),
            "install-cleanup-fixture",
            stop.clone(),
            move || {
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                while !cancelled.load(Ordering::Acquire) {
                    if std::time::Instant::now() >= deadline {
                        return Err("missing fixture cancellation".into());
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                Ok(())
            },
        )
        .checked("register an owned worker for each participating window");
        let completion = crate::terminal::transport_completion_for_test(&stop)
            .unwrap_or_else(|| panic!("worker must be registered before confirmation"));
        (stop, completion)
    });
    let attempt = cx
        .update_window(first.window, |_, window, cx| {
            first.workspace.update(cx, |view, cx| {
                view.confirm_window_close(ticket, window, cx);
                view.finish_test_install_check(ticket, window, cx);
                let shared = view.app_windows.read(cx);
                assert!(shared.quitting && shared.quit_install && shared.cleaned.is_empty());
                let attempt = shared
                    .cleanup_attempt
                    .unwrap_or_else(|| panic!("install cleanup"));
                assert_eq!(shared.cleanup_attempt_for(view.window_id), Some(attempt));
                let peer = second.workspace.read(cx);
                assert_eq!(shared.cleanup_attempt_for(peer.window_id), Some(attempt));
                assert!(view.closing.is_some() && peer.closing.is_some());
                panel.read(cx).assert_install_pending(attempt);
                attempt
            })
        })
        .checked("approve both owners before processing any cleanup results");
    cx.wait_for(first.window, Duration::from_secs(5), |_, cx| {
        !first.workspace.read(cx).app_windows.read(cx).quitting
    })
    .await;
    assert_retained(&first, &second, cx);
    for (stop, completion) in workers {
        assert!(stop.load(Ordering::Acquire));
        assert_eq!(
            *completion.lock().checked("joined worker receipt"),
            Some(Ok(()))
        );
        assert!(crate::terminal::transport_completion_for_test(&stop).is_none());
    }
    cx.update(|cx| {
        panel
            .read(cx)
            .assert_install_ready(&first._state_directory.0, "first");
        for fixture in [&first, &second] {
            let view = fixture.workspace.read(cx);
            assert!(view.cleanup_unknown.is_none());
            assert!(
                view.app_windows
                    .read(cx)
                    .cleanup_attempt_for(view.window_id)
                    .is_none()
            );
        }
        for pane in first_panes.iter().chain(&second_panes) {
            assert!(!pane.terminal.read(cx).is_open());
            assert!(
                pane.terminal
                    .update(cx, |terminal, _| {
                        terminal.try_write(b"revoked".to_vec())
                    })
                    .is_err()
            );
            assert!(writes(pane).is_empty());
        }
    });

    let new_ticket = review(&second, CloseIntent::Quit, cx);
    cx.update_window(second.window, |_, window, cx| {
        second.workspace.update(cx, |view, cx| {
            // A replay from the failed attempt must not remove this owner or
            // consume the independent Quit ticket just created on the peer.
            view.finish_window_cleanup_for_attempt(Some(attempt), Ok(Vec::new()), window, cx);
            assert_eq!(
                view.close_review.as_ref().map(|review| review.id),
                Some(new_ticket)
            );
            view.cancel_window_close(window, cx);
        });
    })
    .checked("retain a fresh ordinary Quit review after a stale completion");
    let fresh = click_install(&first, cx);
    assert_ne!(ticket, fresh);
    cx.update_window(first.window, |_, window, cx| {
        first.workspace.update(cx, |view, cx| {
            view.confirm_window_close(ticket, window, cx);
            assert_eq!(
                view.close_review.as_ref().map(|review| review.id),
                Some(fresh)
            );
            view.cancel_window_close(window, cx);
        });
    })
    .checked("retry only with new consent");
    assert_retained(&first, &second, cx);
}

fn dismiss_unknown(owner: &Fixture, escape: bool, cx: &mut TestAppContext) -> uuid::Uuid {
    let hidden = cx
        .update_window(owner.window, |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("window-close-unknown-card").visible());
            let ticket = owner
                .workspace
                .read(cx)
                .cleanup_unknown_ticket()
                .unwrap_or_else(|| panic!("visible acknowledgement ticket"));
            if escape {
                owner
                    .workspace
                    .read(cx)
                    .modal_focus
                    .clone()
                    .focus(window, cx);
                window.press("escape", cx);
            } else {
                window.click("window-close-cancel", cx);
            }
            ticket
        })
        .checked("dismiss the cleanup prompt without acknowledging it");
    cx.run_until_parked();
    cx.update_window(owner.window, |_, window, cx| {
        owner.workspace.update(cx, |view, cx| {
            assert!(view.cleanup_unknown.is_some());
            assert!(view.cleanup_unknown_ticket().is_none());
            assert_ne!(view.active_modal(), Some(ModalKind::WindowClose));
            view.retry_unknown_window_cleanup(hidden, window, cx);
            assert!(view.cleanup_unknown.is_some() && view.cleanup_unknown_ticket().is_none());
            assert!(view.close_review.is_none() && view.closing.is_none());
        });
    })
    .checked("a dismissed acknowledgement cannot be replayed");
    hidden
}

fn redisplay_unknown(owner: &Fixture, hidden: uuid::Uuid, cx: &mut TestAppContext) {
    cx.update_window(owner.window, |_, window, cx| {
        owner.workspace.update(cx, |view, cx| {
            // Requesting a different scope must only redisplay the unknown
            // result. The original intent survives, with a fresh ticket.
            view.request_window_close(CloseIntent::Quit, window, cx);
            let current = view
                .cleanup_unknown_ticket()
                .unwrap_or_else(|| panic!("reopened acknowledgement"));
            assert_ne!(current, hidden);
            view.retry_unknown_window_cleanup(hidden, window, cx);
            assert_eq!(view.cleanup_unknown_ticket(), Some(current));
            assert!(view.close_review.is_none() && view.closing.is_none());
            assert!(!view.app_windows.read(cx).quitting);
        });
        window.render_frame(cx);
        assert!(window.find("window-close-unknown-card").visible());
    })
    .checked("redisplay the unresolved result without increasing its scope");
}

fn unknown_window_close(owner: &Fixture, cx: &mut TestAppContext) {
    cx.update_window(owner.window, |_, window, cx| {
        owner.workspace.update(cx, |view, cx| {
            view.closing = Some(Message::new("fixture cleanup", "fixture cleanup"));
            view.closing_intent = Some(CloseIntent::Window);
            view.finish_window_cleanup(Err("fixture worker did not report".into()), window, cx);
        });
    })
    .checked("inject an unknown individual-window cleanup");
}

#[gpui_kit::test]
fn unknown_install_cleanup_returns_stage_but_waits_for_acknowledgement(cx: &mut TestAppContext) {
    let first = mount(cx, Vec::new());
    let second = open_empty(&first, cx);
    let panel = open_installer(&first, cx);
    let ticket = click_install(&first, cx);
    cx.update_window(first.window, |_, window, cx| {
        first.workspace.update(cx, |view, cx| {
            view.confirm_window_close(ticket, window, cx);
            view.finish_test_install_check(ticket, window, cx);
            let attempt = view
                .app_windows
                .read(cx)
                .cleanup_attempt
                .unwrap_or_else(|| panic!("install cleanup"));
            panel.read(cx).assert_install_pending(attempt);
            // Inject the unknown result before the queued callbacks can run.
            // The peer's actual late callback must retain both owners.
            view.finish_window_cleanup_for_attempt(
                Some(attempt),
                Err("fixture cleanup unconfirmed".into()),
                window,
                cx,
            );
            assert!(view.cleanup_unknown.is_some());
            assert!(!view.app_windows.read(cx).quitting);
            panel
                .read(cx)
                .assert_install_ready(&first._state_directory.0, "first");
        });
    })
    .checked("abort exactly the reviewed installation");
    cx.run_until_parked();
    assert_retained(&first, &second, cx);
    let hidden = dismiss_unknown(&first, false, cx);
    cx.update_window(second.window, |_, window, cx| {
        second.workspace.update(cx, |view, cx| {
            view.request_window_close(CloseIntent::Quit, window, cx);
            assert!(view.close_review.is_none());
        });
    })
    .checked("the peer cannot bypass an unknown result");
    redisplay_unknown(&first, hidden, cx);
    cx.update_window(first.window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("window-close-unknown-card").visible());
        window.click("window-close-recover", cx);
    })
    .checked("acknowledge the unknown result without authorizing a retry");
    cx.run_until_parked();
    assert_retained(&first, &second, cx);
    cx.update(|cx| {
        assert!(first.workspace.read(cx).cleanup_unknown.is_none());
        panel
            .read(cx)
            .assert_install_ready(&first._state_directory.0, "first");
    });
    assert_ne!(ticket, click_install(&first, cx));
}

#[gpui_kit::test]
fn automatic_replacement_after_install_click_requires_a_new_two_window_review(
    cx: &mut TestAppContext,
) {
    let first = mount(cx, Vec::new());
    let second = open_empty(&first, cx);
    let panes = attach_remote_panes(&second, cx);
    let panel = open_installer(&first, cx);
    let ticket = click_install(&first, cx);
    panel.update(cx, |panel, cx| {
        panel.replace_install_fixture(&first._state_directory.0, cx)
    });
    cx.update_window(first.window, |_, window, cx| {
        first.workspace.update(cx, |view, cx| {
            view.confirm_window_close(ticket, window, cx);
            assert!(view.app_windows.read(cx).cleanup_attempt.is_none());
        });
        panel
            .read(cx)
            .assert_install_ready(&first._state_directory.0, "replacement");
        window.render_frame(cx);
        let status = window.find("update-status");
        assert!(status.visible());
        assert!(
            status
                .label()
                .is_some_and(|label| label.contains("安装目标或更新窗口已变化"))
        );
        panes[0]
            .terminal
            .update(cx, |terminal, _| terminal.try_write(b"unchanged".to_vec()))
            .checked("stale authorization leaves the other owner's input live");
    })
    .checked("reject the old ticket before revoking authority");
    assert_eq!(writes(&panes[0]), b"unchanged");
    assert_retained(&first, &second, cx);
    assert_ne!(ticket, click_install(&first, cx));
}

#[gpui_kit::test]
fn update_panel_explains_a_busy_peer_and_a_stale_window_review(cx: &mut TestAppContext) {
    let owner = mount(cx, Vec::new());
    let peer = open_empty(&owner, cx);
    let panel = open_installer(&owner, cx);
    peer.workspace.update(cx, |peer, _| peer.saving = true);
    cx.update_window(owner.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("install-update", cx);
    })
    .checked("request installation while a peer is saving");
    cx.run_until_parked();
    cx.update_window(owner.window, |_, window, cx| {
        window.render_frame(cx);
        let status = window.find("update-status");
        assert!(status.visible());
        assert!(
            status
                .label()
                .is_some_and(|label| label.contains("配置保存"))
        );
        assert!(owner.workspace.read(cx).close_review.is_none());
    })
    .checked("the visible update panel explains the blocker");
    peer.workspace.update(cx, |peer, _| peer.saving = false);
    let ticket = click_install(&owner, cx);
    peer.workspace.update(cx, |peer, _| peer.saving = true);
    cx.update_window(owner.window, |_, window, cx| {
        owner.workspace.update(cx, |view, cx| {
            view.confirm_window_close(ticket, window, cx);
            assert!(view.close_review.is_none());
            assert!(view.app_windows.read(cx).cleanup_attempt.is_none());
        });
        window.render_frame(cx);
        let status = window.find("update-status");
        assert!(status.visible());
        assert!(
            status
                .label()
                .is_some_and(|label| label.contains("关闭审核已过期"))
        );
        panel
            .read(cx)
            .assert_install_ready(&owner._state_directory.0, "first");
    })
    .checked("the visible update panel explains a superseded close review");
}

#[gpui_kit::test]
fn escape_keeps_unknown_cleanup_blocking_peer_install_and_preserves_local_scope(
    cx: &mut TestAppContext,
) {
    let first = mount(cx, Vec::new());
    let second = open_empty(&first, cx);
    let panel = open_installer(&second, cx);
    let stale_quit = review(&second, CloseIntent::Quit, cx);
    unknown_window_close(&first, cx);
    // The peer must immediately retire its aggregate ticket, before either
    // window dismisses or acknowledges the individual cleanup result.
    second
        .workspace
        .read_with(cx, |view, _| assert!(view.close_review.is_none()));
    let hidden = dismiss_unknown(&first, true, cx);
    cx.update_window(second.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("install-update", cx);
    })
    .checked("request installation from the other window while cleanup is hidden");
    cx.run_until_parked();
    assert_retained(&first, &second, cx);
    cx.update(|cx| {
        let owner = first.workspace.read(cx);
        assert!(owner.cleanup_unknown.is_some() && owner.cleanup_unknown_ticket().is_none());
        panel
            .read(cx)
            .assert_install_ready(&second._state_directory.0, "first");
    });

    redisplay_unknown(&first, hidden, cx);
    cx.update_window(first.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("window-close-recover", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("window-close-scope-card").label(),
            Some("关闭工作区窗口")
        );
        let view = first.workspace.read(cx);
        assert!(view.cleanup_unknown.is_none() && view.close_review.is_some());
        assert!(view.closing.is_none() && !view.app_windows.read(cx).quitting);
        window.click("window-close-cancel", cx);
    })
    .checked("acknowledgement only proposes the original local close, without executing it");
    assert_retained(&first, &second, cx);
    let fresh = click_install(&second, cx);
    cx.update_window(second.window, |_, window, cx| {
        second.workspace.update(cx, |view, cx| {
            view.confirm_window_close(stale_quit, window, cx);
            assert_eq!(
                view.close_review.as_ref().map(|review| review.id),
                Some(fresh)
            );
            assert!(!view.app_windows.read(cx).quitting);
        });
    })
    .checked("an earlier Quit ticket cannot consume the new installation review");
}

#[gpui_kit::test]
fn hidden_cleanup_blocks_single_window_recovery_until_acknowledgement(cx: &mut TestAppContext) {
    let owner = mount(cx, Vec::new());
    owner.workspace.read_with(cx, |view, cx| {
        assert!(view.window_maintenance_idle(cx) && view.profile_sync_maintenance_idle(cx));
    });
    unknown_window_close(&owner, cx);
    let hidden = dismiss_unknown(&owner, false, cx);
    cx.update_window(owner.window, |_, window, cx| {
        owner.workspace.update(cx, |view, cx| {
            assert!(view.active_modal().is_none());
            assert!(!view.window_maintenance_idle(cx) && !view.profile_sync_maintenance_idle(cx));
            view.open_configuration_recovery(window, cx);
            assert!(view.configuration_recovery.is_none());
        });
    })
    .checked("a hidden unresolved result still blocks maintenance in an otherwise idle window");

    redisplay_unknown(&owner, hidden, cx);
    cx.update_window(owner.window, |_, window, cx| {
        owner.workspace.update(cx, |view, cx| {
            let visible = view
                .cleanup_unknown_ticket()
                .unwrap_or_else(|| panic!("reopened ticket"));
            view.retry_unknown_window_cleanup(visible, window, cx);
            assert!(view.cleanup_unknown.is_none() && view.close_review.is_some());
            view.cancel_window_close(window, cx);
            assert!(view.window_maintenance_idle(cx) && view.profile_sync_maintenance_idle(cx));
            view.open_configuration_recovery(window, cx);
            assert!(view.configuration_recovery.is_some());
        });
    })
    .checked("explicit acknowledgement and cancelling the new review release maintenance");
}

// Keep confirmation and all injected receipts in a single foreground turn.
// The real cleanup callbacks are drained afterwards as additional replays.
fn ordered_install_cleanup(
    cx: &mut TestAppContext,
    exercise: impl FnOnce(&Fixture, &Fixture, uuid::Uuid, &mut gpui_kit::App),
) {
    let owner = mount(cx, Vec::new());
    let peer = open_empty(&owner, cx);
    let panel = open_installer(&owner, cx);
    let ticket = click_install(&owner, cx);
    let attempt = cx.update(|cx| {
        let attempt = owner
            .window
            .update(cx, |_, window, cx| {
                owner.workspace.update(cx, |view, cx| {
                    view.confirm_window_close(ticket, window, cx);
                    view.finish_test_install_check(ticket, window, cx);
                    let group = view.app_windows.read(cx);
                    let attempt = group
                        .cleanup_attempt
                        .unwrap_or_else(|| panic!("install attempt"));
                    assert!(group.quitting && group.quit_install && group.cleaned.is_empty());
                    assert_eq!(group.cleanup_attempt_for(view.window_id), Some(attempt));
                    assert_eq!(
                        group.cleanup_attempt_for(peer.workspace.read(cx).window_id),
                        Some(attempt)
                    );
                    panel.read(cx).assert_install_pending(attempt);
                    attempt
                })
            })
            .checked("start the reviewed install before delivering receipts");
        exercise(&owner, &peer, attempt, cx);
        attempt
    });
    cx.run_until_parked();
    assert_retained(&owner, &peer, cx);
    cx.update(|cx| {
        assert!(owner.workspace.read(cx).cleanup_unknown.is_none());
        assert!(peer.workspace.read(cx).cleanup_unknown.is_none());
        panel
            .read(cx)
            .assert_install_ready(&owner._state_directory.0, "first");
    });
    let fresh = click_install(&owner, cx);
    assert_ne!(ticket, fresh);
    cx.update(|cx| {
        replay_cleanup(&owner, attempt, cx);
        replay_cleanup(&peer, attempt, cx);
        let view = owner.workspace.read(cx);
        assert_eq!(
            view.close_review.as_ref().map(|review| review.id),
            Some(fresh)
        );
        assert!(!view.app_windows.read(cx).quitting);
        assert!(
            view.cleanup_unknown.is_none() && peer.workspace.read(cx).cleanup_unknown.is_none()
        );
    });
}

fn deliver_cleanup(
    owner: &Fixture,
    attempt: uuid::Uuid,
    result: Result<Vec<String>, String>,
    cx: &mut gpui_kit::App,
) {
    owner
        .window
        .update(cx, |_, window, cx| {
            owner.workspace.update(cx, |view, cx| {
                view.finish_window_cleanup_for_attempt(Some(attempt), result, window, cx);
            });
        })
        .checked("deliver an exact window cleanup receipt");
}

fn acknowledge_install_cleanup(owner: &Fixture, ticket: uuid::Uuid, cx: &mut gpui_kit::App) {
    owner
        .window
        .update(cx, |_, window, cx| {
            owner.workspace.update(cx, |view, cx| {
                assert_eq!(view.cleanup_unknown_ticket(), Some(ticket));
                view.retry_unknown_window_cleanup(ticket, window, cx);
                assert!(view.cleanup_unknown.is_none() && view.close_review.is_none());
                assert!(view.closing.is_none() && view.closing_intent.is_none());
            });
        })
        .checked("acknowledge one owner without retrying installation");
}

fn replay_cleanup(owner: &Fixture, attempt: uuid::Uuid, cx: &mut gpui_kit::App) {
    deliver_cleanup(owner, attempt, Ok(Vec::new()), cx);
    deliver_cleanup(owner, attempt, Err("duplicate completion".into()), cx);
}

#[gpui_kit::test]
fn installation_abort_waits_for_a_peer_and_keeps_its_late_failure_distinct(
    cx: &mut TestAppContext,
) {
    ordered_install_cleanup(cx, |owner, peer, attempt, cx| {
        deliver_cleanup(owner, attempt, Err("owner cleanup failed".into()), cx);
        let first = owner
            .workspace
            .read(cx)
            .cleanup_unknown_ticket()
            .unwrap_or_else(|| panic!("owner needs acknowledgement"));
        peer.window
            .update(cx, |_, window, cx| {
                peer.workspace.update(cx, |view, cx| {
                    assert!(
                        view.closing.is_some() && view.closing_intent == Some(CloseIntent::Install)
                    );
                    view.request_window_close(CloseIntent::Window, window, cx);
                    assert!(view.close_review.is_none() && view.closing.is_some());
                    assert_eq!(
                        view.app_windows
                            .read(cx)
                            .cleanup_attempt_for(view.window_id),
                        Some(attempt)
                    );
                });
            })
            .checked("a peer still cleaning up cannot start an individual close");
        acknowledge_install_cleanup(owner, first, cx);
        owner
            .window
            .update(cx, |_, window, cx| {
                owner.workspace.update(cx, |view, cx| {
                    let panel = view.update_service.clone();
                    panel
                        .read(cx)
                        .assert_install_ready(&owner._state_directory.0, "first");
                    let retry = panel
                        .update(cx, |panel, cx| panel.pending_review_fixture(window, cx))
                        .unwrap_or_else(|| panic!("fresh package review"));
                    assert!(retry.matches(panel.read(cx), window, panel.entity_id()));
                    view.request_install_close(&retry, window, cx);
                    assert!(view.close_review.is_none() && view.closing.is_none());
                    let group = view.app_windows.read(cx);
                    let other = peer.workspace.read(cx);
                    assert!(!group.quitting && !group.quit_install && other.closing.is_some());
                    assert_eq!(group.cleanup_attempt_for(other.window_id), Some(attempt));
                });
            })
            .checked("the new package ticket must not supersede an outstanding cleanup");

        deliver_cleanup(peer, attempt, Err("late peer cleanup failed".into()), cx);
        let second = peer
            .workspace
            .read(cx)
            .cleanup_unknown_ticket()
            .unwrap_or_else(|| panic!("the late error needs its own acknowledgement"));
        assert_ne!(first, second);
        replay_cleanup(owner, attempt, cx);
        replay_cleanup(peer, attempt, cx);
        assert!(owner.workspace.read(cx).cleanup_unknown.is_none());
        peer.window
            .update(cx, |_, window, cx| {
                peer.workspace.update(cx, |view, cx| {
                    view.retry_unknown_window_cleanup(first, window, cx);
                    assert_eq!(view.cleanup_unknown_ticket(), Some(second));
                });
            })
            .checked("the first acknowledgement cannot release the second owner");
        acknowledge_install_cleanup(peer, second, cx);
        replay_cleanup(peer, attempt, cx);
    });
}

#[gpui_kit::test]
fn installation_abort_releases_a_peer_that_already_finished_cleanup(cx: &mut TestAppContext) {
    ordered_install_cleanup(cx, |owner, peer, attempt, cx| {
        deliver_cleanup(peer, attempt, Ok(Vec::new()), cx);
        deliver_cleanup(peer, attempt, Err("duplicate failure".into()), cx);
        {
            let view = peer.workspace.read(cx);
            let group = view.app_windows.read(cx);
            assert!(
                group.quitting && group.quit_install && group.cleaned.contains(&view.window_id)
            );
            assert!(view.closing.is_some() && view.cleanup_unknown.is_none());
            view.update_service.read(cx).assert_install_pending(attempt);
        }

        deliver_cleanup(owner, attempt, Err("owner cleanup failed".into()), cx);
        let unknown = owner
            .workspace
            .read(cx)
            .cleanup_unknown_ticket()
            .unwrap_or_else(|| panic!("owner needs acknowledgement"));
        let review = peer
            .window
            .update(cx, |_, window, cx| {
                peer.workspace.update(cx, |view, cx| {
                    assert!(view.closing.is_none() && view.closing_intent.is_none());
                    assert!(view.cleanup_unknown.is_none());
                    view.request_window_close(CloseIntent::Window, window, cx);
                    view.close_review
                        .as_ref()
                        .map(|review| review.id)
                        .unwrap_or_else(|| panic!("the completed peer can review its own close"))
                })
            })
            .checked("release the already cleaned window");
        replay_cleanup(peer, attempt, cx);
        replay_cleanup(owner, attempt, cx);
        peer.window
            .update(cx, |_, window, cx| {
                peer.workspace.update(cx, |view, cx| {
                    assert_eq!(
                        view.close_review.as_ref().map(|review| review.id),
                        Some(review)
                    );
                    assert!(view.cleanup_unknown.is_none());
                    view.cancel_window_close(window, cx);
                });
            })
            .checked("old receipts cannot retire an independent local review");
        acknowledge_install_cleanup(owner, unknown, cx);
    });
}

#[gpui_kit::test]
fn confirmation_shows_the_original_archive_and_action_in_both_languages(cx: &mut TestAppContext) {
    use sha2::{Digest, Sha256};
    let owner = mount(cx, Vec::new());
    let peer = open_empty(&owner, cx);
    let panel = open_installer(&owner, cx);
    let ticket = click_install(&owner, cx);
    let expected: String = Sha256::digest(b"first")
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    panel.update(cx, |panel, cx| {
        panel.replace_install_fixture(&owner._state_directory.0, cx)
    });
    for (language, action) in [
        (Language::ZhCn, "确认安装并重启"),
        (Language::En, "Install and restart"),
    ] {
        cx.update_window(owner.window, |_, window, cx| {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            let package = window.find("window-close-install-package");
            assert!(package.visible());
            let label = package.label().checked_option("reviewed package identity");
            assert!(label.starts_with("KeelShell v99.0.0 · "));
            assert!(label.contains(std::env::consts::ARCH));
            assert!(label.ends_with(&expected));
            let confirm = window.find("window-close-confirm");
            assert!(confirm.visible());
            assert_eq!(confirm.label(), Some(action));
            assert_eq!(
                owner
                    .workspace
                    .read(cx)
                    .close_review
                    .as_ref()
                    .map(|review| review.id),
                Some(ticket)
            );
        })
        .checked("the visible review still identifies the originally displayed archive");
    }
    cx.update_window(owner.window, |_, window, cx| {
        window.click("window-close-cancel", cx);
        i18n::set_language(Language::ZhCn, cx);
    })
    .checked("cancelling retains the replacement and the peer");
    assert_retained(&owner, &peer, cx);
    panel.read_with(cx, |panel, _| {
        panel.assert_install_ready(&owner._state_directory.0, "replacement")
    });
}
