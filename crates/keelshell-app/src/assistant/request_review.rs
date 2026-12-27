//! Render only values bound to the current review. The HTTP adapter owns its
//! request bytes. An installed client owns its own HTTP serialization.
use super::{PreparedAssistantRequest, byte_unit_en, redaction_summary};
use crate::i18n::{Message, t};
use gpui_kit::{base::ElementExt, component::label::Label, *};
use keelshell_ai::LocalAgentWorkingDirectory;

impl PreparedAssistantRequest {
    pub(super) fn ready_message(&self) -> Message {
        let counts = redaction_summary(self.redaction_report());
        let (zh, en) = counts.translations();
        match self {
            Self::Api(_) => Message::new(
                format!("{zh}。请核对 API 请求正文。"),
                format!("{en}. Review the API request body."),
            ),
            Self::Local(_) => Message::new(
                format!("{zh}。请核对 CLI 输入和启动配置。"),
                format!("{en}. Review the CLI input and launch settings."),
            ),
        }
    }

    pub(super) fn confirmation_label(&self, cx: &App) -> &'static str {
        match self {
            Self::Api(_) => t(cx, "确认发送此请求", "Send this API request"),
            Self::Local(_) => t(cx, "确认通过 CLI 发送", "Send via CLI"),
        }
    }

    pub(super) fn scrollbar_label(&self, cx: &App) -> &'static str {
        match self {
            Self::Api(_) => t(cx, "API 请求正文滚动条", "API request body scrollbars"),
            Self::Local(_) => t(
                cx,
                "CLI 输入和配置滚动条",
                "CLI input and settings scrollbars",
            ),
        }
    }

    pub(super) fn review_summary(&self, reveal: Option<ScrollHandle>, cx: &App) -> AnyElement {
        let visual = crate::design::palette(cx);
        let counts = redaction_summary(self.redaction_report()).render(cx);
        let (title, detail, label) = match self {
            Self::Api(_) => (
                t(cx, "API 请求正文", "API request body"),
                t(
                    cx,
                    "下方是将发送的完整 JSON 正文。请核对目的地、路由与正文后再确认。",
                    "Review the destination, route and complete JSON body before sending.",
                ),
                format!(
                    "{} · {counts}",
                    t(cx, "人工审核请求", "Human-reviewed request")
                ),
            ),
            Self::Local(request) => {
                let title = t(cx, "CLI 输入审核", "CLI input review");
                let detail = match request.config().working_directory() {
                    LocalAgentWorkingDirectory::Selected(_) => t(
                        cx,
                        "CLI 生成 HTTP 请求，可能附加指令、所选目录路径和元数据。确认前请核对输入和启动配置。",
                        "The CLI builds the HTTP request and may add instructions, the selected path and metadata. Check the input and launch settings.",
                    ),
                    LocalAgentWorkingDirectory::Isolated => t(
                        cx,
                        "CLI 生成 HTTP 请求，可能附加指令和元数据。本次使用临时隔离目录。",
                        "The CLI builds the HTTP request and may add instructions and metadata. This run uses an isolated temporary directory.",
                    ),
                };
                (title, detail, format!("{title} · {counts} · {detail}"))
            }
        };
        div()
            .id("assistant-request-review-summary")
            .test_support()
            .aria_label(label)
            .on_prepaint(move |bounds, window, _| {
                // The settings, question and target can fill a compact panel.
                // Reveal this review once, after layout knows their real heights.
                let Some(scroll) = &reveal else { return };
                let offset = scroll.offset();
                let y = (offset.y + scroll.bounds().top() - bounds.top())
                    .clamp(-scroll.max_offset().y, px(0.));
                if y != offset.y {
                    scroll.set_offset(point(offset.x, y));
                    window.request_animation_frame();
                }
            })
            .p_2()
            .rounded(px(crate::design::components(cx).control_radius))
            .bg(rgb(visual.selected))
            .border_1()
            .border_color(rgb(visual.accent))
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Label::new(title)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        Label::new(t(cx, "等待确认", "Awaiting confirmation"))
                            .text_xs()
                            .text_color(rgb(visual.warning)),
                    ),
            )
            .child(
                Label::new(detail)
                    .id("assistant-review-scope")
                    .w_full()
                    .min_w_0()
                    .text_xs()
                    .text_color(rgb(visual.text)),
            )
            .child(
                Label::new(counts)
                    .id("assistant-review-counts")
                    .text_xs()
                    .text_color(rgb(visual.muted)),
            )
            .into_any_element()
    }

    pub(super) fn review_sections(&self, cx: &App) -> Vec<AnyElement> {
        let Self::Local(request) = self else {
            return vec![review_text(
                "assistant-api-body",
                self.preview_json().to_owned(),
            )];
        };
        let input = request.preview_stdin();
        let size = input.len() + 1;
        let heading = Message::new(
            format!("标准输入 · {size} 字节，含末尾 1 个 LF"),
            format!(
                "Standard input · {size} {} including final LF",
                byte_unit_en(size)
            ),
        );
        let mut sections = vec![
            section_title("assistant-cli-stdin-heading", heading.render(cx), cx),
            review_text("assistant-cli-stdin", format!("{input}\n")),
        ];
        if let Some(instructions) = request.codex_text_instructions() {
            sections.push(section_title(
                "assistant-cli-instructions-heading",
                t(
                    cx,
                    "Codex 固定指令 · 单独提供",
                    "Codex instruction · supplied separately",
                ),
                cx,
            ));
            sections.push(review_text(
                "assistant-cli-instructions",
                instructions.to_owned(),
            ));
        }
        sections.push(section_title(
            "assistant-cli-settings-heading",
            t(cx, "启动配置与权限", "Launch settings and permissions"),
            cx,
        ));
        sections.push(review_text(
            "assistant-cli-settings",
            request.launch_review_json().to_owned(),
        ));
        sections
    }
}

fn review_text(id: &'static str, text: String) -> AnyElement {
    Label::new(text)
        .id(id)
        .text_xs()
        .whitespace_nowrap()
        .flex_shrink_0()
        .into_any_element()
}

fn section_title(id: &'static str, text: impl Into<SharedString>, cx: &App) -> AnyElement {
    Label::new(text)
        .id(id)
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(crate::design::palette(cx).accent))
        .whitespace_nowrap()
        .flex_shrink_0()
        .into_any_element()
}
