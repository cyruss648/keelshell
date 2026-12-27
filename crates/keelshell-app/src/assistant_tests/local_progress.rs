//! Production progress reducer, foreground bridge and minimum-window layout.
use super::super::{LocalRequestProgress, stage_message};
use super::*;
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, TestSupportExt,
    Window, div,
};
use keelshell_ai::{LocalAskProgress, LocalAskStage, LocalAskTextEvent};

fn begin(panel: &mut AssistantPanel) -> (u64, (String, String)) {
    let revision = panel.request_revision;
    let target = (panel.host.clone(), panel.session_id.clone());
    panel.busy = true;
    panel.response_streaming = true;
    panel.cancellation = Some(RequestCancellation::new());
    panel.local_progress = Some(LocalRequestProgress::new(revision, target.clone()));
    (revision, target)
}

#[gpui_kit::test]
async fn local_ask_disconnected_before_first_poll_releases_the_window_without_claiming_cleanup(
    cx: &mut TestAppContext,
) {
    let (window, panel) = mount(cx);
    for cancel in [true, false] {
        // The real send path queues the operation, but this runtime never runs
        // it. Dropping the runtime disconnects the bridge without launching a CLI.
        let queued = panel.update(cx, |panel, cx| {
            panel.set_profile(
                Some(local_profile(keelshell_core::AiLocalAgent::Codex)),
                Some(Zeroizing::new("fixture-key".into())),
                cx,
            );
            panel.prepare(cx);
            assert!(matches!(
                panel.prepared,
                Some(PreparedAssistantRequest::Local(_))
            ));
            let parked = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let runtime = std::mem::replace(&mut panel.runtime, Arc::new(parked));
            panel.send(cx);
            assert!(panel.busy);
            if cancel {
                panel.cancel(cx);
                assert!(!panel.busy && panel.local_cancel_notice.is_some());
            }
            assert!(!panel.config_recovery_idle());
            std::mem::replace(&mut panel.runtime, runtime)
        });
        drop(queued);
        cx.wait_for(window, Duration::from_secs(5), |_, cx| {
            let panel = panel.read(cx);
            panel.config_recovery_idle() && panel.local_cancel_notice.is_none()
        })
        .await;
        panel.read_with(cx, |panel, _| {
            assert!(
                panel
                    .status
                    .translations()
                    .1
                    .contains("cleanup could not be confirmed")
            );
            assert!(panel.response.is_empty() && panel.suggestions.is_empty());
            assert!(!panel.can_copy_response(panel.response_revision));
        });
    }
}

#[gpui_kit::test]
async fn local_ask_cleanup_survives_observer_loss_and_overlapping_cancelled_requests(
    cx: &mut TestAppContext,
) {
    let (window, panel) = mount(cx);
    let (entered, observed) = std::sync::mpsc::channel();
    let launch = |panel: &mut AssistantPanel, cx: &mut Context<AssistantPanel>| {
        let (revision, target) = begin(panel);
        let cancellation = panel.cancellation.clone().unwrap();
        let (release, hold) = tokio::sync::oneshot::channel();
        let entered = entered.clone();
        let (_, events) = LocalAskProgress::channel();
        let mut bridge = crate::runtime_bridge::spawn_local_ask(
            &panel.runtime,
            cx.background_executor().clone(),
            events,
            panel.local_cli_tasks.track(async move {
                let _ = tokio::time::timeout(Duration::from_secs(15), async move {
                    cancellation.wait_cancelled().await;
                    let _ = entered.send(());
                    let _ = hold.await;
                })
                .await;
            }),
        );
        panel._job = Some(cx.spawn(async move |_, _| {
            let _ = bridge.next().await;
        }));
        assert!(panel.append_local_response_delta(revision, &target, "first fragment", cx));
        release
    };
    let (old, newer, status) = panel.update(cx, |panel, cx| {
        let old = launch(panel, cx);
        panel.cancel(cx);
        assert!(!panel.busy && !panel.config_recovery_idle());
        panel.prepare(cx);
        assert!(panel._job.is_none() && panel.local_cancel_notice.is_none());
        assert!(!panel.config_recovery_idle());
        let newer = launch(panel, cx);
        panel.set_context("edited".into(), "other host".into(), "session-B".into(), cx);
        assert!(!panel.busy && panel._job.is_none() && !panel.config_recovery_idle());
        (old, newer, panel.status.clone())
    });
    let mut cleaning = 0;
    cx.wait_for(window, Duration::from_secs(5), |_, _| {
        cleaning += observed.try_iter().count();
        cleaning == 2
    })
    .await;
    newer.send(()).unwrap();
    cx.wait_for(window, Duration::from_secs(5), |_, cx| {
        panel.read(cx).local_cli_tasks.pending() == 1
    })
    .await;
    assert!(!panel.read_with(cx, |panel, _| panel.config_recovery_idle()));
    old.send(()).unwrap();
    cx.wait_for(window, Duration::from_secs(5), |_, cx| {
        panel.read(cx).config_recovery_idle()
    })
    .await;
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.status, status);
        assert_eq!(panel.session_id, "session-B");
        assert!(panel.response.is_empty() && panel.response_target.is_none());
    });
}

#[gpui_kit::test]
fn local_progress_admits_exact_owner_once_and_finalizing_does_not_regress(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let (revision, target) = begin(panel);
        panel.observe_local_stage(
            revision,
            &(target.0.clone(), "other-session".into()),
            LocalAskStage::CliAdmitted,
            cx,
        );
        panel.observe_local_stage(
            revision.wrapping_add(1),
            &target,
            LocalAskStage::CliAdmitted,
            cx,
        );
        assert!(
            panel
                .local_progress
                .as_ref()
                .is_some_and(|p| p.facts.is_empty())
        );
        panel.finish_reply(
            revision,
            ("other-host".into(), target.1.clone()),
            Ok("wrong response".into()),
            cx,
        );
        assert!(panel.busy && panel.response.is_empty());
        for stage in [
            LocalAskStage::InputDelivered,
            LocalAskStage::InputDelivered,
            LocalAskStage::Finalizing,
            LocalAskStage::ProtocolCompleted,
        ] {
            panel.observe_local_stage(revision, &target, stage, cx);
        }
        let progress = panel
            .local_progress
            .as_ref()
            .unwrap_or_else(|| panic!("progress"));
        assert_eq!(
            progress.facts,
            [
                LocalAskStage::InputDelivered,
                LocalAskStage::Finalizing,
                LocalAskStage::ProtocolCompleted
            ]
        );
        assert_eq!(
            progress.headline(),
            stage_message(LocalAskStage::Finalizing)
        );
        assert!(panel.suggestions.is_empty());
        panel.finish_reply(
            revision,
            target.clone(),
            Ok("```sh\necho reviewed\n```".into()),
            cx,
        );
        assert!(!panel.busy);
        assert_eq!(panel.suggestions, ["echo reviewed"]);
        assert!(
            panel
                .local_progress
                .as_ref()
                .is_some_and(|p| p.outcome == Some(true))
        );
        panel.observe_local_stage(revision, &target, LocalAskStage::ProcessStarted, cx);
        assert_eq!(
            panel.local_progress.as_ref().map(|p| p.facts.len()),
            Some(3)
        );
    });
}

#[gpui_kit::test]
fn local_progress_clears_on_cancel_and_session_change_and_rejects_old_events(
    cx: &mut TestAppContext,
) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let (old_revision, old_target) = begin(panel);
        let cancellation = panel
            .cancellation
            .clone()
            .unwrap_or_else(|| panic!("token"));
        panel.observe_local_stage(old_revision, &old_target, LocalAskStage::ProcessStarted, cx);
        panel.cancel(cx);
        assert!(cancellation.is_cancelled());
        assert!(panel.local_progress.is_none());
        assert!(panel.status.render(cx).contains("已请求取消"));
        panel.set_context(
            "new context".into(),
            "new-host".into(),
            "session-B".into(),
            cx,
        );
        let (new_revision, new_target) = begin(panel);
        panel.observe_local_stage(new_revision, &new_target, LocalAskStage::WorkspaceReady, cx);
        panel.observe_local_stage(old_revision, &old_target, LocalAskStage::Finalizing, cx);
        panel.finish_reply(old_revision, old_target, Ok("old answer".into()), cx);
        assert!(panel.busy && panel.response.is_empty());
        assert_eq!(
            panel.local_progress.as_ref().map(|p| p.facts.clone()),
            Some(vec![LocalAskStage::WorkspaceReady])
        );
        panel.invalidate_session("session-B", cx);
        assert!(panel.local_progress.is_none());
        assert!(!panel.busy);
    });
}

#[gpui_kit::test]
fn local_text_event_reaches_response_reducer_and_late_text_is_rejected(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let (revision, target) = begin(panel);
        panel.response_streaming = true;
        assert!(panel.observe_local_text(
            revision,
            &target,
            LocalAskTextEvent::Delta("first local fragment".into()),
            cx,
        ));
        assert_eq!(panel.response, "first local fragment");
        assert_eq!(panel.response_target, Some(target.clone()));

        panel.cancel(cx);
        assert!(panel.response.is_empty());
        panel.observe_local_text(
            revision,
            &target,
            LocalAskTextEvent::Delta("late local fragment".into()),
            cx,
        );
        assert!(panel.response.is_empty());
        assert!(panel.response_target.is_none());
    });
}

#[gpui_kit::test]
fn local_preview_holds_split_known_values_and_workflow_waits_for_completion(
    cx: &mut TestAppContext,
) {
    use super::super::AssistantWorkflowStepState::{Active, Complete, Locked};
    use AssistantWorkflowStep::{Review, Send};
    let (_handle, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        for secret in ["stream-secret", "其他🔑"] {
            panel
                .credentials
                .insert(uuid::Uuid::new_v4(), Zeroizing::new(secret.to_owned()));
        }
        let (revision, target) = begin(panel);
        panel.response_streaming = true;
        for (part, shown) in [
            ("prefix stream-", "prefix "),
            ("secret 其", "prefix [REDACTED] "),
            ("他", "prefix [REDACTED] "),
            ("🔑!", "prefix [REDACTED] [REDACTED]!"),
        ] {
            assert!(panel.observe_local_text(
                revision,
                &target,
                LocalAskTextEvent::Delta(part.into()),
                cx
            ));
            assert_eq!(panel.response, shown);
            assert!(panel.suggestions.is_empty());
            assert_eq!(panel.current_workflow_step(), Send);
            assert_eq!(panel.workflow_step_state(Send, cx), Active);
            assert_eq!(panel.workflow_step_state(Review, cx), Locked);
            assert!(panel.review_target_unavailable().is_some());
        }
        panel.finish_reply(
            revision,
            target,
            Ok("prefix stream-secret 其他🔑!".into()),
            cx,
        );
        assert_eq!(panel.response, "prefix [REDACTED] [REDACTED]!");
        assert_eq!(panel.current_workflow_step(), Review);
        assert_eq!(panel.workflow_step_state(Send, cx), Complete);
        assert_eq!(panel.workflow_step_state(Review, cx), Active);
        assert!(panel.response_filter.is_none());
        assert_eq!(
            panel.local_progress.as_ref().and_then(|p| p.outcome),
            Some(true)
        );
    });
}

#[gpui_kit::test]
fn cancellation_discards_held_secret_prefix_before_next_preview(cx: &mut TestAppContext) {
    let (_handle, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel
            .credentials
            .insert(uuid::Uuid::new_v4(), Zeroizing::new("stream-secret".into()));
        let (revision, target) = begin(panel);
        panel.response_streaming = true;
        assert!(panel.append_local_response_delta(revision, &target, "stream-", cx));
        assert!(panel.response.is_empty());
        panel.cancel(cx);
        assert!(panel.response_filter.is_none());
        let (next, target) = begin(panel);
        panel.response_streaming = true;
        assert!(!panel.append_local_response_delta(revision, &target, "secret!", cx));
        assert!(panel.append_local_response_delta(next, &target, "secret!", cx));
        assert_eq!(panel.response, "secret!");
    });
}

#[gpui_kit::test]
fn provider_bridge_preserves_last_send_when_producer_closes_during_timer(cx: &mut TestAppContext) {
    use keelshell_ai::ProviderStreamEvent::Delta;
    use std::task::{Context as TaskContext, Poll, Waker};
    let (sender, mut bridge) =
        crate::runtime_bridge::provider_stream_channel(cx.background_executor.clone());
    let mut poll = TaskContext::from_waker(Waker::noop());
    let mut waiting = std::pin::pin!(bridge.next());
    assert_eq!(waiting.as_mut().poll(&mut poll), Poll::Pending);
    sender.try_send(Delta("last".into())).unwrap();
    drop(sender);
    cx.dispatcher.advance_clock(Duration::from_millis(32));
    assert_eq!(
        waiting.as_mut().poll(&mut poll),
        Poll::Ready(Some(Delta("last".into())))
    );
}

#[gpui_kit::test]
async fn provider_bridge_drains_all_queued_fragments_before_closed(cx: &mut TestAppContext) {
    use keelshell_ai::ProviderStreamEvent::{Completed, Delta};
    let (sender, mut bridge) =
        crate::runtime_bridge::provider_stream_channel(cx.background_executor.clone());
    for part in ["one", "两", "three"] {
        sender.try_send(Delta(part.into())).unwrap();
    }
    sender.try_send(Completed { model: None }).unwrap();
    drop(sender);
    for part in ["one", "两", "three"] {
        assert_eq!(bridge.next().await, Some(Delta(part.into())));
    }
    assert_eq!(bridge.next().await, Some(Completed { model: None }));
    assert_eq!(bridge.next().await, None);
}

#[gpui_kit::test]
async fn local_progress_bridge_delivers_real_failure_on_foreground_and_stale_completion_is_rejected(
    cx: &mut TestAppContext,
) {
    use crate::runtime_bridge::{LocalAskEvent, spawn_local_ask};
    use keelshell_ai::{
        ContextDraft, LocalAgentClient, LocalAgentConfig, LocalAgentCredential, LocalAgentKind,
    };
    let (handle, panel) = mount(cx);
    let scratch = tempfile::tempdir().unwrap_or_else(|e| panic!("owned scratch: {e}"));
    // libtest is deliberately not a supported CLI. The owned --version child
    // really exits unsuccessfully; no installed supplier or model is invoked.
    let executable = std::env::current_exe().unwrap_or_else(|e| panic!("test exe: {e}"));
    let config = LocalAgentConfig::new(
        LocalAgentKind::Codex,
        executable,
        scratch.path(),
        "fixture-model",
    )
    .unwrap_or_else(|e| panic!("config: {e}"));
    let review = config
        .prepare(ContextDraft::new("fixed canary"), &[], 8192)
        .unwrap_or_else(|e| panic!("review: {e}"));
    let (revision, target, runtime) = panel.update(cx, |panel, _| {
        let (revision, target) = begin(panel);
        (revision, target, panel.runtime.clone())
    });
    let (progress, receiver) = LocalAskProgress::channel();
    let signal = RequestCancellation::new();
    let mut job = spawn_local_ask(
        &runtime,
        cx.background_executor.clone(),
        receiver,
        async move {
            let credential = LocalAgentCredential::new("owned-test-token")
                .unwrap_or_else(|e| panic!("credential: {e}"));
            LocalAgentClient
                .ask_with_progress(review.approve(), credential, &signal, progress)
                .await
                .map(|reply| reply.text().to_owned())
                .map_err(crate::ai_settings::local_agent_error)
        },
    );
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done_copy = done.clone();
    let observed = Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed_copy = observed.clone();
    let panel_copy = panel.clone();
    let task = cx.spawn(async move |mut cx| {
        loop {
            match job
                .next()
                .await
                .unwrap_or_else(|_| panic!("bridge disconnected"))
            {
                LocalAskEvent::Stage(stage) => {
                    observed_copy
                        .lock()
                        .unwrap_or_else(|_| panic!("facts lock"))
                        .push(stage);
                    panel_copy.update(&mut cx, |panel, cx| {
                        panel.observe_local_stage(revision, &target, stage, cx);
                        if stage == LocalAskStage::WorkspaceReady {
                            panel.set_context(
                                "fresh context".into(),
                                "new-host".into(),
                                "session-B".into(),
                                cx,
                            );
                            let (revision, target) = begin(panel);
                            panel.observe_local_stage(
                                revision,
                                &target,
                                LocalAskStage::InputDelivered,
                                cx,
                            );
                        }
                    });
                }
                LocalAskEvent::Text(_) => {}
                LocalAskEvent::Complete(result) => {
                    assert!(result.is_err());
                    panel_copy.update(&mut cx, |panel, cx| {
                        panel.finish_reply(revision, target, result, cx)
                    });
                    done_copy.store(true, std::sync::atomic::Ordering::Release);
                    break;
                }
            }
        }
    });
    cx.wait_for(handle, Duration::from_secs(5), |_, _| {
        done.load(std::sync::atomic::Ordering::Acquire)
    })
    .await;
    task.await;
    assert_eq!(
        *observed.lock().unwrap_or_else(|_| panic!("facts lock")),
        [
            LocalAskStage::WorkspaceReady,
            LocalAskStage::CheckingCli,
            LocalAskStage::Finalizing
        ]
    );
    panel.read_with(cx, |panel, _| {
        assert!(panel.busy && panel.response.is_empty());
        assert_eq!(panel.session_id, "session-B");
        assert_eq!(
            panel.local_progress.as_ref().map(|p| p.facts.clone()),
            Some(vec![LocalAskStage::InputDelivered])
        );
    });
    assert_eq!(
        std::fs::read_dir(scratch.path())
            .unwrap_or_else(|e| panic!("scratch: {e}"))
            .count(),
        0
    );
}

struct ProgressScene(Entity<AssistantPanel>);

#[gpui_kit::test]
fn local_progress_question_profile_and_panel_destruction_revoke_ownership(cx: &mut TestAppContext) {
    let (handle, panel) = mount(cx);
    let mut token = RequestCancellation::new();
    cx.update_window(handle, |_, window, cx| {
        panel.update(cx, |panel, cx| {
            panel.set_profile(
                Some(local_profile(keelshell_core::AiLocalAgent::Codex)),
                Some(Zeroizing::new("fixed-token".into())),
                cx,
            );
            let (revision, target) = begin(panel);
            token = panel
                .cancellation
                .clone()
                .unwrap_or_else(|| panic!("question token"));
            panel.observe_local_stage(revision, &target, LocalAskStage::ProcessStarted, cx);
        });
        window.render_frame(cx);
        window.click(("input", panel.read(cx).prompt.entity_id()), cx);
        window.input("x", cx);
    })
    .unwrap_or_else(|e| panic!("real question edit: {e}"));
    cx.run_until_parked();
    assert!(token.is_cancelled());
    panel.update(cx, |panel, cx| {
        assert!(panel.local_progress.is_none());
        let (revision, target) = begin(panel);
        let token = panel
            .cancellation
            .clone()
            .unwrap_or_else(|| panic!("profile token"));
        panel.observe_local_stage(revision, &target, LocalAskStage::ProcessStarted, cx);
        let mut selected = panel.profile.clone().unwrap_or_else(|| panic!("profile"));
        selected.model = "different-model".into();
        panel.set_profile(
            Some(selected),
            Some(Zeroizing::new("fixed-token".into())),
            cx,
        );
        assert!(token.is_cancelled());
        assert!(panel.local_progress.is_none());
        let (revision, target) = begin(panel);
        panel.observe_local_stage(revision, &target, LocalAskStage::InputDelivered, cx);
    });
    // A rendered window root and cached elements can retain owners. Exercise
    // actual last-owner destruction with a real, unmounted panel, and verify
    // the weak entity is gone before making a cleanup-request claim.
    let (catalog, credentials, runtime) = panel.read_with(cx, |panel, _| {
        (
            panel.profiles.clone(),
            panel.credentials.clone(),
            panel.runtime.clone(),
        )
    });
    let detached = cx
        .update_window(handle, |_, window, cx| {
            cx.new(|cx| AssistantPanel::new(&catalog, &credentials, runtime, window, cx))
        })
        .unwrap_or_else(|e| panic!("unmounted panel: {e}"));
    let token = detached.update(cx, |panel, cx| {
        let (revision, target) = begin(panel);
        panel.observe_local_stage(revision, &target, LocalAskStage::InputDelivered, cx);
        panel
            .cancellation
            .clone()
            .unwrap_or_else(|| panic!("drop token"))
    });
    let weak = detached.downgrade();
    drop(detached);
    cx.update(|_| {});
    cx.run_until_parked();
    assert!(
        weak.upgrade().is_none(),
        "last owner was not actually released"
    );
    assert!(
        token.is_cancelled(),
        "destroying the last panel owner must request cleanup"
    );
}

impl Render for ProgressScene {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().justify_end().child(
            div()
                .id("progress-panel-area")
                .test_support()
                .w(px(320.))
                .h_full()
                .min_w_0()
                .overflow_hidden()
                .child(self.0.clone()),
        )
    }
}

fn contains(inner: Bounds<gpui_kit::Pixels>, outer: Bounds<gpui_kit::Pixels>) -> bool {
    inner.origin.x >= outer.origin.x
        && inner.origin.y >= outer.origin.y
        && inner.right() <= outer.right()
        && inner.bottom() <= outer.bottom()
}

fn assert_facts_collapsed(window: &Window) {
    let toggle = window.find("local-ask-toggle-facts");
    assert_eq!(toggle.role(), Some(gpui_kit::accesskit::Role::Button));
    assert_eq!(toggle.expanded(), Some(false));
    for id in [
        "local-ask-facts",
        "local-ask-facts-scrollbar",
        "local-ask-facts-note",
    ] {
        assert!(window.try_find(id).is_none());
    }
    for index in 0..LocalAskStage::ALL.len() {
        assert!(window.try_find(("local-ask-fact", index)).is_none());
    }
}

#[gpui_kit::test]
fn local_progress_discloses_only_observed_facts_to_assistive_technology(cx: &mut TestAppContext) {
    use gpui_kit::accesskit::Role;
    let (handle, panel) = mount_with_size(cx, 306., 580.);
    cx.update_window(handle, |_, window, cx| {
        for language in [Language::ZhCn, Language::En] {
            set_language(language, cx);
            for agent in [false, true] {
                let (revision, target) = panel.update(cx, |panel, cx| {
                    panel.invalidate_request(cx);
                    panel.agent.mode = agent;
                    let (revision, target) = begin(panel);
                    panel.observe_local_stage(revision, &target, LocalAskStage::WorkspaceReady, cx);
                    (revision, target)
                });
                window.render_frame(cx);
                let title = window
                    .try_find("local-ask-progress-title")
                    .expect("readable progress title");
                assert_eq!(title.role(), Some(Role::Label));
                assert_eq!(
                    title.value(),
                    Some(match (language, agent) {
                        (Language::ZhCn, false) => "本地 Ask · 请求进度",
                        (Language::En, false) => "Local Ask · Request progress",
                        (Language::ZhCn, true) => "本地推理 · 本回合请求进度",
                        (Language::En, true) => "Local inference · Current round progress",
                    })
                );
                let count = |n| match language {
                    Language::ZhCn => format!("事实记录 ({n})"),
                    Language::En => format!("Observed facts ({n})"),
                };
                assert_facts_collapsed(window);
                assert_eq!(
                    window.find("local-ask-toggle-facts").label(),
                    Some(count(1).as_str())
                );
                window.click("local-ask-toggle-facts", cx);
                window.render_frame(cx);
                assert!(window.try_find(("local-ask-fact", 1_usize)).is_none());
                panel.update(cx, |panel, cx| {
                    for stage in LocalAskStage::ALL {
                        panel.observe_local_stage(revision, &target, stage, cx);
                    }
                });
                window.render_frame(cx);
                let toggle = window.find("local-ask-toggle-facts");
                assert_eq!(toggle.expanded(), Some(true));
                assert_eq!(toggle.label(), Some(count(8).as_str()));
                let headline = window.find("local-ask-headline");
                assert_eq!(headline.role(), Some(Role::Label));
                assert_eq!(
                    headline.value(),
                    Some(stage_message(LocalAskStage::Finalizing).render(cx).as_str())
                );
                for (index, stage) in LocalAskStage::ALL.into_iter().enumerate() {
                    let row = window.find(("local-ask-fact", index));
                    assert_eq!(row.role(), Some(Role::Label));
                    assert_eq!(row.value(), Some(stage_message(stage).render(cx).as_str()));
                }
                let note = window.find("local-ask-facts-note");
                assert_eq!(note.role(), Some(Role::Label));
                assert!(
                    note.value()
                        .expect("facts note")
                        .contains(if language == Language::En {
                            "Facts may interleave"
                        } else {
                            "事实可能交错"
                        })
                );
                window.click("local-ask-toggle-facts", cx);
                window.render_frame(cx);
                assert_facts_collapsed(window);
            }
        }
    })
    .expect("bilingual local progress disclosure");
}

#[gpui_kit::test]
fn local_progress_drag_reveals_last_fact_without_moving_cancel_or_the_main_scroll(
    cx: &mut TestAppContext,
) {
    let (handle, panel) = mount_with_size(cx, 306., 580.);
    cx.update_window(handle, |_, window, cx| {
        for language in [Language::ZhCn, Language::En] {
            set_language(language, cx);
            for completed in [false, true] {
                panel.update(cx, |panel, cx| {
                    panel.invalidate_request(cx);
                    let (revision, target) = begin(panel);
                    for stage in LocalAskStage::ALL {
                        panel.observe_local_stage(revision, &target, stage, cx);
                    }
                    if completed {
                        panel.finish_reply(revision, target, Ok("verified reply".into()), cx);
                    }
                });
                window.render_frame(cx);
                assert!(window.try_find("local-ask-facts").is_none());
                window.click("local-ask-toggle-facts", cx);
                window.render_frame(cx);
                let viewport = window.find("local-ask-facts").bounds();
                assert!(viewport.size.height <= px(144.));
                let first = window.find(("local-ask-fact", 0_usize));
                assert!(
                    first.visible() && contains(first.bounds(), viewport),
                    "new request starts at the first fact"
                );
                let last = ("local-ask-fact", 7_usize);
                assert!(window.find(last).bounds().bottom() > viewport.bottom());
                let bar = window
                    .try_find("local-ask-facts-scrollbar")
                    .expect("visible local scrollbar");
                assert!(bar.visible() && contains(bar.bounds(), viewport));
                let main = window.find("assistant-scroll").bounds();
                assert!(main.size.height > px(100.));
                let cancel = window
                    .try_find("assistant-cancel-request")
                    .map(|node| node.bounds());
                assert_eq!(cancel.is_none(), completed);
                if let Some(bounds) = cancel {
                    assert!(contains(bounds, window.bounds()) && bounds.bottom() <= main.top());
                }
                let offset = panel.read(cx).content_scroll.offset();
                let x = viewport.right() - px(7.);
                window.drag(
                    point(x, viewport.top() + px(14.)),
                    point(x, viewport.bottom() - px(2.)),
                    cx,
                );
                window.render_frame(cx);
                let final_row = window.find(last);
                assert!(
                    final_row.visible() && contains(final_row.bounds(), viewport),
                    "entire last fact visible after drag"
                );
                assert!(final_row.bounds().right() <= viewport.right() - px(12.));
                assert!(window.find(("local-ask-fact", 0_usize)).bounds().top() < viewport.top());
                assert_eq!(window.find("assistant-scroll").bounds(), main);
                assert_eq!(panel.read(cx).content_scroll.offset(), offset);
                assert_eq!(
                    window
                        .try_find("assistant-cancel-request")
                        .map(|node| node.bounds()),
                    cancel
                );
            }
        }
    })
    .expect("narrow facts drag");
}

#[gpui_kit::test]
fn local_progress_minimum_window_keeps_cancel_history_and_command_review_reachable(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap_or_else(|e| panic!("runtime: {e}")),
    );
    let profile = local_profile(keelshell_core::AiLocalAgent::Codex);
    let catalog = AiProfileCatalog {
        active_id: Some(profile.id),
        profiles: vec![profile],
    };
    let (handle, scene) = crate::open_test_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.), px(0.)),
                size(px(900.), px(580.)),
            ))),
            ..Default::default()
        },
        cx,
        move |window, cx| {
            let panel = cx.new(|cx| {
                AssistantPanel::new(&catalog, &EphemeralCredentials::new(), runtime, window, cx)
            });
            cx.new(|_| ProgressScene(panel))
        },
    )
    .unwrap_or_else(|e| panic!("progress window: {e}"));
    let panel = scene.read_with(cx, |scene, _| scene.0.clone());
    panel.update(cx, |panel, cx| {
        panel.set_context(
            "fixed context".into(),
            "fixture-host".into(),
            "fixture-session".into(),
            cx,
        );
        let (revision, target) = begin(panel);
        for stage in LocalAskStage::ALL {
            panel.observe_local_stage(revision, &target, stage, cx);
        }
    });
    for language in [Language::ZhCn, Language::En] {
        for theme in [keelshell_core::Theme::Light, keelshell_core::Theme::Dark] {
            for expanded in [false, true] {
                cx.update_window(handle, |_, window, cx| {
                    set_language(language, cx);
                    crate::design::apply(theme, Some(window), cx);
                    panel.update(cx, |panel, cx| { if let Some(p) = &mut panel.local_progress { p.expanded = expanded; } cx.notify(); });
                    window.render_frame(cx);
                    let area = window.find("progress-panel-area").bounds();
                    let cancel = window.find("assistant-cancel-request");
                    assert!(cancel.visible() && contains(cancel.bounds(), area) && contains(cancel.bounds(), window.bounds()), "cancel inaccessible: {language:?}/{theme:?}/{expanded}");
                    assert!(window.find("assistant-scroll").bounds().size.height > px(100.));
                    window.scroll("assistant-scroll", gpui_kit::ScrollDelta::Lines(point(0., -1000.)), cx);
                    window.render_frame(cx);
                    assert_eq!(window.find("assistant-cancel-request").bounds(), cancel.bounds(), "body scroll moved fixed cancellation");
                    if expanded {
                        assert!(window.find("local-ask-facts").bounds().size.height <= px(144.));
                        window.scroll("local-ask-facts", gpui_kit::ScrollDelta::Lines(point(0., -1000.)), cx);
                        window.render_frame(cx);
                        assert!(window.find(("local-ask-fact", 7_usize)).visible());
                    }
                    eprintln!("local-progress 900x580 320px {language:?}/{theme:?}/expanded={expanded}: cancel={:?}; body={:?}", window.find("assistant-cancel-request").bounds(), window.find("assistant-scroll").bounds());
                }).unwrap_or_else(|e| panic!("progress layout: {e}"));
            }
        }
    }
    cx.update_window(handle, |_, window, cx| {
        window.click("assistant-cancel-request", cx);
        window.render_frame(cx);
        assert!(window.try_find("assistant-request-bar").is_none());
    })
    .unwrap_or_else(|e| panic!("actual cancel: {e}"));
    let observed = Arc::new(std::sync::Mutex::new(None));
    let captured = observed.clone();
    let _subscription = cx.update(|cx| {
        cx.subscribe(&panel, move |_, event: &AssistantEvent, _| {
            if let AssistantEvent::Suggestion {
                command,
                session_id,
            } = event
            {
                *captured
                    .lock()
                    .unwrap_or_else(|_| panic!("suggestion lock")) =
                    Some((command.clone(), session_id.clone()));
            }
        })
    });
    for language in [Language::ZhCn, Language::En] {
        for theme in [keelshell_core::Theme::Light, keelshell_core::Theme::Dark] {
            cx.update_window(handle, |_, window, cx| {
                set_language(language, cx);
                crate::design::apply(theme, Some(window), cx);
                panel.update(cx, |panel, cx| {
                    panel.invalidate_request(cx);
                    let (revision, target) = begin(panel);
                    panel.observe_local_stage(revision, &target, LocalAskStage::Finalizing, cx);
                    panel.finish_reply(
                        revision,
                        target,
                        Ok(format!(
                            "{}\n```sh\necho reviewed\n```",
                            "fixed explanation\n".repeat(80)
                        )),
                        cx,
                    );
                });
                window.render_frame(cx);
                window.scroll(
                    "assistant-scroll",
                    gpui_kit::ScrollDelta::Lines(point(0., -1000.)),
                    cx,
                );
                window.render_frame(cx);
                let review = window.find(("review-suggestion", 0_usize));
                assert!(
                    review.visible()
                        && contains(review.bounds(), window.find("assistant-scroll").bounds())
                );
                window.click(("review-suggestion", 0_usize), cx);
            })
            .unwrap_or_else(|e| panic!("post-result review layout: {e}"));
        }
    }
    assert_eq!(
        *observed
            .lock()
            .unwrap_or_else(|_| panic!("suggestion lock")),
        Some(("echo reviewed".into(), "fixture-session".into()))
    );
}

#[gpui_kit::test]
fn local_cancel_ack_requires_both_process_result_and_scratch_close_without_reviving_the_reply(
    cx: &mut TestAppContext,
) {
    use keelshell_ai::LocalAgentError::{Cancelled, CleanupFailed, PipeFailed, ScratchFailed};
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        for (result, closed, expected) in [
            (
                Err(Cancelled),
                true,
                "Local request cancelled and cleanup completed",
            ),
            (
                Ok("late reply".into()),
                true,
                "Reply discarded. Local cleanup completed",
            ),
            (Err(Cancelled), false, "cleanup could not be confirmed"),
            (Err(CleanupFailed), true, "cleanup could not be confirmed"),
            (Err(ScratchFailed), false, "cleanup could not be confirmed"),
            (Err(PipeFailed), true, "cleanup could not be confirmed"),
        ] {
            let (revision, target) = begin(panel);
            panel.response_streaming = true;
            assert!(panel.append_local_response_delta(revision, &target, "partial", cx));
            panel.cancel(cx);
            assert!(
                panel
                    .status
                    .translations()
                    .1
                    .contains("Waiting for local cleanup")
            );
            assert!(!panel.append_local_response_delta(revision, &target, "late delta", cx));
            panel.finish_local_reply(revision, target.clone(), result, closed, cx);
            assert!(panel.status.translations().1.contains(expected));
            assert!(panel.local_cancel_notice.is_none());
            assert!(panel.response.is_empty() && panel.suggestions.is_empty());
            assert!(panel.response_target.is_none() && panel.local_progress.is_none());
            assert!(!panel.can_copy_response(panel.response_revision));
            let status = panel.status.clone();
            panel.finish_local_reply(revision, target, Ok("ignored duplicate".into()), true, cx);
            assert_eq!(panel.status, status);
        }
    });
}

#[gpui_kit::test]
fn cancelled_local_observer_cannot_replace_a_new_notice_review_or_session(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |p, cx| {
        p.invalidate_request(cx);
        assert!(!p.status.translations().1.contains("Cancellation"));
        let (rev, target) = begin(p);
        p.cancel(cx);
        let pending = p.status.clone();
        p.finish_local_reply(
            rev,
            (target.0.clone(), "different".into()),
            Ok("wrong".into()),
            true,
            cx,
        );
        assert_eq!(p.status, pending);
        p.prepare(cx);
        assert!(p.local_cancel_notice.is_none());
        let status = p.status.clone();
        let prepared = p.prepared.is_some();
        p.finish_local_reply(rev, target, Ok("stale".into()), true, cx);
        assert_eq!(p.status, status);
        assert_eq!(p.prepared.is_some(), prepared);
        assert!(p.response.is_empty());

        p.invalidate_request(cx);
        let (old, old_target) = begin(p);
        p.cancel(cx);
        p.set_context(
            "other context".into(),
            "other-host".into(),
            "another-session".into(),
            cx,
        );
        let (current, current_target) = begin(p);
        p.cancel(cx);
        let pending = p.status.clone();
        p.finish_local_reply(old, old_target, Ok("stale".into()), true, cx);
        assert_eq!(p.status, pending);
        assert_eq!(
            p.local_cancel_notice.as_ref().map(|(owner, _)| *owner),
            Some(current)
        );
        p.status = crate::i18n::Message::new("后续状态", "A newer notice");
        p.finish_local_reply(current, current_target, Ok("late".into()), true, cx);
        assert_eq!(p.status.translations().1, "A newer notice");
        assert!(p.response.is_empty() && p.suggestions.is_empty());
    });
}

#[gpui_kit::test]
fn cancelling_a_new_directory_check_after_an_ask_never_waits_for_a_cli_receipt(
    cx: &mut TestAppContext,
) {
    use keelshell_core::{AiBackend, AiLocalAgent, AiLocalAgentWorkingDirectory};
    let root = tempfile::tempdir().unwrap_or_else(|e| panic!("test directory: {e}"));
    let (_, panel) = mount(cx);
    let mut profile = local_profile(AiLocalAgent::ClaudeCode);
    if let AiBackend::LocalAgent {
        working_directory, ..
    } = &mut profile.backend
    {
        *working_directory = AiLocalAgentWorkingDirectory::Selected {
            path: owned_selected_directory_path(root.path())
                .to_string_lossy()
                .into_owned(),
        };
    }
    panel.update(cx, |p, cx| {
        p.set_profile(Some(profile), Some(Zeroizing::new("owned-key".into())), cx);
        for success in [true, false] {
            let (revision, target) = begin(p);
            let result = if success {
                Ok("prior reply".to_owned())
            } else {
                Err(keelshell_ai::LocalAgentError::InvalidProtocol)
            };
            p.finish_local_reply(revision, target, result, true, cx);
            assert_eq!(
                p.local_progress.as_ref().and_then(|x| x.outcome),
                Some(success)
            );
            p.prepare(cx);
            assert!(p.busy && !p.response_streaming);
            assert!(p.local_progress.is_none());
            assert_eq!(
                p.request_headline(cx),
                crate::i18n::t(cx, "正在校验工作目录…", "Checking working directory…")
            );
            let token = p
                .cancellation
                .clone()
                .unwrap_or_else(|| panic!("preparation owner"));
            p.cancel(cx);
            assert!(token.is_cancelled());
            assert!(p.local_cancel_notice.is_none() && p._job.is_none());
            assert!(
                p.status
                    .translations()
                    .1
                    .contains("No model request was sent")
            );
            assert!(!p.busy && !p.preview && p.prepared.is_none());
        }
    });
}
