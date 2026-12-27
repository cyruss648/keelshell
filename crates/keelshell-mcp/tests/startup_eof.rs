#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::{
    future::Future,
    io,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll, Waker},
    time::Duration,
};

use keelshell_mcp::{KeelShellMcpServer, StdioFailure, serve_stream_with_shutdown};
use serde_json::Value;
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Output {
    bytes: Mutex<Vec<u8>>,
    flushes: AtomicUsize,
}

struct CaptureWriter(Arc<Output>);

impl AsyncWrite for CaptureWriter {
    fn poll_write(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.0.bytes.lock().unwrap().extend_from_slice(bytes);
        Poll::Ready(Ok(bytes.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.0.flushes.fetch_add(1, Ordering::Release);
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

async fn eof_after_first_flush(first_frame: &[u8]) -> (Value, Result<(), StdioFailure>) {
    let (mut input, reader) = tokio::io::duplex(8192);
    let closed = CancellationToken::new();
    let output = Arc::new(Output::default());
    let mut serving = Box::pin(serve_stream_with_shutdown(
        KeelShellMcpServer::default(),
        reader,
        CaptureWriter(output.clone()),
        closed.clone(),
    ));
    input.write_all(first_frame).await.unwrap();

    // Pause the SDK consumer once the independently owned writer has really
    // flushed InitializeResult. The client may close input at this point,
    // before a scheduler next polls the startup future.
    tokio::time::timeout(Duration::from_secs(3), async {
        while output.flushes.load(Ordering::Acquire) == 0 {
            assert!(
                serving
                    .as_mut()
                    .poll(&mut Context::from_waker(Waker::noop()))
                    .is_pending()
            );
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    let response: Value = serde_json::from_slice(&output.bytes.lock().unwrap()).unwrap();
    input.shutdown().await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), closed.cancelled())
        .await
        .unwrap();
    let result = tokio::time::timeout(Duration::from_secs(3), serving)
        .await
        .unwrap();
    (response, result)
}

#[tokio::test]
async fn eof_after_initialize_response_flush_is_success_even_before_sdk_resume() {
    let (response, result) = eof_after_first_flush(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-11-25\",\"capabilities\":{},\"clientInfo\":{\"name\":\"startup-eof-test\",\"version\":\"1.0\"}}}\n").await;
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"]["protocolVersion"], "2025-11-25");
    assert!(
        result.is_ok(),
        "flushed initialization followed by EOF: {result:?}"
    );
}

#[tokio::test]
async fn eof_after_preinitialize_ping_flush_remains_a_startup_failure() {
    let (response, result) =
        eof_after_first_flush(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n").await;
    assert_eq!(response["id"], 1);
    assert_eq!(response["result"], serde_json::json!({}));
    assert!(matches!(result, Err(StdioFailure::Startup)));
}

#[tokio::test]
async fn eof_after_metadata_error_flush_remains_a_startup_failure() {
    let (response, result) = eof_after_first_flush(
        b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\",\"params\":{}}\n",
    )
    .await;
    assert_eq!(response["id"], 1);
    assert!(response["error"]["code"].is_number());
    assert!(matches!(result, Err(StdioFailure::Startup)));
}

// A pipe reader can consume a whole line while Tokio's blocking stdout worker
// still owes the async writer its flush completion. Control that hand-off
// explicitly; no sleep, scheduler ordering or kernel pipe size is assumed.
mod deferred {
    use super::*;
    use tokio::{
        io::{AsyncRead, DuplexStream, ReadBuf},
        sync::oneshot,
    };

    const INITIALIZE: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-11-25\",\"capabilities\":{},\"clientInfo\":{\"name\":\"flush-test\",\"version\":\"1.0\"}}}\n";
    const INITIALIZED: &[u8] = b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n";
    const PING: &[u8] = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n";

    struct Reader {
        stream: DuplexStream,
        end: End,
        closed: CancellationToken,
    }

    impl AsyncRead for Reader {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buffer: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            let before = buffer.filled().len();
            let result = Pin::new(&mut self.stream).poll_read(cx, buffer);
            if let Poll::Ready(Ok(())) = &result
                && buffer.filled().len() == before
            {
                match self.end {
                    // Revocation can win inside a read, after the actor has
                    // polled the cancellation branch of its biased select.
                    End::RevokedAtEof => self.closed.cancel(),
                    End::ReadError => {
                        return Poll::Ready(Err(io::ErrorKind::ConnectionReset.into()));
                    }
                    _ => {}
                }
            }
            result
        }
    }

    struct Writer {
        bytes: Arc<Mutex<Vec<u8>>>,
        entered: Option<oneshot::Sender<()>>,
        completion: oneshot::Receiver<io::Result<()>>,
        partial: bool,
        cancel_on_error: Option<CancellationToken>,
    }

    impl AsyncWrite for Writer {
        fn poll_write(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            bytes: &[u8],
        ) -> Poll<io::Result<usize>> {
            let this = self.get_mut();
            if this.partial && this.entered.is_none() {
                return Poll::Pending;
            }
            let count = if this.partial {
                bytes.len().min(7)
            } else {
                bytes.len()
            };
            this.bytes
                .lock()
                .unwrap()
                .extend_from_slice(&bytes[..count]);
            if this.partial {
                this.entered.take().unwrap().send(()).unwrap();
            }
            Poll::Ready(Ok(count))
        }

        fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            let this = self.get_mut();
            if let Some(entered) = this.entered.take() {
                entered.send(()).unwrap();
            }
            let result = Pin::new(&mut this.completion).poll(cx).map(Result::unwrap);
            if let Poll::Ready(Err(_)) = &result
                && let Some(closed) = &this.cancel_on_error
            {
                closed.cancel();
            }
            result
        }

        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            panic!("the connection owner is responsible for shutdown")
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum End {
        Flushed,
        Failed,
        WriteError,
        Stalled,
        Partial,
        Revoked,
        RevokedAtEof,
        ReadError,
        Ping,
        Overloaded,
    }

    async fn finish(end: End) -> Result<(), StdioFailure> {
        let (mut input, stream) = tokio::io::duplex(8192);
        let closed = CancellationToken::new();
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let (entered, pending) = oneshot::channel();
        let (release, completion) = oneshot::channel();
        let serving = tokio::spawn(serve_stream_with_shutdown(
            KeelShellMcpServer::default(),
            Reader {
                stream,
                end,
                closed: closed.clone(),
            },
            Writer {
                bytes: bytes.clone(),
                entered: Some(entered),
                completion,
                partial: end == End::Partial,
                cancel_on_error: (end == End::WriteError).then(|| closed.clone()),
            },
            closed.clone(),
        ));
        tokio::time::timeout(Duration::from_secs(3), async {
            input
                .write_all(if end == End::Ping { PING } else { INITIALIZE })
                .await
                .unwrap();
            pending.await.unwrap();
        })
        .await
        .unwrap();
        let visible = bytes.lock().unwrap().clone();
        if end == End::Partial {
            assert_eq!(visible.len(), 7);
        } else {
            let response: Value = serde_json::from_slice(&visible).unwrap();
            assert_eq!(response["id"], 1);
            if end == End::Ping {
                assert_eq!(response["result"], serde_json::json!({}));
            } else {
                assert_eq!(response["result"]["serverInfo"]["name"], "keelshell-mcp");
            }
        }
        if end == End::Revoked {
            closed.cancel();
        } else if end != End::WriteError {
            tokio::time::timeout(Duration::from_secs(3), async {
                if !matches!(end, End::Partial | End::Ping) {
                    let mut burst = INITIALIZED.to_vec();
                    let count = if end == End::Overloaded {
                        keelshell_mcp::MAX_PENDING_FRAMES
                    } else {
                        19
                    };
                    for id in 2..2 + count {
                        let request = serde_json::json!({
                            "jsonrpc": "2.0", "id": id, "method": "tools/list", "params": {}
                        });
                        serde_json::to_writer(&mut burst, &request).unwrap();
                        burst.push(b'\n');
                    }
                    input.write_all(&burst).await.unwrap();
                }
                input.shutdown().await.unwrap();
                closed.cancelled().await;
            })
            .await
            .unwrap();
        }
        // Keep the sender alive on all non-completing paths. Only the input
        // boundary or the shared shutdown deadline can release the writer.
        let limit = match end {
            End::Flushed | End::Failed | End::WriteError => {
                let result = if end == End::Flushed {
                    Ok(())
                } else {
                    Err(io::ErrorKind::BrokenPipe.into())
                };
                assert!(
                    release.send(result).is_ok(),
                    "writer lost the pending handshake"
                );
                Duration::from_secs(1)
            }
            End::Stalled => Duration::from_secs(3),
            _ => Duration::from_secs(1),
        };
        let result = tokio::time::timeout(limit, serving).await.unwrap().unwrap();
        assert_eq!(
            *bytes.lock().unwrap(),
            visible,
            "no additional replies after EOF"
        );
        result
    }

    #[tokio::test]
    async fn initialize_flush_can_complete_after_clean_eof() {
        finish(End::Flushed).await.unwrap();
    }

    #[tokio::test]
    async fn initialize_flush_error_after_eof_is_not_success() {
        assert!(matches!(
            finish(End::Failed).await,
            Err(StdioFailure::Startup)
        ));
    }

    #[tokio::test]
    async fn failing_writer_cancelling_its_connection_is_not_a_clean_revocation() {
        assert!(matches!(
            finish(End::WriteError).await,
            Err(StdioFailure::Startup)
        ));
    }

    #[tokio::test]
    async fn initialize_flush_never_extends_the_shared_shutdown_deadline() {
        assert!(matches!(
            finish(End::Stalled).await,
            Err(StdioFailure::Shutdown)
        ));
    }

    #[tokio::test]
    async fn partial_initialize_write_is_cancelled_at_eof() {
        assert!(matches!(
            finish(End::Partial).await,
            Err(StdioFailure::Startup)
        ));
    }

    #[tokio::test]
    async fn external_revocation_does_not_drain_initialization() {
        finish(End::Revoked).await.unwrap();
    }

    #[tokio::test]
    async fn revocation_inside_eof_poll_preempts_the_pending_flush() {
        finish(End::RevokedAtEof).await.unwrap();
    }

    #[tokio::test]
    async fn read_failure_does_not_drain_initialization() {
        assert!(matches!(
            finish(End::ReadError).await,
            Err(StdioFailure::Startup)
        ));
    }

    #[tokio::test]
    async fn eof_does_not_drain_a_preinitialize_ping() {
        assert!(matches!(
            finish(End::Ping).await,
            Err(StdioFailure::Startup)
        ));
    }

    #[tokio::test]
    async fn frame_exhaustion_does_not_drain_initialization() {
        assert!(matches!(
            finish(End::Overloaded).await,
            Err(StdioFailure::Startup)
        ));
    }
}
