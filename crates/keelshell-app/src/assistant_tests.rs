#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::{
    AssistantEvent, AssistantPanel, AssistantWorkflowStep, MAX_PENDING_SNIPPET_REVIEWS,
    PreparedAssistantRequest, ReviewedCommandSuggestion, shell_blocks,
};
use crate::{
    ai_settings::EphemeralCredentials, i18n::set_language, snippet_editor::AI_REVIEW_LIFETIME,
};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Entity, InputEvent as _, TestAppContext, WindowBounds,
    WindowOptions, point, px, size,
    test::{TestAppContextExt, TestWindowExt},
};
use keelshell_ai::{AiError, RequestCancellation};
use keelshell_core::{
    AiApiStyle, AiAuthentication, AiPreset, AiProfileCatalog, Language, NamedAiProfile,
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::Arc,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

impl AssistantPanel {
    pub(crate) fn prepare_ask_for_test(
        &mut self,
        cx: &mut gpui_kit::Context<Self>,
    ) -> Option<uuid::Uuid> {
        self.prepare(cx);
        self.prepared_review_id
    }

    // Keep even a wrongly admitted request unpolled until the test drops this runtime.
    pub(crate) fn confirm_ask_parked_for_test(
        &mut self,
        review_id: uuid::Uuid,
        cx: &mut gpui_kit::Context<Self>,
    ) -> Arc<tokio::runtime::Runtime> {
        let runtime = std::mem::replace(
            &mut self.runtime,
            crate::ai_settings::tests::parked_ai_runtime(),
        );
        self.send_reviewed(review_id, cx);
        std::mem::replace(&mut self.runtime, runtime)
    }
}

fn profile(name: &str) -> NamedAiProfile {
    let mut profile = NamedAiProfile::draft(AiPreset::OpenAiCompatible);
    profile.name = name.into();
    profile.endpoint = "https://provider.example/v1/chat/completions".into();
    profile.model = "fixture-model".into();
    profile.authentication = AiAuthentication::None;
    profile
}

// Start each owned exchange only after the corresponding control is revealed.
// UI preparation cannot consume its six-second request-arrival budget.
struct ProxyFixture {
    listener: TcpListener,
    origin: std::net::SocketAddr,
}

impl ProxyFixture {
    fn start(&self, step: usize) -> ProxyExchange {
        ProxyExchange::start(
            self.listener
                .try_clone()
                .unwrap_or_else(|error| panic!("proxy clone: {error}")),
            self.origin,
            step,
            Duration::from_secs(6),
        )
    }
}

struct ProxyExchange {
    accepted: Arc<std::sync::atomic::AtomicBool>,
    arrived: Arc<std::sync::atomic::AtomicBool>,
    stopped: Arc<std::sync::atomic::AtomicBool>,
    release: Option<std::sync::mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ProxyExchange {
    fn start(
        listener: TcpListener,
        origin_address: std::net::SocketAddr,
        step: usize,
        limit: Duration,
    ) -> Self {
        use std::sync::atomic::{AtomicBool, Ordering};
        let accepted = Arc::new(AtomicBool::new(false));
        let connection_observed = accepted.clone();
        let arrived = Arc::new(AtomicBool::new(false));
        let stopped = Arc::new(AtomicBool::new(false));
        let (release, gated) = std::sync::mpsc::channel();
        let observed = arrived.clone();
        let cancelled = stopped.clone();
        let thread = std::thread::spawn(move || {
            let deadline = Instant::now() + limit;
            let mut stream = loop {
                assert!(
                    !cancelled.load(Ordering::Acquire),
                    "proxy exchange cancelled"
                );
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(error) => panic!("proxy accept step {step}: {error}"),
                }
            };
            connection_observed.store(true, Ordering::Release);
            proxy_exchange(
                &mut stream,
                origin_address,
                step,
                &observed,
                &cancelled,
                gated,
            );
        });
        Self {
            accepted,
            arrived,
            stopped,
            release: Some(release),
            thread: Some(thread),
        }
    }

    fn arrived(&self) -> bool {
        self.arrived.load(std::sync::atomic::Ordering::Acquire)
    }

    fn finished(&self) -> bool {
        self.thread
            .as_ref()
            .is_none_or(std::thread::JoinHandle::is_finished)
    }

    fn release_reply(&mut self) {
        self.release
            .take()
            .unwrap_or_else(|| panic!("one reply gate"))
            .send(())
            .unwrap_or_else(|error| panic!("proxy reply: {error}"));
    }

    fn join(&mut self) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(4);
        while !self.finished() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        if !self.finished() {
            return Err("owned proxy thread exceeded cleanup budget".into());
        }
        self.thread
            .take()
            .ok_or("owned proxy thread already joined")?
            .join()
            .map_err(|_| "owned proxy fixture panicked".into())
    }

    fn finish(mut self) {
        self.join()
            .unwrap_or_else(|error| panic!("proxy fixture: {error}"));
    }
}

impl Drop for ProxyExchange {
    fn drop(&mut self) {
        self.stopped
            .store(true, std::sync::atomic::Ordering::Release);
        self.release.take();
        if self.thread.is_some() {
            let result = self.join();
            // A failing test must still close its listener and join its worker.
            if let Err(error) = result {
                eprintln!("owned proxy fixture cleanup: {error}");
            }
        }
    }
}

fn proxy_read_exact(
    stream: &mut std::net::TcpStream,
    mut bytes: &mut [u8],
    deadline: Instant,
    stopped: &std::sync::atomic::AtomicBool,
) -> std::io::Result<()> {
    while !bytes.is_empty() {
        if stopped.load(std::sync::atomic::Ordering::Acquire) {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(remaining.min(Duration::from_millis(20))))?;
        match stream.read(bytes) {
            Ok(0) => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            Ok(count) => bytes = &mut bytes[count..],
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn proxy_exchange(
    stream: &mut std::net::TcpStream,
    origin_address: std::net::SocketAddr,
    step: usize,
    arrived: &std::sync::atomic::AtomicBool,
    stopped: &std::sync::atomic::AtomicBool,
    gated: std::sync::mpsc::Receiver<()>,
) {
    stream
        .set_nonblocking(false)
        .unwrap_or_else(|error| panic!("stream mode: {error}"));
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap_or_else(|error| panic!("write limit: {error}"));
    let read_deadline = Instant::now() + Duration::from_secs(3);
    let mut headers = Vec::new();
    while !headers.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        proxy_read_exact(stream, &mut byte, read_deadline, stopped)
            .unwrap_or_else(|error| panic!("proxy header: {error}"));
        headers.push(byte[0]);
        assert!(headers.len() <= 8192);
    }
    let headers = String::from_utf8(headers).unwrap_or_else(|error| panic!("header utf8: {error}"));
    let lower = headers.to_ascii_lowercase();
    assert!(lower.contains("x-project: synthetic-route-header\r\n"));
    assert!(lower.contains("proxy-authorization: basic "));
    assert!(headers.starts_with(&format!(
        "{} http://{origin_address}/v1/{} HTTP/1.1",
        if step == 0 { "GET" } else { "POST" },
        if step == 0 {
            "models"
        } else {
            "chat/completions"
        }
    )));
    let length = lower
        .lines()
        .find_map(|line| {
            line.strip_prefix("content-length: ")
                .and_then(|value| value.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    assert!(length <= 32768);
    let mut body = vec![0; length];
    proxy_read_exact(stream, &mut body, read_deadline, stopped)
        .unwrap_or_else(|error| panic!("proxy body: {error}"));
    let body = String::from_utf8(body).unwrap_or_else(|error| panic!("body utf8: {error}"));
    for secret in [
        "synthetic-route-header",
        "synthetic-route-user",
        "synthetic-route-password",
    ] {
        assert!(
            !body.contains(secret),
            "credentials never enter request context"
        );
    }
    if step == 1 {
        assert!(body.contains(keelshell_ai::CONNECTIVITY_PROMPT));
        assert!(!body.contains("synthetic-question"));
    } else if step == 2 {
        assert!(body.contains("synthetic-question"));
    }
    // Arrival means the complete real request and all route/body assertions passed.
    arrived.store(true, std::sync::atomic::Ordering::Release);
    gated
        .recv_timeout(Duration::from_secs(6))
        .unwrap_or_else(|error| panic!("reply gate: {error}"));
    assert!(!stopped.load(std::sync::atomic::Ordering::Acquire));
    let response = if step == 0 {
        r#"{"data":[{"id":"fixture-model"}]}"#
    } else if step == 1 {
        r#"{"model":"fixture-model","choices":[{"message":{"content":"OK"}}]}"#
    } else {
        r#"{"choices":[{"message":{"content":"synthetic-answer synthetic-route-header synthetic-route-user synthetic-route-password"}}]}"#
    };
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}", response.len()).unwrap_or_else(|error| panic!("proxy response: {error}"));
}

fn assert_proxy_peer_closed(peer: &mut std::net::TcpStream) {
    match peer.read(&mut [0]) {
        Ok(0) => {}
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::BrokenPipe
            ) => {}
        result => panic!("owned peer was not closed: {result:?}"),
    }
}

fn wait_for_proxy_arrival(exchange: &ProxyExchange) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !exchange.arrived() && !exchange.finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(exchange.arrived(), "complete validated request must arrive");
}

fn proxy_fixture_request(address: std::net::SocketAddr) -> std::net::TcpStream {
    let mut stream = std::net::TcpStream::connect(address)
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    stream
        .set_write_timeout(Some(Duration::from_secs(1)))
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    stream.write_all(b"GET http://127.0.0.1:1/v1/models HTTP/1.1\r\nx-project: synthetic-route-header\r\nproxy-authorization: basic fixture\r\n\r\n").unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    stream
}

#[test]
fn proxy_fixture_late_preparation_does_not_consume_exchange_deadline() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    let address = listener
        .local_addr()
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    // Deliberately finish preparation after the original six-second arrival budget.
    // The request still has six seconds once started; no worker exists during setup.
    let setup = Instant::now();
    std::thread::sleep(Duration::from_millis(6050));
    assert!(setup.elapsed() > Duration::from_secs(6));
    let mut exchange = ProxyExchange::start(
        listener,
        "127.0.0.1:1"
            .parse()
            .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}")),
        0,
        Duration::from_secs(6),
    );
    let mut peer = proxy_fixture_request(address);
    wait_for_proxy_arrival(&exchange);
    assert!(
        !exchange.finished(),
        "reply gate holds the actual exchange pending"
    );
    exchange.release_reply();
    let mut response = String::new();
    peer.read_to_string(&mut response)
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    assert!(response.contains("fixture-model"));
    exchange.finish();
}

#[test]
fn proxy_fixture_missing_peer_expires_and_joins_without_arrival() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    let address = listener
        .local_addr()
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    let mut exchange = ProxyExchange::start(
        listener,
        "127.0.0.1:1"
            .parse()
            .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}")),
        0,
        Duration::from_millis(30),
    );
    assert!(exchange.join().is_err());
    assert!(!exchange.arrived());
    assert!(exchange.thread.is_none());
    assert!(std::net::TcpStream::connect(address).is_err());
}

#[test]
fn proxy_fixture_partial_peer_drop_cancels_and_joins_worker() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    let address = listener
        .local_addr()
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    let exchange = ProxyExchange::start(
        listener,
        "127.0.0.1:1"
            .parse()
            .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}")),
        0,
        Duration::from_secs(6),
    );
    let mut peer = std::net::TcpStream::connect(address)
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    peer.set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    peer.write_all(b"G")
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    let accepted_deadline = Instant::now() + Duration::from_secs(3);
    while !exchange.accepted.load(std::sync::atomic::Ordering::Acquire)
        && !exchange.finished()
        && Instant::now() < accepted_deadline
    {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(exchange.accepted.load(std::sync::atomic::Ordering::Acquire));
    assert!(!exchange.arrived());
    let start = Instant::now();
    drop(exchange);
    assert!(start.elapsed() < Duration::from_secs(4));
    assert_proxy_peer_closed(&mut peer);
    assert!(std::net::TcpStream::connect(address).is_err());
}

#[test]
fn proxy_fixture_pending_reply_drop_closes_gate_and_joins_worker() {
    let listener = TcpListener::bind("127.0.0.1:0")
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    let address = listener
        .local_addr()
        .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}"));
    let exchange = ProxyExchange::start(
        listener,
        "127.0.0.1:1"
            .parse()
            .unwrap_or_else(|error| panic!("owned proxy fixture operation: {error}")),
        0,
        Duration::from_secs(6),
    );
    let mut peer = proxy_fixture_request(address);
    wait_for_proxy_arrival(&exchange);
    let start = Instant::now();
    drop(exchange);
    assert!(start.elapsed() < Duration::from_secs(4));
    assert_proxy_peer_closed(&mut peer);
    assert!(std::net::TcpStream::connect(address).is_err());
}

#[gpui_kit::test]
async fn request_options_real_settings_apply_uses_same_proxy_for_discovery_test_and_ask(
    cx: &mut TestAppContext,
) {
    use crate::ai_settings::{
        AiSettingsEvent,
        tests::{mount_sized, request_has_finished, request_tasks},
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    let origin = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|error| panic!("origin: {error}"));
    origin
        .set_nonblocking(true)
        .unwrap_or_else(|error| panic!("origin mode: {error}"));
    let origin_address = origin
        .local_addr()
        .unwrap_or_else(|error| panic!("origin address: {error}"));
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|error| panic!("proxy: {error}"));
    proxy
        .set_nonblocking(true)
        .unwrap_or_else(|error| panic!("proxy mode: {error}"));
    let proxy_address = proxy
        .local_addr()
        .unwrap_or_else(|error| panic!("proxy address: {error}"));
    let fixture = ProxyFixture {
        listener: proxy,
        origin: origin_address,
    };
    let mut configuration = profile("Proxy fixture");
    configuration.endpoint = format!("http://{origin_address}/v1/chat/completions");
    let (settings_handle, settings) = mount_sized(cx, configuration, 900., 580.);
    // Real controls generate the metadata and ephemeral slots; no fixture inserts them directly.
    cx.update_window(settings_handle, |_, window, cx| {
        window.render_frame(cx);
        window.scroll(
            "ai-profile-form-scroll",
            gpui_kit::ScrollDelta::Lines(point(0., -1000.)),
            cx,
        );
        window.click("ai-header-add", cx);
    })
    .unwrap_or_else(|error| panic!("add UI header: {error}"));
    for (id, value) in [
        (
            gpui_kit::ElementId::from(("ai-header-name", 0_usize)),
            "x-project".to_owned(),
        ),
        (
            gpui_kit::ElementId::from(("ai-header-value", 0_usize)),
            "synthetic-route-header".to_owned(),
        ),
    ] {
        input_request_option(settings_handle, id, &value, cx);
    }
    cx.update_window(settings_handle, |_, window, cx| {
        reveal_request_option(window, "ai-proxy-explicit".into(), cx);
        window.click("ai-proxy-explicit", cx);
    })
    .unwrap_or_else(|error| panic!("explicit UI route: {error}"));
    input_request_option(
        settings_handle,
        "ai-proxy-url".into(),
        &format!("http://{proxy_address}"),
        cx,
    );
    cx.update_window(settings_handle, |_, window, cx| {
        reveal_request_option(window, "ai-proxy-auth-toggle".into(), cx);
        window.click("ai-proxy-auth-toggle", cx);
    })
    .unwrap_or_else(|error| panic!("proxy UI auth: {error}"));
    input_request_option(
        settings_handle,
        "ai-proxy-username".into(),
        "synthetic-route-user",
        cx,
    );
    input_request_option(
        settings_handle,
        "ai-proxy-password".into(),
        "synthetic-route-password",
        cx,
    );
    let settings_tasks = cx.update(|cx| request_tasks(&settings, cx));
    assert_eq!(
        (settings_tasks.pending(), settings_tasks.revision()),
        (0, 0)
    );
    for (step, id) in ["ai-models-discover", "ai-profile-test"]
        .into_iter()
        .enumerate()
    {
        let revision = step as u64 + 1;
        let mut exchange = None;
        cx.update_window(settings_handle, |_, window, cx| {
            reveal_request_option(window, id.into(), cx);
            exchange = Some(fixture.start(step));
            window.click(id, cx);
            assert_eq!(settings_tasks.pending(), 1, "{id} must reserve on dispatch");
            assert_eq!(settings_tasks.revision(), revision);
        })
        .unwrap_or_else(|error| panic!("explicit settings request: {error}"));
        let mut exchange = exchange.unwrap_or_else(|| panic!("settings request gate"));
        cx.run_until_parked();
        cx.wait_for(settings_handle, Duration::from_secs(5), |_, _| {
            exchange.arrived() || exchange.finished()
        })
        .await;
        assert!(
            exchange.arrived(),
            "validated settings request arrived before release"
        );
        assert!(!cx.update(|cx| request_has_finished(&settings, cx)));
        assert_eq!(settings_tasks.pending(), 1);
        assert_eq!(settings_tasks.revision(), revision);
        exchange.release_reply();
        cx.wait_for(settings_handle, Duration::from_secs(5), |_, cx| {
            request_has_finished(&settings, cx)
        })
        .await;
        exchange.finish();
        assert_eq!(settings_tasks.pending(), 0);
        assert_eq!(settings_tasks.revision(), revision);
    }
    let (assistant_handle, assistant) = mount(cx);
    let ask_tasks = assistant.read_with(cx, |panel, _| panel.ai_tasks.clone());
    let applied = Arc::new(AtomicBool::new(false));
    assistant.update(cx, |panel, cx| {
        let applied = applied.clone();
        panel
            ._subscriptions
            .push(cx.subscribe(&settings, move |panel, settings, event, cx| {
                if let AiSettingsEvent::Apply {
                    catalog,
                    credentials,
                    revision,
                } = event
                {
                    panel.set_profiles(catalog, credentials, cx);
                    panel.select_profile(
                        catalog
                            .active_id
                            .unwrap_or_else(|| panic!("applied profile")),
                        cx,
                    );
                    settings.update(cx, |settings, cx| settings.mark_saved(*revision, cx));
                    applied.store(true, Ordering::Release);
                }
            }));
    });
    cx.update_window(settings_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("ai-settings-apply", cx);
    })
    .unwrap_or_else(|error| panic!("apply UI options: {error}"));
    cx.run_until_parked();
    assert!(applied.load(Ordering::Acquire));
    cx.update_window(assistant_handle, |_, window, cx| {
        assistant.update(cx, |panel, cx| {
            panel.prompt.update(cx, |input, cx| input.set_value("synthetic-question synthetic-route-header synthetic-route-user synthetic-route-password", window, cx));
        });
    }).unwrap_or_else(|error| panic!("question: {error}"));
    cx.run_until_parked();
    cx.update_window(assistant_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("prepare-request", cx);
    })
    .unwrap_or_else(|error| panic!("review UI options: {error}"));
    let reviewed_options = assistant.read_with(cx, |panel, cx| {
        let prepared = panel
            .prepared
            .as_ref()
            .unwrap_or_else(|| panic!("prepared routed request"));
        let summary = prepared.request_options_summary(panel.profile.as_ref(), cx);
        assert!(summary.contains(&proxy_address.to_string()));
        assert!(summary.contains("x-project"));
        assert!(summary.contains("临时值"));
        for secret in [
            "synthetic-route-header",
            "synthetic-route-user",
            "synthetic-route-password",
        ] {
            assert!(!summary.contains(secret));
            assert!(!prepared.preview_json().contains(secret));
        }
        summary
    });
    let mut exchange = None;
    cx.update_window(assistant_handle, |_, window, cx| {
        window.render_frame(cx);
        let options = window.find("assistant-request-options");
        assert_eq!(options.role(), Some(gpui_kit::accesskit::Role::Label));
        assert_eq!(options.value(), Some(reviewed_options.as_str()));
        window.scroll(
            "assistant-scroll",
            gpui_kit::ScrollDelta::Lines(point(0., -1000.)),
            cx,
        );
        // These mounts own separate counters. Preview must not reserve or send.
        assert_eq!((ask_tasks.pending(), ask_tasks.revision()), (0, 0));
        assert!(matches!(fixture.listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock));
        exchange = Some(fixture.start(2));
        window.click("send-approved-request", cx);
        assert_eq!((ask_tasks.pending(), ask_tasks.revision()), (1, 1));
    })
    .unwrap_or_else(|error| panic!("send reviewed UI options: {error}"));
    let mut exchange = exchange.unwrap_or_else(|| panic!("Ask request gate"));
    cx.run_until_parked();
    cx.wait_for(assistant_handle, Duration::from_secs(5), |_, _| {
        exchange.arrived() || exchange.finished()
    })
    .await;
    assert!(
        exchange.arrived(),
        "validated Ask request arrived before release"
    );
    assert!(assistant.read_with(cx, |panel, _| panel.busy));
    assert_eq!((ask_tasks.pending(), ask_tasks.revision()), (1, 1));
    assert_eq!(
        (settings_tasks.pending(), settings_tasks.revision()),
        (0, 2)
    );
    cx.update_window(assistant_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("assistant-request-destination").is_none());
        assert!(window.try_find("assistant-request-options").is_none());
    })
    .expect("confirmed requests leave no routing preview while in flight");
    exchange.release_reply();
    cx.wait_for(assistant_handle, Duration::from_secs(5), |_, cx| {
        !assistant.read(cx).busy
    })
    .await;
    assert_eq!((ask_tasks.pending(), ask_tasks.revision()), (0, 1));
    assistant.read_with(cx, |panel, _| {
        assert!(panel.response.contains("synthetic-answer"));
        for secret in [
            "synthetic-route-header",
            "synthetic-route-user",
            "synthetic-route-password",
        ] {
            assert!(!panel.response.contains(secret));
        }
    });
    exchange.finish();
    assert!(
        matches!(origin.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
}

fn reveal_request_option(
    window: &mut gpui_kit::Window,
    id: gpui_kit::ElementId,
    cx: &mut gpui_kit::App,
) {
    window.render_frame(cx);
    let viewport = window.find("ai-profile-form-scroll").bounds();
    let bounds = window.find(id.clone()).bounds();
    window.scroll(
        "ai-profile-form-scroll",
        gpui_kit::ScrollDelta::Pixels(point(px(0.), viewport.top() + px(30.) - bounds.top())),
        cx,
    );
    assert!(window.find(id).visible());
}

fn input_request_option(
    handle: AnyWindowHandle,
    id: gpui_kit::ElementId,
    value: &str,
    cx: &mut TestAppContext,
) {
    cx.update_window(handle, |_, window, cx| {
        reveal_request_option(window, id.clone(), cx);
        window.click(id, cx);
        window.input(value, cx);
    })
    .unwrap_or_else(|error| panic!("UI request option: {error}"));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn request_options_credential_change_on_inactive_profile_revokes_review(cx: &mut TestAppContext) {
    use crate::ai_request_options::{RequestSecret, SecretPurpose};
    use keelshell_core::{AiCustomHeader, AiSecretRef};
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel.prepare(cx);
        assert!(panel.prepared.is_some());
        let revision = panel.request_revision;
        let mut profiles = panel.profiles.clone();
        let inactive = &mut profiles.profiles[1];
        let reference = AiSecretRef::Ephemeral {
            id: uuid::Uuid::new_v4(),
        };
        inactive.custom_headers.push(AiCustomHeader {
            name: "x-project".into(),
            value_ref: reference.clone(),
        });
        let original_credentials = panel.credentials.clone();
        let mut credentials = original_credentials.clone();
        credentials.insert_request(
            inactive,
            SecretPurpose::Header("x-project".into()),
            reference,
            RequestSecret::Header(Zeroizing::new("synthetic-inactive-secret".into())),
        );
        panel.set_profiles(&profiles, &credentials, cx);
        assert!(panel.prepared.is_none());
        assert!(panel.request_revision > revision);
        panel.prepare(cx);
        let reviewed = panel.prepared_review_id;
        assert!(reviewed.is_some());
        panel.replace_profiles(&profiles, &credentials, cx);
        assert_eq!(panel.prepared_review_id, reviewed);
        // Reloading a catalog can remove just one inactive header secret.
        // The selected model and its key have not changed.
        let revision = panel.request_revision;
        panel.replace_profiles(&profiles, &original_credentials, cx);
        assert!(panel.prepared.is_none());
        assert!(panel.prepared_review_id.is_none());
        assert!(!panel.preview);
        assert_eq!(panel.request_revision, revision.wrapping_add(1));
        panel.replace_profiles(&profiles, &credentials, cx);
        panel.set_context(
            "synthetic-inactive-secret".into(),
            "host".into(),
            "session-A".into(),
            cx,
        );
        panel.prepare(cx);
        assert!(
            !panel
                .prepared
                .as_ref()
                .unwrap_or_else(|| panic!("redacted review"))
                .preview_json()
                .contains("synthetic-inactive-secret")
        );
        let selected = &mut profiles.profiles[0];
        let reference = AiSecretRef::Ephemeral {
            id: uuid::Uuid::new_v4(),
        };
        selected.custom_headers.push(AiCustomHeader {
            name: "x-selected".into(),
            value_ref: reference.clone(),
        });
        credentials.insert_request(
            selected,
            SecretPurpose::Header("x-selected".into()),
            reference,
            RequestSecret::Header(Zeroizing::new("synthetic-selected-secret".into())),
        );
        panel.set_profiles(&profiles, &credentials, cx);
        panel.prepare(cx);
        let request = panel
            .prepared
            .as_ref()
            .unwrap_or_else(|| panic!("options review"));
        let summary = request.request_options_summary(panel.profile.as_ref(), cx);
        assert!(summary.contains("x-selected"));
        assert!(!summary.contains("synthetic-selected-secret"));
        assert!(panel.prepared_key.is_none());
    });
}

fn mount(cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<AssistantPanel>) {
    mount_with_size(cx, 720., 900.)
}

fn mount_with_size(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (AnyWindowHandle, Entity<AssistantPanel>) {
    cx.update(gpui_kit::init);
    let one = profile("Profile A");
    let catalog = AiProfileCatalog {
        active_id: Some(one.id),
        profiles: vec![one, profile("Profile B")],
    };
    let runtime = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap_or_else(|error| panic!("test runtime: {error}")),
    );
    let fixture = crate::open_test_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.), px(0.)),
                size(px(width), px(height)),
            ))),
            ..Default::default()
        },
        cx,
        move |window, cx| {
            cx.new(|cx| {
                AssistantPanel::new(&catalog, &EphemeralCredentials::new(), runtime, window, cx)
            })
        },
    )
    .unwrap_or_else(|error| panic!("assistant window: {error}"));
    cx.update_window(fixture.0, |_, window, cx| {
        fixture.1.update(cx, |panel, cx| {
            panel.prompt.update(cx, |prompt, cx| {
                prompt.set_value("Explain this output", window, cx)
            });
            panel.set_context(
                "selected output".into(),
                "ops@server.example:22".into(),
                "session-A".into(),
                cx,
            );
        });
    })
    .unwrap_or_else(|error| panic!("assistant fixture: {error}"));
    cx.run_until_parked();
    fixture
}

#[gpui_kit::test]
fn reviewed_snippet_binding_is_one_shot_and_matches_every_review_field(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, _| {
        let reviewed_at = Instant::now();
        let review_id = uuid::Uuid::new_v4();
        let suggestion = ReviewedCommandSuggestion {
            command: "printf reviewed".into(),
            target: "ops@server.example:22".into(),
            session_id: "session-A".into(),
            review_id,
            reviewed_at,
            response_revision: panel.response_revision,
        };
        panel
            .pending_snippet_reviews
            .insert(review_id, suggestion.clone());

        assert!(panel.consume_snippet_review(
            &suggestion.command,
            &suggestion.target,
            &suggestion.session_id,
            suggestion.review_id,
            suggestion.reviewed_at,
            suggestion.response_revision,
        ));
        assert!(!panel.consume_snippet_review(
            &suggestion.command,
            &suggestion.target,
            &suggestion.session_id,
            suggestion.review_id,
            suggestion.reviewed_at,
            suggestion.response_revision,
        ));

        for (command, target, session_id, reviewed_at, response_revision) in [
            (
                "printf wrong-command",
                suggestion.target.as_str(),
                suggestion.session_id.as_str(),
                suggestion.reviewed_at,
                suggestion.response_revision,
            ),
            (
                suggestion.command.as_str(),
                "ops@other.example:22",
                suggestion.session_id.as_str(),
                suggestion.reviewed_at,
                suggestion.response_revision,
            ),
            (
                suggestion.command.as_str(),
                suggestion.target.as_str(),
                "session-B",
                suggestion.reviewed_at,
                suggestion.response_revision,
            ),
            (
                suggestion.command.as_str(),
                suggestion.target.as_str(),
                suggestion.session_id.as_str(),
                suggestion.reviewed_at + Duration::from_millis(1),
                suggestion.response_revision,
            ),
        ] {
            panel
                .pending_snippet_reviews
                .insert(review_id, suggestion.clone());
            assert!(!panel.consume_snippet_review(
                command,
                target,
                session_id,
                review_id,
                reviewed_at,
                response_revision,
            ));
            assert!(!panel.consume_snippet_review(
                &suggestion.command,
                &suggestion.target,
                &suggestion.session_id,
                review_id,
                suggestion.reviewed_at,
                suggestion.response_revision,
            ));
        }
    });
}

#[gpui_kit::test]
fn reviewed_snippet_bindings_expire_and_remain_bounded(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, _| {
        let now = Instant::now();
        let expired_id = uuid::Uuid::new_v4();
        panel.pending_snippet_reviews.insert(
            expired_id,
            ReviewedCommandSuggestion {
                command: "printf expired".into(),
                target: "ops@server.example:22".into(),
                session_id: "session-expired".into(),
                review_id: expired_id,
                reviewed_at: now
                    .checked_sub(AI_REVIEW_LIFETIME + Duration::from_secs(1))
                    .unwrap_or(now),
                response_revision: panel.response_revision,
            },
        );

        let mut review_ids = Vec::with_capacity(MAX_PENDING_SNIPPET_REVIEWS + 1);
        for index in 0..=MAX_PENDING_SNIPPET_REVIEWS {
            let review_id = uuid::Uuid::new_v4();
            review_ids.push(review_id);
            panel.remember_snippet_review(ReviewedCommandSuggestion {
                command: format!("printf {index}"),
                target: "ops@server.example:22".into(),
                session_id: format!("session-{index}"),
                review_id,
                reviewed_at: now
                    .checked_sub(Duration::from_millis(
                        (MAX_PENDING_SNIPPET_REVIEWS - index) as u64,
                    ))
                    .unwrap_or(now),
                response_revision: panel.response_revision,
            });
        }

        assert!(!panel.pending_snippet_reviews.contains_key(&expired_id));
        assert_eq!(
            panel.pending_snippet_reviews.len(),
            MAX_PENDING_SNIPPET_REVIEWS
        );
        assert!(!panel.pending_snippet_reviews.contains_key(&review_ids[0]));
        assert!(
            panel.pending_snippet_reviews.contains_key(
                review_ids
                    .last()
                    .unwrap_or_else(|| panic!("newest review id"))
            )
        );
    });
}

#[gpui_kit::test]
fn reviewed_snippet_binding_rejects_old_response_revision_and_new_response_after_invalidation(
    cx: &mut TestAppContext,
) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let reviewed_at = Instant::now();
        let review_id = uuid::Uuid::new_v4();
        let suggestion = ReviewedCommandSuggestion {
            command: "printf reviewed".into(),
            target: "ops@server.example:22".into(),
            session_id: "session-A".into(),
            review_id,
            reviewed_at,
            response_revision: panel.response_revision,
        };
        panel
            .pending_snippet_reviews
            .insert(review_id, suggestion.clone());
        panel.response_revision = panel.response_revision.wrapping_add(1);
        assert!(!panel.consume_snippet_review(
            &suggestion.command,
            &suggestion.target,
            &suggestion.session_id,
            suggestion.review_id,
            suggestion.reviewed_at,
            suggestion.response_revision,
        ));

        let next_review_id = uuid::Uuid::new_v4();
        let next_review = ReviewedCommandSuggestion {
            review_id: next_review_id,
            response_revision: panel.response_revision,
            ..suggestion
        };
        panel
            .pending_snippet_reviews
            .insert(next_review_id, next_review.clone());
        panel.invalidate_request(cx);
        assert!(!panel.consume_snippet_review(
            &next_review.command,
            &next_review.target,
            &next_review.session_id,
            next_review.review_id,
            next_review.reviewed_at,
            next_review.response_revision,
        ));
    });
}

#[gpui_kit::test]
fn starting_a_new_request_invalidates_pending_snippet_reviews_before_reply(
    cx: &mut TestAppContext,
) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let mut loopback = profile("Loopback");
        loopback.endpoint = "http://127.0.0.1:1/v1/chat/completions".into();
        panel.set_profile(Some(loopback), None, cx);
        panel.prepare(cx);
        assert!(panel.prepared.is_some());

        let reviewed_at = Instant::now();
        let review_id = uuid::Uuid::new_v4();
        let suggestion = ReviewedCommandSuggestion {
            command: "printf stale".into(),
            target: panel.host.clone(),
            session_id: panel.session_id.clone(),
            review_id,
            reviewed_at,
            response_revision: panel.response_revision,
        };
        panel.pending_snippet_reviews.insert(review_id, suggestion);
        let previous_revision = panel.response_revision;

        panel.send(cx);

        assert_ne!(panel.response_revision, previous_revision);
        assert!(panel.pending_snippet_reviews.is_empty());
        panel.invalidate_request(cx);
    });
}

#[gpui_kit::test]
fn failed_reply_invalidates_pending_snippet_reviews(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let reviewed_at = Instant::now();
        let review_id = uuid::Uuid::new_v4();
        panel.pending_snippet_reviews.insert(
            review_id,
            ReviewedCommandSuggestion {
                command: "printf stale".into(),
                target: panel.host.clone(),
                session_id: panel.session_id.clone(),
                review_id,
                reviewed_at,
                response_revision: panel.response_revision,
            },
        );
        let previous_revision = panel.response_revision;

        panel.finish_request(
            panel.request_revision,
            (panel.host.clone(), panel.session_id.clone()),
            Err(AiError::Transport),
            cx,
        );

        assert_ne!(panel.response_revision, previous_revision);
        assert!(panel.pending_snippet_reviews.is_empty());
    });
}

#[gpui_kit::test]
fn token_profile_change_revokes_exact_request_and_stale_completion(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let mut selected = panel.profile.clone().unwrap_or_else(|| panic!("profile"));
        selected.max_output_tokens = Some(512);
        selected.context_window_tokens = Some(8192);
        panel.set_profile(Some(selected.clone()), None, cx);
        panel.prepare(cx);
        let prepared = panel
            .prepared
            .as_ref()
            .unwrap_or_else(|| panic!("prepared"));
        let payload: serde_json::Value = serde_json::from_str(prepared.preview_json())
            .unwrap_or_else(|error| panic!("JSON: {error}"));
        assert_eq!(payload["max_completion_tokens"], 512);
        let old_revision = panel.request_revision;
        let cancellation = RequestCancellation::new();
        panel.cancellation = Some(cancellation.clone());
        panel.busy = true;
        selected.max_output_tokens = Some(1024);
        panel.set_profile(Some(selected), None, cx);
        assert!(cancellation.is_cancelled());
        assert!(panel.prepared.is_none());
        panel.finish_request(
            old_revision,
            ("host".into(), "session-A".into()),
            Ok("stale".into()),
            cx,
        );
        assert!(panel.response.is_empty());
        panel.prepare(cx);
        let prepared = panel
            .prepared
            .as_ref()
            .unwrap_or_else(|| panic!("new prepared"));
        let payload: serde_json::Value = serde_json::from_str(prepared.preview_json())
            .unwrap_or_else(|error| panic!("JSON: {error}"));
        assert_eq!(payload["max_completion_tokens"], 1024);
    });
}

#[gpui_kit::test]
fn native_question_edit_revokes_approved_payload_and_old_reply(cx: &mut TestAppContext) {
    let (window, panel) = mount(cx);
    let (revision, cancellation) = panel.update(cx, |panel, cx| {
        panel.prepare(cx);
        assert!(panel.prepared.is_some());
        let token = RequestCancellation::new();
        panel.cancellation = Some(token.clone());
        panel.busy = true;
        (panel.request_revision, token)
    });
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(("input", panel.read(cx).prompt.entity_id()), cx);
        window.input("x", cx);
    })
    .unwrap_or_else(|error| panic!("edit question: {error}"));
    cx.run_until_parked();
    panel.update(cx, |panel, cx| {
        assert!(cancellation.is_cancelled());
        assert!(panel.request_revision > revision);
        assert!(panel.prepared.is_none());
        panel.finish_request(
            revision,
            ("oldhost".into(), "session-A".into()),
            Ok("```sh\necho stale\n```".into()),
            cx,
        );
        assert!(panel.response.is_empty());
        assert!(panel.response_target.is_none());
    });
}

#[gpui_kit::test]
fn reconnect_revokes_only_the_retired_context_and_keeps_question(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel.prepare(cx);
        let revision = panel.request_revision;
        let cancellation = RequestCancellation::new();
        panel.cancellation = Some(cancellation.clone());
        panel.busy = true;
        panel.invalidate_session("different-session", cx);
        assert!(panel.prepared.is_some());
        assert!(!cancellation.is_cancelled());
        panel.invalidate_session("session-A", cx);
        assert!(cancellation.is_cancelled());
        assert_eq!(
            panel.prompt.read(cx).value().as_ref(),
            "Explain this output"
        );
        assert!(panel.context.is_empty());
        assert!(panel.host.is_empty());
        assert!(panel.session_id.is_empty());
        assert!(panel.prepared.is_none());
        panel.finish_request(
            revision,
            ("old-host".into(), "session-A".into()),
            Ok("```sh\necho stale\n```".into()),
            cx,
        );
        assert!(panel.response.is_empty());
        assert!(panel.suggestions.is_empty());
        assert!(panel.response_target.is_none());
    });
}

#[gpui_kit::test]
fn changing_profile_preserves_host_question_and_context_but_revokes_old_result(
    cx: &mut TestAppContext,
) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel.prepare(cx);
        let revision = panel.request_revision;
        let second = panel.profiles.profiles[1].id;
        panel.select_profile(second, cx);
        assert_eq!(panel.profile.as_ref().map(|p| p.id), Some(second));
        assert_eq!(panel.host, "ops@server.example:22");
        assert_eq!(panel.session_id, "session-A");
        assert_eq!(panel.context, "selected output");
        assert_eq!(panel.prompt.read(cx).value(), "Explain this output");
        assert!(panel.prepared.is_none());
        panel.busy = true; // Simulate a new request starting before the old one resolves.
        panel.finish_request(
            revision,
            ("oldhost".into(), "session-A".into()),
            Ok("```sh\necho stale\n```".into()),
            cx,
        );
        assert!(
            panel.busy,
            "old response must not clear a newer request's busy state"
        );
        assert!(panel.response.is_empty());
        assert!(panel.response_target.is_none());
    });
}

#[gpui_kit::test]
fn credential_rotation_and_profile_removal_revoke_preview(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel.prepare(cx);
        assert!(panel.prepared.is_some());
        let profile = panel.profile.clone();
        panel.set_profile(profile, Some(Zeroizing::new("temporary-key".into())), cx);
        assert!(panel.prepared.is_none());
        panel.prepare(cx);
        assert!(panel.prepared.is_some());
        panel.set_profiles(
            &AiProfileCatalog::default(),
            &EphemeralCredentials::new(),
            cx,
        );
        assert!(panel.profile.is_none());
        assert!(panel.prepared.is_none());
        assert_eq!(panel.session_id, "session-A");
    });
}

#[gpui_kit::test]
fn changing_selected_session_discards_previous_target_and_reply(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let revision = panel.request_revision;
        panel.finish_request(
            revision,
            ("ops@server.example:22".into(), "session-A".into()),
            Ok("```sh\necho reviewed\n```".into()),
            cx,
        );
        assert_eq!(panel.suggestions, ["echo reviewed"]);
        assert_eq!(
            panel
                .response_target
                .as_ref()
                .map(|target| target.1.as_str()),
            Some("session-A")
        );
        panel.set_context(
            "new output".into(),
            "otherhost".into(),
            "session-B".into(),
            cx,
        );
        panel.finish_request(
            revision,
            ("oldhost".into(), "session-A".into()),
            Ok("```sh\necho stale\n```".into()),
            cx,
        );
        assert!(panel.suggestions.is_empty());
        assert!(panel.response_target.is_none());
        assert_eq!(panel.session_id, "session-B");
    });
}

#[gpui_kit::test]
fn focus_and_language_changes_preserve_the_exact_preview(cx: &mut TestAppContext) {
    let (window, panel) = mount(cx);
    let (revision, payload, selected, status_zh) = panel.update(cx, |panel, cx| {
        panel.prepare(cx);
        let payload = panel
            .prepared
            .as_ref()
            .map(PreparedAssistantRequest::preview_json)
            .unwrap_or_else(|| panic!("fixture prepares"))
            .to_owned();
        (
            panel.request_revision,
            payload,
            panel.profile.clone(),
            panel.status.render(cx),
        )
    });
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.click(("input", panel.read(cx).prompt.entity_id()), cx);
        set_language(Language::En, cx);
        panel.update(cx, |panel, cx| panel.refresh_locale(window, cx));
        window.render_frame(cx);
    })
    .unwrap_or_else(|error| panic!("change locale: {error}"));
    cx.run_until_parked();
    panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.request_revision, revision);
        assert_eq!(
            panel
                .prepared
                .as_ref()
                .map(PreparedAssistantRequest::preview_json),
            Some(payload.as_str())
        );
        assert_eq!(panel.profile, selected);
        assert_eq!(panel.prompt.read(cx).value(), "Explain this output");
        assert_eq!(panel.session_id, "session-A");
        assert_ne!(panel.status.render(cx), status_zh);
    });
}

#[gpui_kit::test]
fn unsupported_configuration_and_missing_bearer_key_never_prepare(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let mut needs_key = profile("Needs key");
        needs_key.authentication = AiAuthentication::Bearer { credential: None };
        panel.set_profile(Some(needs_key.clone()), None, cx);
        panel.prepare(cx);
        assert!(panel.prepared.is_none());
        needs_key.proxy = keelshell_core::AiProxy::Explicit {
            url: "http://127.0.0.1:9080/invalid-path".into(),
            credentials: None,
        };
        panel.set_profile(
            Some(needs_key),
            Some(Zeroizing::new("temporary".into())),
            cx,
        );
        panel.prepare(cx);
        assert!(panel.prepared.is_none());

        let mut anthropic = profile("Anthropic");
        anthropic.api_style = AiApiStyle::AnthropicMessages;
        anthropic.endpoint = "http://127.0.0.1:9911/v1/messages".into();
        anthropic.authentication = AiAuthentication::Header {
            name: "x-api-key".into(),
            credential: None,
        };
        panel.set_profile(
            Some(anthropic),
            Some(Zeroizing::new("temporary-anthropic".into())),
            cx,
        );
        panel.prepare(cx);
        let preview = panel
            .prepared
            .as_ref()
            .map(PreparedAssistantRequest::preview_json)
            .unwrap_or_else(|| panic!("Anthropic profile should prepare"));
        assert!(preview.contains("\"max_tokens\": 4096"));
        assert!(preview.contains("\"system\""));
    });
}

#[gpui_kit::test]
async fn approved_send_delivers_delayed_tokio_reply_after_gpui_waits(cx: &mut TestAppContext) {
    let listener =
        TcpListener::bind("127.0.0.1:0").unwrap_or_else(|error| panic!("loopback bind: {error}"));
    let address = listener
        .local_addr()
        .unwrap_or_else(|error| panic!("loopback address: {error}"));
    let (release_reply, reply_gate) = std::sync::mpsc::sync_channel(1);
    let server = std::thread::spawn(move || {
        listener
            .set_nonblocking(true)
            .unwrap_or_else(|error| panic!("nonblocking listener: {error}"));
        let deadline = Instant::now() + Duration::from_secs(3);
        let (mut stream, _) = loop {
            match listener.accept() {
                Ok(connection) => break connection,
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        && Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("bounded loopback accept: {error}"),
            }
        };
        // Some platforms inherit nonblocking mode from the listening socket.
        // Explicit blocking mode makes the bounded read/write timeouts apply.
        stream
            .set_nonblocking(false)
            .unwrap_or_else(|error| panic!("blocking HTTP stream: {error}"));
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap_or_else(|error| panic!("read timeout: {error}"));
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap_or_else(|error| panic!("write timeout: {error}"));
        let mut header = Vec::new();
        while !header.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream
                .read_exact(&mut byte)
                .unwrap_or_else(|error| panic!("read HTTP: {error}"));
            header.push(byte[0]);
            assert!(header.len() <= 4096, "request header bound");
        }
        let header = String::from_utf8_lossy(&header);
        assert!(header.starts_with("POST /v1/chat/completions HTTP/1.1"));
        assert!(!header.to_ascii_lowercase().contains("authorization"));
        let length = header
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or_else(|| panic!("content length"));
        assert!(length <= 64 * 1024, "request body bound");
        let mut body = vec![0; length];
        stream
            .read_exact(&mut body)
            .unwrap_or_else(|error| panic!("read reviewed payload: {error}"));
        reply_gate
            .recv_timeout(Duration::from_secs(3))
            .unwrap_or_else(|error| panic!("reply gate: {error}"));
        let response = r#"{"choices":[{"message":{"content":"```sh\necho reviewed\n```"}}]}"#;
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response)
            .unwrap_or_else(|error| panic!("reply HTTP: {error}"));
        String::from_utf8(body).unwrap_or_else(|error| panic!("UTF-8 payload: {error}"))
    });
    let (window, panel) = mount(cx);
    let preview = panel.update(cx, |panel, cx| {
        let mut profile = profile("Loopback");
        profile.endpoint = format!("http://{address}/v1/chat/completions");
        panel.set_profile(Some(profile), None, cx);
        panel.prepare(cx);
        let preview = panel
            .prepared
            .as_ref()
            .map(PreparedAssistantRequest::preview_json)
            .unwrap_or_else(|| panic!("reviewed request"))
            .to_owned();
        panel.send(cx);
        preview
    });
    // The server cannot reply until GPUI has suspended its completion task.
    cx.run_until_parked();
    assert!(panel.read_with(cx, |panel, _| panel.busy));
    release_reply
        .send(())
        .unwrap_or_else(|error| panic!("release reply: {error}"));
    cx.wait_for(window, Duration::from_secs(3), |_, cx| !panel.read(cx).busy)
        .await;
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.response, "```sh\necho reviewed\n```");
        assert_eq!(panel.suggestions, ["echo reviewed"]);
        assert_eq!(
            panel.response_target,
            Some(("ops@server.example:22".into(), "session-A".into()))
        );
    });
    assert_eq!(
        server.join().unwrap_or_else(|_| panic!("loopback server")),
        preview,
        "only the exact approved payload reaches the provider"
    );
    let payload: serde_json::Value =
        serde_json::from_str(&preview).unwrap_or_else(|error| panic!("preview JSON: {error}"));
    assert_eq!(payload["stream"], serde_json::Value::Bool(true));
}

#[test]
fn only_extracts_closed_explicit_shell_blocks() {
    assert_eq!(
        shell_blocks("```bash\necho hi\n```\n```json\n{}\n```"),
        vec!["echo hi"]
    );
    assert!(shell_blocks("```sh\nrm -rf /").is_empty());
}

#[gpui_kit::test]
fn diagnostic_plan_requires_explicit_build_and_keeps_session_binding(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel.finish_request(
            panel.request_revision,
            ("ops@server.example:22".into(), "session-A".into()),
            Ok("The load is high.\n```sh\nuptime\n```\n```bash\nrm -rf /tmp/unknown\n```".into()),
            cx,
        );
        assert!(panel.diagnostic_plan.is_none());
        panel.build_diagnostic_plan(cx);
        let plan = panel
            .diagnostic_plan
            .as_ref()
            .unwrap_or_else(|| panic!("explicit build creates a plan"));
        assert_eq!(plan.steps().len(), 2);
        assert_eq!(plan.session_id(), "session-A");
        assert_eq!(plan.steps()[0].command(), "uptime");
        assert_eq!(
            plan.steps()[1].risk(),
            keelshell_ai::DiagnosticRisk::ReviewRequired
        );

        let review = plan
            .review_step(0, Duration::from_secs(60))
            .unwrap_or_else(|error| panic!("review step: {error}"));
        let proposal = review
            .into_proposal(plan, "session-A")
            .unwrap_or_else(|error| panic!("proposal: {error}"));
        assert_eq!(proposal.command, "uptime");
        assert!(panel.diagnostic_plan.is_some());
        panel.invalidate_session("session-A", cx);
        assert!(panel.diagnostic_plan.is_none());
    });
}

#[gpui_kit::test]
fn diagnostic_plan_buttons_only_emit_reviewable_text(cx: &mut TestAppContext) {
    let (window, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel.finish_request(
            panel.request_revision,
            ("ops@server.example:22".into(), "session-A".into()),
            Ok("```sh\nss -ltn\n```".into()),
            cx,
        );
    });
    let observed = Arc::new(std::sync::Mutex::new(None::<(String, String)>));
    let copy = observed.clone();
    let _subscription = cx.update(|cx| {
        cx.subscribe(&panel, move |_, event: &AssistantEvent, _| {
            if let AssistantEvent::Suggestion {
                command,
                session_id,
            } = event
            {
                let Ok(mut value) = copy.lock() else {
                    return;
                };
                *value = Some((command.clone(), session_id.clone()));
            }
        })
    });
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        // The verified reply schedules its scroll anchor on the next native
        // frame. The test window has no platform frame clock.
        window.simulate_next_frame(cx);
        window.render_frame(cx);
        let viewport = window.find("assistant-scroll").bounds();
        let build = window.find("build-diagnostic-plan").bounds();
        assert!(
            build.is_contained_within(&viewport),
            "{build:?} outside {viewport:?}"
        );
        window.click("build-diagnostic-plan", cx);
        assert!(panel.read(cx).diagnostic_plan.is_some());
    })
    .unwrap_or_else(|error| panic!("build diagnostic plan: {error}"));
    cx.run_until_parked();
    assert!(
        observed.lock().unwrap().is_none(),
        "building a plan cannot emit a suggestion"
    );
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        // The generated plan extends the scrollable response; exercise the
        // visible control through the same scrolling path as a user.
        window.scroll(
            "assistant-scroll",
            gpui_kit::ScrollDelta::Lines(point(0., -1000.)),
            cx,
        );
        window.render_frame(cx);
        let viewport = window.find("assistant-scroll").bounds();
        let step = window.find(("review-diagnostic-step", 0_usize)).bounds();
        assert!(
            step.is_contained_within(&viewport),
            "{step:?} outside {viewport:?}"
        );
        window.click(("review-diagnostic-step", 0_usize), cx);
    })
    .unwrap_or_else(|error| panic!("diagnostic plan buttons: {error}"));
    cx.run_until_parked();
    let observed = observed
        .lock()
        .ok()
        .and_then(|value| value.clone())
        .unwrap_or_else(|| panic!("step emits a review suggestion"));
    assert_eq!(observed, ("ss -ltn".into(), "session-A".into()));
}

#[test]
fn rejects_terminal_control_in_suggestion() {
    assert!(shell_blocks("```bash\necho \u{1b}[2J\n``` ").is_empty());
}

#[gpui_kit::test]
fn locked_reference_blocks_preview_and_key_or_reference_changes_revoke_it(cx: &mut TestAppContext) {
    use keelshell_core::AiSecretRef;
    use uuid::Uuid;
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let mut selected = panel
            .profile
            .clone()
            .unwrap_or_else(|| panic!("selected profile"));
        selected.authentication = AiAuthentication::Bearer {
            credential: Some(AiSecretRef::SecretStore { id: Uuid::new_v4() }),
        };
        panel.set_profile(Some(selected.clone()), None, cx);
        panel.prepare(cx);
        assert!(panel.prepared.is_none());
        assert!(!panel.busy);
        panel.set_profile(
            Some(selected.clone()),
            Some(Zeroizing::new("fixture-key".into())),
            cx,
        );
        panel.prepare(cx);
        assert!(panel.prepared.is_some());
        selected.authentication = AiAuthentication::Bearer {
            credential: Some(AiSecretRef::SecretStore { id: Uuid::new_v4() }),
        };
        panel.set_profile(Some(selected.clone()), None, cx);
        assert!(panel.prepared.is_none());
        panel.prepare(cx);
        assert!(panel.prepared.is_none());
        panel.set_profile(
            Some(selected.clone()),
            Some(Zeroizing::new("fixture-key".into())),
            cx,
        );
        panel.prepare(cx);
        assert!(panel.prepared.is_some());
        selected.endpoint = "https://other.example/v1/chat/completions".into();
        panel.set_profile(Some(selected), None, cx);
        assert!(panel.prepared.is_none());
    });
}

fn local_profile(agent: keelshell_core::AiLocalAgent) -> NamedAiProfile {
    use keelshell_core::{AiBackend, AiLocalAgent};
    let mut profile = profile("Local CLI");
    profile.backend = AiBackend::LocalAgent {
        working_directory: Default::default(),
        agent,
        limits: Default::default(),
        executable: std::env::temp_dir()
            .join(format!("keelshell-nonexistent-{}", uuid::Uuid::new_v4()))
            .to_string_lossy()
            .into_owned(),
    };
    match agent {
        AiLocalAgent::Codex => {
            profile.api_style = AiApiStyle::Responses;
            profile.endpoint = "https://api.openai.com/v1".into();
            profile.authentication = AiAuthentication::Bearer { credential: None };
        }
        AiLocalAgent::ClaudeCode => {
            profile.api_style = AiApiStyle::AnthropicMessages;
            profile.endpoint = "https://api.anthropic.com".into();
            profile.authentication = AiAuthentication::Header {
                name: "x-api-key".into(),
                credential: None,
            };
        }
    }
    profile
}

fn owned_selected_directory_path(root: &std::path::Path) -> std::path::PathBuf {
    // Unix resolves aliases such as /var; Windows admission expects an ordinary
    // drive path and intentionally rejects canonicalize's verbatim namespace.
    #[cfg(unix)]
    let path = root.canonicalize().expect("canonical owned root");
    #[cfg(not(unix))]
    let path = root.to_path_buf();
    path
}

#[gpui_kit::test]
fn request_preview_destination_is_readable_once_in_both_languages(cx: &mut TestAppContext) {
    use keelshell_core::AiLocalAgent;

    let (handle, panel) = mount_with_size(cx, 306., 580.);
    let endpoint = format!("https://provider.example/{}/v1", "x".repeat(144));
    for agent in [
        Some(AiLocalAgent::ClaudeCode),
        Some(AiLocalAgent::Codex),
        None,
    ] {
        let mut config = agent.map_or_else(|| profile("API"), local_profile);
        config.endpoint = endpoint.clone();
        let exact = panel.update(cx, |panel, cx| {
            let key = agent.map(|_| Zeroizing::new("synthetic-preview-key".into()));
            panel.set_profile(Some(config), key, cx);
            panel.prepare(cx);
            panel
                .prepared
                .as_ref()
                .expect("prepared review")
                .preview_json()
                .to_owned()
        });
        cx.update_window(handle, |_, window, cx| {
            for language in [Language::ZhCn, Language::En] {
                set_language(language, cx);
                panel.update(cx, |panel, cx| panel.refresh_locale(window, cx));
                window.render_frame(cx);
                let viewport = window.find("assistant-scroll").bounds();
                let destination = window
                    .try_find("assistant-request-destination")
                    .expect("the visible destination needs a dedicated accessible value");
                let scroll = panel.read(cx).content_scroll.clone();
                let y = scroll.offset().y + viewport.top() - destination.bounds().top();
                scroll.set_offset(point(px(0.), y));
                window.render_frame(cx);
                let destination = window.find("assistant-request-destination");
                let expected = match language {
                    Language::ZhCn => format!("发送至：{endpoint}"),
                    Language::En => format!("Destination: {endpoint}"),
                };
                assert_eq!(destination.role(), Some(gpui_kit::accesskit::Role::Label));
                assert_eq!(destination.value(), Some(expected.as_str()));
                let rendered = gpui_kit::base::test_support::texts(window);
                assert!(rendered.iter().any(|text| {
                    text.visible() && text.path() == destination.path() && text.text() == expected
                }));
                assert!(destination.label().is_none());
                let summary = window.find("assistant-request-review-summary");
                assert!(!summary.label().expect("review summary").contains(&endpoint));
                assert!(
                    destination.visible() && destination.bounds().is_contained_within(&viewport)
                );
                assert!(destination.bounds().size.height > px(40.), "long URL wraps");
                let preview = window.find("assistant-request-full-preview").bounds();
                assert!(summary.bounds().bottom() <= destination.bounds().top());
                assert!(destination.bounds().bottom() <= preview.top());
                let options = window.try_find("assistant-request-options");
                if agent.is_some() {
                    assert!(options.is_none(), "no empty CLI routing label");
                } else {
                    let options = options.expect("API route preview");
                    assert_eq!(options.role(), Some(gpui_kit::accesskit::Role::Label));
                    let value = options.value().expect("accessible route");
                    assert!(rendered.iter().any(|text| {
                        text.visible() && text.path() == options.path() && text.text() == value
                    }));
                    assert!(value.contains(if language == Language::En {
                        "Proxy authentication"
                    } else {
                        "代理认证"
                    }));
                    assert!(options.bounds().top() >= destination.bounds().bottom());
                    assert!(options.bounds().bottom() <= preview.top());
                }
                assert!(window.find("send-approved-request").visible());
                assert_eq!(
                    panel
                        .read(cx)
                        .prepared
                        .as_ref()
                        .expect("same review")
                        .preview_json(),
                    exact
                );
            }
            panel.update(cx, |panel, cx| panel.invalidate_request(cx));
            window.render_frame(cx);
            assert!(window.try_find("assistant-request-destination").is_none());
            assert!(window.try_find("assistant-request-options").is_none());
        })
        .expect("review destination");
    }
}

#[gpui_kit::test]
fn local_review_requires_explicit_key_redacts_context_and_survives_language(
    cx: &mut TestAppContext,
) {
    let (handle, panel) = mount(cx);
    cx.update_window(handle, |_, window, cx| {
        for agent in [
            keelshell_core::AiLocalAgent::Codex,
            keelshell_core::AiLocalAgent::ClaudeCode,
        ] {
            panel.update(cx, |panel, cx| {
                let profile = local_profile(agent);
                panel.set_profile(Some(profile.clone()), None, cx);
                panel.prepare(cx);
                assert!(
                    panel.prepared.is_none(),
                    "subscription/environment login never substitutes for an explicit key"
                );
                panel.set_profile(
                    Some(profile),
                    Some(Zeroizing::new("fixture-quote-\"-slash-\\-key".into())),
                    cx,
                );
                panel.set_context(
                    "selected fixture-quote-\"-slash-\\-key text".into(),
                    "fixture-host".into(),
                    "fixture-session".into(),
                    cx,
                );
                panel.prepare(cx);
                let PreparedAssistantRequest::Local(request) = panel
                    .prepared
                    .as_ref()
                    .unwrap_or_else(|| panic!("CLI review: {}", panel.status.render(cx)))
                else {
                    panic!("must not prepare HTTP");
                };
                assert!(!request.preview_stdin().contains("fixture-quote-"));
                let payload: serde_json::Value = serde_json::from_str(request.preview_json())
                    .unwrap_or_else(|_| panic!("review JSON"));
                assert_eq!(payload["model"], "fixture-model");
                assert_eq!(
                    payload["inference_endpoint"],
                    panel
                        .profile
                        .as_ref()
                        .unwrap_or_else(|| panic!("profile"))
                        .endpoint
                );
                assert!(
                    payload["credential"]
                        .as_str()
                        .unwrap_or_else(|| panic!("policy"))
                        .contains("subscription login not reused")
                );
                assert!(request.redaction_report().total_redactions() > 0);
                let before = request.preview_json().to_owned();
                assert!(!panel.busy);
                assert!(
                    panel._job.is_none(),
                    "preparation performs no filesystem/process lookup"
                );
                set_language(Language::En, cx);
                panel.refresh_locale(window, cx);
                assert_eq!(
                    panel
                        .prepared
                        .as_ref()
                        .unwrap_or_else(|| panic!("same review"))
                        .preview_json(),
                    before
                );
                set_language(Language::ZhCn, cx);
            });
        }
    })
    .unwrap_or_else(|_| panic!("CLI review languages"));
}

#[gpui_kit::test]
async fn selected_directory_review_runs_in_background_and_preserves_scrollable_payload(
    cx: &mut TestAppContext,
) {
    use keelshell_core::{AiBackend, AiLocalAgent, AiLocalAgentWorkingDirectory};
    let root = tempfile::tempdir().expect("owned selected directory");
    let path = owned_selected_directory_path(root.path()).join("完整-directory-".repeat(12));
    std::fs::create_dir(&path).expect("owned selected directory");
    let (handle, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let mut profile = local_profile(AiLocalAgent::Codex);
        if let AiBackend::LocalAgent {
            working_directory, ..
        } = &mut profile.backend
        {
            *working_directory = AiLocalAgentWorkingDirectory::Selected {
                path: path.to_string_lossy().into_owned(),
            };
        }
        panel.set_profile(
            Some(profile),
            Some(Zeroizing::new("owned-ephemeral-key".into())),
            cx,
        );
        panel.set_context(
            "unbroken-explicit-selected-output-".repeat(140),
            "owned-host".into(),
            "owned-session".into(),
            cx,
        );
        panel.prepare(cx);
        assert!(panel.busy);
        // A fast directory worker may already be done, but dispatch must be visible.
        assert_eq!(panel.ai_tasks.revision(), 1);
        assert!(
            panel.prepared.is_none(),
            "no approval before background validation"
        );
        assert!(panel._job.is_some());
    });
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .expect("responsive frame while validating");
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| !panel.read(cx).busy)
        .await;
    let exact = panel.read_with(cx, |panel, _| {
        assert_eq!(
            (panel.ai_tasks.pending(), panel.ai_tasks.revision()),
            (0, 1)
        );
        let Some(PreparedAssistantRequest::Local(request)) = &panel.prepared else {
            panic!("selected review");
        };
        let preview: serde_json::Value =
            serde_json::from_str(request.preview_json()).expect("complete review JSON");
        assert_eq!(
            preview["workspace"]["selected_path"].as_str(),
            path.to_str(),
            "JSON escaping does not change the selected native path"
        );
        assert_eq!(
            preview["workspace"]["canonical_path"].as_str(),
            path.canonicalize()
                .expect("canonical selected directory")
                .to_str(),
            "the independently resolved identity is included in the review"
        );
        assert!(
            !request.preview_json().contains("owned-session"),
            "request identity remains local"
        );
        assert!(
            !request
                .preview_stdin()
                .contains(path.to_str().expect("path"))
        );
        request.preview_json().to_owned()
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // The workflow header keeps the long request review below the first
        // viewport; bring the nested preview into view before dispatching
        // user-like two-axis scroll input.
        panel.read(cx).content_scroll.scroll_to_bottom();
        window.render_frame(cx);
        let viewport = window.find("assistant-request-full-preview").bounds();
        let scroll = panel.read(cx).preview_scroll.clone();
        assert!(
            scroll.max_offset().x > px(0.),
            "long original JSON line has a horizontal range"
        );
        assert!(
            scroll.max_offset().y > px(0.),
            "complete policy JSON has a vertical range"
        );
        let position = viewport.center();
        window.dispatch_event(
            gpui_kit::MouseMoveEvent {
                position,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        for delta in [point(px(-10000.), px(0.)), point(px(0.), px(-10000.))] {
            window.dispatch_event(
                gpui_kit::ScrollEvent {
                    position,
                    delta: gpui_kit::ScrollDelta::Pixels(delta),
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
            window.render_frame(cx);
        }
        assert!(scroll.offset().x < px(0.));
        assert!(scroll.offset().y < px(0.));
        assert!(window.find("assistant-request-preview-scrollbar").visible());
        let settings = window.find("assistant-cli-settings");
        let launch: serde_json::Value = serde_json::from_str(settings.value().unwrap()).unwrap();
        assert_eq!(launch["workspace"]["selected_path"].as_str(), path.to_str());
        assert_eq!(
            launch["workspace"]["canonical_path"].as_str(),
            path.canonicalize().unwrap().to_str()
        );
        assert!(launch.get("stdin").is_none());
        for language in [Language::En, Language::ZhCn] {
            set_language(language, cx);
            panel.update(cx, |panel, cx| panel.refresh_locale(window, cx));
            window.render_frame(cx);
            let path_note = if language == Language::En {
                "the selected path"
            } else {
                "所选目录路径"
            };
            assert!(
                window
                    .find("assistant-review-scope")
                    .value()
                    .unwrap()
                    .contains(path_note)
            );
            assert!(
                window
                    .find("assistant-request-review-summary")
                    .label()
                    .unwrap()
                    .contains(path_note)
            );
            assert_eq!(
                panel
                    .read(cx)
                    .prepared
                    .as_ref()
                    .expect("immutable review")
                    .preview_json(),
                exact
            );
        }
        panel.update(cx, |panel, cx| {
            panel.set_context(
                "changed".into(),
                "new-host".into(),
                "new-session".into(),
                cx,
            )
        });
        assert_eq!(scroll.offset(), point(px(0.), px(0.)));
        assert!(panel.read(cx).prepared.is_none());
    })
    .expect("two-axis original preview");
}

#[gpui_kit::test]
async fn changing_selected_directory_cancels_pending_prepare_without_replacing_new_review(
    cx: &mut TestAppContext,
) {
    use keelshell_core::{AiBackend, AiLocalAgent, AiLocalAgentWorkingDirectory};
    let root = tempfile::tempdir().expect("owned selected directory");
    let (handle, panel) = mount(cx);
    let cancellation = panel.update(cx, |panel, cx| {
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
        panel.set_profile(
            Some(profile.clone()),
            Some(Zeroizing::new("owned-key".into())),
            cx,
        );
        panel.prepare(cx);
        assert_eq!(panel.ai_tasks.revision(), 1);
        assert!(panel.checking_working_directory());
        assert_eq!(
            panel.current_workflow_step(),
            AssistantWorkflowStep::Preview
        );
        assert_eq!(
            panel.workflow_step_state(AssistantWorkflowStep::Preview, cx),
            super::AssistantWorkflowStepState::Active
        );
        for step in [AssistantWorkflowStep::Send, AssistantWorkflowStep::Review] {
            assert_eq!(
                panel.workflow_step_state(step, cx),
                super::AssistantWorkflowStepState::Locked
            );
        }
        let cancellation = panel
            .cancellation
            .as_ref()
            .expect("background owner")
            .clone();
        if let AiBackend::LocalAgent {
            working_directory, ..
        } = &mut profile.backend
        {
            *working_directory = AiLocalAgentWorkingDirectory::Isolated;
        }
        panel.set_profile(Some(profile), Some(Zeroizing::new("owned-key".into())), cx);
        assert!(cancellation.is_cancelled());
        panel.set_context(
            "new SSH selection".into(),
            "new host".into(),
            "new session".into(),
            cx,
        );
        panel.prepare(cx);
        assert!(
            !panel.busy,
            "default empty mode keeps historical synchronous preview"
        );
        cancellation
    });
    let exact = panel.read_with(cx, |panel, _| {
        panel
            .prepared
            .as_ref()
            .expect("new default review")
            .preview_json()
            .to_owned()
    });
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| {
        panel.read(cx).ai_tasks.pending() == 0
    })
    .await;
    cx.run_until_parked();
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.ai_tasks.revision(), 1);
        assert!(cancellation.is_cancelled());
        assert_eq!(
            panel
                .prepared
                .as_ref()
                .expect("new review retained")
                .preview_json(),
            exact
        );
        assert!(panel.prepared_key.is_some());
        assert!(!panel.busy);
        assert!(panel.cancellation.is_none());
    });
}

#[gpui_kit::test]
fn local_executable_change_cancels_inflight_and_rejects_old_completion(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let mut profile = local_profile(keelshell_core::AiLocalAgent::Codex);
        let key = Some(Zeroizing::new("fixture-key".into()));
        panel.set_profile(Some(profile.clone()), key.clone(), cx);
        panel.prepare(cx);
        assert!(matches!(
            panel.prepared,
            Some(PreparedAssistantRequest::Local(_))
        ));
        let revision = panel.request_revision;
        let cancellation = RequestCancellation::new();
        panel.cancellation = Some(cancellation.clone());
        panel.busy = true;
        if let keelshell_core::AiBackend::LocalAgent { executable, .. } = &mut profile.backend {
            *executable = std::env::temp_dir()
                .join("new-cli")
                .to_string_lossy()
                .into_owned();
        }
        panel.set_profile(Some(profile), key, cx);
        assert!(cancellation.is_cancelled());
        assert!(panel.prepared.is_none());
        panel.finish_reply(
            revision,
            ("old-target".into(), "old-session".into()),
            Ok("```sh\nwrong-target\n```".into()),
            cx,
        );
        assert!(panel.response.is_empty());
        assert!(panel.suggestions.is_empty());
        assert!(panel.response_target.is_none());
    });
}

#[gpui_kit::test]
async fn approved_local_failure_returns_on_gpui_without_http_fallback(cx: &mut TestAppContext) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|_| panic!("owned endpoint"));
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|_| panic!("nonblocking endpoint"));
    let (handle, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let mut profile = local_profile(keelshell_core::AiLocalAgent::Codex);
        profile.endpoint = format!(
            "http://{}",
            listener.local_addr().unwrap_or_else(|_| panic!("endpoint"))
        );
        panel.set_profile(
            Some(profile),
            Some(Zeroizing::new("fixture-key".into())),
            cx,
        );
        panel.prepare(cx);
        assert!(matches!(
            panel.prepared,
            Some(PreparedAssistantRequest::Local(_))
        ));
        panel.send(cx);
        assert!(panel.busy);
    });
    cx.wait_for(handle, Duration::from_secs(5), |_, cx| !panel.read(cx).busy)
        .await;
    panel.read_with(cx, |panel, cx| {
        assert!(panel.status.render(cx).contains("无法启动 CLI"));
        assert!(panel.response.is_empty());
        assert!(panel.suggestions.is_empty());
        assert!(panel.response_target.is_none());
        assert!(panel.prepared.is_none(), "send consumes its review once");
    });
    assert!(
        matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
}

#[gpui_kit::test]
fn native_local_profile_choice_revokes_http_review_and_selects_cli(cx: &mut TestAppContext) {
    let (handle, panel) = mount(cx);
    let local = local_profile(keelshell_core::AiLocalAgent::ClaudeCode);
    let id = local.id;
    panel.update(cx, |panel, cx| {
        let mut catalog = panel.profiles.clone();
        catalog.profiles.push(local);
        let mut keys = EphemeralCredentials::new();
        keys.insert(id, Zeroizing::new("fixture-key".into()));
        panel.set_profiles(&catalog, &keys, cx);
        panel.prepare(cx);
        assert!(matches!(
            panel.prepared,
            Some(PreparedAssistantRequest::Api(_))
        ));
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        // Opening a review reveals its scope. Scroll back to the profile
        // selector without dismissing the pending API request.
        window.scroll(
            "assistant-scroll",
            gpui_kit::ScrollDelta::Lines(point(0., 1000.)),
            cx,
        );
        window.render_frame(cx);
        assert!(matches!(
            panel.read(cx).prepared,
            Some(PreparedAssistantRequest::Api(_))
        ));
        window.click("assistant-profile", cx);
        window.render_frame(cx);
        window.click(("assistant-profile-choice", 2_usize), cx);
    })
    .unwrap_or_else(|error| panic!("select local profile: {error}"));
    panel.update(cx, |panel, cx| {
        assert_eq!(panel.profile.as_ref().map(|p| p.id), Some(id));
        assert!(
            panel.prepared.is_none(),
            "selecting CLI revokes the old HTTP review"
        );
        panel.prepare(cx);
        assert!(matches!(
            panel.prepared,
            Some(PreparedAssistantRequest::Local(_))
        ));
        assert!(!panel.busy);
    });
}

#[gpui_kit::test]
fn assistant_api_review_exposes_only_the_exact_http_body(cx: &mut TestAppContext) {
    let (handle, panel) = mount_with_size(cx, 720., 1400.);
    cx.update_window(handle, |_, window, cx| {
        let id = panel
            .update(cx, |p, cx| p.prepare_ask_for_test(cx))
            .unwrap();
        for language in [Language::ZhCn, Language::En] {
            set_language(language, cx);
            panel.update(cx, |p, cx| p.refresh_locale(window, cx));
            window.render_frame(cx);
            panel.read(cx).content_scroll.scroll_to_bottom();
            window.render_frame(cx);
            let p = panel.read(cx);
            let Some(PreparedAssistantRequest::Api(request)) = &p.prepared else {
                panic!("API review")
            };
            assert_eq!(p.prepared_review_id, Some(id));
            assert_eq!(
                window.find("assistant-api-body").value(),
                Some(request.preview_json())
            );
            for key in [
                "assistant-cli-stdin",
                "assistant-cli-instructions",
                "assistant-cli-settings",
            ] {
                assert!(window.try_find(key).is_none());
            }
            assert!(window.find("assistant-request-options").value().is_some());
            assert!(!p.busy && p._job.is_none());
        }
    })
    .expect("API body review");
}

#[gpui_kit::test]
fn assistant_codex_review_shows_the_fixed_instruction_and_exact_input(cx: &mut TestAppContext) {
    assert_cli_input_review(cx, keelshell_core::AiLocalAgent::Codex);
}

#[gpui_kit::test]
fn assistant_claude_review_shows_the_exact_input_without_codex_policy(cx: &mut TestAppContext) {
    assert_cli_input_review(cx, keelshell_core::AiLocalAgent::ClaudeCode);
}

fn assert_cli_input_review(cx: &mut TestAppContext, kind: keelshell_core::AiLocalAgent) {
    let (handle, panel) = mount_with_size(cx, 400., 1200.);
    cx.update_window(handle, |_, window, cx| {
        for agent in [false, true] {
            let id = panel.update(cx, |p, cx| {
                p.set_profile(
                    Some(local_profile(kind)),
                    Some(Zeroizing::new("fixture-key".into())),
                    cx,
                );
                p.set_context(
                    "选择文字\nfixture-key".into(),
                    "fixture-host".into(),
                    "fixture-session".into(),
                    cx,
                );
                p.agent.mode = agent;
                p.prepare_ask_for_test(cx).expect("local review")
            });
            for (language, title, expected, button) in [
                (
                    Language::ZhCn,
                    "CLI 输入审核",
                    "CLI 生成 HTTP 请求",
                    "确认通过 CLI 发送",
                ),
                (
                    Language::En,
                    "CLI input review",
                    "The CLI builds the HTTP request",
                    "Send via CLI",
                ),
            ] {
                set_language(language, cx);
                panel.update(cx, |p, cx| p.refresh_locale(window, cx));
                window.render_frame(cx);
                panel.read(cx).content_scroll.scroll_to_bottom();
                window.render_frame(cx);
                let p = panel.read(cx);
                assert_eq!(p.prepared_review_id, Some(id));
                let Some(PreparedAssistantRequest::Local(request)) = &p.prepared else {
                    panic!("local review")
                };
                assert!(p.status.render(cx).contains("CLI"));
                let summary = window.find("assistant-request-review-summary");
                assert!(summary.label().unwrap().starts_with(title));
                assert!(summary.label().unwrap().contains(expected));
                let scope = window.find("assistant-review-scope");
                assert!(scope.value().unwrap().contains(expected));
                assert!(scope.bounds().is_contained_within(&summary.bounds()));
                if agent {
                    let warning = window.find("assistant-agent-safety");
                    let message = window.find("assistant-agent-safety-message");
                    assert!(message.bounds().is_contained_within(&warning.bounds()));
                    assert!(
                        message
                            .value()
                            .unwrap()
                            .contains(if language == Language::En {
                                "approve"
                            } else {
                                "批准"
                            })
                    );
                }
                let send = window.find("send-approved-request");
                assert!(send.visible());
                assert_eq!(send.label(), Some(button));
                let scroll_label = window.find("assistant-request-preview-scrollbar");
                assert!(scroll_label.label().unwrap().contains("CLI"));
                let stdin = format!("{}\n", request.preview_stdin());
                assert!(!stdin.contains("fixture-key"));
                assert!(stdin.contains("选择文字"));
                assert!(stdin.len() > stdin.chars().count());
                let heading = window.find("assistant-cli-stdin-heading");
                let label = heading.value().expect("input size");
                assert!(label.contains(&stdin.len().to_string()) && label.contains("LF"));
                assert!(label.contains(if language == Language::En {
                    "bytes"
                } else {
                    "字节"
                }));
                assert_eq!(
                    window.find("assistant-cli-stdin").value(),
                    Some(stdin.as_str())
                );
                let settings = window.find("assistant-cli-settings");
                assert_eq!(settings.value(), Some(request.launch_review_json()));
                assert!(!settings.value().unwrap().contains("fixture-key"));
                assert!(!settings.value().unwrap().contains("选择文字"));
                let instruction = window.try_find("assistant-cli-instructions");
                assert_eq!(
                    instruction.as_ref().and_then(|i| i.value()),
                    request.codex_text_instructions()
                );
                assert_eq!(
                    instruction.is_some(),
                    kind == keelshell_core::AiLocalAgent::Codex
                );
                assert!(window.try_find("assistant-api-body").is_none());
                assert!(window.try_find("assistant-request-options").is_none());
                assert!(!p.busy && p._job.is_none() && p.ai_tasks.pending() == 0);
            }
        }
    })
    .expect("CLI input review in both modes");
}

#[gpui_kit::test]
fn assistant_old_confirmation_does_not_consume_a_new_cli_or_api_review(cx: &mut TestAppContext) {
    let (_, panel) = mount(cx);
    panel.update(cx, |p, cx| {
        for agent in [
            None,
            Some(keelshell_core::AiLocalAgent::Codex),
            Some(keelshell_core::AiLocalAgent::ClaudeCode),
        ] {
            if let Some(kind) = agent {
                p.set_profile(
                    Some(local_profile(kind)),
                    Some(Zeroizing::new("fixture-key".into())),
                    cx,
                );
            }
            // A prior answer may remain readable. Its terminal progress and
            // completion marks must never be attributed to either new review.
            if agent.is_some() {
                p.local_progress = Some(super::LocalRequestProgress::new(
                    p.request_revision,
                    (p.host.clone(), p.session_id.clone()),
                ));
            }
            p.receive_review_response_for_test("previous confirmed reply".into(), cx);
            assert_eq!(p.current_workflow_step(), AssistantWorkflowStep::Review);
            assert_eq!(
                p.workflow_step_state(AssistantWorkflowStep::Send, cx),
                super::AssistantWorkflowStepState::Complete
            );
            let first = p.prepare_ask_for_test(cx).unwrap();
            let second = p.prepare_ask_for_test(cx).unwrap();
            assert_ne!(first, second);
            let previous_runtime = p.confirm_ask_parked_for_test(first, cx);
            assert_eq!(p.prepared_review_id, Some(second));
            assert!(p.preview && p.prepared.is_some());
            assert!(!p.busy && p._job.is_none() && p.ai_tasks.pending() == 0);
            assert_eq!(p.response, "previous confirmed reply");
            assert!(p.local_progress.is_none());
            assert_eq!(p.current_workflow_step(), AssistantWorkflowStep::Send);
            assert_eq!(
                p.workflow_step_state(AssistantWorkflowStep::Send, cx),
                super::AssistantWorkflowStepState::Active
            );
            assert_eq!(
                p.workflow_step_state(AssistantWorkflowStep::Review, cx),
                super::AssistantWorkflowStepState::Locked
            );
            drop(previous_runtime);
        }
    });
}

#[gpui_kit::test]
fn assistant_repeated_review_resets_both_axes_only_for_a_new_review(cx: &mut TestAppContext) {
    let (handle, panel) = mount_with_size(cx, 360., 580.);
    cx.update_window(handle, |_, window, cx| {
        set_language(Language::ZhCn, cx);
        let (original, payload) = panel.update(cx, |panel, cx| {
            panel.set_profile(
                Some(local_profile(keelshell_core::AiLocalAgent::Codex)),
                Some(Zeroizing::new("fixture-key".into())),
                cx,
            );
            panel.set_context(
                "reviewed text ".repeat(120),
                "host".into(),
                "session".into(),
                cx,
            );
            let id = panel.prepare_ask_for_test(cx).expect("initial review");
            (
                id,
                panel.prepared.as_ref().unwrap().preview_json().to_owned(),
            )
        });
        window.render_frame(cx);
        window.render_frame(cx);
        let outer = panel.read(cx).content_scroll.clone();
        let viewport = window.find("assistant-scroll").bounds();
        let summary = window.find("assistant-request-review-summary");
        assert!(
            summary.visible() && summary.bounds().is_contained_within(&viewport),
            "new review should reveal the summary {:?} in {viewport:?}",
            summary.bounds()
        );
        outer.set_offset(point(px(0.), px(-20.)));
        let scroll = panel.read(cx).preview_scroll.clone();
        assert!(scroll.max_offset().x > px(10.) && scroll.max_offset().y > px(10.));
        let position = point(px(-10.), px(-10.));
        scroll.set_offset(position);
        for language in [Language::En, Language::ZhCn] {
            set_language(language, cx);
            panel.update(cx, |panel, cx| panel.refresh_locale(window, cx));
            window.render_frame(cx);
            assert_eq!(panel.read(cx).prepared_review_id, Some(original));
            assert_eq!(panel.read(cx).preview_scroll.offset(), position);
            assert_eq!(outer.offset().y, px(-20.));
        }
        // No question, capture or settings change to invalidate the old review first.
        let fresh = panel
            .update(cx, |panel, cx| panel.prepare_ask_for_test(cx))
            .unwrap();
        window.render_frame(cx);
        window.render_frame(cx);
        let summary = window.find("assistant-request-review-summary");
        assert!(summary.visible() && summary.bounds().is_contained_within(&viewport));
        let panel = panel.read(cx);
        assert_ne!(fresh, original);
        assert_eq!(panel.prepared.as_ref().unwrap().preview_json(), payload);
        assert_eq!(panel.preview_scroll.offset(), point(px(0.), px(0.)));
        assert!(!panel.busy && panel._job.is_none());
    })
    .expect("repeat the same review");
}

#[gpui_kit::test]
fn long_cli_review_scrolls_to_visible_send_in_both_languages(cx: &mut TestAppContext) {
    let (handle, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        panel.set_profile(
            Some(local_profile(keelshell_core::AiLocalAgent::Codex)),
            Some(Zeroizing::new("fixture-key".into())),
            cx,
        );
        panel.set_context(
            "controlled remote context\n".repeat(500),
            "fixture-host".into(),
            "fixture-session".into(),
            cx,
        );
        panel.prepare(cx);
        assert!(matches!(
            panel.prepared,
            Some(PreparedAssistantRequest::Local(_))
        ));
    });
    cx.update_window(handle, |_, window, cx| {
        for language in [Language::ZhCn, Language::En] {
            set_language(language, cx);
            panel.update(cx, |panel, cx| panel.refresh_locale(window, cx));
            window.render_frame(cx);
            let viewport = window.find("assistant-scroll").bounds();
            let preview = window.find("assistant-request-full-preview").bounds();
            let scroll = panel.read(cx).preview_scroll.clone();
            assert!(
                scroll.max_offset().x > px(0.),
                "original long JSON line is readable horizontally"
            );
            assert!(
                scroll.max_offset().y > px(0.),
                "complete policy remains readable vertically"
            );
            assert!(preview.size.width <= viewport.size.width);
            window.scroll(
                "assistant-scroll",
                gpui_kit::ScrollDelta::Lines(point(0., -1000.)),
                cx,
            );
            window.render_frame(cx);
            let position = window
                .find("assistant-request-full-preview")
                .bounds()
                .center();
            window.dispatch_event(
                gpui_kit::MouseMoveEvent {
                    position,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
            for delta in [point(px(-10000.), px(0.)), point(px(0.), px(-10000.))] {
                window.dispatch_event(
                    gpui_kit::ScrollEvent {
                        position,
                        delta: gpui_kit::ScrollDelta::Pixels(delta),
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
                window.render_frame(cx);
            }
            assert!(
                scroll.offset().x < px(0.),
                "horizontal event at {position:?}: max {:?}, offset {:?}",
                scroll.max_offset(),
                scroll.offset()
            );
            assert!(scroll.offset().y < px(0.));
            // The input spans many more columns than the settings. Return
            // to column zero without changing the final vertical position.
            let bottom = scroll.offset().y;
            let outer_before = panel.read(cx).content_scroll.offset();
            window.dispatch_event(
                gpui_kit::ScrollEvent {
                    position,
                    delta: gpui_kit::ScrollDelta::Pixels(point(px(10000.), px(0.))),
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
            window.render_frame(cx);
            assert_eq!(scroll.offset(), point(px(0.), bottom));
            let preview = window.find("assistant-request-full-preview").bounds();
            let last = window.find("assistant-cli-settings");
            assert_eq!(
                panel.read(cx).content_scroll.offset(),
                outer_before,
                "the horizontal gesture must not scroll the whole assistant"
            );
            assert!(preview.is_contained_within(&viewport));
            assert!(
                last.visible(),
                "settings {:?}, viewport {:?}, max {:?}, scroll {:?}",
                last.bounds(),
                preview,
                scroll.max_offset(),
                scroll.offset()
            );
            assert!(
                last.bounds().bottom() <= preview.bottom(),
                "end of settings clipped at {:?}, viewport {:?}",
                last.bounds(),
                preview
            );
            let send = window.find("send-approved-request");
            let footer = window.find("assistant-confirmation-footer").bounds();
            assert!(
                send.visible(),
                "send visible after scrolling with {language:?}"
            );
            assert!(
                send.bounds().bottom() <= footer.bottom(),
                "send stays inside the fixed confirmation footer"
            );
            assert!(send.bounds().origin.y >= footer.origin.y);
            assert!(footer.top() >= viewport.bottom());
            assert!(send.bounds().size.height >= px(28.));
        }
        set_language(Language::ZhCn, cx);
    })
    .unwrap_or_else(|error| panic!("scroll CLI review: {error}"));
    panel.read_with(cx, |panel, _| {
        assert!(!panel.busy, "scroll and locale refresh do not send");
        assert!(panel.prepared.is_some());
        assert!(panel._job.is_none());
    });
}

#[gpui_kit::test]
fn local_budget_change_revokes_exact_review_and_old_result_without_changing_key(
    cx: &mut TestAppContext,
) {
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        for agent in [
            keelshell_core::AiLocalAgent::Codex,
            keelshell_core::AiLocalAgent::ClaudeCode,
        ] {
            let mut profile = local_profile(agent);
            let key = Some(Zeroizing::new("fixture-key".into()));
            panel.set_profile(Some(profile.clone()), key.clone(), cx);
            panel.prepare(cx);
            let Some(PreparedAssistantRequest::Local(request)) = panel.prepared.as_ref() else {
                panic!("local review");
            };
            let original = request.config().clone();
            let old_revision = panel.request_revision;
            let cancellation = RequestCancellation::new();
            panel.cancellation = Some(cancellation.clone());
            panel.busy = true;
            if let keelshell_core::AiBackend::LocalAgent { limits, .. } = &mut profile.backend {
                *limits = keelshell_core::AiLocalAgentLimits::new(27, 3, 19)
                    .unwrap_or_else(|_| panic!("valid budgets"));
            }
            panel.set_profile(Some(profile), key.clone(), cx);
            assert!(cancellation.is_cancelled());
            assert!(panel.prepared.is_none());
            assert!(panel.request_revision > old_revision);
            assert_eq!(panel.key, key);
            assert_eq!(
                original.limits(),
                keelshell_ai::LocalAgentLimits::default(),
                "captured review remains immutable"
            );
            panel.finish_reply(
                old_revision,
                ("old-host".into(), "old-session".into()),
                Ok("untrusted late answer".into()),
                cx,
            );
            assert!(panel.response.is_empty());
            assert!(panel.response_target.is_none());
            panel.prepare(cx);
            let Some(PreparedAssistantRequest::Local(request)) = panel.prepared.as_ref() else {
                panic!("updated review");
            };
            assert_eq!(request.config().limits().timeout(), Duration::from_secs(27));
            let preview: serde_json::Value = serde_json::from_str(request.preview_json())
                .unwrap_or_else(|_| panic!("valid review"));
            assert_eq!(preview["timeout_ms"], 27000);
            assert_eq!(preview["answer_bytes"], 3 * 1024);
            assert_eq!(preview["combined_output_bytes"], 19 * 1024);
        }
        panel.set_profile(Some(profile("API remains independent")), None, cx);
        panel.prepare(cx);
        let Some(PreparedAssistantRequest::Api(request)) = panel.prepared.as_ref() else {
            panic!("API request");
        };
        let preview: serde_json::Value =
            serde_json::from_str(request.preview_json()).unwrap_or_else(|_| panic!("API JSON"));
        for field in [
            "timeout_ms",
            "answer_bytes",
            "combined_output_bytes",
            "limits",
        ] {
            assert!(
                preview.get(field).is_none(),
                "local budget must not alter API payload"
            );
        }
    });
}

// Keep the independent five-path counterexample byte-for-byte for regression replay.
include!("assistant_tests/inactive_basic_probe.rs");

#[path = "assistant_tests/retained_drafts.rs"]
mod retained_drafts;

#[path = "assistant_tests/local_progress.rs"]
mod local_progress;

#[path = "assistant_tests/redaction_boundaries.rs"]
mod redaction_boundaries;

#[path = "assistant_tests/command_review_target.rs"]
mod command_review_target;

#[gpui_kit::test]
fn inactive_proxy_basic_reply_is_redacted_and_late_reply_after_clear_is_discarded(
    cx: &mut TestAppContext,
) {
    use crate::ai_request_options::{RequestSecret, SecretPurpose};
    use keelshell_core::{AiProxy, AiSecretRef};
    let (_, panel) = mount(cx);
    panel.update(cx, |panel, cx| {
        let active = profile("Active");
        let mut inactive = profile("Inactive");
        let reference = AiSecretRef::Ephemeral {
            id: uuid::Uuid::new_v4(),
        };
        inactive.proxy = AiProxy::Explicit {
            url: "http://127.0.0.1:9".into(),
            credentials: Some(reference.clone()),
        };
        let mut credentials = EphemeralCredentials::new();
        credentials.insert_request(
            &inactive,
            SecretPurpose::Proxy,
            reference,
            RequestSecret::Proxy {
                username: Zeroizing::new("synthetic-user".into()),
                password: Zeroizing::new("synthetic-pass".into()),
            },
        );
        let catalog = AiProfileCatalog {
            active_id: Some(active.id),
            profiles: vec![active, inactive.clone()],
        };
        panel.set_profiles(&catalog, &credentials, cx);
        let basic = "c3ludGhldGljLXVzZXI6c3ludGhldGljLXBhc3M=";
        panel.prepare(cx);
        assert!(panel.prepared.is_some());
        let revision = panel.request_revision;
        panel.finish_reply(
            revision,
            ("ops@server.example:22".into(), "session-A".into()),
            Ok(format!(
                "ordinary reply {basic}; Basic {basic}\n```shell\nprintf '{basic}'\n```"
            )),
            cx,
        );
        assert!(panel.response.contains("ordinary reply"));
        assert!(!panel.response.contains(basic));
        assert!(
            panel
                .suggestions
                .iter()
                .all(|command| !command.contains(basic))
        );
        let cancellation = RequestCancellation::new();
        panel.cancellation = Some(cancellation.clone());
        panel.busy = true;
        credentials.clear_requests(inactive.id);
        panel.set_profiles(&catalog, &credentials, cx);
        assert!(cancellation.is_cancelled());
        assert!(panel.prepared.is_none());
        assert!(panel.response.is_empty());
        assert!(panel.credentials.all_secrets().is_empty());
        panel.finish_reply(
            revision,
            ("host".into(), "session-A".into()),
            Ok(format!("late {basic}")),
            cx,
        );
        assert!(panel.response.is_empty());
        assert!(panel.response_target.is_none());
        assert!(!panel.busy);
        assert!(panel._job.is_none());
    });
}

#[gpui_kit::test]
#[allow(clippy::expect_used)]
fn local_environment_key_requires_explicit_binding_and_freezes_review_snapshot(
    cx: &mut TestAppContext,
) {
    let (_, panel) = mount(cx);
    for agent in [
        keelshell_core::AiLocalAgent::Codex,
        keelshell_core::AiLocalAgent::ClaudeCode,
    ] {
        panel.update(cx, |panel, cx| {
            let mut profile = local_profile(agent);
            let source = keelshell_core::AiSecretRef::Environment {
                name: "KEELSHELL_IMPORT_ONLY_KEY".into(),
            };
            match &mut profile.authentication {
                AiAuthentication::Bearer { credential }
                | AiAuthentication::Header { credential, .. } => *credential = Some(source),
                AiAuthentication::None => panic!("fixed key auth"),
            }
            let catalog = AiProfileCatalog {
                active_id: Some(profile.id),
                profiles: vec![profile.clone()],
            };
            let mut credentials = EphemeralCredentials::new();
            // A generic manually assigned key cannot impersonate a successful
            // environment import. No environment lookup is attempted here.
            credentials.insert(profile.id, Zeroizing::new("unbound-manual-key".into()));
            panel.set_profiles(&catalog, &credentials, cx);
            panel.prepare(cx);
            assert!(panel.prepared.is_none());
            credentials
                .retain_local_environment(profile.id, Zeroizing::new("frozen-import-key".into()));
            credentials
                .bind_local_environment(&profile, Zeroizing::new("frozen-import-key".into()));
            panel.set_profiles(&catalog, &credentials, cx);
            panel.prepare(cx);
            let request = panel
                .prepared
                .as_ref()
                .expect("prepared with explicit import");
            assert!(request.preview_json().contains("KEELSHELL_IMPORT_ONLY_KEY"));
            assert!(!request.preview_json().contains("frozen-import-key"));
            assert_eq!(
                panel.prepared_key.as_ref().expect("snapshot").as_str(),
                "frozen-import-key"
            );
            // The caller's later cache edit cannot mutate an already reviewed
            // request. Applying that edit revokes the old review and operation.
            credentials
                .bind_local_environment(&profile, Zeroizing::new("rotated-import-key".into()));
            assert_eq!(
                panel.prepared_key.as_ref().expect("still frozen").as_str(),
                "frozen-import-key"
            );
            let cancellation = RequestCancellation::new();
            panel.cancellation = Some(cancellation.clone());
            panel.set_profiles(&catalog, &credentials, cx);
            assert!(cancellation.is_cancelled());
            assert!(panel.prepared.is_none());
            let mut changed = profile.clone();
            changed.endpoint = "https://changed.example/v1".into();
            let changed_catalog = AiProfileCatalog {
                active_id: Some(changed.id),
                profiles: vec![changed],
            };
            panel.set_profiles(&changed_catalog, &credentials, cx);
            panel.prepare(cx);
            assert!(
                panel.prepared.is_none(),
                "old import is not admitted for new receiver"
            );
            assert!(!panel.busy);
            assert!(panel._job.is_none());
        });
    }
}

#[gpui_kit::test]
fn assistant_workflow_surface_separates_capture_preview_reply_and_knowledge_review(
    cx: &mut TestAppContext,
) {
    let (window, panel) = mount(cx);
    cx.update_window(window, |_, window, cx| {
        set_language(keelshell_core::Language::ZhCn, cx);
        window.render_frame(cx);
        assert!(window.find("assistant-header").visible());
        assert!(window.find("assistant-workflow-rail").visible());
        assert!(
            window
                .find("assistant-header")
                .label()
                .unwrap_or_default()
                .contains("提问")
        );
        assert!(
            window
                .find("assistant-context-summary")
                .label()
                .unwrap_or_default()
                .contains("已明确捕获")
        );
        assert!(window.find("assistant-status-card").visible());
        assert!(
            window
                .try_find("assistant-request-review-summary")
                .is_none()
        );

        panel.update(cx, |panel, cx| panel.prepare(cx));
        window.render_frame(cx);
        assert!(window.find("assistant-request-review-summary").visible());
        assert!(window.find("assistant-confirmation-footer").visible());
        assert!(
            window
                .find("assistant-workflow-rail")
                .label()
                .unwrap_or_default()
                .contains("发送")
        );
        assert!(
            window
                .find("assistant-request-review-summary")
                .label()
                .unwrap_or_default()
                .contains("人工审核请求")
        );

        panel.update(cx, |panel, cx| {
            panel.prepared = None;
            panel.preview = false;
            panel.receive_review_response_for_test(
                "已收到回复\n```sh\nprintf 'reviewed'\n```".into(),
                cx,
            );
        });
        window.render_frame(cx);
        panel.read(cx).content_scroll.scroll_to_bottom();
        window.render_frame(cx);
        assert!(window.find("assistant-response-header").visible());
        assert!(window.find("assistant-response-body").visible());
        assert!(window.try_find("assistant-confirmation-footer").is_none());
        assert!(
            window
                .find("assistant-workflow-rail")
                .label()
                .unwrap_or_default()
                .contains("审核回复")
        );

        panel.update(cx, |panel, cx| {
            panel.set_context(
                "service is healthy".into(),
                "fixture-host".into(),
                "session-a".into(),
                cx,
            );
            panel.build_knowledge_preview(cx);
        });
        window.render_frame(cx);
        panel
            .read(cx)
            .content_scroll
            .set_offset(point(px(0.), px(0.)));
        window.render_frame(cx);
        assert!(window.find("knowledge-preview").visible());
        assert!(
            window
                .find("assistant-workflow-rail")
                .label()
                .unwrap_or_default()
                .contains("保存知识")
        );
        panel.update(cx, |panel, cx| {
            let review = panel.knowledge_preview.as_ref().unwrap().review_id;
            panel.prepare(cx);
            assert!(panel.preview && !panel.busy);
            assert_eq!(panel.current_workflow_step(), AssistantWorkflowStep::Send);
            assert_eq!(panel.knowledge_preview.as_ref().unwrap().review_id, review);
        });
        window.render_frame(cx);
        assert!(
            window
                .find("assistant-header")
                .label()
                .unwrap()
                .contains("发送")
        );
    })
    .unwrap_or_else(|error| panic!("assistant workflow surface: {error}"));
}

#[gpui_kit::test]
fn assistant_header_keeps_the_library_and_safety_cue_inside_the_bilingual_sidebar(
    cx: &mut TestAppContext,
) {
    // The 900 px desktop workspace gives the assistant 34% of its width.
    let (window, panel) = mount_with_size(cx, 306., 580.);
    for width in [306., 360., 240., 720.] {
        cx.simulate_window_resize(window, size(px(width), px(580.)));
        cx.run_until_parked();
        cx.update_window(window, |_, window, cx| {
            assert_eq!(window.viewport_size(), size(px(width), px(580.)));
            for language in [Language::ZhCn, Language::En] {
                set_language(language, cx);
                for agent in [false, true] {
                    panel.update(cx, |panel, cx| {
                        panel.agent.mode = agent;
                        panel.refresh_locale(window, cx);
                        panel.content_scroll.set_offset(point(px(0.), px(0.)));
                    });
                    window.render_frame(cx);
                    let header = window.find("assistant-header").bounds();
                    let scroll = window.find("assistant-scroll").bounds();
                    let mut previous = Vec::new();
                    for id in [
                        "assistant-header-icon",
                        "assistant-header-title",
                        "open-knowledge-library",
                        "assistant-header-description",
                        "assistant-safety-summary",
                    ] {
                        let node = window.find(id);
                        let bounds = node.bounds();
                        assert!(
                            node.visible()
                                && bounds.is_contained_within(&header)
                                && bounds.is_contained_within(&scroll),
                            "{width}/{language:?}/agent={agent} clipped {id}: {bounds:?} in {header:?} / {scroll:?}"
                        );
                        for (other, rect) in &previous {
                            assert!(
                                !bounds.intersects(rect),
                                "{width}/{language:?}/agent={agent} overlap {id} and {other}"
                            );
                        }
                        previous.push((id, bounds));
                    }
                    let warning = window.find("assistant-safety-text");
                    assert!(warning.visible() && warning.bounds().is_contained_within(&header));
                }
            }
        }).unwrap_or_else(|error| panic!("assistant header: {error}"));
    }
}

#[gpui_kit::test]
fn assistant_workflow_rail_wraps_all_stages_inside_a_narrow_bilingual_panel(
    cx: &mut TestAppContext,
) {
    let (window, _) = mount_with_size(cx, 360., 760.);
    cx.update_window(window, |_, window, cx| {
        for language in [keelshell_core::Language::ZhCn, keelshell_core::Language::En] {
            set_language(language, cx);
            window.render_frame(cx);
            let rail = window.find("assistant-workflow-rail");
            let rail_bounds = rail.bounds();
            for index in 0..AssistantWorkflowStep::ALL.len() {
                let step = window.find(("assistant-workflow-step", index));
                let bounds = step.bounds();
                assert!(step.visible(), "workflow step {index} is hidden");
                assert!(
                    bounds.left() >= rail_bounds.left() && bounds.right() <= rail_bounds.right(),
                    "workflow step {index} is clipped: {bounds:?} / {rail_bounds:?}"
                );
            }
        }
    })
    .unwrap_or_else(|error| panic!("narrow workflow rail: {error}"));
}

#[gpui_kit::test]
fn assistant_review_localizes_captured_and_omitted_bytes_in_text_and_accessibility(
    cx: &mut TestAppContext,
) {
    let (handle, panel) = mount_with_size(cx, 1024., 1440.);
    let text = format!("password=synthetic-value\n{}", "界".repeat(6000));
    let bytes = text.len();
    let (id, omitted) = panel.update(cx, |panel, cx| {
        panel.set_context(text, "fixture".into(), "new-session".into(), cx);
        let id = panel
            .prepare_ask_for_test(cx)
            .expect("review after redaction");
        let request = panel.prepared.as_ref().unwrap();
        assert!(!request.preview_json().contains("synthetic-value"));
        let report = request.redaction_report();
        assert_eq!(report.total_redactions(), 1);
        assert!(report.truncated_bytes > 1);
        (id, report.truncated_bytes)
    });
    cx.update_window(handle, |_, window, cx| {
        for (language, state, details, title, counts) in [
            (
                Language::ZhCn,
                "已明确捕获",
                format!("明确选择文本 · {bytes} 字节 · 版本 1"),
                "人工审核请求",
                format!("已脱敏 1 处，已省略 {omitted} 字节"),
            ),
            (
                Language::En,
                "Explicitly captured",
                format!("Explicit selection · {bytes} bytes · revision 1"),
                "Human-reviewed request",
                format!("1 redaction, {omitted} bytes omitted"),
            ),
        ] {
            set_language(language, cx);
            panel.update(cx, |panel, cx| panel.refresh_locale(window, cx));
            window.render_frame(cx);
            let context = format!("{state} · fixture · new-session · {details}");
            let review = format!("{title} · {counts}");
            assert_eq!(
                window.find("assistant-context-summary").label(),
                Some(context.as_str())
            );
            assert_eq!(
                window.find("assistant-request-review-summary").label(),
                Some(review.as_str())
            );
            assert!(
                window
                    .find("assistant-status-card")
                    .label()
                    .unwrap()
                    .contains(&counts)
            );
            let rendered = gpui_kit::base::test_support::texts(window);
            for expected in [details, counts] {
                assert!(
                    rendered
                        .iter()
                        .any(|text| text.visible() && text.text() == expected)
                );
            }
            assert_eq!(panel.read(cx).prepared_review_id, Some(id));
        }
    })
    .expect("bilingual visible and accessible review counts");
}

#[gpui_kit::test]
fn assistant_blank_remote_selection_reports_no_selected_text(cx: &mut TestAppContext) {
    assert_blank_remote_capture(
        cx,
        super::KnowledgeCaptureKind::Selection,
        "已绑定目标，未选中可见文本",
        "Target bound · No visible text selected",
    );
}

#[gpui_kit::test]
fn assistant_blank_remote_screen_reports_no_visible_text(cx: &mut TestAppContext) {
    assert_blank_remote_capture(
        cx,
        super::KnowledgeCaptureKind::VisibleScreen,
        "已绑定目标，屏幕无可见文本",
        "Target bound · No visible text on screen",
    );
}

fn assert_blank_remote_capture(
    cx: &mut TestAppContext,
    kind: super::KnowledgeCaptureKind,
    zh: &str,
    en: &str,
) {
    use super::{AssistantWorkflowStepState, KnowledgeCaptureSnapshot};
    let (handle, panel) = mount(cx);
    cx.update_window(handle, |_, window, cx| {
        for text in ["", " \t\n"] {
            panel.update(cx, |panel, cx| {
                panel.set_context_snapshot(
                    KnowledgeCaptureSnapshot {
                        text: text.into(),
                        host: "remote-host".into(),
                        session_id: "bound-session".into(),
                        source_id: uuid::Uuid::new_v4(),
                        revision: 7,
                        captured_at: 1,
                        kind,
                    },
                    cx,
                );
                assert_eq!(
                    panel.current_workflow_step(),
                    AssistantWorkflowStep::Question
                );
                assert_eq!(
                    panel.workflow_step_state(AssistantWorkflowStep::Capture, cx),
                    AssistantWorkflowStepState::Complete
                );
                assert_eq!(
                    panel.workflow_step_state(AssistantWorkflowStep::Send, cx),
                    AssistantWorkflowStepState::Locked
                );
                assert_eq!(
                    panel.captured_context_for_test(),
                    (text, "remote-host", "bound-session")
                );
            });
            for (language, state, unit) in [
                (Language::ZhCn, zh, "字节 · 版本 7"),
                (Language::En, en, "bytes · revision 7"),
            ] {
                set_language(language, cx);
                panel.update(cx, |panel, cx| panel.refresh_locale(window, cx));
                window.render_frame(cx);
                let expected = format!(
                    "{state} · remote-host · bound-session · {} · {} {unit}",
                    kind.label(cx),
                    text.len()
                );
                assert_eq!(
                    window.find("assistant-context-summary").label(),
                    Some(expected.as_str())
                );
                let status = format!("{state} · remote-host");
                assert_eq!(panel.read(cx).status.render(cx), status);
                assert!(
                    window
                        .find("assistant-status-card")
                        .label()
                        .unwrap()
                        .ends_with(status.as_str())
                );
                assert!(
                    gpui_kit::base::test_support::texts(window)
                        .iter()
                        .any(|row| row.visible() && row.text() == state)
                );
                assert_eq!(
                    window.find("knowledge-preview-action").disabled(),
                    Some(true)
                );
                assert!(window.try_find("send-approved-request").is_none());
            }
            panel.update(cx, |panel, cx| {
                panel.build_knowledge_preview(cx);
                assert!(panel.knowledge_preview.is_none());
                assert!(panel.prepared.is_none() && panel._job.is_none() && !panel.busy);
                panel.invalidate_session("bound-session", cx);
                assert_eq!(
                    panel.current_workflow_step(),
                    AssistantWorkflowStep::Capture
                );
            });
            window.render_frame(cx);
            let summary = window.find("assistant-context-summary");
            let label = summary.label().unwrap();
            assert!(label.contains("Waiting for explicit capture"));
            assert!(!label.contains("remote-host") && !label.contains("bound-session"));
        }
        // A capture record alone, without both parts of the remote target,
        // must not advance the workflow or expose a partial target.
        for (host, session) in [("", "unbound"), ("unbound", "")] {
            panel.update(cx, |panel, cx| {
                panel.set_context(String::new(), host.into(), session.into(), cx);
                assert_eq!(
                    panel.current_workflow_step(),
                    AssistantWorkflowStep::Capture
                );
            });
            window.render_frame(cx);
            let summary = window.find("assistant-context-summary");
            assert!(!summary.label().unwrap().contains("unbound"));
            for language in [Language::En, Language::ZhCn] {
                set_language(language, cx);
                panel.update(cx, |panel, cx| panel.refresh_locale(window, cx));
                window.render_frame(cx);
                let status = panel.read(cx).status.render(cx);
                assert!(!status.contains("unbound"));
                let expected = if language == Language::En {
                    "Capture is incomplete"
                } else {
                    "捕获信息不完整"
                };
                assert_eq!(status, expected);
                assert!(
                    window
                        .find("assistant-status-card")
                        .label()
                        .unwrap()
                        .ends_with(expected)
                );
            }
        }
    })
    .expect("empty remote capture and retired session");
}

#[gpui_kit::test]
fn assistant_workflow_surface_retranslates_without_replacing_reviewed_payload(
    cx: &mut TestAppContext,
) {
    let (window, panel) = mount(cx);
    let exact = panel.update(cx, |panel, cx| {
        panel.prepare(cx);
        panel
            .prepared
            .as_ref()
            .map(PreparedAssistantRequest::preview_json)
            .unwrap_or_else(|| panic!("prepared request"))
            .to_owned()
    });
    cx.update_window(window, |_, window, cx| {
        for language in [keelshell_core::Language::ZhCn, keelshell_core::Language::En] {
            set_language(language, cx);
            panel.update(cx, |panel, cx| panel.refresh_locale(window, cx));
            window.render_frame(cx);
            assert!(window.find("assistant-request-review-summary").visible());
            assert!(window.find("send-approved-request").visible());
            assert_eq!(
                panel
                    .read(cx)
                    .prepared
                    .as_ref()
                    .map(PreparedAssistantRequest::preview_json),
                Some(exact.as_str())
            );
            let header = window
                .find("assistant-header")
                .label()
                .unwrap_or_default()
                .to_owned();
            let context = window
                .find("assistant-context-summary")
                .label()
                .unwrap_or_default()
                .to_owned();
            match language {
                keelshell_core::Language::ZhCn => {
                    assert!(header.contains("人工确认发送"));
                    assert!(context.contains("已明确捕获"));
                }
                keelshell_core::Language::En => {
                    assert!(header.contains("human-confirmed send"));
                    assert!(context.contains("Explicitly captured"));
                }
            }
        }
    })
    .unwrap_or_else(|error| panic!("assistant bilingual review surface: {error}"));
}
