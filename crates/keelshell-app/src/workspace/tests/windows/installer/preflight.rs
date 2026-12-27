//! Drive the production close ticket and the GPUI background preflight.
//! The peer terminals use bounded in-memory transports.

use super::*;

const DRAFT: &str = "retained preflight draft";

struct Review {
    owner: Fixture,
    peer: Fixture,
    panes: Vec<RemotePane>,
    panel: Entity<UpdatePanel>,
    ticket: uuid::Uuid,
}

impl Review {
    fn start(cx: &mut TestAppContext) -> Self {
        let owner = mount(cx, Vec::new());
        let peer = open_empty(&owner, cx);
        let panes = attach_remote_panes(&peer, cx);
        cx.update_window(peer.window, |_, window, cx| {
            peer.workspace.update(cx, |view, cx| {
                view.command
                    .update(cx, |draft, cx| draft.set_value(DRAFT, window, cx));
            });
        })
        .checked("seed an unsent peer draft before taking the close snapshot");
        cx.run_until_parked();
        let panel = open_installer(&owner, cx);
        let ticket = click_install(&owner, cx);
        Self {
            owner,
            peer,
            panes,
            panel,
            ticket,
        }
    }

    fn assert_no_attempt(&self, owner: &Workspace, cx: &gpui_kit::App) {
        let group = owner.app_windows.read(cx);
        assert!(!group.quitting && !group.quit_install);
        assert!(group.cleanup_attempt.is_none() && group.cleaned.is_empty());
        for view in [owner, self.peer.workspace.read(cx)] {
            assert!(group.cleanup_attempt_for(view.window_id).is_none());
            assert!(view.closing.is_none() && view.closing_intent.is_none());
            assert!(view.cleanup_unknown.is_none());
        }
    }

    fn confirm_then(
        &self,
        cx: &mut TestAppContext,
        action: impl FnOnce(&mut Workspace, &mut gpui_kit::Window, &mut gpui_kit::Context<Workspace>),
    ) {
        cx.update_window(self.owner.window, |_, window, cx| {
            self.owner.workspace.update(cx, |view, cx| {
                view.confirm_window_close(self.ticket, window, cx);
                assert_eq!(
                    view.close_review.as_ref().map(|review| review.id),
                    Some(self.ticket)
                );
                assert_eq!(view.active_modal(), Some(ModalKind::WindowClose));
                self.assert_no_attempt(view, cx);
                // The background task cannot deliver into this borrowed
                // workspace until the rest of this foreground turn finishes.
                action(view, window, cx);
                self.assert_no_attempt(view, cx);
            });
        })
        .checked("confirm a reviewed installation without prematurely starting cleanup");
    }

    async fn wait_for_refusal(&self, expected: &str, cx: &mut TestAppContext) {
        cx.wait_for(self.owner.window, Duration::from_secs(5), |_, cx| {
            let owner = self.owner.workspace.read(cx);
            owner.close_review.is_none() && owner.active_modal() == Some(ModalKind::Updates)
        })
        .await;
        cx.run_until_parked();
        cx.update_window(self.owner.window, |_, window, cx| {
            window.render_frame(cx);
            let status = window.find("update-status");
            assert!(status.visible());
            assert!(status.label().is_some_and(|label| label.contains(expected)));
        })
        .checked("the update panel explains why the background review stopped");
        self.assert_preserved(cx);
    }

    async fn require_new_review(&self, cx: &mut TestAppContext) {
        self.wait_for_refusal("关闭审核已过期", cx).await;
        self.panel.read_with(cx, |panel, _| {
            panel.assert_install_ready(&self.owner._state_directory.0, "first")
        });
        assert_ne!(self.ticket, click_install(&self.owner, cx));
        self.owner.workspace.read_with(cx, |owner, cx| {
            self.assert_no_attempt(owner, cx);
            assert!(self.peer.workspace.read(cx).window_maintenance_idle(cx));
        });
    }

    fn assert_preserved(&self, cx: &mut TestAppContext) {
        assert_retained(&self.owner, &self.peer, cx);
        cx.update(|cx| {
            let owner = self.owner.workspace.read(cx);
            self.assert_no_attempt(owner, cx);
            assert_eq!(owner.active_modal(), Some(ModalKind::Updates));
            assert_eq!(
                self.peer
                    .workspace
                    .read(cx)
                    .command
                    .read(cx)
                    .value()
                    .as_str(),
                DRAFT
            );
            assert_eq!(self.panes.len(), 2);
            for pane in &self.panes {
                assert!(writes(pane).is_empty());
                assert!(pane.terminal.read(cx).is_open());
                pane.terminal
                    .update(cx, |terminal, _| terminal.try_write(b"still-live".to_vec()))
                    .checked("preflight failure must leave the peer's input authority intact");
                assert_eq!(writes(pane), b"still-live");
            }
        });
    }
}

#[gpui_kit::test]
async fn replaced_manifest_at_the_reviewed_path_is_rejected_before_window_cleanup(
    cx: &mut TestAppContext,
) {
    let review = Review::start(cx);
    let path = review
        .owner
        ._state_directory
        .0
        .join("first/payload/package-manifest.json");
    let original = std::fs::read(&path).checked("read the reviewed fixture manifest");
    let mut changed = original.clone();
    changed
        .iter_mut()
        .find(|byte| byte.is_ascii_lowercase())
        .checked_option("the manifest has an ASCII field")
        .make_ascii_uppercase();
    assert_ne!(changed, original);
    assert_eq!(changed.len(), original.len());
    std::fs::write(&path, &changed).checked("alter only the bytes at the approved manifest path");
    review.confirm_then(cx, |_, _, _| {});
    review.wait_for_refusal("重新下载", cx).await;
    assert_eq!(
        std::fs::read(path).checked("an unapproved stage must not be destroyed by preflight"),
        changed
    );
}

#[gpui_kit::test]
fn cancelling_preflight_before_foreground_delivery_cannot_consume_a_fresh_ticket(
    cx: &mut TestAppContext,
) {
    let review = Review::start(cx);
    review.confirm_then(cx, |owner, window, cx| {
        owner.cancel_window_close(window, cx);
        assert!(owner.close_review.is_none());
        assert_eq!(owner.active_modal(), Some(ModalKind::Updates));
    });
    // Drain the production GPUI background executor and its foreground
    // continuation. Merely observing an empty review after Cancel is too early.
    cx.run_until_parked();
    review.assert_preserved(cx);
    review.panel.read_with(cx, |panel, _| {
        panel.assert_install_ready(&review.owner._state_directory.0, "first")
    });
    let fresh = click_install(&review.owner, cx);
    assert_ne!(review.ticket, fresh);
    cx.update_window(review.owner.window, |_, window, cx| {
        review.owner.workspace.update(cx, |owner, cx| {
            owner.confirm_window_close(review.ticket, window, cx);
            assert_eq!(
                owner.close_review.as_ref().map(|review| review.id),
                Some(fresh)
            );
            review.assert_no_attempt(owner, cx);
            owner.cancel_window_close(window, cx);
        });
    })
    .checked("an explicitly cancelled ticket cannot authorize or dismiss the new review");
    cx.run_until_parked();
    assert_retained(&review.owner, &review.peer, cx);
}

#[gpui_kit::test]
async fn peer_save_starting_after_confirmation_blocks_the_background_install_result(
    cx: &mut TestAppContext,
) {
    let review = Review::start(cx);
    review.confirm_then(cx, |_, _, cx| {
        review
            .peer
            .workspace
            .update(cx, |peer, _| peer.saving = true);
    });
    review.wait_for_refusal("关闭审核已过期", cx).await;
    review.peer.workspace.update(cx, |peer, _| {
        assert!(peer.saving);
        peer.saving = false;
    });
    review.panel.read_with(cx, |panel, _| {
        panel.assert_install_ready(&review.owner._state_directory.0, "first")
    });
    assert_ne!(review.ticket, click_install(&review.owner, cx));
}

#[gpui_kit::test]
async fn peer_cli_probe_finished_before_preflight_delivery_requires_new_install_review(
    cx: &mut TestAppContext,
) {
    use std::task::{Context as TaskContext, Waker};

    let review = Review::start(cx);
    review.confirm_then(cx, |_, _, cx| {
        let peer = review.peer.workspace.read(cx);
        let tasks = &peer.assistant.read(cx).ai_tasks;
        assert!(peer.window_maintenance_idle(cx));
        assert_eq!(tasks.pending(), 0);
        // Exercise the shared probe guard to completion without starting a CLI.
        let mut probe = std::pin::pin!(tasks.track(std::future::ready(())));
        assert_eq!(tasks.pending(), 1);
        assert!(!peer.window_maintenance_idle(cx));
        let mut context = TaskContext::from_waker(Waker::noop());
        assert!(probe.as_mut().poll(&mut context).is_ready());
        assert_eq!(tasks.pending(), 0);
        assert!(peer.window_maintenance_idle(cx));
    });
    review.require_new_review(cx).await;
}

#[gpui_kit::test]
async fn peer_mcp_revocation_finished_before_preflight_delivery_requires_new_install_review(
    cx: &mut TestAppContext,
) {
    let review = Review::start(cx);
    review.confirm_then(cx, |_, _, cx| {
        review.peer.workspace.update(cx, |peer, cx| {
            assert!(peer.window_maintenance_idle(cx) && peer.mcp.window_close_idle());
            let original = peer.mcp.status.clone();
            // Model a pending grant without SSH or a listener. The production
            // stop invalidates its revision in this same foreground turn.
            peer.mcp.busy = true;
            assert!(!peer.mcp.window_close_idle());
            peer.mcp_test_disable();
            assert!(!peer.mcp.busy && !peer.mcp_test_enabled());
            assert!(peer.mcp_test_workers_finished() && peer.mcp_test_transport_idle());
            peer.mcp.status = original;
            assert!(peer.window_maintenance_idle(cx) && peer.mcp.window_close_idle());
        });
    });
    review.require_new_review(cx).await;
}

#[gpui_kit::test]
async fn replacement_after_confirmation_keeps_the_new_download_and_retires_the_old_result(
    cx: &mut TestAppContext,
) {
    let review = Review::start(cx);
    review.confirm_then(cx, |_, _, cx| {
        review.panel.update(cx, |panel, cx| {
            panel.replace_install_fixture(&review.owner._state_directory.0, cx)
        });
    });
    review
        .wait_for_refusal("安装目标或更新窗口已变化", cx)
        .await;
    review.panel.read_with(cx, |panel, _| {
        panel.assert_install_ready(&review.owner._state_directory.0, "replacement")
    });
    assert_ne!(review.ticket, click_install(&review.owner, cx));
}

#[gpui_kit::test]
async fn root_recovery_instructions_stop_preflight_before_disconnect(cx: &mut TestAppContext) {
    let review = Review::start(cx);
    let note = review
        .owner
        ._state_directory
        .0
        .join("first/recovery-required.txt");
    std::fs::write(&note, b"retain backup").checked("existing recovery note");
    review.confirm_then(cx, |_, _, _| {});
    review.wait_for_refusal("重新下载", cx).await;
    assert_eq!(
        std::fs::read(note).checked("read recovery note"),
        b"retain backup"
    );
}

#[gpui_kit::test]
async fn real_preflight_completion_drives_cleanup_and_returns_after_helper_refusal(
    cx: &mut TestAppContext,
) {
    let review = Review::start(cx);
    cx.update_window(review.owner.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("window-close-confirm", cx);
    })
    .checked("submit the visible final confirmation");
    // No injected callback. The stage and installation are valid fixtures.
    // The launcher must then refuse to substitute a different running image.
    cx.wait_for(review.owner.window, Duration::from_secs(5), |_, cx| {
        let owner = review.owner.workspace.read(cx);
        owner.close_review.is_none()
            && owner.active_modal() == Some(ModalKind::Updates)
            && !owner.app_windows.read(cx).quitting
            && review
                .panes
                .iter()
                .all(|pane| !pane.terminal.read(cx).is_open())
    })
    .await;
    assert_retained(&review.owner, &review.peer, cx);
    cx.update_window(review.owner.window, |_, window, cx| {
        window.render_frame(cx);
        let status = window.find("update-status");
        assert!(status.visible());
        assert!(
            status
                .label()
                .is_some_and(|label| label.contains("原安装未被替换"))
        );
        let owner = review.owner.workspace.read(cx);
        assert!(owner.app_windows.read(cx).cleanup_attempts.is_empty());
        for pane in &review.panes {
            assert!(writes(pane).is_empty());
        }
        review
            .panel
            .read(cx)
            .assert_install_ready(&review.owner._state_directory.0, "first");
    })
    .checked("the update owner explains the failed launch after real worker completion");
    assert_ne!(click_install(&review.owner, cx), review.ticket);
}
