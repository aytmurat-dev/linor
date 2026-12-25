//! Length-prefixed frames: 4 bytes big-endian length, then the body (E.3).

use linor_core::consts::{MAX_BIN_FRAME, MAX_JSON_FRAME};
use serde::de::DeserializeOwned;
use serde::Serialize;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[derive(Debug, Error)]
pub enum FrameError {
    #[error("frame is too large")]
    TooLarge,
    #[error("end of stream")]
    Eof,
    #[error("i/o error: {0}")]
    Io(std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

impl From<std::io::Error> for FrameError {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            Self::Eof
        } else {
            Self::Io(e)
        }
    }
}

async fn write_frame<W>(w: &mut W, body: &[u8], max: usize) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin + ?Sized,
{
    let len = u32::try_from(body.len()).map_err(|_| FrameError::TooLarge)?;
    if body.len() > max {
        return Err(FrameError::TooLarge);
    }
    w.write_all(&len.to_be_bytes()).await?;
    w.write_all(body).await?;
    w.flush().await?;
    Ok(())
}

async fn read_frame<R>(r: &mut R, max: usize) -> Result<Vec<u8>, FrameError>
where
    R: AsyncRead + Unpin + ?Sized,
{
    let mut len = [0u8; 4];
    r.read_exact(&mut len).await?;
    let len = u32::from_be_bytes(len) as usize;
    if len > max {
        return Err(FrameError::TooLarge);
    }
    // Grow with the received data, so a forged length cannot reserve memory by itself.
    let mut body = Vec::with_capacity(len.min(64 * 1024));
    let read = r.take(len as u64).read_to_end(&mut body).await?;
    if read != len {
        return Err(FrameError::Eof);
    }
    Ok(body)
}

pub async fn write_json<W, T>(w: &mut W, value: &T) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin + ?Sized,
    T: Serialize + ?Sized,
{
    write_frame(w, &serde_json::to_vec(value)?, MAX_JSON_FRAME).await
}

pub async fn read_json<R, T>(r: &mut R) -> Result<T, FrameError>
where
    R: AsyncRead + Unpin + ?Sized,
    T: DeserializeOwned,
{
    Ok(serde_json::from_slice(
        &read_frame(r, MAX_JSON_FRAME).await?,
    )?)
}

pub async fn write_bin<W>(w: &mut W, bytes: &[u8]) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin + ?Sized,
{
    write_frame(w, bytes, MAX_BIN_FRAME).await
}

pub async fn read_bin<R>(r: &mut R) -> Result<Vec<u8>, FrameError>
where
    R: AsyncRead + Unpin + ?Sized,
{
    read_bin_up_to(r, MAX_BIN_FRAME).await
}

pub async fn read_bin_up_to<R>(r: &mut R, max: usize) -> Result<Vec<u8>, FrameError>
where
    R: AsyncRead + Unpin + ?Sized,
{
    read_frame(r, max).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[tokio::test]
    async fn json_and_bin_round_trip() {
        let mut buf = Vec::new();
        write_json(&mut buf, &json!({"a": 1})).await.unwrap();
        write_bin(&mut buf, b"xyz").await.unwrap();
        let mut r = buf.as_slice();
        assert_eq!(
            read_json::<_, Value>(&mut r).await.unwrap(),
            json!({"a": 1})
        );
        assert_eq!(read_bin(&mut r).await.unwrap(), b"xyz");
        assert!(matches!(read_bin(&mut r).await, Err(FrameError::Eof)));
    }

    #[tokio::test]
    async fn limits_and_damage() {
        let mut buf = Vec::new();
        let big = vec![0u8; MAX_BIN_FRAME + 1];
        assert!(matches!(
            write_bin(&mut buf, &big).await,
            Err(FrameError::TooLarge)
        ));
        let len = u32::try_from(MAX_JSON_FRAME + 1).unwrap().to_be_bytes();
        assert!(matches!(
            read_json::<_, Value>(&mut len.as_slice()).await,
            Err(FrameError::TooLarge)
        ));
        let cut = [0u8, 0, 0, 9, 1, 2];
        assert!(matches!(
            read_bin(&mut cut.as_slice()).await,
            Err(FrameError::Eof)
        ));
        let bad = [0u8, 0, 0, 1, b'{'];
        assert!(matches!(
            read_json::<_, Value>(&mut bad.as_slice()).await,
            Err(FrameError::Json(_))
        ));
    }
}
