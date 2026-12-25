//! Request and response layer over iroh streams (E.3).

use crate::frame::{read_json, write_bin, write_json, FrameError};
use iroh::endpoint::{Connection, RecvStream, SendStream, VarInt};
use iroh::{Endpoint, EndpointAddr};
use linor_core::consts::{FRAME_WAIT_MS, RPC_TIMEOUT_MS};
use linor_core::logging::short_text;
use linor_core::proto::{ErrBody, ErrCode, Request, Response};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::sync::Semaphore;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum RpcError {
    #[error("{}: {msg}", code.as_str())]
    Remote {
        code: ErrCode,
        msg: String,
        extra: Map<String, Value>,
    },
    #[error("timeout")]
    Timeout,
    #[error("transport: {0}")]
    Transport(String),
}

impl RpcError {
    pub fn transport(e: impl std::fmt::Display) -> Self {
        Self::Transport(e.to_string())
    }

    /// Error code sent by the remote side, if there is one.
    pub fn remote_code(&self) -> Option<ErrCode> {
        match self {
            Self::Remote { code, .. } => Some(*code),
            _ => None,
        }
    }
}

/// Client side of one connection.
#[derive(Debug, Clone)]
pub struct RpcClient {
    conn: Connection,
    timeout: Duration,
}

impl RpcClient {
    pub fn new(conn: Connection) -> Self {
        crate::endpoint::open_window(&conn);
        Self {
            conn,
            timeout: Duration::from_millis(RPC_TIMEOUT_MS),
        }
    }

    pub async fn connect(
        endpoint: &Endpoint,
        addr: EndpointAddr,
        alpn: &[u8],
    ) -> Result<Self, RpcError> {
        let limit = Duration::from_millis(RPC_TIMEOUT_MS);
        match tokio::time::timeout(limit, endpoint.connect(addr, alpn)).await {
            Ok(Ok(conn)) => Ok(Self::new(conn)),
            Ok(Err(e)) => Err(RpcError::Transport(format!("{e:#}"))),
            Err(_) => Err(RpcError::Timeout),
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    pub fn close(&self) {
        self.conn.close(VarInt::from_u32(0), b"bye");
    }

    /// Simple command: one request, one response.
    pub async fn call<D: DeserializeOwned>(
        &self,
        op: &str,
        args: &impl Serialize,
    ) -> Result<D, RpcError> {
        let run = async {
            let (id, mut send, mut recv) = self.send_request(op, args).await?;
            send.finish().map_err(RpcError::transport)?;
            self.read_response(&mut recv, id).await
        };
        tokio::time::timeout(self.timeout, run)
            .await
            .map_err(|_| RpcError::Timeout)?
    }

    /// Stream command: returns the first response and both halves of the stream.
    pub async fn open_stream<D: DeserializeOwned>(
        &self,
        op: &str,
        args: &impl Serialize,
    ) -> Result<(D, SendStream, RecvStream), RpcError> {
        let run = async {
            let (id, send, mut recv) = self.send_request(op, args).await?;
            let data = self.read_response(&mut recv, id).await?;
            Ok((data, send, recv))
        };
        tokio::time::timeout(self.timeout, run)
            .await
            .map_err(|_| RpcError::Timeout)?
    }

    /// Upload command: the caller sends the frames and then asks for the response.
    pub async fn upload(&self, op: &str, args: &impl Serialize) -> Result<Upload, RpcError> {
        let run = self.send_request(op, args);
        let (id, send, recv) = tokio::time::timeout(self.timeout, run)
            .await
            .map_err(|_| RpcError::Timeout)??;
        Ok(Upload {
            client: self.clone(),
            id,
            send,
            recv,
        })
    }

    async fn send_request(
        &self,
        op: &str,
        args: &impl Serialize,
    ) -> Result<(Uuid, SendStream, RecvStream), RpcError> {
        let req = Request {
            id: Uuid::new_v4(),
            op: op.to_owned(),
            args: serde_json::to_value(args).map_err(RpcError::transport)?,
        };
        let (mut send, recv) = self.conn.open_bi().await.map_err(RpcError::transport)?;
        write_json(&mut send, &req)
            .await
            .map_err(RpcError::transport)?;
        Ok((req.id, send, recv))
    }

    /// A frame over the limit ends the connection (E.3.2).
    async fn read_response<D: DeserializeOwned>(
        &self,
        recv: &mut RecvStream,
        id: Uuid,
    ) -> Result<D, RpcError> {
        let res: Response = read_json(recv).await.map_err(|e| {
            if matches!(e, FrameError::TooLarge) {
                self.close();
            }
            RpcError::transport(e)
        })?;
        parse_response(res, id)
    }
}

/// A running upload (E.3.9).
pub struct Upload {
    client: RpcClient,
    id: Uuid,
    send: SendStream,
    recv: RecvStream,
}

impl Upload {
    /// For frames of another kind. The answer is not read.
    pub fn into_stream(self) -> SendStream {
        self.send
    }

    /// Sends one frame. Returns false when the other side wants no more: it has answered
    /// already, usually with an error, and `finish` returns that answer.
    pub async fn send(&mut self, frame: &[u8]) -> Result<bool, RpcError> {
        let run = write_bin(&mut self.send, frame);
        match tokio::time::timeout(Duration::from_millis(FRAME_WAIT_MS), run).await {
            Ok(Ok(())) => Ok(true),
            Ok(Err(FrameError::TooLarge)) => Err(RpcError::transport(FrameError::TooLarge)),
            Ok(Err(_)) => Ok(false),
            Err(_) => Err(RpcError::Timeout),
        }
    }

    /// Ends the upload and waits for the response, which may take a while.
    pub async fn finish<D: DeserializeOwned>(mut self, wait: Duration) -> Result<D, RpcError> {
        // Fails only when the other side has stopped the stream.
        let _ = self.send.finish();
        let run = self.client.read_response(&mut self.recv, self.id);
        tokio::time::timeout(wait, run)
            .await
            .map_err(|_| RpcError::Timeout)?
    }
}

fn parse_response<D: DeserializeOwned>(res: Response, id: Uuid) -> Result<D, RpcError> {
    if res.id != id {
        return Err(RpcError::Transport("response id does not match".into()));
    }
    if res.ok {
        let data = res.data.unwrap_or_else(|| Value::Object(Map::new()));
        return serde_json::from_value(data).map_err(RpcError::transport);
    }
    let err = res
        .err
        .ok_or_else(|| RpcError::Transport("error response without a body".into()))?;
    Err(RpcError::Remote {
        code: err.code,
        msg: short_text(&err.msg),
        extra: short_values(err.extra),
    })
}

/// The parameters of an error are shown to the person.
fn short_values(mut extra: Map<String, Value>) -> Map<String, Value> {
    for value in extra.values_mut() {
        if let Value::String(text) = value {
            *text = short_text(text);
        }
    }
    extra
}

/// Handshakes at the same time. A room has about forty computers.
const MAX_HANDSHAKES: usize = 64;
const HANDSHAKE_WAIT: Duration = Duration::from_secs(5);

/// Accepts connections until the endpoint is closed. Every connection runs in its own task.
pub async fn serve<F, Fut>(endpoint: Endpoint, alpns: &[&[u8]], on_conn: F)
where
    F: Fn(Connection, Vec<u8>) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    endpoint.set_alpns(alpns.iter().map(|a| a.to_vec()).collect());
    let places = Arc::new(Semaphore::new(MAX_HANDSHAKES));
    while let Some(incoming) = endpoint.accept().await {
        // Every handshake costs a signature, and the address of a packet is easily forged.
        let half = places.available_permits() < MAX_HANDSHAKES / 2;
        if half && !incoming.remote_addr_validated() {
            if let Err(e) = incoming.retry() {
                tracing::debug!("retry: {e}");
            }
            continue;
        }
        let Ok(place) = places.clone().try_acquire_owned() else {
            incoming.ignore();
            continue;
        };
        let on_conn = on_conn.clone();
        tokio::spawn(async move {
            // Dropping `incoming` or a failed handshake simply ends this attempt.
            let opened = tokio::time::timeout(HANDSHAKE_WAIT, incoming).await;
            drop(place);
            match opened {
                Ok(Ok(conn)) => {
                    let alpn = conn.alpn().to_vec();
                    on_conn(conn, alpn).await;
                }
                Ok(Err(e)) => tracing::debug!("incoming connection failed: {e:#}"),
                Err(_) => tracing::debug!("incoming handshake timed out"),
            }
        });
    }
}

/// Accepts the next stream and reads its request. After an error the caller closes the
/// connection: the peer either left or does not follow the protocol.
pub async fn next_request(
    conn: &Connection,
) -> Result<(Request, SendStream, RecvStream), FrameError> {
    let (send, mut recv) = conn
        .accept_bi()
        .await
        .map_err(|e| FrameError::Io(std::io::Error::other(e)))?;
    let req = read_request(&mut recv).await?;
    Ok((req, send, recv))
}

pub async fn read_request(recv: &mut RecvStream) -> Result<Request, FrameError> {
    let limit = Duration::from_millis(RPC_TIMEOUT_MS);
    tokio::time::timeout(limit, read_json(recv))
        .await
        .map_err(|_| FrameError::Io(std::io::ErrorKind::TimedOut.into()))?
}

pub async fn reply_ok(
    send: &mut SendStream,
    id: Uuid,
    data: &impl Serialize,
) -> Result<(), FrameError> {
    let res = Response {
        id,
        ok: true,
        data: Some(serde_json::to_value(data)?),
        err: None,
    };
    write_json(send, &res).await
}

pub async fn reply_err(
    send: &mut SendStream,
    id: Uuid,
    code: ErrCode,
    msg: &str,
) -> Result<(), FrameError> {
    reply_err_extra(send, id, code, msg, Map::new()).await
}

pub async fn reply_err_extra(
    send: &mut SendStream,
    id: Uuid,
    code: ErrCode,
    msg: &str,
    extra: Map<String, Value>,
) -> Result<(), FrameError> {
    let res = Response {
        id,
        ok: false,
        data: None,
        err: Some(ErrBody {
            code,
            msg: msg.to_owned(),
            extra,
        }),
    };
    write_json(send, &res).await
}

/// Finishes the stream and waits (at most one second) until the peer has read everything,
/// so that closing the connection afterwards does not lose the last reply.
pub async fn finish_and_flush(send: &mut SendStream) {
    if send.finish().is_ok() {
        let _ = tokio::time::timeout(Duration::from_secs(1), send.stopped()).await;
    }
}
