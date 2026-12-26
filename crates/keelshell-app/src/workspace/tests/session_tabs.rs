//! Actual GPUI bounds and pointer routing; these are not native desktop screenshots.
use super::*;
use crate::workspace::CloseTab;
use crate::{
    terminal::TransportState,
    workspace::{SessionTabProjection, SessionTabStatus},
};
use gpui_kit::{InteractiveElement, MouseButton, Styled, Window, div};
use keelshell_session::ShellEnd;
use std::time::Duration;
use tokio::sync::watch;

fn render_and_reveal(window: &mut Window, cx: &mut gpui_kit::App) {
    window.render_frame(cx);
    window.simulate_next_frame(cx);
    window.render_frame(cx);
}

fn assert_active_close_visible(fixture: &Fixture, window: &Window, cx: &gpui_kit::App) {
    let active = fixture.workspace.read(cx).active;
    let viewport = window.find("session-tabs").bounds();
    let close = window.find(("close-tab", active));
    let bounds = close.bounds();
    assert!(close.visible());
    assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
    assert!(
        bounds.left() >= viewport.left(),
        "close is left-clipped: {bounds:?} / {viewport:?}"
    );
    assert!(
        bounds.right() <= viewport.right(),
        "close is right-clipped: {bounds:?} / {viewport:?}"
    );
    assert!(bounds.top() >= viewport.top() && bounds.bottom() <= viewport.bottom());
    let title = window.find(("session-tab-title", active)).bounds();
    assert!(title.size.width > px(0.));
    assert!(
        title.right() <= bounds.left(),
        "title overlaps close: {title:?} / {bounds:?}"
    );
}

fn session_navigation_shortcut(direction: &str) -> String {
    format!(
        "{}-alt-{direction}",
        if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        }
    )
}

#[gpui_kit::test]
fn long_session_titles_keep_close_visible_in_both_languages_and_window_sizes(
    cx: &mut TestAppContext,
) {
    for width in [900., 1100., 1279., 1280., 1440.] {
        let fixture = mount_sized(cx, Vec::new(), width, 580.);
        let panes = attach_remote_panes(&fixture, cx);
        cx.update_window(fixture.window, |_, window, cx| {
            for (index, pane) in panes.iter().enumerate() {
                pane.terminal.update(cx, |terminal, cx| {
                    terminal.title = format!(
                        "超长远程会话-{index}-production-readonly@host.example.invalid:22222"
                    );
                    cx.notify();
                });
            }
            for language in [Language::ZhCn, Language::En] {
                i18n::set_language(language, cx);
                for assistant in [false, true] {
                    for active in 0..panes.len() {
                        fixture.workspace.update(cx, |workspace, cx| {
                            workspace.show_assistant = assistant;
                            workspace.active = active;
                            cx.notify();
                        });
                        render_and_reveal(window, cx);
                        assert_active_close_visible(&fixture, window, cx);
                    }
                }
            }
        })
        .checked("measure real bilingual long-title close controls");
        assert!(panes.iter().all(|pane| writes(pane).is_empty()));
    }
}

#[gpui_kit::test]
fn compact_session_tabs_keep_scroll_surface_and_close_controls_inside_strip(
    cx: &mut TestAppContext,
) {
    let fixture = mount_sized(cx, Vec::new(), 480., 580.);
    let panes: Vec<_> = (0..2)
        .flat_map(|_| attach_remote_panes(&fixture, cx))
        .collect();
    cx.update_window(fixture.window, |_, window, cx| {
        fixture.workspace.update(cx, |workspace, cx| {
            workspace.tabs = panes.iter().map(|pane| pane.terminal.clone()).collect();
            workspace.active = panes.len().saturating_sub(1);
            cx.notify();
        });
        i18n::set_language(Language::En, cx);
        render_and_reveal(window, cx);

        let strip = window.find("session-strip").bounds();
        let tabs = window.find("session-tabs").bounds();
        let actions = window.find("session-actions-group").bounds();
        assert!(tabs.size.width > px(0.) && tabs.size.height > px(0.));
        assert!(tabs.left() >= strip.left() && tabs.right() <= strip.right());
        assert!(actions.left() >= tabs.right() && actions.right() <= strip.right());
        assert_active_close_visible(&fixture, window, cx);

        // The active tab is deliberately the final item. A horizontal wheel
        // must reveal it without remapping onto the surrounding workspace.
        window.scroll(
            "session-tabs",
            ScrollDelta::Pixels(point(px(-100_000.), px(0.))),
            cx,
        );
        render_and_reveal(window, cx);
        assert_active_close_visible(&fixture, window, cx);
    })
    .checked("exercise compact session tab overflow and close reachability");
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
fn session_strip_groups_keep_navigation_accessible_at_compact_and_wide_widths(
    cx: &mut TestAppContext,
) {
    let fixture = mount_sized(cx, Vec::new(), 1440., 580.);
    let panes: Vec<_> = (0..3)
        .flat_map(|_| attach_remote_panes(&fixture, cx))
        .collect();
    cx.update_window(fixture.window, |_, window, cx| {
        fixture.workspace.update(cx, |workspace, cx| {
            workspace.tabs = panes.iter().map(|pane| pane.terminal.clone()).collect();
            workspace.active = 1;
            cx.notify();
        });
        for (width, language) in [(1440., Language::ZhCn), (900., Language::En)] {
            window.resize(size(px(width), px(580.)));
            window.bounds_changed(cx);
            i18n::set_language(language, cx);
            render_and_reveal(window, cx);

            let strip = window.find("session-strip").bounds();
            let content = window.find("session-content-group");
            let actions = window.find("session-actions-group");
            let divider = window.find("session-action-divider");
            assert!(content.visible() && actions.visible() && divider.visible());
            assert!(content.bounds().left() >= strip.left());
            assert!(content.bounds().right() <= actions.bounds().left());
            assert!(actions.bounds().right() <= strip.right());
            assert!(divider.bounds().left() >= actions.bounds().left());
            assert!(divider.bounds().right() <= actions.bounds().right());
            assert_eq!(
                window.find("session-strip").label(),
                Some(if language == Language::ZhCn {
                    "SSH 会话导航"
                } else {
                    "SSH session navigation"
                })
            );
            assert_eq!(
                window.find("previous-session").label(),
                Some(if language == Language::ZhCn {
                    "上一个 SSH 会话"
                } else {
                    "Previous SSH session"
                })
            );
            assert_eq!(
                window.find("next-session").label(),
                Some(if language == Language::ZhCn {
                    "下一个 SSH 会话"
                } else {
                    "Next SSH session"
                })
            );
            assert_eq!(
                window.find("new-session").label(),
                Some(if language == Language::ZhCn {
                    "新建 SSH 会话"
                } else {
                    "New SSH session"
                })
            );
        }
    })
    .checked("keep grouped session navigation inside the strip in both layouts");
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
fn navigation_reveals_and_closes_the_selected_session_without_sending_drafts(
    cx: &mut TestAppContext,
) {
    let fixture = mount_sized(cx, Vec::new(), 900., 580.);
    let panes: Vec<_> = (0..3)
        .flat_map(|_| attach_remote_panes(&fixture, cx))
        .collect();
    let identities: Vec<_> = panes.iter().map(|pane| pane.terminal.entity_id()).collect();
    cx.update_window(fixture.window, |_, window, cx| {
        i18n::set_language(Language::En, cx);
        fixture.workspace.update(cx, |workspace, cx| {
            workspace.tabs = panes.iter().map(|pane| pane.terminal.clone()).collect();
            workspace.active = 0;
            // The helper mounts each pair separately. This test assembles them
            // into one new ordered pane, rather than retaining the final
            // helper pair's local order ahead of the other sessions.
            workspace.session_panes = crate::workspace::pane_sessions::SessionPanes::new();
            assert!(workspace.sync_session_panes());
            workspace.command.update(cx, |input, cx| {
                input.set_value("printf '尚未发送'", window, cx);
            });
            cx.notify();
        });
        render_and_reveal(window, cx);
        assert_active_close_visible(&fixture, window, cx);
        window.click("previous-session", cx);
        assert_eq!(fixture.workspace.read(cx).active, 0);
        for expected in 1..panes.len() {
            window.click("next-session", cx);
            render_and_reveal(window, cx);
            assert_eq!(fixture.workspace.read(cx).active, expected);
            assert_active_close_visible(&fixture, window, cx);
        }
        window.click("next-session", cx);
        assert_eq!(fixture.workspace.read(cx).active, panes.len() - 1);
        window.click(("close-tab", panes.len() - 1), cx);
        render_and_reveal(window, cx);
        let workspace = fixture.workspace.read(cx);
        assert_eq!(workspace.tabs.len(), panes.len() - 1);
        assert_eq!(workspace.active, panes.len() - 2);
        assert_eq!(
            workspace
                .tabs
                .iter()
                .map(Entity::entity_id)
                .collect::<Vec<_>>(),
            identities[..identities.len() - 1]
        );
        assert_eq!(workspace.command.read(cx).value(), "printf '尚未发送'");
        assert_active_close_visible(&fixture, window, cx);
        window.click("previous-session", cx);
        render_and_reveal(window, cx);
        assert_eq!(fixture.workspace.read(cx).active, panes.len() - 3);
        assert_active_close_visible(&fixture, window, cx);
    })
    .checked("navigate and close real session controls at minimum width");
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
fn keyboard_session_navigation_keeps_the_active_target_and_exposes_count(cx: &mut TestAppContext) {
    let fixture = mount_sized(cx, Vec::new(), 900., 580.);
    let panes: Vec<_> = (0..3)
        .flat_map(|_| attach_remote_panes(&fixture, cx))
        .collect();
    cx.update_window(fixture.window, |_, window, cx| {
        super::super::bind_keys(cx);
        fixture.workspace.update(cx, |workspace, cx| {
            workspace.tabs = panes[..3]
                .iter()
                .map(|pane| pane.terminal.clone())
                .collect();
            workspace.active = 1;
            workspace.command.update(cx, |input, cx| {
                input.set_value("printf '键盘导航草稿'", window, cx);
            });
            cx.notify();
        });
        render_and_reveal(window, cx);
        assert_eq!(
            window.find("session-count").label(),
            Some("3 个会话"),
            "Chinese session count"
        );
        window.press(&session_navigation_shortcut("right"), cx);
        render_and_reveal(window, cx);
        assert_eq!(fixture.workspace.read(cx).active, 2);
        assert_active_close_visible(&fixture, window, cx);
        window.press(&session_navigation_shortcut("left"), cx);
        render_and_reveal(window, cx);
        assert_eq!(fixture.workspace.read(cx).active, 1);
        assert_eq!(
            fixture.workspace.read(cx).command.read(cx).value(),
            "printf '键盘导航草稿'"
        );
        i18n::set_language(Language::En, cx);
        render_and_reveal(window, cx);
        assert_eq!(window.find("session-count").label(), Some("3 sessions"));
        let session_strip = window.find("session-strip");
        let description = session_strip
            .description()
            .checked_option("session shortcut description");
        assert!(description.contains("Command/Control"));
    })
    .checked("navigate sessions from the keyboard without changing the reviewed draft");
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
fn session_tabs_project_lifecycle_statuses_bilingually_and_use_registry_colors(
    cx: &mut TestAppContext,
) {
    let fixture = mount_sized(cx, Vec::new(), 900., 580.);
    let mut panes = attach_remote_panes(&fixture, cx);
    panes.extend(attach_remote_panes(&fixture, cx));
    let panes = &panes[..3];
    let (closed_sender, closed_source) = watch::channel(TransportState::Starting);
    let (ready_sender, ready_source) = watch::channel(TransportState::Starting);
    let (ended_sender, ended_source) = watch::channel(TransportState::Starting);
    for (pane, source) in [
        (&panes[0].terminal, closed_source),
        (&panes[1].terminal, ready_source),
        (&panes[2].terminal, ended_source),
    ] {
        pane.update(cx, |terminal, _| terminal.attach_lifecycle(source));
    }
    cx.update(|cx| {
        for pane in panes {
            assert!(pane.terminal.read(cx).subscribe_lifecycle().is_some());
        }
        i18n::set_language(Language::En, cx);
    });
    cx.update_window(fixture.window, |_, _, cx| {
        fixture.workspace.update(cx, |workspace, cx| {
            workspace.tabs = panes.iter().map(|pane| pane.terminal.clone()).collect();
            workspace.active = 1;
            cx.notify();
        });
    })
    .checked("mount lifecycle-backed session tabs");

    cx.update_window(fixture.window, |_, window, cx| {
        let visual = crate::design::palette(cx);
        render_and_reveal(window, cx);
        let starting = [
            (
                SessionTabStatus::Pending,
                "Status: Starting…",
                visual.warning,
            ),
            (
                SessionTabStatus::Pending,
                "Status: Starting…",
                visual.warning,
            ),
            (
                SessionTabStatus::Pending,
                "Status: Starting…",
                visual.warning,
            ),
        ];
        for (index, (expected_state, expected_description, expected_color)) in
            starting.into_iter().enumerate()
        {
            assert_eq!(
                window.find(("session-tab", index)).description(),
                Some(expected_description),
                "starting description for tab {index}"
            );
            let terminal = panes[index].terminal.read(cx);
            assert_eq!(
                SessionTabProjection::from_terminal(terminal).status,
                expected_state,
                "starting lifecycle projection for tab {index}"
            );
            assert_eq!(
                expected_state.color(visual),
                expected_color,
                "starting registry color mapping for tab {index}"
            );
        }
        ready_sender.send_replace(TransportState::Ready);
        ended_sender.send_replace(TransportState::Ended(ShellEnd::Exited { code: 0 }));
        drop(closed_sender);
        // The producer can disappear between two foreground polls. The
        // rendered projection must fail closed before any poll catches up.
        render_and_reveal(window, cx);
        let before_poll = [
            (
                SessionTabStatus::Ended,
                "Status: SSH connection ended; cause unknown",
            ),
            (SessionTabStatus::Connected, "Status: Connected"),
            (SessionTabStatus::Ended, "Status: Exited (0)"),
        ];
        for (index, (expected_state, expected_description)) in before_poll.into_iter().enumerate() {
            assert_eq!(
                window.find(("session-tab", index)).description(),
                Some(expected_description),
                "pre-poll lifecycle description for tab {index}"
            );
            assert_eq!(
                SessionTabProjection::from_terminal(panes[index].terminal.read(cx)).status,
                expected_state,
                "pre-poll lifecycle projection for tab {index}"
            );
        }
        for pane in panes {
            pane.terminal.update(cx, |terminal, cx| {
                terminal.poll_lifecycle_for_test();
                cx.notify();
            });
        }
        render_and_reveal(window, cx);
        let expected = [
            (
                SessionTabStatus::Ended,
                "Status: SSH connection ended; cause unknown",
                visual.muted,
            ),
            (
                SessionTabStatus::Connected,
                "Status: Connected",
                visual.success,
            ),
            (SessionTabStatus::Ended, "Status: Exited (0)", visual.muted),
        ];
        for (index, (expected_state, expected_description, expected_color)) in
            expected.into_iter().enumerate()
        {
            let dot = window.find(("session-status-dot", index));
            assert!(dot.visible());
            assert!(dot.bounds().size.width >= px(6.));
            assert!(dot.bounds().size.height >= px(6.));
            let tab = window.find(("session-tab", index));
            assert_eq!(
                tab.description(),
                Some(expected_description),
                "English lifecycle description for tab {index}"
            );
            let terminal = panes[index].terminal.read(cx);
            assert_eq!(
                SessionTabProjection::from_terminal(terminal).status,
                expected_state,
                "lifecycle projection for tab {index}"
            );
            assert_eq!(
                expected_state.color(visual),
                expected_color,
                "registry color mapping for tab {index}"
            );
        }
        i18n::set_language(Language::ZhCn, cx);
        render_and_reveal(window, cx);
        let expected_zh = [
            "状态: SSH 连接已结束，原因未知",
            "状态: 已连接",
            "状态: 会话已退出（0）",
        ];
        for (index, expected_description) in expected_zh.into_iter().enumerate() {
            assert_eq!(
                window.find(("session-tab", index)).description(),
                Some(expected_description),
                "Chinese lifecycle description for tab {index}"
            );
        }
        assert_active_close_visible(&fixture, window, cx);
    })
    .checked("project lifecycle state into bilingual session tabs");
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
fn session_tab_close_action_exposes_bilingual_tooltip_semantics(cx: &mut TestAppContext) {
    let fixture = mount_sized(cx, Vec::new(), 900., 580.);
    let panes = attach_remote_panes(&fixture, cx);
    cx.update_window(fixture.window, |_, window, cx| {
        i18n::set_language(Language::En, cx);
        render_and_reveal(window, cx);
        window.hover(("close-tab", 0_usize), cx);
    })
    .checked("hover the real session close button");
    cx.run_until_parked();
    cx.dispatcher.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update_window(fixture.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("localized-tooltip-content").label(),
            Some("Close SSH session")
        );
        i18n::set_language(Language::ZhCn, cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("localized-tooltip-content").label(),
            Some("关闭 SSH 会话")
        );
    })
    .checked("expose the session close tooltip in both languages");
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
fn session_status_dot_render_style_uses_the_projected_registry_color(cx: &mut TestAppContext) {
    let fixture = mount_sized(cx, Vec::new(), 900., 580.);
    let panes = attach_remote_panes(&fixture, cx);
    cx.update_window(fixture.window, |_, window, cx| {
        let visual = crate::design::palette(cx);
        let projection = SessionTabProjection::from_terminal(panes[0].terminal.read(cx));
        let mut dot = div().id("status-dot-style-probe");
        super::super::apply_session_status_dot_style(&mut dot, &projection, visual);
        assert_eq!(
            dot.style().background,
            Some(gpui_kit::rgb(projection.color(visual)).into())
        );
        window.render_frame(cx);
    })
    .checked("bind the rendered status dot to the registry color");
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
fn painted_close_resolves_its_session_after_another_tab_is_removed(cx: &mut TestAppContext) {
    let fixture = mount_sized(cx, Vec::new(), 1440., 580.);
    let panes: Vec<_> = (0..2)
        .flat_map(|_| attach_remote_panes(&fixture, cx))
        .collect();
    cx.update_window(fixture.window, |_, window, cx| {
        fixture.workspace.update(cx, |workspace, cx| {
            workspace.tabs = panes[..3]
                .iter()
                .map(|pane| pane.terminal.clone())
                .collect();
            workspace.active = 2;
            cx.notify();
        });
        render_and_reveal(window, cx);
        let position = window.find(("close-tab", 2_usize)).bounds().center();
        // Keep the painted listeners: the table can change in a foreground
        // turn before the platform delivers the pointer activation.
        fixture.workspace.update(cx, |workspace, cx| {
            workspace.active = 1;
            workspace.close_tab(&CloseTab, window, cx);
        });
        for input in [
            gpui_kit::MouseDownEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
        ] {
            window.dispatch_event(input, cx);
        }
        let workspace = fixture.workspace.read(cx);
        assert_eq!(workspace.tabs.len(), 1);
        assert_eq!(workspace.tabs[0].entity_id(), panes[0].terminal.entity_id());
        // A second activation of the same painted control has no live target.
        for input in [
            gpui_kit::MouseDownEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            gpui_kit::MouseUpEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
        ] {
            window.dispatch_event(input, cx);
        }
        let workspace = fixture.workspace.read(cx);
        assert_eq!(workspace.tabs.len(), 1);
        assert_eq!(workspace.tabs[0].entity_id(), panes[0].terminal.entity_id());
    })
    .checked("activate the previously painted close without repainting stale indices");
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}

#[gpui_kit::test]
fn same_active_tab_survives_language_resize_and_manual_scroll(cx: &mut TestAppContext) {
    let fixture = mount_sized(cx, Vec::new(), 1440., 580.);
    let panes: Vec<_> = (0..3)
        .flat_map(|_| attach_remote_panes(&fixture, cx))
        .collect();
    cx.update_window(fixture.window, |_, window, cx| {
        fixture.workspace.update(cx, |workspace, cx| {
            workspace.tabs = panes.iter().map(|pane| pane.terminal.clone()).collect();
            // The dedicated strip is wider than the old global-toolbar slot.
            // Choose a tab beyond its first viewport so a legal manual scroll
            // can still clip the active close control without a positive offset.
            workspace.active = 4;
            cx.notify();
        });
        for width in [1440., 900., 1440., 900.] {
            window.resize(size(px(width), px(580.)));
            window.bounds_changed(cx);
            for language in [Language::ZhCn, Language::En] {
                i18n::set_language(language, cx);
                render_and_reveal(window, cx);
                assert_eq!(fixture.workspace.read(cx).active, 4);
                assert_active_close_visible(&fixture, window, cx);
            }
        }
        let initial = fixture.workspace.read(cx).session_tab_scroll.offset();
        let move_right = window.find("session-tabs").bounds().right()
            - window.find(("close-tab", 4_usize)).bounds().right()
            + px(20.);
        fixture
            .workspace
            .read(cx)
            .session_tab_scroll
            .set_offset(point(initial.x + move_right, initial.y));
        // Ordinary repaint must preserve manual exploration, even when it
        // partially clips the currently active tab.
        window.render_frame(cx);
        let manual = fixture.workspace.read(cx).session_tab_scroll.offset();
        assert_eq!(manual.x, initial.x + move_right);
        assert!(
            window.find(("close-tab", 4_usize)).bounds().right()
                > window.find("session-tabs").bounds().right()
        );
        render_and_reveal(window, cx);
        assert_eq!(
            fixture.workspace.read(cx).session_tab_scroll.offset(),
            manual
        );
        window.click(("session-tab", 4_usize), cx);
        render_and_reveal(window, cx);
        assert_active_close_visible(&fixture, window, cx);
        assert_eq!(fixture.workspace.read(cx).active, 4);
    })
    .checked("keep the same active tab visible after language, layout and explicit reselection");
    assert!(panes.iter().all(|pane| writes(pane).is_empty()));
}
