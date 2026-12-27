//! History cleanup and explicit acknowledgements keep uncertain actions distinct.
use super::*;
use crate::workspace::modal_scope::ModalKind;
use gpui_kit::{App, ElementId, Window};

async fn held_unknown(h: &Harness, cx: &mut TestAppContext) -> uuid::Uuid {
    h.grant(
        0,
        &[
            ToolKind::ListSessions,
            ToolKind::ProposeCommand,
            ToolKind::GetActionStatus,
        ],
        "",
        cx,
    )
    .await;
    let target = h.target(cx).await;
    let before = h.command.requests().len();
    let id = h.propose(target, "hold", cx).await;
    h.fixture
        .workspace
        .update(cx, |view, cx| view.review_mcp_action(id, true, cx));
    cx.wait_for(h.fixture.window, Duration::from_secs(7), |_, _| {
        h.command.requests().len() > before
    })
    .await;
    h.grant(
        0,
        &[
            ToolKind::ListSessions,
            ToolKind::ProposeCommand,
            ToolKind::GetActionStatus,
        ],
        "",
        cx,
    )
    .await;
    assert!(matches!(
        h.fixture
            .workspace
            .read_with(cx, |view, _| view.mcp_test_state(id)),
        Some(ActionState::OutcomeUnknown)
    ));
    id
}

fn reveal_in_history(window: &mut Window, id: ElementId, cx: &mut App) {
    window.render_frame(cx);
    let bounds = window.find(id.clone()).bounds();
    let viewport = window.find("mcp-scroll").bounds();
    window.scroll(
        "mcp-scroll",
        ScrollDelta::Pixels(point(px(0.), viewport.center().y - bounds.center().y)),
        cx,
    );
    window.render_frame(cx);
    assert!(window.find(id).visible());
}

fn click_in_history(h: &Harness, id: impl Into<ElementId>, cx: &mut TestAppContext) {
    let id = id.into();
    cx.update_window(h.fixture.window, |_, window, cx| {
        reveal_in_history(window, id.clone(), cx);
        window.click(id, cx);
        window.render_frame(cx);
    })
    .checked("click the reachable history control");
}

#[gpui_kit::test]
async fn mcp_commands_show_distinct_literals_and_send_only_the_approved_bytes(
    cx: &mut TestAppContext,
) {
    let h = Harness::new(cx);
    h.grant(
        0,
        &[
            ToolKind::ListSessions,
            ToolKind::ProposeCommand,
            ToolKind::GetActionStatus,
        ],
        "",
        cx,
    )
    .await;
    let target = h.target(cx).await;
    // These produced identical previews before literal introducers were escaped.
    let command = "printf '\t \\u{0009}'\r\n";
    let real = h.propose(target, command, cx).await;
    // A short first proposal should be reviewable immediately on a desktop.
    // Keep both decisions in the viewport without moving the user's scroll
    // position when new proposals arrive or the language changes.
    cx.update_window(h.fixture.window, |_, window, cx| {
        for language in [Language::ZhCn, Language::En] {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            let viewport = window.find("mcp-scroll").bounds();
            let status = window.find("mcp-status").bounds();
            let footer = window.find("mcp-disable").bounds();
            assert!(viewport.bottom() <= status.origin.y && status.bottom() <= footer.origin.y);
            for part in ["execute", "reject", "review-note", "command-preview"] {
                let item = window.find(format!("mcp-{part}-{real}"));
                let bounds = item.bounds();
                assert!(
                    item.visible()
                        && bounds.origin.x >= viewport.origin.x
                        && bounds.right() <= viewport.right()
                        && bounds.origin.y >= viewport.origin.y
                        && bounds.bottom() <= viewport.bottom(),
                    "{language:?} first {part} clipped: {bounds:?} in {viewport:?}",
                );
            }
        }
    })
    .checked("reach both first command decisions without scrolling");
    let literal = h
        .propose(target, "printf '\\u{0009} \\u{0009}'\r\n", cx)
        .await;
    let check_cards = |window: &mut Window, cx: &mut App| {
        for language in [Language::ZhCn, Language::En] {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            for (id, expected) in [
                (real, "printf '\\u{0009} \\u{005c}u{0009}'\\u{000d}\n"),
                (
                    literal,
                    "printf '\\u{005c}u{0009} \\u{005c}u{0009}'\\u{000d}\n",
                ),
            ] {
                assert_eq!(
                    window.find(format!("mcp-command-preview-{id}")).label(),
                    Some(expected)
                );
                let note = window.find(format!("mcp-review-note-{id}"));
                let label = note.label().checked_option("independent command ending");
                assert!(label.starts_with(i18n::t(
                    cx,
                    "命令末尾 · CRLF\n",
                    "Command ending · CRLF\n"
                )));
                assert!(label.contains(r"\u{005c}"));
                assert!(label.contains(i18n::t(
                    cx,
                    "其他控制字符和部分不可见字符",
                    "Other control characters and some invisible characters"
                )));
            }
        }
    };
    cx.update_window(h.fixture.window, |_, window, cx| check_cards(window, cx))
        .checked("review both immutable commands");
    click_in_history(&h, format!("mcp-reject-{literal}"), cx);
    assert!(matches!(
        h.fixture
            .workspace
            .read_with(cx, |view, _| view.mcp_test_state(literal)),
        Some(ActionState::Rejected)
    ));
    assert_eq!(
        h.call(
            "keelshell_get_action_status",
            json!({"target":target, "action_id":literal}),
            cx,
        )
        .await
        .checked("the client sees the rejected literal proposal")["state"],
        "rejected"
    );
    assert!(h.command.requests().is_empty());
    click_in_history(&h, format!("mcp-execute-{real}"), cx);
    cx.wait_for(h.fixture.window, Duration::from_secs(7), |_, cx| {
        h.fixture
            .workspace
            .update(cx, |view, cx| view.maintain_mcp(cx));
        matches!(
            h.fixture.workspace.read(cx).mcp_test_state(real),
            Some(ActionState::Succeeded)
        )
    })
    .await;
    assert_eq!(h.command.requests(), vec![command.as_bytes().to_vec()]);
    cx.update_window(h.fixture.window, |_, window, cx| {
        check_cards(window, cx);
        let output = window.find(format!("mcp-output-{real}"));
        let text = output.label().checked_option("escaped peer output");
        assert!(text.contains(r"\u{001b}[31mraw") && !text.contains('\u{001b}'));
        assert!(
            window
                .try_find(format!("mcp-output-truncated-{real}"))
                .is_none()
        );
    })
    .checked("history preserves both proposals and the visible output");
}

#[gpui_kit::test]
async fn mcp_stdout_limit_shows_a_separate_notice_and_regrant_clears_both(cx: &mut TestAppContext) {
    let h = Harness::new(cx);
    let tools = [
        ToolKind::ListSessions,
        ToolKind::ProposeCommand,
        ToolKind::GetActionStatus,
    ];
    h.grant(0, &tools, "", cx).await;
    let target = h.target(cx).await;
    let exact = h.propose(target, "fixture-mcp-output-exact", cx).await;
    let long = h.propose(target, "fixture-mcp-output-long", cx).await;
    assert!(h.command.requests().is_empty());
    for id in [exact, long] {
        click_in_history(&h, format!("mcp-execute-{id}"), cx);
        cx.wait_for(h.fixture.window, Duration::from_secs(7), |_, cx| {
            h.fixture.workspace.update(cx, |view, cx| {
                view.maintain_mcp(cx);
                matches!(view.mcp_test_state(id), Some(ActionState::Succeeded))
            })
        })
        .await;
    }

    // The decoded values agree through scalar 4096. A visible ellipsis
    // belongs to both peer replies and must not be the truncation signal.
    let expected = format!(r"{}\u{{e007f}}…", "a ".repeat(2047));
    cx.update_window(h.fixture.window, |_, window, cx| {
        for language in [Language::ZhCn, Language::En] {
            i18n::set_language(language, cx);
            let notice = format!("mcp-output-truncated-{long}");
            reveal_in_history(window, notice.clone().into(), cx);
            for id in [exact, long] {
                assert_eq!(
                    window.find(format!("mcp-output-{id}")).label(),
                    Some(expected.as_str())
                );
            }
            assert!(
                window
                    .try_find(format!("mcp-output-truncated-{exact}"))
                    .is_none()
            );
            let warning = window.find(notice);
            assert_eq!(
                warning.label(),
                Some(i18n::t(
                    cx,
                    "输出已截断，仅显示原文前 4096 个字符（按 Unicode 标量值计）。",
                    "Output truncated to 4096 Unicode scalar values before escaping."
                ))
            );
            let bottom = warning.bounds().bottom();
            let output = window.find(format!("mcp-output-{long}")).bounds();
            assert!(bottom <= output.origin.y && output.size.height > px(0.));
        }
    })
    .checked("show the warning outside the output in both languages");

    h.grant(0, &tools, "", cx).await;
    assert_ne!(h.target(cx).await, target);
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        let view = h.fixture.workspace.read(cx);
        for id in [exact, long] {
            assert!(matches!(
                view.mcp_test_state(id),
                Some(ActionState::Succeeded)
            ));
            assert_eq!(view.mcp_test_output(id), Some(""));
            assert!(window.try_find(format!("mcp-output-{id}")).is_none());
            assert!(
                window
                    .try_find(format!("mcp-output-truncated-{id}"))
                    .is_none()
            );
        }
    })
    .checked("replacing the lease clears both previews and the separate warning");
    click_in_history(&h, "mcp-clear-actions", cx);
    assert_eq!(
        h.fixture
            .workspace
            .read_with(cx, |view, _| view.mcp_test_action_count()),
        0
    );
    h.fixture
        .workspace
        .update(cx, |view, _| view.mcp_test_disable());
    h.wait_for_disabled_cleanup(cx).await;
    assert_eq!(
        h.command.requests(),
        vec![
            b"fixture-mcp-output-exact".to_vec(),
            b"fixture-mcp-output-long".to_vec()
        ]
    );
    assert!(h.panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
async fn mcp_history_clear_preserves_unknown_pending_and_window_close_hold(
    cx: &mut TestAppContext,
) {
    let h = Harness::new(cx);
    let unknown = held_unknown(&h, cx).await;
    let target = h.target(cx).await;
    let pending = h.propose(target, "must remain pending", cx).await;
    let rejected = h.propose(target, "must not execute", cx).await;
    h.fixture.workspace.update(cx, |view, cx| {
        view.review_mcp_action(rejected, false, cx);
        // A direct/stale confirmation without an open review has no effect.
        view.acknowledge_mcp_unknown(unknown, cx);
        assert_eq!(view.mcp_test_unknown_acknowledged(unknown), Some(false));
    });
    click_in_history(&h, "mcp-clear-actions", cx);
    h.fixture.workspace.read_with(cx, |view, _| {
        assert!(view.mcp_test_state(rejected).is_none());
        assert!(matches!(
            view.mcp_test_state(pending),
            Some(ActionState::PendingReview)
        ));
        assert!(matches!(
            view.mcp_test_state(unknown),
            Some(ActionState::OutcomeUnknown)
        ));
        assert_eq!(view.mcp_test_unknown_acknowledged(unknown), Some(false));
    });
    h.fixture
        .workspace
        .update(cx, |view, _| view.mcp_test_disable());
    h.wait_for_disabled_cleanup(cx).await;
    click_in_history(&h, "mcp-clear-actions", cx);
    h.fixture.workspace.read_with(cx, |view, _| {
        assert!(view.mcp_test_state(pending).is_none());
        assert!(matches!(
            view.mcp_test_state(unknown),
            Some(ActionState::OutcomeUnknown)
        ));
        assert!(!view.mcp.window_close_idle());
    });
    assert_eq!(h.command.requests(), vec![b"hold".to_vec()]);
    assert_eq!(
        h.files.filesystem.transfer_writes_started(),
        h.initial_writes
    );
}

#[gpui_kit::test]
async fn mcp_unknown_review_cancel_and_confirm_preserve_original_state_without_replay(
    cx: &mut TestAppContext,
) {
    let h = Harness::new(cx);
    let id = held_unknown(&h, cx).await;
    h.fixture
        .workspace
        .update(cx, |view, _| view.mcp_test_disable());
    h.wait_for_disabled_cleanup(cx).await;
    click_in_history(&h, format!("mcp-unknown-review-{id}"), cx);
    cx.update_window(h.fixture.window, |_, window, cx| {
        assert_eq!(
            h.fixture.workspace.read(cx).active_modal(),
            Some(ModalKind::McpUnknownReview)
        );
        assert!(window.try_find("mcp-disable").is_none());
        for language in [Language::ZhCn, Language::En] {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            assert_eq!(
                window.find("mcp-unknown-review-content").label(),
                Some("hold")
            );
            let note = window.find("mcp-unknown-review-note");
            let label = note.label().checked_option("independent command ending");
            assert!(label.starts_with(i18n::t(
                cx,
                "命令末尾 · 无末尾换行\n",
                "Command ending · no final newline\n"
            )));
        }
        window.press("escape", cx);
        window.render_frame(cx);
        assert_eq!(
            h.fixture.workspace.read(cx).active_modal(),
            Some(ModalKind::Mcp)
        );
    })
    .checked("escape leaves the unknown acknowledgement unconsumed");
    click_in_history(&h, format!("mcp-unknown-review-{id}"), cx);
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.click("mcp-unknown-review-cancel", cx);
        window.render_frame(cx);
    })
    .checked("cancel keeps the close hold");
    h.fixture.workspace.read_with(cx, |view, _| {
        assert_eq!(view.mcp_test_unknown_acknowledged(id), Some(false));
        assert!(!view.mcp.window_close_idle());
    });
    click_in_history(&h, format!("mcp-unknown-review-{id}"), cx);
    cx.update_window(h.fixture.window, |_, window, cx| {
        assert!(window.find("mcp-unknown-review-identity").label().is_some());
        window.click("mcp-unknown-review-confirm", cx);
        window.render_frame(cx);
        assert_eq!(
            h.fixture.workspace.read(cx).active_modal(),
            Some(ModalKind::Mcp)
        );
        assert_eq!(window.find("mcp-clear-actions").disabled(), Some(true));
    })
    .checked("explicitly acknowledge the exact unknown outcome");
    h.fixture.workspace.read_with(cx, |view, _| {
        assert_eq!(view.mcp_test_unknown_acknowledged(id), Some(true));
        assert!(matches!(
            view.mcp_test_state(id),
            Some(ActionState::OutcomeUnknown)
        ));
        assert!(view.mcp.window_close_idle());
        assert_eq!(view.mcp_test_output(id), Some(""));
    });
    assert_eq!(h.command.requests(), vec![b"hold".to_vec()]);
}

#[gpui_kit::test]
async fn mcp_unknown_review_rejects_a_confirmation_for_another_action(cx: &mut TestAppContext) {
    let h = Harness::new(cx);
    let first = held_unknown(&h, cx).await;
    let second = held_unknown(&h, cx).await;
    h.fixture.workspace.update(cx, |view, cx| {
        view.open_mcp_unknown_review(first, cx);
    });
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        window.press("escape", cx);
        window.render_frame(cx);
    })
    .checked("dismiss the first review");
    h.fixture.workspace.update(cx, |view, cx| {
        view.open_mcp_unknown_review(second, cx);
        view.acknowledge_mcp_unknown(first, cx);
        assert_eq!(view.mcp.unknown_reviewing, Some(second));
        assert_eq!(view.mcp_test_unknown_acknowledged(first), Some(false));
        assert_eq!(view.mcp_test_unknown_acknowledged(second), Some(false));
    });
    cx.update_window(h.fixture.window, |_, window, cx| {
        window.render_frame(cx);
        window.click("mcp-unknown-review-confirm", cx);
        window.render_frame(cx);
    })
    .checked("acknowledge only the currently reviewed action");
    h.fixture.workspace.read_with(cx, |view, _| {
        assert_eq!(view.mcp_test_unknown_acknowledged(first), Some(false));
        assert_eq!(view.mcp_test_unknown_acknowledged(second), Some(true));
        assert!(matches!(
            view.mcp_test_state(first),
            Some(ActionState::OutcomeUnknown)
        ));
        assert!(matches!(
            view.mcp_test_state(second),
            Some(ActionState::OutcomeUnknown)
        ));
    });
    assert_eq!(
        h.command.requests(),
        vec![b"hold".to_vec(), b"hold".to_vec()]
    );
}
