//! Count the actual SFTP streams on the loopback peer, including a stalled request.
use std::{
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll},
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

// russh-sftp starts the protocol loop on a separate task. The future returned by
// server::run can finish before the first packet. Move the guard with the stream
// and drop it after the underlying channel, even if the protocol task is aborted.
struct Counted<S> {
    stream: S,
    _guard: Guard,
}

struct Guard(Arc<AtomicUsize>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Observe channel ownership, independently of the task that starts the server.
pub(crate) fn tracked_subsystem<S>(
    stream: S,
    active: &Arc<AtomicUsize>,
) -> impl AsyncRead + AsyncWrite + Unpin + Send + 'static
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    active.fetch_add(1, Ordering::AcqRel);
    Counted {
        stream,
        _guard: Guard(active.clone()),
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Counted<S> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Counted<S> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().stream).poll_write(cx, buf)
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(cx)
    }
}

#[tokio::test]
async fn protocol_tasks_are_counted_until_each_stream_closes() {
    use super::{Checked, filesystem::Filesystem};
    use std::time::Duration;

    tokio::time::timeout(Duration::from_secs(5), async {
        let active = Arc::new(AtomicUsize::new(0));
        let (client, first) = tokio::io::duplex(4096);
        let (silent, second) = tokio::io::duplex(4096);
        for stream in [first, second] {
            russh_sftp::server::run(tracked_subsystem(stream, &active), Filesystem::default())
                .await;
        }
        let sftp = russh_sftp::client::SftpSession::new(client)
            .await
            .checked("complete SFTP negotiation on one stream");
        assert_eq!(active.load(Ordering::Acquire), 2);
        drop(silent);
        while active.load(Ordering::Acquire) == 2 {
            tokio::task::yield_now().await;
        }
        assert_eq!(active.load(Ordering::Acquire), 1);
        sftp.close().await.checked("close negotiated SFTP channel");
        drop(sftp);
        while active.load(Ordering::Acquire) != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .checked("bounded lifetime of both protocol tasks");
}
