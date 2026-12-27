//! Staged fixtures for the two-window installation review tests.
use super::super::{
    InFlight, PanelState, RequestOrigin, StageCleanup, StagedUpdate, UpdatePanel, hex_digest,
    worker,
};
use super::test_release;
use gpui_kit::{AnyWindowHandle, AppContext, Context, Entity, TestAppContext, WindowOptions};
use keelshell_core::UpdatePreferences;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

// An inert, packaged layout exercises every preflight. The launcher
// separately requires the actual running image and can never spawn this one.
fn target() -> String {
    super::super::target_triple().expect("test platform")
}

fn fixture_release(name: &str) -> super::super::ReleaseInfo {
    let mut release = test_release(&target());
    release.archive_size = name.len() as u64;
    release
}

impl UpdatePanel {
    pub(crate) fn pending_review_fixture(
        &self,
        window: &gpui_kit::Window,
        cx: &Context<Self>,
    ) -> Option<super::super::InstallReview> {
        self.install_review(window, cx)
    }

    fn installer_fixture(&self, parent: &Path, name: &str) -> StagedUpdate {
        let root = parent.join(name);
        fs::create_dir(&root).expect("owned test stage");
        let archive = root.join("fixture.zip");
        fs::write(&archive, name).expect("owned archive marker");
        let (_temporary, payload_src, platform, _) = super::companion_payload();
        assert_eq!(platform, target());
        let payload = root.join("payload");
        fs::rename(payload_src, &payload).expect("isolated fixture payload");
        let release = fixture_release(name);
        let plan = super::super::validate_payload(&payload, &release).expect("verified fixture");
        StagedUpdate {
            release,
            digest: hex_digest(&Sha256::digest(name.as_bytes())),
            manifest_digest: plan.manifest_digest,
            archive,
            payload,
            cleanup: Some(
                StageCleanup::fixture(root, self.runtime.handle().clone()).expect("owned stage"),
            ),
        }
    }

    pub(crate) fn prepare_install_fixture(&mut self, parent: &Path, cx: &mut Context<Self>) {
        assert!(self.request.is_none() && self.release_endpoint.is_none());
        self.current_target = Some(target());
        let exe = parent.join("installed").join(
            super::super::packaged_binary_path(super::super::platform_name()).expect("app layout"),
        );
        fs::create_dir_all(exe.parent().expect("parent")).expect("install root");
        fs::write(&exe, b"inert original executable").expect("original fixture");
        self.installation_fixture = Some(exe);
        self.state = PanelState::Ready(self.installer_fixture(parent, "first"));
        cx.notify();
    }

    pub(crate) fn replace_install_fixture(&mut self, parent: &Path, cx: &mut Context<Self>) {
        self.assert_install_ready(parent, "first");
        let replacement = self.installer_fixture(parent, "replacement");
        self.retain_ready();
        let identity = self.identity(target(), Some(replacement.release.clone()));
        // Deliver an automatic completion through the production ownership
        // checks without scheduling a release check or a network download.
        let cancelled = Arc::new(AtomicBool::new(false));
        let (owner, completion) = worker::spawn(
            &self.runtime,
            cx.background_executor().clone(),
            cancelled.clone(),
            std::future::pending::<()>(),
        );
        drop(completion);
        self.request = Some(InFlight {
            identity: identity.clone(),
            origin: RequestOrigin::Automatic,
            _worker: owner,
        });
        self.state = PanelState::Downloading(replacement.release.clone());
        self.finish_download(&identity, Ok(replacement), cx);
        assert!(cancelled.load(Ordering::Acquire));
        self.assert_install_ready(parent, "replacement");
    }

    #[track_caller]
    pub(crate) fn assert_install_ready(&self, parent: &Path, name: &str) {
        let PanelState::Ready(staged) = &self.state else {
            panic!("expected a retained stage awaiting fresh install consent");
        };
        assert!(self.request.is_none() && self.retained_stage.is_none());
        assert_eq!(staged.release, fixture_release(name));
        assert_eq!(staged.digest, hex_digest(&Sha256::digest(name.as_bytes())));
        assert_eq!(staged.archive, parent.join(name).join("fixture.zip"));
        assert_eq!(staged.payload, parent.join(name).join("payload"));
        assert_eq!(
            fs::read(&staged.archive).expect("retained archive"),
            name.as_bytes()
        );
        assert!(
            staged
                .cleanup
                .as_ref()
                .is_some_and(|guard| { guard.armed && guard.root == parent.join(name) })
        );
    }

    #[track_caller]
    pub(crate) fn assert_install_pending(&self, current: uuid::Uuid) {
        assert!(matches!(
            &self.state,
            PanelState::InstallPending { staged, location, attempt }
                if *attempt == current && location.target == target() && !location.still_current() && staged.payload.is_absolute()
        ));
    }
}

fn test_panel(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<UpdatePanel>) {
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("isolated updater runtime"),
    );
    crate::open_test_window(WindowOptions::default(), cx, move |_, cx| {
        cx.new(|cx| UpdatePanel::new(runtime, UpdatePreferences::default(), cx))
    })
    .expect("open isolated updater")
}

#[gpui_kit::test]
fn install_consent_is_specific_to_the_window_service_target_and_every_staged_field(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let (owner, panel) = test_panel(cx);
    let (peer, other_service) = test_panel(cx);
    let root = tempfile::tempdir().expect("owned stage");
    let review = cx
        .update_window(owner, |_, window, cx| {
            panel.update(cx, |panel, cx| {
                panel.prepare_install_fixture(root.path(), cx);
                panel.install_review(window, cx).expect("ready for review")
            })
        })
        .expect("capture the original installation request");
    cx.update_window(peer, |_, window, cx| {
        panel.update(cx, |panel, cx| {
            assert!(!review.matches(panel, window, cx.entity_id()));
            assert!(
                panel
                    .confirm_install_review(
                        review.clone().preflight().expect("valid snapshot"),
                        window,
                        cx
                    )
                    .is_none()
            );
            panel.assert_install_ready(root.path(), "first");
        });
    })
    .expect("the review cannot move to a sibling window");
    cx.update_window(owner, |_, window, cx| {
        panel.update(cx, |panel, cx| {
            assert!(!review.matches(panel, window, other_service.entity_id()));
            let edits: [fn(&mut StagedUpdate); 5] = [
                |stage| stage.release.body.push_str("changed notes"),
                |stage| stage.digest = "f".repeat(64),
                |stage| stage.manifest_digest = "e".repeat(64),
                |stage| stage.archive = stage.archive.with_file_name("other.zip"),
                |stage| stage.payload = stage.payload.with_file_name("other-payload"),
            ];
            for edit in edits {
                assert!(review.matches(panel, window, cx.entity_id()));
                let PanelState::Ready(stage) = &mut panel.state else {
                    panic!("ready stage")
                };
                let original = stage.identity();
                edit(stage);
                assert!(!review.matches(panel, window, cx.entity_id()));
                assert!(
                    panel
                        .confirm_install_review(
                            review.clone().preflight().expect("valid snapshot"),
                            window,
                            cx
                        )
                        .is_none()
                );
                let PanelState::Ready(stage) = &mut panel.state else {
                    panic!("replacement retained")
                };
                stage.release = original.release;
                stage.digest = original.digest;
                stage.manifest_digest = original.manifest_digest;
                stage.archive = original.archive;
                stage.payload = original.payload;
            }
            for change_root in [false, true] {
                let mut moved = review.clone();
                if change_root {
                    moved.location.install_root.push("different-root");
                } else {
                    moved.location.current_exe.set_file_name("different-binary");
                }
                assert!(!moved.matches(panel, window, cx.entity_id()));
                assert!(moved.preflight().is_err());
                panel.assert_install_ready(root.path(), "first");
            }
            panel.current_target = Some("different-target".into());
            assert!(!review.matches(panel, window, cx.entity_id()));
            assert!(
                panel
                    .confirm_install_review(
                        review.clone().preflight().expect("valid snapshot"),
                        window,
                        cx
                    )
                    .is_none()
            );
            panel.assert_install_ready(root.path(), "first");
        });
    })
    .expect("each identity component independently invalidates consent");
}

#[gpui_kit::test]
fn stale_cleanup_cannot_start_or_abort_a_new_installation_attempt(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (owner, panel) = test_panel(cx);
    let root = tempfile::tempdir().expect("owned stage");
    cx.update_window(owner, |_, window, cx| {
        panel.update(cx, |panel, cx| {
            panel.prepare_install_fixture(root.path(), cx);
            let review = panel.install_review(window, cx).expect("first review");
            let first = panel
                .confirm_install_review(
                    review.clone().preflight().expect("valid snapshot"),
                    window,
                    cx,
                )
                .expect("first attempt");
            panel.assert_install_pending(first);
            panel.abort_reviewed_install(first, cx);
            panel.assert_install_ready(root.path(), "first");

            // Restoring the same bytes must not revive the consumed ticket.
            assert!(!review.matches(panel, window, cx.entity_id()));
            assert!(
                panel
                    .confirm_install_review(
                        review.clone().preflight().expect("valid snapshot"),
                        window,
                        cx
                    )
                    .is_none()
            );
            panel.assert_install_ready(root.path(), "first");

            let review = panel.install_review(window, cx).expect("explicit retry");
            let retry = panel
                .confirm_install_review(
                    review.clone().preflight().expect("valid snapshot"),
                    window,
                    cx,
                )
                .expect("retry attempt");
            assert_ne!(first, retry);
            panel.abort_reviewed_install(first, cx);
            panel.assert_install_pending(retry);
            assert!(panel.start_reviewed_helper(first, cx).is_none());
            panel.assert_install_pending(retry);

            panel.current_target = None;
            assert!(panel.start_reviewed_helper(retry, cx).is_none());
            panel.assert_install_ready(root.path(), "first");
        });
    })
    .expect("late completion and early helper failure preserve reviewed stage ownership");
}
