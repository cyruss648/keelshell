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
    for (width, language, inactive, hint) in [
        (560., Language::ZhCn, "此编号未生效", "仅预览使用"),
        (900., Language::En, "ID not active", "for preview only"),
    ] {
        cx.simulate_window_resize(scene.window, size(px(width), px(580.)));
        scene.frame(cx, |window, cx| {
            i18n::set_language(language, cx);
            window.render_frame(cx);
            let view = scene.workspace.read(cx);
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
    for (width, language) in [(900., Language::En), (560., Language::ZhCn)] {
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
