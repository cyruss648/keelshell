//! Real GPUI controls and captured-target admission; no provider request is sent.
use super::super::{LocalRequestProgress, MAX_STREAMED_RESPONSE_BYTES};
use super::*;
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, TestSupportExt,
    Window, div,
};

type Observed = Arc<std::sync::Mutex<Vec<(String, String)>>>;

fn observe(
    panel: &Entity<AssistantPanel>,
    cx: &mut TestAppContext,
) -> (Observed, gpui_kit::Subscription) {
    let observed = Arc::new(std::sync::Mutex::new(Vec::new()));
    let copied = observed.clone();
    let subscription = cx.update(|cx| {
        cx.subscribe(panel, move |_, event: &AssistantEvent, _| {
            if let AssistantEvent::Suggestion {
                command,
                session_id,
            } = event
            {
                copied
                    .lock()
                    .unwrap_or_else(|_| panic!("events lock"))
                    .push((command.clone(), session_id.clone()));
            }
        })
    });
    (observed, subscription)
}

fn reveal_review(window: &mut Window, cx: &mut gpui_kit::App) {
    window.render_frame(cx);
    window.scroll(
        "assistant-scroll",
        gpui_kit::ScrollDelta::Lines(point(0., -1000.)),
        cx,
    );
    window.render_frame(cx);
}

fn assert_inert_review_control(
    id: impl Into<gpui_kit::ElementId>,
    panel: &Entity<AssistantPanel>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    // Kit 0.7 does not expose aria-disabled on Button. Observe real GPUI pointer/key
    // dispatch instead: disabled controls cannot focus or run their callback.
    let before = panel.read(cx).status.render(cx);
    window.blur(cx);
    window.click(id, cx);
    assert!(window.focused(cx).is_none());
    window.press("enter", cx);
    window.press("space", cx);
    assert_eq!(panel.read(cx).status.render(cx), before);
}

#[gpui_kit::test]
fn streamed_response_is_redacted_and_keeps_review_locked_until_completion(cx: &mut TestAppContext) {
    let (_handle, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let credential_id = uuid::Uuid::new_v4();
        panel.credentials.insert(
            credential_id,
            zeroize::Zeroizing::new("stream-secret".to_owned()),
        );
        panel.host = "fixture-host".into();
        panel.session_id = "fixture-session".into();
        let revision = panel.request_revision;
        let target = (panel.host.clone(), panel.session_id.clone());
        panel.response_target = Some(target.clone());
        panel.busy = true;
        panel.response_streaming = true;

        assert!(panel.review_target_unavailable().is_some());
        assert!(panel.append_response_delta(revision, &target, "prefix stream-secret suffix", cx));
        assert_eq!(panel.response, "prefix [REDACTED] suffix");
        assert!(panel.review_target_unavailable().is_some());

        // A cancellation/revision change drops a late provider event without
        // allowing it to rebind to the new request.
        panel.invalidate_request(cx);
        assert!(!panel.append_response_delta(revision, &target, "late delta", cx));
        assert!(panel.response.is_empty());
    });
}

#[gpui_kit::test]
fn failed_stream_clears_partial_text_before_review_can_resume(cx: &mut TestAppContext) {
    let (_handle, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel.host = "fixture-host".into();
        panel.session_id = "fixture-session".into();
        let revision = panel.request_revision;
        let target = (panel.host.clone(), panel.session_id.clone());
        panel.response_target = Some(target.clone());
        panel.response = "partial unreviewed output".into();
        panel.busy = true;
        panel.response_streaming = true;

        panel.finish_reply(
            revision,
            target,
            Err(crate::i18n::Message::new("stream failed", "stream failed")),
            cx,
        );
        assert!(panel.response.is_empty());
        assert!(panel.response_target.is_none());
        assert!(panel.suggestions.is_empty());
    });
}

#[gpui_kit::test]
fn local_stream_binds_target_on_first_delta_and_drops_late_revision(cx: &mut TestAppContext) {
    let (_handle, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel.host = "fixture-host".into();
        panel.session_id = "fixture-session".into();
        let revision = panel.request_revision;
        let target = (panel.host.clone(), panel.session_id.clone());
        panel.busy = true;
        panel.response_streaming = true;
        assert!(panel.response_target.is_none());
        assert!(panel.append_local_response_delta(
            revision,
            &target,
            "local untrusted suggestion",
            cx
        ));
        assert_eq!(panel.response, "local untrusted suggestion");
        assert_eq!(panel.response_target, Some(target.clone()));
        panel.invalidate_request(cx);
        assert!(!panel.append_local_response_delta(revision, &target, "late local text", cx));
        assert!(panel.response.is_empty());
    });
}

#[gpui_kit::test]
fn oversized_stream_clears_partial_text_and_target_immediately(cx: &mut TestAppContext) {
    let (_handle, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel.host = "fixture-host".into();
        panel.session_id = "fixture-session".into();
        let revision = panel.request_revision;
        let target = (panel.host.clone(), panel.session_id.clone());
        panel.response_target = Some(target.clone());
        panel.response = "partial".into();
        panel.busy = true;
        panel.response_streaming = true;
        panel.cancellation = Some(RequestCancellation::new());

        let oversized = "x".repeat(MAX_STREAMED_RESPONSE_BYTES);
        let cancellation = panel.cancellation.clone().unwrap();
        assert!(!panel.append_response_delta(revision, &target, &oversized, cx));
        assert!(cancellation.is_cancelled());
        assert_ne!(revision, panel.request_revision);
        panel.finish_reply(revision, target, Ok("```sh\necho late\n```".into()), cx);
        assert!(!panel.busy);
        assert!(!panel.response_streaming);
        assert!(panel.response.is_empty());
        assert!(panel.response_target.is_none());
        assert!(panel.suggestions.is_empty());
        assert!(panel.diagnostic_plan.is_none());
        assert!(panel.review_target_unavailable().is_some());
    });
}

#[gpui_kit::test]
fn terminal_redaction_growth_cannot_restore_review_or_keep_an_old_revision(
    cx: &mut TestAppContext,
) {
    let (_handle, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel
            .credentials
            .insert(uuid::Uuid::new_v4(), Zeroizing::new("xy".into()));
        let revision = panel.request_revision;
        let target = (panel.host.clone(), panel.session_id.clone());
        panel.busy = true;
        panel.response_streaming = true;
        panel.finish_reply(
            revision,
            target.clone(),
            Ok("xy".repeat(MAX_STREAMED_RESPONSE_BYTES / 8)),
            cx,
        );
        assert_ne!(revision, panel.request_revision);
        panel.finish_reply(revision, target, Ok("late".into()), cx);
        assert!(panel.response.is_empty());
        assert!(panel.suggestions.is_empty());
        assert!(panel.response_target.is_none());
        assert!(!panel.busy);
        assert!(!panel.response_streaming);
    });
}

#[gpui_kit::test]
fn unavailable_target_disables_controls_with_localized_reason_and_defensive_guard(
    cx: &mut TestAppContext,
) {
    let (handle, panel) = mount(cx);
    let (observed, _subscription) = observe(&panel, cx);
    for language in [Language::ZhCn, Language::En] {
        for (host, session, missing) in [
            ("", "", true),
            (" \t", "\n", true),
            ("fixture-host", "", false),
            ("", "session-A", false),
        ] {
            cx.update_window(handle, |_, window, cx| {
                set_language(language, cx);
                panel.update(cx, |panel, cx| {
                    panel.set_context(String::new(), host.into(), session.into(), cx);
                    panel.receive_review_response_for_test(
                        "```sh\nprintf 'ordinary-command'\n```".into(),
                        cx,
                    );
                });
                reveal_review(window, cx);
                let review = window.find(("review-suggestion", 0_usize));
                assert!(review.visible());
                let target = window.find(("suggestion-review-target", 0_usize));
                assert_eq!(target.role(), Some(gpui_kit::accesskit::Role::Group));
                let label = target
                    .label()
                    .unwrap_or_else(|| panic!("accessible reason"));
                let expected = match (language, missing) {
                    (Language::ZhCn, true) => "未绑定 SSH 主机和会话",
                    (Language::En, true) => "has no SSH host or session",
                    (Language::ZhCn, false) => "不完整或无效",
                    (Language::En, false) => "incomplete or invalid",
                };
                assert!(target.visible() && label.contains(expected), "{label}");
                assert_inert_review_control(("review-suggestion", 0_usize), &panel, window, cx);
                assert_inert_review_control("build-diagnostic-plan", &panel, window, cx);
                assert!(
                    observed
                        .lock()
                        .unwrap_or_else(|_| panic!("events lock"))
                        .is_empty()
                );
                panel.update(cx, |panel, cx| {
                    panel.suggest(0, cx);
                    panel.build_diagnostic_plan(cx);
                    assert!(panel.diagnostic_plan.is_none());
                    assert!(panel.status.render(cx).contains(expected));
                });
            })
            .unwrap_or_else(|e| panic!("unavailable controls: {e}"));
        }
    }
    assert!(
        observed
            .lock()
            .unwrap_or_else(|_| panic!("events lock"))
            .is_empty()
    );
}

#[gpui_kit::test]
fn exact_captured_command_and_diagnostic_step_emit_only_after_manual_click(
    cx: &mut TestAppContext,
) {
    const COMMAND: &str = "  printf 'review 中文\\n'\n\tprintf 'done'";
    let (handle, panel) = mount(cx);
    let (observed, _subscription) = observe(&panel, cx);
    panel.update(cx, |panel, cx| {
        panel.receive_review_response_for_test(format!("```sh\n{COMMAND}\n```"), cx)
    });
    assert!(
        observed
            .lock()
            .unwrap_or_else(|_| panic!("events lock"))
            .is_empty()
    );
    cx.update_window(handle, |_, window, cx| {
        set_language(Language::En, cx);
        reveal_review(window, cx);
        let target = window.find(("suggestion-review-target", 0_usize));
        assert_eq!(target.role(), Some(gpui_kit::accesskit::Role::Group));
        let label = target
            .label()
            .unwrap_or_else(|| panic!("captured target label"));
        assert!(label.contains("ops@server.example:22") && label.contains("session-A"));
        window.click(("review-suggestion", 0_usize), cx);
    })
    .unwrap_or_else(|e| panic!("manual exact proposal: {e}"));
    // Entity events are delivered after the window update has completed.
    cx.run_until_parked();
    assert_eq!(
        observed
            .lock()
            .unwrap_or_else(|_| panic!("events lock"))
            .as_slice(),
        [(COMMAND.into(), "session-A".into())]
    );
    cx.update_window(handle, |_, window, cx| {
        window.click("build-diagnostic-plan", cx);
        reveal_review(window, cx);
        window.click(("review-diagnostic-step", 0_usize), cx);
    })
    .unwrap_or_else(|e| panic!("manual exact proposals: {e}"));
    cx.run_until_parked();
    assert_eq!(
        *observed.lock().unwrap_or_else(|_| panic!("events lock")),
        [
            (COMMAND.into(), "session-A".into()),
            (COMMAND.into(), "session-A".into())
        ]
    );
}

#[gpui_kit::test]
fn stale_response_target_and_plan_cannot_rebind_to_changed_panel_session(cx: &mut TestAppContext) {
    let (handle, panel) = mount(cx);
    let (observed, _subscription) = observe(&panel, cx);
    panel.update(cx, |panel, cx| {
        panel.receive_review_response_for_test("```sh\nuptime\n```".into(), cx);
        panel.build_diagnostic_plan(cx);
        assert!(panel.diagnostic_plan.is_some());
        // Defensive stale-frame case: the old response survives a field change.
        // Normal explicit capture revokes it instead (checked below).
        panel.session_id = "session-B".into();
        panel.suggest(0, cx);
        panel.suggest_diagnostic_step(0, cx);
        panel.build_diagnostic_plan(cx);
        assert_eq!(
            panel.response_target.as_ref().map(|t| t.1.as_str()),
            Some("session-A")
        );
        assert_eq!(
            panel.diagnostic_plan.as_ref().map(|p| p.session_id()),
            Some("session-A")
        );
    });
    cx.update_window(handle, |_, window, cx| {
        set_language(Language::En, cx);
        reveal_review(window, cx);
        assert_inert_review_control(("review-suggestion", 0_usize), &panel, window, cx);
        assert_inert_review_control(("review-diagnostic-step", 0_usize), &panel, window, cx);
        let target = window.find(("suggestion-review-target", 0_usize));
        assert_eq!(target.role(), Some(gpui_kit::accesskit::Role::Group));
        let label = target.label().unwrap_or_default().to_owned();
        assert!(
            label.contains("session-A")
                && !label.contains("session-B")
                && label.contains("captured target has changed")
        );
        panel.update(cx, |panel, cx| {
            let old_revision = panel.request_revision;
            panel.set_context(
                "new context".into(),
                "new-host".into(),
                "session-B".into(),
                cx,
            );
            panel.finish_reply(
                old_revision,
                ("ops@server.example:22".into(), "session-A".into()),
                Ok("```sh\necho stale\n```".into()),
                cx,
            );
            assert!(
                panel.response.is_empty()
                    && panel.response_target.is_none()
                    && panel.diagnostic_plan.is_none()
            );
        });
    })
    .unwrap_or_else(|e| panic!("stale response target: {e}"));
    assert!(
        observed
            .lock()
            .unwrap_or_else(|_| panic!("events lock"))
            .is_empty()
    );
}

struct ReviewScene(Entity<AssistantPanel>);
impl Render for ReviewScene {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().flex().justify_end().child(
            div()
                .id("review-panel-area")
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

#[gpui_kit::test]
fn long_reply_keeps_target_reason_review_and_progress_reachable_in_minimum_layout(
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
    let catalog = AiProfileCatalog::default();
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
            cx.new(|_| ReviewScene(panel))
        },
    )
    .unwrap_or_else(|e| panic!("minimum review window: {e}"));
    let panel = scene.read_with(cx, |scene, _| scene.0.clone());
    let (observed, _subscription) = observe(&panel, cx);
    for language in [Language::ZhCn, Language::En] {
        for theme in [keelshell_core::Theme::Light, keelshell_core::Theme::Dark] {
            for available in [false, true] {
                for expanded in [false, true] {
                    let before = observed
                        .lock()
                        .unwrap_or_else(|_| panic!("events lock"))
                        .len();
                    cx.update_window(handle, |_, window, cx| {
                        set_language(language, cx);
                        crate::design::apply(theme, Some(window), cx);
                        panel.update(cx, |panel, cx| {
                            let target = if available { ("fixture-host".to_owned(), "fixture-session".to_owned()) } else { (String::new(), String::new()) };
                            panel.set_context("fixed context".into(), target.0.clone(), target.1.clone(), cx);
                            let mut progress = LocalRequestProgress::new(panel.request_revision, target.clone());
                            progress.facts = keelshell_ai::LocalAskStage::ALL.to_vec();
                            progress.expanded = expanded;
                            panel.local_progress = Some(progress);
                            panel.receive_review_response_for_test(format!("{}\n```sh\nuptime\n```", "long explanation 中文\n".repeat(100)), cx);
                        });
                        reveal_review(window, cx);
                        let scroll = window.find("assistant-scroll").bounds();
                        let target = window.find(("suggestion-review-target", 0_usize));
                        assert_eq!(target.role(), Some(gpui_kit::accesskit::Role::Group));
                        let review = window.find(("review-suggestion", 0_usize));
                        assert!(target.visible() && review.visible() && contains(target.bounds(), scroll) && contains(review.bounds(), scroll), "review/target clipped {language:?}/{theme:?}/{available}/{expanded}: target={:?}, review={:?}, scroll={scroll:?}", target.bounds(), review.bounds());
                        if available {
                            window.click(("review-suggestion", 0_usize), cx);
                        } else {
                            assert_inert_review_control(("review-suggestion", 0_usize), &panel, window, cx);
                        }
                        assert!(window.find("assistant-request-bar").visible());
                        assert!(window.find("local-ask-headline").visible());
                        assert!(contains(review.bounds(), window.find("review-panel-area").bounds()));
                    }).unwrap_or_else(|e| panic!("minimum target layout: {e}"));
                    cx.run_until_parked();
                    let events = observed.lock().unwrap_or_else(|_| panic!("events lock"));
                    assert_eq!(events.len(), before + usize::from(available));
                    if available {
                        assert_eq!(
                            events.get(before),
                            Some(&("uptime".into(), "fixture-session".into()))
                        );
                    }
                }
            }
        }
    }
}

#[gpui_kit::test]
fn reply_anchor_repaints_once_without_another_user_event(cx: &mut TestAppContext) {
    let (handle, panel) = mount_with_size(cx, 306., 580.);
    panel.update(cx, |p, cx| {
        let target = (p.host.clone(), p.session_id.clone());
        p.response_target = Some(target.clone());
        p.busy = true;
        p.response_streaming = true;
        assert!(p.append_response_delta(p.request_revision, &target, "first fragment", cx));
    });
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();

    // No mouse, key, timer, or second provider event to wake the view.
    let notifications = std::rc::Rc::new(std::cell::Cell::new(0));
    let ticks = notifications.clone();
    let _observer = cx.update(|cx| cx.observe(&panel, move |_, _| ticks.set(ticks.get() + 1)));
    cx.update_window(handle, |_, window, cx| {
        window.simulate_next_frame(cx);
    })
    .unwrap();
    assert_eq!(notifications.get(), 1, "reveal must notify the idle panel");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let viewport = window.find("assistant-scroll").bounds();
        for id in ["assistant-response-condition", "assistant-response-text"] {
            assert!(
                contains(window.find(id).bounds(), viewport),
                "{id} is clipped"
            );
        }
    })
    .unwrap();
    notifications.set(0);
    cx.update_window(handle, |_, window, cx| {
        window.simulate_next_frame(cx);
    })
    .unwrap();
    assert_eq!(notifications.get(), 0, "do not start a redraw loop");
}

#[gpui_kit::test]
fn narrow_streaming_sidebar_shows_one_complete_review_condition_and_keeps_actions_inert(
    cx: &mut TestAppContext,
) {
    let (handle, panel) = mount_with_size(cx, 320., 580.);
    for (language, pending, verified, receiving) in [
        (
            Language::ZhCn,
            "完整回复通过检查后才能审核",
            "命令栏未自动填入",
            "正在接收回复",
        ),
        (
            Language::En,
            "Review unlocks after",
            "command bar is unchanged",
            "Receiving response",
        ),
    ] {
        cx.update_window(handle, |_, window, cx| {
            set_language(language, cx);
            let (revision, target, preview_revision) = panel.update(cx, |p, cx| {
                p.invalidate_request(cx);
                let target = (p.host.clone(), p.session_id.clone());
                p.response_target = Some(target.clone());
                p.busy = true;
                p.response_streaming = true;
                let rev = p.request_revision;
                assert!(p.append_response_delta(rev, &target, "visible partial answer", cx));
                assert!(p.response_reveal_pending);
                assert!(p.status.render(cx).contains(receiving));
                assert!(!p.can_copy_response(p.response_revision));
                (rev, target, p.response_revision)
            });
            reveal_review(window, cx);
            let header = window.find("assistant-response-header");
            let condition = window.find("assistant-response-condition");
            let scroll = window.find("assistant-scroll").bounds();
            assert!(header.label().is_some_and(|text| text.contains(pending)));
            assert!(condition.visible() && contains(condition.bounds(), header.bounds()));
            assert!(contains(condition.bounds(), scroll));
            assert!(window.find("assistant-response-text").visible());
            assert!(window.try_find("assistant-response-target").is_none());
            assert!(window.try_find("diagnostic-review-target").is_none());
            assert_inert_review_control("copy-ai-reply", &panel, window, cx);
            assert_inert_review_control("build-diagnostic-plan", &panel, window, cx);
            panel.update(cx, |p, cx| {
                assert!(!p.response_reveal_pending);
                assert!(p.append_response_delta(revision, &target, " continues", cx));
                assert!(
                    !p.response_reveal_pending,
                    "do not reset the scroll position for each delta"
                );
                p.finish_reply(revision, target, Ok("verified answer".into()), cx);
                assert!(
                    p.response_reveal_pending,
                    "a verified replacement reopens the review header"
                );
                assert!(!p.can_copy_response(preview_revision));
                assert!(p.can_copy_response(p.response_revision));
            });
            reveal_review(window, cx);
            let header = window.find("assistant-response-header");
            let condition = window.find("assistant-response-condition");
            assert!(header.label().is_some_and(|text| text.contains(verified)));
            assert!(condition.visible() && contains(condition.bounds(), header.bounds()));
            assert!(contains(
                condition.bounds(),
                window.find("assistant-scroll").bounds()
            ));
            let target = window.find("assistant-response-target");
            assert_eq!(target.role(), Some(gpui_kit::accesskit::Role::Group));
            assert!(target.visible());
            assert!(target.label().is_some_and(|text| text.contains("SSH")));
            assert!(window.try_find("diagnostic-review-target").is_none());
        })
        .unwrap_or_else(|error| panic!("narrow streaming panel: {error}"));
    }
}
