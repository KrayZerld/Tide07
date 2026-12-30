use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Concord protocol request limit (`limits.maxMessage` = 64 MiB).
pub const MAX_HOST_REQUEST_BYTES: usize = 64 * 1024 * 1024;

/// Tide07 host-side business memory budget for a single incoming reply frame (32 MiB).
///
/// Concord's wire protocol allows up to 1 GiB replies, but the host never
/// allocates blindly on the wire header length; oversized frames fail the
/// session immediately so the caller discards and rebuilds the connection.
pub const DEFAULT_HOST_MAX_REPLY_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("IPC I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("IPC frame of {len} bytes exceeds host limit of {limit} bytes")]
    Oversized { len: usize, limit: usize },
}

/// Reads one `u32` little-endian length-prefixed frame.
///
/// Returns `Ok(None)` on clean EOF between frames. Any error (including
/// `Oversized` or mid-frame EOF) leaves the stream desynchronized and the
/// caller must discard the entire IPC session.
pub async fn read_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<Option<Vec<u8>>, FrameError> {
    let mut header = [0u8; 4];
    let first = reader.read(&mut header[..1]).await?;
    if first == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut header[1..]).await?;

    let len = u32::from_le_bytes(header) as usize;
    if len > max_bytes {
        return Err(FrameError::Oversized {
            len,
            limit: max_bytes,
        });
    }

    let mut payload = vec![0u8; len];
    reader.read_exact(&mut payload).await?;
    Ok(Some(payload))
}

/// Writes one complete `u32` little-endian length-prefixed frame.
///
/// Callers must never cancel a partially written frame and reuse the stream;
/// if this future is dropped or errors mid-frame, the entire session must be
/// torn down.
pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    payload: &[u8],
    max_bytes: usize,
) -> Result<(), FrameError> {
    if payload.len() > max_bytes {
        return Err(FrameError::Oversized {
            len: payload.len(),
            limit: max_bytes,
        });
    }
    let len = u32::try_from(payload.len()).map_err(|_| FrameError::Oversized {
        len: payload.len(),
        limit: max_bytes,
    })?;
    writer.write_all(&len.to_le_bytes()).await?;
    writer.write_all(payload).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn roundtrips_frames_and_detects_clean_eof() {
        let (mut writer, mut reader) = tokio::io::duplex(1024);
        write_frame(&mut writer, br#"{"ok":true}"#, 1024)
            .await
            .expect("write");
        drop(writer);

        let frame = read_frame(&mut reader, 1024).await.expect("read");
        assert_eq!(frame.as_deref(), Some(br#"{"ok":true}"#.as_slice()));
        assert_eq!(read_frame(&mut reader, 1024).await.expect("eof"), None);
    }

    #[tokio::test]
    async fn rejects_oversized_incoming_frame_without_allocating_payload() {
        let (mut writer, mut reader) = tokio::io::duplex(64);
        let huge_len: u32 = 512 * 1024 * 1024;
        writer.write_all(&huge_len.to_le_bytes()).await.unwrap();
        writer.flush().await.unwrap();

        let err = read_frame(&mut reader, 4096).await.unwrap_err();
        assert!(matches!(
            err,
            FrameError::Oversized {
                len: 536_870_912,
                limit: 4096
            }
        ));
    }
}
