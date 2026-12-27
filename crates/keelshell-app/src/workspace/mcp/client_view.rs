use super::*;
use gpui_kit::base::Selectable;
use keelshell_mcp::{McpClientKind, client_configuration_template};

impl McpState {
    fn select_client(&mut self, client: McpClientKind) {
        if self.client_kind != client {
            self.client_kind = client;
            // Only the template depends on the selected client. In particular,
            // switching clients must not dismiss a launch-credential warning.
            if matches!(self.status.panel, Some((PanelFeedback::Template, _))) {
                self.status.panel = None;
            }
        }
    }
}

impl Workspace {
    pub(in crate::workspace) fn mcp_template_listener(
        &self,
    ) -> impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + use<> {
        let painted = self.mcp.controls();
        let kind = self.mcp.client_kind;
        move |view, _, _, cx| {
            if !view.mcp_copy_current(painted, cx) || view.mcp.client_kind != kind {
                return;
            }
            let template = view.mcp.executable.as_ref().and_then(|command| {
                client_configuration_template(view.mcp.client_kind, command).ok()
            });
            if let Some(template) = template {
                cx.write_to_clipboard(ClipboardItem::new_string(template));
                view.mcp.status.feedback(
                    PanelFeedback::Template,
                    "已请求复制不含凭据的客户端模板。请通过启动器提供两项环境值。",
                    "Requested a copy of the client template without credentials. Supply both environment values through the launcher.",
                );
            } else {
                view.mcp.status.feedback(
                    PanelFeedback::Template,
                    "未复制模板，剪贴板未改动。请检查 UTF-8 路径和客户端变量插值规则。",
                    "Template not copied. Clipboard unchanged. Check the UTF-8 path and client variable expansion.",
                );
            }
            cx.notify();
        }
    }

    pub(in crate::workspace) fn mcp_launch_listener(
        &self,
    ) -> impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + use<> {
        let painted = self.mcp.controls();
        move |view, _, _, cx| {
            if !view.mcp_copy_current(painted, cx) {
                return;
            }
            if let (Some(host), Some(executable)) = (&view.mcp.host, &view.mcp.executable) {
                let configuration = match host.launch_environment_for_command(executable) {
                    Ok(configuration) => configuration,
                    Err(error) => {
                        let (zh, en) = match error {
                            keelshell_mcp::IpcFailure::InvalidConfiguration => (
                                "未复制启动配置，剪贴板未改动。MCP 程序路径必须是非空 UTF-8 文本。",
                                "Launch settings not copied. Clipboard unchanged. The MCP program path must be nonempty UTF-8.",
                            ),
                            _ => (
                                "未复制启动配置，剪贴板未改动。请检查 MCP 监听状态。",
                                "Launch settings not copied. Clipboard unchanged. Check the MCP listener.",
                            ),
                        };
                        view.mcp.status.feedback(PanelFeedback::Launch, zh, en);
                        cx.notify();
                        return;
                    }
                };
                cx.write_to_clipboard(ClipboardItem::new_string(configuration));
                view.mcp.status.launch_copy_requested = true;
                view.mcp.status.feedback(
                    PanelFeedback::Launch,
                    "撤销授权可使已复制的凭据失效。",
                    "Revoke access to invalidate any credentials copied.",
                );
            }
            cx.notify();
        }
    }

    pub(super) fn mcp_client_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let visual = crate::design::palette(cx);
        let painted = self.mcp.controls();
        div()
            .id("mcp-client-settings")
            .test_support()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(cx, "连接外部客户端", "Connect an external client")),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("mcp-client-codex")
                            .ghost()
                            .label("Codex CLI")
                            .selected(self.mcp.client_kind == McpClientKind::CodexCli)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if !view.mcp.panel_current(painted) { return; }
                                view.mcp.select_client(McpClientKind::CodexCli);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("mcp-client-claude")
                            .ghost()
                            .label("Claude Code")
                            .selected(self.mcp.client_kind == McpClientKind::ClaudeCode)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                if !view.mcp.panel_current(painted) { return; }
                                view.mcp.select_client(McpClientKind::ClaudeCode);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("mcp-copy-client-template")
                            .ghost()
                            .label(t(cx, "复制配置模板", "Copy configuration template"))
                            .disabled(!self.mcp.can_copy())
                            .on_click(cx.listener(self.mcp_template_listener())),
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(visual.muted))
                    .child(t(cx,
                        "模板只引用临时环境变量。下方的临时启动配置包含当前授权凭据，需单独复制并交给可信启动器；客户端连接状态由客户端确认。",
                        "Templates reference temporary environment variables. The separate temporary launch settings below contain the current grant credentials for a trusted launcher. Check connection status in the client.")),
            )
            .into_any_element()
    }
}
