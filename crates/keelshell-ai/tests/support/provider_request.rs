//! Consume a complete, bounded fixture request before replying. Closing a TCP
//! socket with unread request bytes can reset the peer and discard its response.
use std::{io, time::Duration};
use tokio::{io::AsyncReadExt, net::TcpStream, time::timeout};

#[derive(Debug)]
pub(super) struct RecordedRequest {
    pub(super) headers: String,
    pub(super) body: String,
}

pub(super) async fn read_request(stream: &mut TcpStream) -> io::Result<RecordedRequest> {
    timeout(Duration::from_secs(3), read_full_request(stream))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "fixture request deadline"))?
}

async fn read_full_request(stream: &mut TcpStream) -> io::Result<RecordedRequest> {
    const HEADER_LIMIT: usize = 64 * 1024;
    const BODY_LIMIT: usize = 1024 * 1024;
    let mut bytes = Vec::new();
    let header_end = loop {
        let start = bytes.len().saturating_sub(3);
        let mut chunk = [0_u8; 1024];
        let count = stream.read(&mut chunk).await?;
        if count == 0 {
            return Err(io::Error::other("truncated fixture request headers"));
        }
        bytes.extend_from_slice(&chunk[..count]);
        if let Some(offset) = bytes[start..]
            .windows(4)
            .position(|value| value == b"\r\n\r\n")
        {
            break start + offset + 4;
        }
        if bytes.len() >= HEADER_LIMIT {
            return Err(io::Error::other("fixture request headers exceed limit"));
        }
    };
    if header_end > HEADER_LIMIT {
        return Err(io::Error::other("fixture request headers exceed limit"));
    }
    let headers = String::from_utf8(bytes[..header_end].to_vec()).map_err(io::Error::other)?;
    let mut lengths = headers.lines().filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then_some(value.trim())
    });
    let length = lengths
        .next()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|length| *length <= BODY_LIMIT && lengths.next().is_none())
        .ok_or_else(|| io::Error::other("invalid fixture request length"))?;
    let mut body = bytes.split_off(header_end);
    if body.len() > length {
        return Err(io::Error::other("excess fixture request bytes"));
    }
    let received = body.len();
    body.resize(length, 0);
    stream.read_exact(&mut body[received..]).await?;
    Ok(RecordedRequest {
        headers,
        body: String::from_utf8(body).map_err(io::Error::other)?,
    })
}
