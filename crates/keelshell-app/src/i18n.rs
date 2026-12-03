//! Explicit bilingual UI messages. Remote content is kept outside translations.

use std::{cell::Cell, fmt::Display, rc::Rc};

use gpui_kit::{
    AnyTooltip, App, Global, InteractiveElement, ParentElement, Role, StatefulInteractiveElement,
    Styled, TestSupportExt, base::ElementExt, component::tooltip::Tooltip, div,
};
use keelshell_core::Language;

#[derive(Default)]
struct Locale(Language);

impl Global for Locale {}

/// Current interface language, defaulting to Chinese before application setup.
pub fn language(cx: &App) -> Language {
    cx.try_global::<Locale>()
        .map_or(Language::ZhCn, |locale| locale.0)
}

/// Select a static message. Both supported languages are required at each call.
pub fn t(cx: &App, zh: &'static str, en: &'static str) -> &'static str {
    match language(cx) {
        Language::ZhCn => zh,
        Language::En => en,
    }
}

/// A managed tooltip whose visible content follows the live application language.
///
/// The public GPUI tooltip builder owns a Kit tooltip whose element reads
/// `Locale` on every render, including while the pointer stays in place. This
/// is the default for application controls and keeps the standard tooltip
/// lifecycle provided by GPUI Kit.
pub(crate) trait LocalizedTooltipExt: InteractiveElement {
    /// Attach both complete translations without capturing the current locale.
    fn localized_tooltip(mut self, zh: &'static str, en: &'static str) -> Self {
        self.interactivity().tooltip(move |window, cx| {
            Tooltip::element(move |_, cx| {
                let label = t(cx, zh, en);
                div()
                    .id("localized-tooltip-content")
                    .role(Role::Tooltip)
                    .aria_label(label)
                    .max_w(gpui_kit::px(420.))
                    .child(label)
                    .test_support()
            })
            .build(window, cx)
        });
        self
    }
}

impl<E: InteractiveElement> LocalizedTooltipExt for E {}

/// A localized tooltip registered from the element's prepaint phase.
///
/// GPUI Kit normally manages tooltip overlays at the window root. A custom
/// native window frame or an input boundary can intercept that managed event
/// path. This opt-in variant uses the element's resolved bounds to register
/// the same tooltip directly and is reserved for controls that need that
/// boundary-safe behavior.
pub(crate) trait LocalizedPrepaintTooltipExt: InteractiveElement + ParentElement {
    /// Attach a live bilingual tooltip using the element's resolved bounds.
    fn localized_prepaint_tooltip(self, zh: &'static str, en: &'static str) -> Self;
}

#[derive(Default)]
struct PrepaintTooltipState {
    hovered: Cell<bool>,
    pointer: Cell<Option<gpui_kit::Point<gpui_kit::Pixels>>>,
}

fn apply_prepaint_tooltip<E: InteractiveElement + ParentElement>(
    element: E,
    zh: &'static str,
    en: &'static str,
) -> E {
    element.on_prepaint(move |bounds, window, cx| {
        let state = window.use_keyed_state("localized-prepaint-tooltip", cx, |_, _| {
            PrepaintTooltipState::default()
        });
        // Hit testing is not available during prepaint, so use the
        // resolved bounds and the window pointer position. The headless
        // window-border host can briefly report the origin while it
        // replays a frame. Preserve the last valid pointer through that
        // transient value and clear only after observing a real leave.
        let mouse_position = window.mouse_position();
        if mouse_position != Default::default() {
            if bounds.contains(&mouse_position) {
                state.update(cx, |state, _| {
                    state.pointer.set(Some(mouse_position));
                    state.hovered.set(true);
                });
            } else {
                state.update(cx, |state, _| {
                    state.pointer.set(None);
                    state.hovered.set(false);
                });
            }
        }
        if !state.read(cx).hovered.get() || window.last_input_was_keyboard() {
            return;
        }
        let mouse_position = state
            .read(cx)
            .pointer
            .get()
            .unwrap_or_else(|| window.mouse_position());
        let tooltip = Tooltip::element(move |_, cx| {
            let label = t(cx, zh, en);
            div()
                .id("localized-tooltip-content")
                .role(Role::Tooltip)
                .aria_label(label)
                .max_w(gpui_kit::px(420.))
                .child(label)
                .test_support()
        })
        .build(window, cx);
        window.set_tooltip(AnyTooltip {
            view: tooltip,
            mouse_position,
            check_visible_and_update: Rc::new(move |_, window, cx| {
                state.read(cx).hovered.get() && !window.last_input_was_keyboard()
            }),
        });
    })
}

impl<E: InteractiveElement + ParentElement> LocalizedPrepaintTooltipExt for E {
    fn localized_prepaint_tooltip(self, zh: &'static str, en: &'static str) -> Self {
        apply_prepaint_tooltip(self, zh, en)
    }
}

/// An owned status retaining both translations so it can change language later.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    zh: String,
    en: String,
}

impl Message {
    /// An empty status in both languages.
    pub fn empty() -> Self {
        Self::default()
    }
    /// Keep both complete translations, including any already formatted arguments.
    pub fn new(zh: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            zh: zh.into(),
            en: en.into(),
        }
    }

    /// Add the same uninterpreted technical detail to translated labels.
    ///
    /// Details may be a remote path, host or diagnostic. This does not translate
    /// or execute the detail, and callers must exclude credentials beforehand.
    pub fn detail(zh_label: &str, en_label: &str, detail: impl Display) -> Self {
        Self::new(
            format!("{zh_label}：{detail}"),
            format!("{en_label}: {detail}"),
        )
    }

    /// Borrow both translations for composing a complete bilingual review.
    pub(crate) fn translations(&self) -> (&str, &str) {
        (&self.zh, &self.en)
    }

    /// Render according to the current application language, without mutation.
    pub fn render(&self, cx: &App) -> String {
        match language(cx) {
            Language::ZhCn => self.zh.clone(),
            Language::En => self.en.clone(),
        }
    }
}

/// Update application and GPUI component translations, then redraw every window.
pub fn set_language(language: Language, cx: &mut App) {
    cx.set_global(Locale(language));
    gpui_kit::component::set_locale(language.code());
    // Component direction follows the selected app language, not the desktop locale.
    gpui_kit::base::LayoutDirection::from_locale(language.code()).set_global(cx);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::{
        LocalizedPrepaintTooltipExt, LocalizedTooltipExt, Message, language, set_language, t,
    };
    use gpui_kit::{
        AppContext, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Render,
        ScrollHandle, StatefulInteractiveElement, Styled, TestAppContext, Window, WindowBounds,
        WindowOptions,
        component::button::{Button, ButtonVariants},
        div, point, px, size,
        test::TestWindowExt,
    };
    use keelshell_core::Language;
    use std::time::Duration;

    struct TooltipFixture;
    impl Render for TooltipFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().p_4().child(
                Button::new("live-locale-tooltip")
                    .ghost()
                    .label("SSH")
                    .localized_tooltip("新建 SSH 会话", "New SSH session"),
            )
        }
    }

    struct WrappedTooltipFixture {
        scroll: ScrollHandle,
    }

    impl Render for WrappedTooltipFixture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                div()
                    .id("wrapped-parent")
                    .size_full()
                    .focusable()
                    .role(gpui_kit::accesskit::Role::Tab)
                    .aria_selected(true)
                    .h(px(34.))
                    .w(px(420.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .rounded(px(6.))
                    .px_3()
                    .cursor_pointer()
                    .hover(|style| style.bg(gpui_kit::rgb(0x202020)))
                    .active(|style| style.bg(gpui_kit::rgb(0x303030)))
                    .on_click(|_, _, _| {})
                    .child(
                        div()
                            .id("wrapped-tabs")
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .overflow_x_scroll()
                            .track_scroll(&self.scroll)
                            .child(
                                div()
                                    .id("wrapped-session-tab")
                                    .h(px(34.))
                                    .w(px(184.))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .child(
                                        Button::new("wrapped-live-locale-tooltip")
                                            .ghost()
                                            .compact()
                                            .label("SSH")
                                            .localized_prepaint_tooltip(
                                                "新建 SSH 会话",
                                                "New SSH session",
                                            )
                                            .on_click(|_, _, _| {}),
                                    ),
                            ),
                    ),
            )
        }
    }

    #[gpui_kit::test]
    fn already_open_tooltip_retranslates_without_pointer_movement(cx: &mut TestAppContext) {
        let (window, _) = cx.update(|cx| {
            gpui_kit::init(cx);
            set_language(Language::En, cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        point(px(0.), px(0.)),
                        size(px(640.), px(400.)),
                    ))),
                    ..Default::default()
                },
                cx,
                |_, cx| cx.new(|_| TooltipFixture),
            )
            .unwrap_or_else(|error| panic!("tooltip test window: {error}"))
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.hover("live-locale-tooltip", cx);
        })
        .unwrap_or_else(|error| panic!("hover real localized button: {error}"));
        cx.run_until_parked();
        cx.dispatcher.advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let tooltip = window.find("localized-tooltip-content");
            assert!(tooltip.visible());
            assert_eq!(tooltip.label(), Some("New SSH session"));
        })
        .unwrap_or_else(|error| panic!("show hovered tooltip after bounded delay: {error}"));
        for (language, expected) in [
            (Language::ZhCn, "新建 SSH 会话"),
            (Language::En, "New SSH session"),
        ] {
            cx.update_window(window, |_, window, cx| {
                let pointer = window.mouse_position();
                set_language(language, cx);
                window.render_frame(cx);
                let tooltip = window.find("localized-tooltip-content");
                assert!(tooltip.visible());
                assert_eq!(tooltip.label(), Some(expected));
                assert_eq!(window.mouse_position(), pointer);
                assert!(tooltip.bounds().right() <= window.bounds().right());
                assert!(tooltip.bounds().bottom() <= window.bounds().bottom());
            })
            .unwrap_or_else(|error| panic!("translate still-hovered tooltip: {error}"));
        }
    }

    #[gpui_kit::test]
    fn wrapped_button_tooltip_retranslates_without_pointer_movement(cx: &mut TestAppContext) {
        let (window, _) = cx.update(|cx| {
            gpui_kit::init(cx);
            set_language(Language::En, cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        point(px(0.), px(0.)),
                        size(px(640.), px(400.)),
                    ))),
                    ..Default::default()
                },
                cx,
                |_, cx| {
                    cx.new(|_| WrappedTooltipFixture {
                        scroll: ScrollHandle::new(),
                    })
                },
            )
            .unwrap_or_else(|error| panic!("wrapped tooltip test window: {error}"))
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.hover("wrapped-live-locale-tooltip", cx);
        })
        .unwrap_or_else(|error| panic!("hover wrapped localized button: {error}"));
        cx.run_until_parked();
        cx.dispatcher.advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.find("localized-tooltip-content").label(),
                Some("New SSH session")
            );
        })
        .unwrap_or_else(|error| panic!("show wrapped hovered tooltip: {error}"));
    }

    #[gpui_kit::test]
    fn wrapped_button_tooltip_survives_a_second_frame_before_hover(cx: &mut TestAppContext) {
        let (window, _) = cx.update(|cx| {
            gpui_kit::init(cx);
            set_language(Language::En, cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        point(px(0.), px(0.)),
                        size(px(640.), px(400.)),
                    ))),
                    ..Default::default()
                },
                cx,
                |_, cx| {
                    cx.new(|_| WrappedTooltipFixture {
                        scroll: ScrollHandle::new(),
                    })
                },
            )
            .unwrap_or_else(|error| panic!("second-frame tooltip test window: {error}"))
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.simulate_next_frame(cx);
            window.render_frame(cx);
            window.hover("wrapped-live-locale-tooltip", cx);
        })
        .unwrap_or_else(|error| panic!("hover second-frame localized button: {error}"));
        cx.run_until_parked();
        cx.dispatcher.advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(
                window.find("localized-tooltip-content").label(),
                Some("New SSH session")
            );
        })
        .unwrap_or_else(|error| panic!("show second-frame hovered tooltip: {error}"));
    }

    #[gpui_kit::test]
    fn defaults_to_chinese_and_retranslates_existing_messages(cx: &mut TestAppContext) {
        let message = Message::detail("主机", "Host", "ops@example:22");
        cx.update(|cx| {
            assert_eq!(language(cx), Language::ZhCn);
            assert_eq!(t(cx, "连接", "Connect"), "连接");
            assert_eq!(message.render(cx), "主机：ops@example:22");
            set_language(Language::En, cx);
            assert_eq!(t(cx, "连接", "Connect"), "Connect");
            assert_eq!(message.render(cx), "Host: ops@example:22");
            set_language(Language::ZhCn, cx);
            assert_eq!(message.render(cx), "主机：ops@example:22");
        });
    }

    #[gpui_kit::test]
    fn app_languages_keep_plain_input_navigation_ltr_after_rtl_locale(cx: &mut TestAppContext) {
        use gpui_kit::{
            base::LayoutDirection,
            component::input::{Input, InputState},
        };

        struct DirectionInput {
            state: gpui_kit::Entity<InputState>,
        }

        impl Render for DirectionInput {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .w(gpui_kit::px(300.))
                    .p_4()
                    .child(Input::new(&self.state).id("locale-direction-input"))
            }
        }

        let (handle, view) = cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
                cx.new(|cx| DirectionInput {
                    state: cx.new(|cx| InputState::new(window, cx)),
                })
            })
            .unwrap_or_else(|error| panic!("locale direction test window: {error}"))
        });
        for selected in [Language::ZhCn, Language::En] {
            cx.update_window(handle, |_, window, cx| {
                // The deterministic scheduler defaults to LTR, so seed the
                // direction that a real RTL desktop supplies during Kit init.
                LayoutDirection::Rtl.set_global(cx);
                set_language(selected, cx);
                let state = view.read(cx).state.clone();
                state.update(cx, |state, cx| {
                    state.set_value("", window, cx);
                    state.focus(window, cx);
                });
                window.render_frame(cx);
                window.input("ab", cx);
                window.press("left", cx);
                window.input("X", cx);
                assert_eq!(
                    state.read(cx).value().as_ref(),
                    "aXb",
                    "the app language must control plain-input arrow navigation"
                );
            })
            .unwrap_or_else(|error| panic!("locale direction keyboard interaction: {error}"));
        }
    }
}
