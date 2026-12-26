//! The fixture encodes its path in a binary token. Every operation must echo
//! the exact token, including its non-UTF-8 marker and embedded NUL.

use russh_sftp::protocol::{SftpHandle, StatusCode};

const MARKER: &[u8] = b"\xff\0";

pub(super) fn encode(path: String) -> SftpHandle {
    let mut token = path.into_bytes();
    token.extend_from_slice(MARKER);
    token.into()
}

pub(super) fn decode(handle: SftpHandle) -> Result<String, StatusCode> {
    let mut token = handle.into_bytes();
    if !token.ends_with(MARKER) {
        return Err(StatusCode::BadMessage);
    }
    token.truncate(token.len() - MARKER.len());
    String::from_utf8(token).map_err(|_| StatusCode::BadMessage)
}
