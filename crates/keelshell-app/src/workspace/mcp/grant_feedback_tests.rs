//! Render both translations against an isolated desktop and one owned SSH fixture.
use super::*;
use crate::files::test_server::Server;
use crate::terminal::TerminalCommand;
use ::core::prelude::v1::test;
use gpui_kit::test::{TestAppContextExt, TestWindowExt};
use keelshell_session::SessionEvent;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        atomic::AtomicBool,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
};
use tokio_util::sync::CancellationToken;

#[track_caller]
fn checked<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
    result.unwrap_or_else(|error| panic!("isolated grant fixture: {error:?}"))
}

struct Scene {
    window: AnyWindowHandle,
    workspace: Entity<Workspace>,
    peer: Server,
    _directory: tempfile::TempDir,
    _output: SyncSender<SessionEvent>,
    _commands: Receiver<TerminalCommand>,
}

impl Scene {
    fn new(cx: &mut TestAppContext) -> Self {
        let directory = checked(tempfile::tempdir());
        let store = Arc::new(StateStore::new(directory.path().join("state.json")));
        let mut state = AppState::default();
        state.settings.language = Language::En;
        let state = checked(store.save(&state));
        let runtime = Arc::new(checked(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build(),
        ));
        let peer = Server::new(&runtime);
        let session = peer.connect(&runtime);
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::workspace::bind_keys(cx);
            i18n::set_language(Language::En, cx);
        });
        let (window, workspace) = checked(crate::open_test_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    point(px(0.), px(0.)),
                    size(px(900.), px(580.)),
                ))),
                ..Default::default()
            },
            cx,
            move |window, cx| cx.new(|cx| Workspace::new(store, state, None, runtime, window, cx)),
        ));
        let (output, incoming) = sync_channel(64);
        let (outgoing, commands) = sync_channel(64);
        checked(cx.update_window(window, |_, window, cx| {
            window.activate_window();
            let tab = cx.new(|cx| {
                TerminalView::from_transport(
                    "owned".into(),
                    14.,
                    1000,
                    incoming,
                    outgoing,
                    Arc::new(AtomicBool::new(false)),
                    cx,
                )
            });
            workspace.update(cx, |view, cx| {
                view.tabs = vec![tab.clone()];
                view.active = 0;
                view.remote_hosts
                    .insert(tab.entity_id(), "owned.invalid".into());
                view.remote_sessions.insert(tab.entity_id(), session);
                view.watch_terminal(&tab, window, cx);
                view.open_mcp(window, cx);
            });
            window.render_frame(cx);
        }));
        Self {
            window,
            workspace,
            peer,
            _directory: directory,
            _output: output,
            _commands: commands,
        }
    }

    fn frame(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Window, &mut App)) {
        checked(cx.update_window(self.window, |_, window, cx| {
            window.render_frame(cx);
            f(window, cx);
        }));
    }

    async fn wait(&self, cx: &mut TestAppContext, done: impl Fn(&Workspace) -> bool) {
        cx.wait_for(self.window, Duration::from_secs(7), |_, cx| {
            self.workspace.update(cx, |view, cx| {
                view.maintain_mcp(cx);
                done(view)
            })
        })
        .await;
    }

    async fn grant_list(&self, cx: &mut TestAppContext) {
        self.frame(cx, |window, cx| {
            window.click(ToolKind::ListSessions.name(), cx);
            window.render_frame(cx);
            assert!(window.try_find("mcp-draft-unlisted").is_none());
            window.click("mcp-grant-session", cx);
        });
        self.wait(cx, Workspace::mcp_test_enabled).await;
    }

    async fn discover(&self, cx: &mut TestAppContext) -> Result<Value, McpFailure> {
        self.call("keelshell_list_sessions", json!({}), cx).await
    }

    async fn call(
        &self,
        name: &'static str,
        args: Value,
        cx: &mut TestAppContext,
    ) -> Result<Value, McpFailure> {
        let (server, runtime) = self
            .workspace
            .read_with(cx, |view, _| (view.mcp_test_server(), view.runtime.clone()));
        let query =
            runtime.spawn(async move { server.invoke(name, args, CancellationToken::new()).await });
        self.wait(cx, |_| query.is_finished()).await;
        checked(runtime.block_on(query))?
            .structured_content
            .ok_or(McpFailure::BackendFailure)
    }

    async fn revoke(&self, cx: &mut TestAppContext) {
        self.frame(cx, |window, cx| {
            window.click("mcp-disable", cx);
        });
        self.wait(cx, |view| view.mcp.window_close_idle()).await;
        assert_eq!(self.peer.exec_request_count(), 0);
    }
}

#[track_caller]
fn status_contains(window: &mut Window, parts: &[&str]) {
    let status = window.find("mcp-status");
    for part in parts {
        assert!(
            status.label().is_some_and(|label| label.contains(*part)),
            "missing status text {part}"
        );
    }
    assert!(status.visible());
    let bounds = status.bounds();
    assert!(bounds.origin.y >= window.find("mcp-scroll").bounds().bottom());
    assert!(bounds.bottom() <= window.find("mcp-disable").bounds().origin.y);
    assert!(bounds.right() <= window.bounds().right());
}

fn reveal(window: &mut Window, cx: &mut App, row: impl Into<ElementId>) {
    let row = row.into();
    let viewport = window.find("mcp-scroll").bounds();
    let bounds = window.find(row.clone()).bounds();
    if bounds.origin.y < viewport.origin.y || bounds.bottom() > viewport.bottom() {
        let offset = viewport.center().y - bounds.center().y;
        window.scroll("mcp-scroll", ScrollDelta::Pixels(point(px(0.), offset)), cx);
        window.render_frame(cx);
    }
    let item = window.find(row);
    assert!(item.visible());
    let bounds = item.bounds();
    assert!(bounds.origin.y >= viewport.origin.y && bounds.bottom() <= viewport.bottom());
}

fn visible_tools(window: &mut Window, cx: &mut App, entity: EntityId, expected: &str) {
    let row = ("mcp-grant-tools", entity);
    reveal(window, cx, row);
    let tools = window.find(row);
    assert_eq!(tools.label(), Some(expected));
    let bounds = tools.bounds();
    assert!(bounds.right() <= window.find(("mcp-remove-grant", entity)).bounds().origin.x);
}

#[gpui_kit::test]
async fn mcp_rejected_grant_keeps_old_tools_and_explains_client_access(cx: &mut TestAppContext) {
    let scene = Scene::new(cx);
    scene.frame(cx, |window, cx| {
        window.click(ToolKind::ReadSelection.name(), cx);
        window.render_frame(cx);
        window.click("mcp-grant-session", cx);
        window.render_frame(cx);
        let status = window.find("mcp-status");
        assert!(status.label().is_some_and(|message| {
            message.contains("explicitly capturing a fragment")
                && !message.contains("remain active")
        }));
        assert!(scene.workspace.read(cx).mcp.targets.is_empty());
        window.click(ToolKind::ReadSelection.name(), cx);
    });
    scene.grant_list(cx).await;
    let first = checked(scene.discover(cx).await);
    assert!(first["sessions"][0]["target"].is_object());
    // Equality is checked in memory only. Never print either capability.
    let old = scene.workspace.read_with(cx, |view, _| {
        view.mcp
            .host
            .as_ref()
            .unwrap_or_else(|| panic!("owned listener"))
            .launch_environment()
    });
    scene.frame(cx, |window, cx| {
        window.click(ToolKind::ListSessions.name(), cx);
        window.click(ToolKind::ReadSelection.name(), cx);
        window.render_frame(cx);
        window.click("mcp-grant-session", cx);
        window.render_frame(cx);
        status_contains(
            window,
            &[
                "Existing grants remain active",
                "previous settings",
                "tools already granted",
                "explicitly capturing a fragment",
            ],
        );
        i18n::set_language(Language::ZhCn, cx);
        window.render_frame(cx);
        status_contains(
            window,
            &[
                "原有授权仍有效",
                "持有原配置的客户端",
                "原授权工具",
                "明确捕获",
            ],
        );
        window.click(ToolKind::ReadSelection.name(), cx);
        window.click(ToolKind::SftpList.name(), cx);
        let root = scene.workspace.read(cx).mcp.root.clone();
        root.update(cx, |input, cx| input.set_value("relative", window, cx));
        window.render_frame(cx);
        window.click("mcp-grant-session", cx);
        window.render_frame(cx);
        status_contains(window, &["原有授权仍有效", "原授权工具", "POSIX"]);
        root.update(cx, |input, cx| input.set_value("/missing", window, cx));
        window.render_frame(cx);
        window.click("mcp-grant-session", cx);
    });
    scene.wait(cx, Workspace::mcp_test_enabled).await;
    scene.frame(cx, |window, cx| {
        let view = scene.workspace.read(cx);
        assert!(
            view.mcp
                .host
                .as_ref()
                .is_some_and(|host| host.launch_environment() == old)
        );
        assert_eq!(view.mcp.draft_tools, BTreeSet::from([ToolKind::SftpList]));
        let id = view.tabs[0].entity_id();
        status_contains(window, &["原有授权仍有效", "原授权工具", "实际路径"]);
        visible_tools(window, cx, id, "当前有效工具 · 枚举此会话");
        i18n::set_language(Language::En, cx);
        window.render_frame(cx);
        status_contains(
            window,
            &[
                "Existing grants remain active",
                "tools already granted",
                "canonical remote path",
            ],
        );
        visible_tools(window, cx, id, "Active tools · List this session");
    });
    assert_eq!(checked(scene.discover(cx).await), first);
    scene.revoke(cx).await;
}

#[gpui_kit::test]
async fn mcp_draft_warns_without_silently_granting_session_discovery(cx: &mut TestAppContext) {
    let scene = Scene::new(cx);
    scene.frame(cx, |window, cx| {
        window.click(ToolKind::MonitorSnapshot.name(), cx);
        for language in [Language::En, Language::ZhCn] {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            let (draft, warning) = if language == Language::En {
                ("Draft grant", "cannot discover")
            } else {
                ("授权草案", "无法通过会话列表发现")
            };
            assert!(
                window
                    .find("mcp-grant-draft")
                    .label()
                    .is_some_and(|label| label.contains(draft))
            );
            assert!(
                window
                    .find("mcp-draft-unlisted")
                    .label()
                    .is_some_and(|label| label.contains(warning))
            );
            assert_eq!(
                scene.workspace.read(cx).mcp.draft_tools,
                BTreeSet::from([ToolKind::MonitorSnapshot])
            );
        }
        window.click("mcp-grant-session", cx);
    });
    scene.wait(cx, Workspace::mcp_test_enabled).await;
    assert_eq!(scene.discover(cx).await, Err(McpFailure::Forbidden));
    scene.frame(cx, |window, cx| {
        let view = scene.workspace.read(cx);
        let id = view.tabs[0].entity_id();
        assert_eq!(
            view.mcp.targets[0].tools,
            BTreeSet::from([ToolKind::MonitorSnapshot])
        );
        assert_eq!(
            window.find(("mcp-grant-tools", id)).label(),
            Some("当前有效工具 · 读取监控缓存（不会出现在会话列表中）")
        );
        window.click(ToolKind::ListSessions.name(), cx);
        i18n::set_language(Language::En, cx);
        window.render_frame(cx);
        assert!(window.try_find("mcp-draft-unlisted").is_none());
        visible_tools(
            window,
            cx,
            id,
            "Active tools · Read monitor cache (not in the session list)",
        );
    });
    assert_eq!(scene.discover(cx).await, Err(McpFailure::Forbidden));
    scene.revoke(cx).await;
}

#[gpui_kit::test]
async fn mcp_failed_regrant_retains_the_shared_fragment_and_marks_the_recaptured_id_inactive(
    cx: &mut TestAppContext,
) {
    const ORIGINAL: &str = r"écho\u{0009}";
    const PREVIEW: &str = r"écho\u{005c}u{0009}";
    let scene = Scene::new(cx);
    let tab = scene
        .workspace
        .read_with(cx, |view, _| view.tabs[0].clone());
    tab.update(cx, |terminal, _| {
        // Twelve cells, thirteen UTF-8 bytes. The literal escape is part of the selection.
        terminal
            .emulator
            .feed(format!("\x1b[2J\x1b[H{ORIGINAL} second").as_bytes());
        terminal.emulator.start_selection(0, 0);
        terminal.emulator.update_selection(0, 11);
        assert_eq!(terminal.selected_text(), ORIGINAL);
    });
    scene.frame(cx, |window, cx| {
        window.click(ToolKind::ListSessions.name(), cx);
        window.click(ToolKind::ReadSelection.name(), cx);
        window.render_frame(cx);
        assert!(window.try_find("mcp-draft-fragment-note").is_none());
        // Check an actual tab independently of terminal tab expansion. Only
        // the subsequent selection captured through the button is granted.
        scene.workspace.update(cx, |view, cx| {
            view.mcp.draft_selection = Some((uuid::Uuid::new_v4(), "écho\t".into()));
            cx.notify();
        });
        window.render_frame(cx);
        reveal(window, cx, "mcp-draft-fragment-note");
        reveal(window, cx, "mcp-selection-preview");
        assert_eq!(
            window.find("mcp-selection-preview").label(),
            Some(r"écho\u{0009}")
        );
        reveal(window, cx, "mcp-capture-selection");
        window.click("mcp-capture-selection", cx);
    });
    // Keep the wide English layout for the active-ID checks immediately below.
    let layouts = [
        (560., Language::ZhCn),
        (560., Language::En),
        (900., Language::ZhCn),
        (900., Language::En),
    ];
    for (width, language) in layouts {
        cx.simulate_window_resize(scene.window, size(px(width), px(580.)));
        scene.frame(cx, |window, cx| {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            let view = scene.workspace.read(cx);
            let inactive = t(cx, "此编号未生效", "ID not active");
            let hint = t(cx, "仅预览使用", "for preview only");
            assert!(view.mcp.actions.is_empty() && view.mcp.targets.is_empty());
            assert_eq!(
                view.mcp_test_draft_fragment().map(|(_, s)| s),
                Some(ORIGINAL)
            );
            reveal(window, cx, "mcp-draft-fragment");
            assert!(
                window
                    .find("mcp-draft-fragment")
                    .label()
                    .is_some_and(|text| text.contains(inactive))
            );
            reveal(window, cx, "mcp-draft-fragment-note");
            let original = if language == Language::En {
                "original text"
            } else {
                "读取原文"
            };
            assert!(
                window
                    .find("mcp-draft-fragment-note")
                    .label()
                    .is_some_and(|text| text.contains(hint) && text.contains(original))
            );
            reveal(window, cx, "mcp-selection-preview");
            assert_eq!(window.find("mcp-selection-preview").label(), Some(PREVIEW));
        });
    }
    scene.frame(cx, |window, cx| {
        window.click("mcp-grant-session", cx);
    });
    scene.wait(cx, Workspace::mcp_test_enabled).await;
    let original = checked(scene.discover(cx).await);
    let target = &original["sessions"][0]["target"];
    let first: uuid::Uuid = checked(serde_json::from_value(
        original["sessions"][0]["selection_ids"][0].clone(),
    ));
    tab.update(cx, |terminal, _| {
        terminal.emulator.start_selection(0, 13);
        terminal.emulator.update_selection(0, 18);
        assert_eq!(terminal.selected_text(), "second");
    });
    scene.frame(cx, |window, cx| {
        reveal(window, cx, "mcp-draft-fragment");
        let active = format!("Draft fragment (ID active) · {first} · 13 bytes");
        assert_eq!(
            window.find("mcp-draft-fragment").label(),
            Some(active.as_str())
        );
        assert_eq!(window.find("mcp-selection-preview").label(), Some(PREVIEW));
        reveal(window, cx, "mcp-capture-selection");
        window.click("mcp-capture-selection", cx);
        window.render_frame(cx);
        assert!(window.try_find("mcp-draft-fragment-note").is_none());
        reveal(window, cx, ToolKind::SftpRead.name());
        window.click(ToolKind::SftpRead.name(), cx);
        let root = scene.workspace.read(cx).mcp.root.clone();
        root.update(cx, |input, cx| {
            input.set_value("/missing\u{202e}", window, cx)
        });
        window.render_frame(cx);
        window.click("mcp-grant-session", cx);
    });
    scene.wait(cx, Workspace::mcp_test_enabled).await;
    let second = scene.workspace.read_with(cx, |view, _| {
        let (id, text) = view
            .mcp_test_draft_fragment()
            .unwrap_or_else(|| panic!("recaptured fragment"));
        assert_eq!(text, "second");
        id
    });
    assert_ne!(first, second);
    assert_eq!(checked(scene.discover(cx).await), original);
    let request = |selection_id| json!({"target":target,"selection_id":selection_id});
    let read = checked(
        scene
            .call("keelshell_read_selection", request(first), cx)
            .await,
    );
    assert_eq!(read["text"], ORIGINAL);
    assert_eq!(
        scene
            .call("keelshell_read_selection", request(second), cx)
            .await,
        Err(McpFailure::Forbidden)
    );
    for (width, language) in layouts {
        cx.simulate_window_resize(scene.window, size(px(width), px(580.)));
        scene.frame(cx, |window, cx| {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            let (old, draft, retained) = if language == Language::En {
                (
                    format!("Shared fragment · {first} · 13 bytes"),
                    format!("Draft fragment (ID not active) · {second} · 6 bytes"),
                    "canonical remote path",
                )
            } else {
                (
                    format!("当前授权片段 · {first} · 13 字节"),
                    format!("草案片段（此编号未生效） · {second} · 6 字节"),
                    "实际路径",
                )
            };
            let row = ("mcp-grant-fragment", tab.entity_id());
            reveal(window, cx, row);
            assert_eq!(window.find(row).label(), Some(old.as_str()));
            reveal(window, cx, "mcp-draft-fragment");
            assert_eq!(
                window.find("mcp-draft-fragment").label(),
                Some(draft.as_str())
            );
            reveal(window, cx, "mcp-selection-preview");
            assert_eq!(window.find("mcp-selection-preview").label(), Some("second"));
            assert!(window.try_find("mcp-draft-fragment-note").is_none());
            assert!(
                window
                    .find("mcp-draft-root-note")
                    .label()
                    .is_some_and(|text| text.ends_with(r"/missing\u{202e}"))
            );
            assert_eq!(
                scene.workspace.read(cx).mcp.root.read(cx).value(),
                "/missing\u{202e}"
            );
            status_contains(window, &[retained]);
        });
    }
    scene.revoke(cx).await;
}

#[gpui_kit::test]
async fn mcp_invalid_export_paths_keep_clipboard_and_show_bilingual_feedback(
    cx: &mut TestAppContext,
) {
    let scene = Scene::new(cx);
    scene.grant_list(cx).await;
    // Inject only the defective path. Exercise both actual export callbacks
    // against the GPUI test clipboard, including a scrolled narrow viewport.
    for path in [
        PathBuf::new(),
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            std::ffi::OsString::from_vec(vec![0xff]).into()
        },
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            std::ffi::OsString::from_wide(&[0xd800]).into()
        },
    ] {
        scene.workspace.update(cx, |view, cx| {
            view.mcp_test_set_companion(path);
            cx.notify();
        });
        for (width, language) in [(900., Language::ZhCn), (560., Language::En)] {
            cx.simulate_window_resize(scene.window, size(px(width), px(580.)));
            scene.frame(cx, |window, cx| {
                i18n::set_language(language, cx);
                window.render_frame(cx);
                window.scroll(
                    "mcp-scroll",
                    ScrollDelta::Pixels(point(px(0.), px(-10000.))),
                    cx,
                );
                window.render_frame(cx);
                for (button, zh, en) in [
                    (
                        "mcp-copy-client-template",
                        "未复制模板",
                        "Template not copied",
                    ),
                    (
                        "mcp-copy-launch",
                        "未复制启动配置",
                        "Launch settings not copied",
                    ),
                ] {
                    cx.write_to_clipboard(ClipboardItem::new_string("untouched".into()));
                    assert!(window.find(button).visible());
                    window.click(button, cx);
                    window.render_frame(cx);
                    let clipboard = cx.read_from_clipboard().and_then(|item| item.text());
                    assert!(clipboard.as_deref() == Some("untouched"));
                    if language == Language::En {
                        status_contains(window, &[en, "Clipboard unchanged", "UTF-8"]);
                    } else {
                        status_contains(window, &[zh, "剪贴板未改动", "UTF-8"]);
                    }
                    assert!(scene.workspace.read(cx).mcp_test_enabled());
                }
            });
        }
    }
    scene.revoke(cx).await;
}

#[test]
fn mcp_companion_lookup_requires_a_regular_file_and_unix_execute_bits() {
    use super::grants::usable_companion;
    let dir = checked(tempfile::tempdir());
    let file = dir.path().join("keelshell-mcp");
    assert!(usable_companion(dir.path().to_owned()).is_none());
    assert!(usable_companion(file.clone()).is_none());
    checked(std::fs::write(&file, []));
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        checked(std::fs::set_permissions(
            &file,
            std::fs::Permissions::from_mode(0o600),
        ));
        assert!(usable_companion(file.clone()).is_none());
        checked(std::fs::set_permissions(
            &file,
            std::fs::Permissions::from_mode(0o700),
        ));
        let link = dir.path().join("link");
        checked(symlink(&file, &link));
        assert!(usable_companion(link).is_none());
    }
    assert_eq!(usable_companion(file.clone()), Some(file));
}

#[track_caller]
fn status_omits(window: &mut Window, parts: &[&str]) {
    let status = window.find("mcp-status");
    let label = status.label().unwrap_or_else(|| panic!("status label"));
    for part in parts {
        assert!(!label.contains(*part), "stale status text {part}");
    }
}

fn reopen_panel(scene: &Scene, active: usize, window: &mut Window, cx: &mut App) {
    window.click("mcp-close", cx);
    window.render_frame(cx);
    assert!(!scene.workspace.read(cx).mcp.show);
    let previous = scene.workspace.read(cx).active;
    if previous != active {
        let tab = ("session-tab", active);
        let bounds = window.find(tab).bounds();
        let strip = window.find("session-tabs").bounds();
        if bounds.left() >= strip.left() && bounds.right() <= strip.right() {
            window.click(tab, cx);
        } else {
            // On narrow or localized toolbars the tab center may be clipped.
            let nav = if previous < active {
                "next-session"
            } else {
                "previous-session"
            };
            assert!(window.find(nav).visible());
            window.click(nav, cx);
        }
        window.simulate_next_frame(cx);
        window.render_frame(cx);
    }
    assert_eq!(scene.workspace.read(cx).active, active);
    assert!(window.find("mcp-settings").visible());
    window.click("mcp-settings", cx);
    window.render_frame(cx);
    assert!(scene.workspace.read(cx).mcp.show);
}

fn attach_second_terminal(
    scene: &Scene,
    cx: &mut TestAppContext,
) -> (SyncSender<SessionEvent>, Receiver<TerminalCommand>) {
    let runtime = scene
        .workspace
        .read_with(cx, |view, _| view.runtime.clone());
    let session = scene.peer.connect(&runtime);
    let (output, incoming) = sync_channel(64);
    let (outgoing, commands) = sync_channel(64);
    scene.frame(cx, |window, cx| {
        let other = cx.new(|cx| {
            TerminalView::from_transport(
                "other".into(),
                14.,
                1000,
                incoming,
                outgoing,
                Arc::new(AtomicBool::new(false)),
                cx,
            )
        });
        scene.workspace.update(cx, |view, cx| {
            view.tabs.push(other.clone());
            view.remote_hosts
                .insert(other.entity_id(), "other.invalid".into());
            view.remote_sessions.insert(other.entity_id(), session);
            view.watch_terminal(&other, window, cx);
        });
    });
    (output, commands)
}

#[gpui_kit::test]
fn mcp_capture_feedback_stays_with_the_panel_that_captured_it(cx: &mut TestAppContext) {
    let scene = Scene::new(cx);
    let _second = attach_second_terminal(&scene, cx);
    scene.frame(cx, |window, cx| {
        for (language, next, captured, off) in [
            (Language::En, 1, "Selection captured", "Off by default"),
            (Language::ZhCn, 0, "已捕获所选文本", "默认关闭"),
        ] {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            let view = scene.workspace.read(cx);
            let tab = view.tabs[view.active].clone();
            assert_ne!(tab.entity_id(), view.tabs[next].entity_id());
            tab.update(cx, |terminal, _| {
                terminal.emulator.feed(b"\x1b[2J\x1b[Hdraft");
                terminal.emulator.start_selection(0, 0);
                terminal.emulator.update_selection(0, 4);
                assert_eq!(terminal.selected_text(), "draft");
            });
            reveal(window, cx, "mcp-capture-selection");
            window.click("mcp-capture-selection", cx);
            window.render_frame(cx);
            status_contains(window, &[captured]);
            assert!(window.try_find("mcp-draft-fragment").is_some());
            reopen_panel(&scene, next, window, cx);
            status_contains(window, &[off]);
            status_omits(window, &[captured]);
            assert!(window.try_find("mcp-draft-fragment").is_none());
            let view = scene.workspace.read(cx);
            assert_eq!(view.mcp.draft_entity, Some(view.tabs[next].entity_id()));
            assert!(view.mcp.draft_selection.is_none() && view.mcp.targets.is_empty());
        }
    });
    assert_eq!(scene.peer.exec_request_count(), 0);
}

#[gpui_kit::test]
async fn mcp_reopen_restores_rejected_grant_and_listener_loss_after_capture_error(
    cx: &mut TestAppContext,
) {
    let scene = Scene::new(cx);
    scene.grant_list(cx).await;
    let published = checked(scene.discover(cx).await);
    scene.frame(cx, |window, cx| {
        reveal(window, cx, ToolKind::ReadSelection.name());
        window.click(ToolKind::ReadSelection.name(), cx);
        window.render_frame(cx);
        window.click("mcp-grant-session", cx);
        window.render_frame(cx);
        status_contains(
            window,
            &[
                "Existing grants remain active",
                "explicitly capturing a fragment",
            ],
        );
        reveal(window, cx, "mcp-capture-selection");
        window.click("mcp-capture-selection", cx);
        window.render_frame(cx);
        status_contains(
            window,
            &[
                "Existing grants remain active",
                "explicitly capturing a fragment",
                "The draft fragment is unchanged",
            ],
        );
        reopen_panel(&scene, 0, window, cx);
        status_omits(window, &["The draft fragment is unchanged"]);
        status_contains(
            window,
            &[
                "Existing grants remain active",
                "explicitly capturing a fragment",
            ],
        );
        i18n::set_language(Language::ZhCn, cx);
        window.render_frame(cx);
        status_contains(window, &["原有授权仍有效", "明确捕获"]);
        let view = scene.workspace.read(cx);
        assert_eq!(
            view.mcp.draft_tools,
            BTreeSet::from([ToolKind::ListSessions])
        );
        assert!(view.mcp_test_enabled());
    });
    assert_eq!(checked(scene.discover(cx).await), published);

    // Stop only this fixture's private listener. A later capture warning
    // must not erase the reason the client can no longer connect.
    let executor = scene.workspace.update(cx, |view, cx| {
        let executor = view.mcp_test_queue_listener(cx);
        view.maintain_mcp(cx);
        assert!(view.mcp_test_enabled());
        executor
    });
    install_variable_path_companion(&scene, cx);
    scene.frame(cx, |window, cx| {
        let _ = copy_current_launch(&scene, window, cx);
        status_contains(window, &[RISK_ZH, "撤销授权可使已复制的凭据失效"]);
    });
    executor.shutdown_timeout(Duration::from_secs(5));
    scene
        .wait(cx, |view| {
            !view.mcp_test_enabled() && view.mcp.window_close_idle()
        })
        .await;
    scene.frame(cx, |window, cx| {
        status_contains(window, &["监听意外停止", "已撤销"]);
        status_omits(window, &[RISK_ZH, "撤销授权可使已复制的凭据失效"]);
        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        reveal(window, cx, "mcp-capture-selection");
        window.click("mcp-capture-selection", cx);
        window.render_frame(cx);
        status_contains(window, &["监听意外停止", "已撤销", "草案片段未更新"]);
        reopen_panel(&scene, 0, window, cx);
        status_omits(window, &["草案片段未更新"]);
        status_contains(window, &["监听意外停止", "已撤销"]);
        i18n::set_language(Language::En, cx);
        window.render_frame(cx);
        status_contains(window, &["listener stopped unexpectedly", "revoked"]);
        assert_eq!(window.find("mcp-copy-launch").disabled(), Some(true));
        assert!(scene.workspace.read(cx).mcp.targets.is_empty());
    });
    assert_eq!(scene.peer.exec_request_count(), 0);
}

fn install_variable_path_companion(scene: &Scene, cx: &mut TestAppContext) {
    // A regular file with a literal variable reference passes companion
    // lookup. Only the Claude template rejects that interpolation.
    let folder = scene._directory.path().join("测试-${NAME}");
    checked(std::fs::create_dir(&folder));
    let path = folder.join(if cfg!(windows) {
        "keelshell-mcp.exe"
    } else {
        "keelshell-mcp"
    });
    checked(std::fs::write(&path, []));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        checked(std::fs::set_permissions(
            &path,
            std::fs::Permissions::from_mode(0o700),
        ));
    }
    let command = grants::usable_companion(path).unwrap_or_else(|| panic!("valid fixture path"));
    scene.workspace.update(cx, |view, cx| {
        view.mcp_test_set_companion(command);
        cx.notify();
    });
}

fn click_in_panel(window: &mut Window, cx: &mut App, id: &'static str) {
    reveal(window, cx, id);
    window.click(id, cx);
    window.render_frame(cx);
}

// Only the GPUI test clipboard is read. Never print either side of a
// comparison, including when a regression leaves a capability in place.
fn test_clipboard(cx: &mut App) -> zeroize::Zeroizing<String> {
    zeroize::Zeroizing::new(
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_else(|| panic!("missing test clipboard text")),
    )
}

fn copy_current_launch(
    scene: &Scene,
    window: &mut Window,
    cx: &mut App,
) -> zeroize::Zeroizing<String> {
    window.click("mcp-copy-launch", cx);
    window.render_frame(cx);
    let copied = test_clipboard(cx);
    let state = &scene.workspace.read(cx).mcp;
    let host = state
        .host
        .as_ref()
        .unwrap_or_else(|| panic!("owned listener"));
    let command = state
        .executable
        .as_ref()
        .unwrap_or_else(|| panic!("fixture command"));
    let expected = zeroize::Zeroizing::new(checked(host.launch_environment_for_command(command)));
    assert!(copied.as_str() == expected.as_str());
    copied
}

const RISK_ZH: &str = "此前已申请复制临时凭据。粘贴前请核对内容";
const RISK_EN: &str =
    "A copy of temporary credentials was requested. Check the contents before pasting";

#[gpui_kit::test]
async fn mcp_codex_template_survives_claude_refusal_without_stale_copy_feedback(
    cx: &mut TestAppContext,
) {
    let scene = Scene::new(cx);
    scene.grant_list(cx).await;
    let published = checked(scene.discover(cx).await);
    install_variable_path_companion(&scene, cx);
    let _second = attach_second_terminal(&scene, cx);
    for (width, language, prior_request) in
        [(900., Language::ZhCn, false), (560., Language::En, true)]
    {
        cx.simulate_window_resize(scene.window, size(px(width), px(580.)));
        scene.frame(cx, |window, cx| {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            let copied = t(
                cx,
                "已请求复制不含凭据的客户端模板",
                "Requested a copy of the client template",
            );
            let refused = t(cx, "未复制模板", "Template not copied");
            let unchanged = t(cx, "剪贴板未改动", "Clipboard unchanged");
            let launch = t(
                cx,
                "撤销授权可使已复制的凭据失效",
                "Revoke access to invalidate any credentials copied",
            );
            let risk = t(cx, RISK_ZH, RISK_EN);
            let capture = t(cx, "草案片段未更新", "The draft fragment is unchanged");
            let enabled = t(cx, "授权已启用", "Grant enabled");
            let grant = scene.workspace.read(cx).mcp.status.render(cx);
            assert_eq!(grant.contains(risk), prior_request);
            let unavailable = t(cx, "无法复制配置", "Copy unavailable");
            status_omits(window, &[unavailable]);
            let revision = scene.workspace.read(cx).mcp.revision();
            click_in_panel(window, cx, "mcp-client-codex");
            click_in_panel(window, cx, "mcp-copy-client-template");
            status_contains(window, &[copied]);
            status_omits(window, &[unavailable]);
            let codex = test_clipboard(cx);
            assert!(codex.starts_with("[mcp_servers.keelshell]\n") && codex.contains("${NAME}"));

            click_in_panel(window, cx, "mcp-client-claude");
            assert!(window.find("mcp-status").label() == Some(grant.as_str()));
            click_in_panel(window, cx, "mcp-copy-client-template");
            status_contains(window, &[refused, unchanged]);
            status_omits(window, &[copied, unavailable]);
            if prior_request {
                status_contains(window, &[risk]);
            } else {
                status_omits(window, &[risk]);
            }
            assert!(test_clipboard(cx).as_str() == codex.as_str());

            reopen_panel(&scene, 0, window, cx);
            assert!(window.find("mcp-status").label() == Some(grant.as_str()));
            click_in_panel(window, cx, "mcp-client-codex");
            let credentials = copy_current_launch(&scene, window, cx);
            status_contains(window, &[launch, risk]);
            status_omits(window, &[unavailable]);
            click_in_panel(window, cx, "mcp-client-claude");
            status_contains(window, &[launch, risk]);
            status_omits(window, &[unavailable]);
            click_in_panel(window, cx, "mcp-copy-client-template");
            assert!(test_clipboard(cx).as_str() == credentials.as_str());
            status_contains(window, &[refused, unchanged, risk, enabled]);
            status_omits(window, &[launch, copied]);

            click_in_panel(window, cx, "mcp-client-codex");
            status_contains(window, &[enabled, risk]);
            status_omits(window, &[refused, unchanged]);
            click_in_panel(window, cx, "mcp-capture-selection");
            status_contains(window, &[enabled, capture, risk]);
            reopen_panel(&scene, 1, window, cx);
            status_contains(window, &[enabled, risk]);
            status_omits(window, &[capture, launch, refused, copied]);
            reopen_panel(&scene, 0, window, cx);
            status_contains(window, &[enabled, risk]);
            status_omits(window, &[launch, capture, refused, copied]);
            assert!(test_clipboard(cx).as_str() == credentials.as_str());

            click_in_panel(window, cx, "mcp-copy-client-template");
            assert!(test_clipboard(cx).as_str() == codex.as_str());
            // The test clipboard received the template. Production cannot
            // observe delivery, so the prior credential request still matters.
            status_contains(window, &[enabled, copied, risk]);
            status_omits(window, &[unavailable, launch]);
            reopen_panel(&scene, 0, window, cx);
            status_contains(window, &[enabled, risk]);
            status_omits(window, &[unavailable, copied, launch, capture]);
            let status = window.find("mcp-status");
            assert!(
                status
                    .label()
                    .is_some_and(|text| text.matches(risk).count() == 1)
            );
            let view = scene.workspace.read(cx);
            assert_eq!(view.mcp.revision(), revision);
            assert!(view.mcp_test_enabled());
        });
    }
    assert_eq!(checked(scene.discover(cx).await), published);
    scene.revoke(cx).await;
}

#[gpui_kit::test]
async fn mcp_clipboard_warning_survives_pending_and_rejected_grants_until_revocation(
    cx: &mut TestAppContext,
) {
    let scene = Scene::new(cx);
    scene.grant_list(cx).await;
    install_variable_path_companion(&scene, cx);
    cx.simulate_window_resize(scene.window, size(px(560.), px(580.)));
    let hold = checked(scene.peer.filesystem.hold_canonical_path("/missing"));
    scene.frame(cx, |window, cx| {
        let credentials = copy_current_launch(&scene, window, cx);
        click_in_panel(window, cx, ToolKind::ReadSelection.name());
        window.click("mcp-grant-session", cx);
        window.render_frame(cx);
        status_contains(
            window,
            &[
                "Existing grants remain active",
                "explicitly capturing a fragment",
                RISK_EN,
            ],
        );
        assert!(test_clipboard(cx).as_str() == credentials.as_str());
        click_in_panel(window, cx, ToolKind::ReadSelection.name());
        click_in_panel(window, cx, ToolKind::SftpList.name());
        let root = scene.workspace.read(cx).mcp.root.clone();
        root.update(cx, |input, cx| input.set_value("/missing", window, cx));
        window.render_frame(cx);
        window.click("mcp-grant-session", cx);
    });
    scene
        .wait(cx, |view| view.mcp.busy && hold.entered() == 1)
        .await;
    scene.frame(cx, |window, _| {
        status_contains(
            window,
            &[
                "Checking the grant change",
                "Existing grants remain active",
                RISK_EN,
            ],
        );
        status_omits(
            window,
            &["Revoke access to invalidate any credentials copied"],
        );
    });
    assert!(!hold.expired());
    hold.release();
    scene.wait(cx, Workspace::mcp_test_enabled).await;
    scene.frame(cx, |window, cx| {
        status_contains(
            window,
            &[
                "Existing grants remain active",
                "canonical remote path",
                RISK_EN,
            ],
        );
        click_in_panel(window, cx, "mcp-client-claude");
        click_in_panel(window, cx, "mcp-copy-client-template");
        for language in [Language::En, Language::ZhCn] {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            status_contains(
                window,
                &[
                    t(cx, "原有授权仍有效", "Existing grants remain active"),
                    t(cx, "实际路径", "canonical remote path"),
                    t(cx, "未复制模板", "Template not copied"),
                    t(cx, "剪贴板未改动", "Clipboard unchanged"),
                    t(cx, RISK_ZH, RISK_EN),
                ],
            );
            assert!(window.find("mcp-scroll").bounds().size.height >= px(100.));
        }
        reopen_panel(&scene, 0, window, cx);
        status_contains(window, &["原有授权仍有效", "实际路径", RISK_ZH]);
        status_omits(window, &["未复制模板"]);
    });
    scene.revoke(cx).await;
    scene.frame(cx, |window, cx| {
        status_contains(window, &["已撤销全部临时授权"]);
        status_omits(window, &[RISK_ZH]);
        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
    });
}

#[gpui_kit::test]
async fn mcp_replaced_listener_forgets_old_copy_requests_and_tracks_companion_availability(
    cx: &mut TestAppContext,
) {
    let scene = Scene::new(cx);
    scene.grant_list(cx).await;
    install_variable_path_companion(&scene, cx);
    scene.frame(cx, |window, cx| {
        let _ = copy_current_launch(&scene, window, cx);
        status_contains(window, &["Grant enabled", RISK_EN]);
        status_omits(window, &["Copy unavailable"]);
    });
    // Rotate the actual fixture listener. Only control its optional companion
    // lookup, independent of the binaries installed alongside the test runner.
    let (executor, command) = scene.workspace.update(cx, |view, cx| {
        let command = view
            .mcp
            .executable
            .clone()
            .unwrap_or_else(|| panic!("fixture command"));
        let executor = view.mcp_test_queue_listener(cx);
        let mut started = checked(view.mcp.results.try_recv());
        let Completion::Started { executable, .. } = &mut started else {
            panic!("expected listener completion");
        };
        *executable = None;
        assert!(view.mcp.result_sender.try_send(started).is_ok());
        view.maintain_mcp(cx);
        assert!(view.mcp_test_enabled());
        (executor, command)
    });
    scene.frame(cx, |window, cx| {
        for language in [Language::En, Language::ZhCn] {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            status_contains(
                window,
                &[
                    t(cx, "授权已启用", "Grant enabled"),
                    t(cx, "无法复制配置", "Copy unavailable"),
                ],
            );
            status_omits(window, &[t(cx, RISK_ZH, RISK_EN)]);
            assert_eq!(window.find("mcp-copy-launch").disabled(), Some(true));
        }
    });
    scene.workspace.update(cx, |view, cx| {
        view.mcp_test_set_companion(command);
        cx.notify();
    });
    scene.frame(cx, |window, cx| {
        status_contains(window, &["授权已启用"]);
        status_omits(window, &["无法复制配置", RISK_ZH]);
        let _ = copy_current_launch(&scene, window, cx);
        for language in [Language::ZhCn, Language::En] {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            status_contains(
                window,
                &[
                    t(cx, "授权已启用", "Grant enabled"),
                    t(cx, RISK_ZH, RISK_EN),
                ],
            );
            status_omits(
                window,
                &[
                    t(cx, "无法复制配置", "Copy unavailable"),
                    t(cx, "临时凭据已复制", "Temporary credentials copied"),
                ],
            );
        }
        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
    });
    scene.revoke(cx).await;
    executor.shutdown_timeout(Duration::from_secs(5));
}
