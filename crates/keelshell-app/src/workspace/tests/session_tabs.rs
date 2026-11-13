//! Actual GPUI bounds and pointer routing; these are not native desktop screenshots.
use super::*;
use crate::workspace::CloseTab;
use gpui_kit::{MouseButton, Window};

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
fn session_tabs_expose_status_dots_and_bilingual_status_descriptions(cx: &mut TestAppContext) {
    let fixture = mount_sized(cx, Vec::new(), 900., 580.);
    let panes = attach_remote_panes(&fixture, cx);
    cx.update_window(fixture.window, |_, window, cx| {
        i18n::set_language(Language::En, cx);
        fixture.workspace.update(cx, |workspace, cx| {
            workspace.active = 1;
            cx.notify();
        });
        render_and_reveal(window, cx);
        for index in 0..panes.len() {
            let dot = window.find(("session-status-dot", index));
            assert!(dot.visible());
            assert!(dot.bounds().size.width >= px(6.));
            assert!(dot.bounds().size.height >= px(6.));
            let tab = window.find(("session-tab", index));
            let description = tab
                .description()
                .checked_option("session status description");
            assert!(description.contains("Status:"));
        }
        assert_active_close_visible(&fixture, window, cx);
    })
    .checked("expose session connection state without hiding the close control");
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
