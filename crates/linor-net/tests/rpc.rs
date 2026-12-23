//! RPC over two real endpoints on loopback.

use iroh::endpoint::Connection;
use linor_core::consts::{ALPN_SESSION, MAX_JSON_FRAME};
use linor_core::crypto::KeyPair;
use linor_core::proto::ErrCode;
use linor_net::endpoint::{bind_endpoint, lan_addr, peer_pk};
use linor_net::frame::{read_json, write_json};
use linor_net::iroh;
use linor_net::rpc::{next_request, reply_err, reply_ok, serve, RpcClient, RpcError};
use serde_json::{json, Value};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

const LOOPBACK: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);

async fn echo(conn: Connection, _alpn: Vec<u8>) {
    let peer = peer_pk(&conn);
    while let Ok((req, mut send, _recv)) = next_request(&conn).await {
        match req.op.as_str() {
            "echo" => reply_ok(&mut send, req.id, &req.args).await.unwrap(),
            "peer" => reply_ok(&mut send, req.id, &peer).await.unwrap(),
            "stream" => {
                reply_ok(&mut send, req.id, &json!({})).await.unwrap();
                write_json(&mut send, &json!({"ev": "x"})).await.unwrap();
            }
            "huge" => {
                let len = u32::try_from(MAX_JSON_FRAME + 1).unwrap();
                send.write_all(&len.to_be_bytes()).await.unwrap();
            }
            "silent" => {
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    drop(send);
                });
            }
            _ => reply_err(&mut send, req.id, ErrCode::Unsupported, "unknown op")
                .await
                .unwrap(),
        }
    }
    conn.close(1u32.into(), b"bad frame");
}

async fn setup() -> (iroh::Endpoint, iroh::Endpoint, RpcClient, KeyPair) {
    let server_key = KeyPair::generate().unwrap();
    let client_key = KeyPair::generate().unwrap();
    let server = bind_endpoint(&server_key.seed(), LOOPBACK).await.unwrap();
    let client = bind_endpoint(&client_key.seed(), LOOPBACK).await.unwrap();
    tokio::spawn(serve(server.clone(), &[ALPN_SESSION], echo));
    let addr = lan_addr(&server_key.public(), server.bound_sockets()[0]).unwrap();
    let rpc = RpcClient::connect(&client, addr, ALPN_SESSION)
        .await
        .unwrap();
    (server, client, rpc, client_key)
}

#[tokio::test]
async fn request_response_and_errors() {
    let (_server, _client, rpc, key) = setup().await;
    let data: Value = rpc.call("echo", &json!({"n": 7})).await.unwrap();
    assert_eq!(data, json!({"n": 7}));
    // The iroh endpoint id equals the Ed25519 public key (B.6).
    let peer: String = rpc.call("peer", &json!({})).await.unwrap();
    assert_eq!(peer, key.public().as_str());

    let err = rpc.call::<Value>("nope", &json!({})).await.unwrap_err();
    assert_eq!(err.remote_code(), Some(ErrCode::Unsupported));

    let (_, _send, mut recv) = rpc
        .open_stream::<Value>("stream", &json!({}))
        .await
        .unwrap();
    assert_eq!(read_json::<_, Value>(&mut recv).await.unwrap()["ev"], "x");

    let quick = rpc.clone().with_timeout(Duration::from_millis(200));
    let err = quick.call::<Value>("silent", &json!({})).await.unwrap_err();
    assert!(matches!(err, RpcError::Timeout), "{err}");
}

#[tokio::test]
async fn oversized_frame_closes_the_connection() {
    let (_server, _client, rpc, _) = setup().await;
    let (mut send, _recv) = rpc.connection().open_bi().await.unwrap();
    let len = u32::try_from(MAX_JSON_FRAME + 1).unwrap();
    send.write_all(&len.to_be_bytes()).await.unwrap();
    send.flush().await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), rpc.connection().closed())
        .await
        .expect("connection must be closed");
    assert!(rpc.call::<Value>("echo", &json!({})).await.is_err());
}

#[tokio::test]
async fn oversized_response_closes_the_connection() {
    let (_server, _client, rpc, _) = setup().await;
    assert!(rpc.call::<Value>("huge", &json!({})).await.is_err());
    assert!(rpc.connection().close_reason().is_some());
}

#[tokio::test]
async fn unidirectional_streams_are_refused() {
    let (_server, _client, rpc, _) = setup().await;
    let open = rpc.connection().open_uni();
    assert!(tokio::time::timeout(Duration::from_millis(300), open)
        .await
        .is_err());
}

#[tokio::test]
async fn wrong_peer_key_is_rejected() {
    let server_key = KeyPair::generate().unwrap();
    let server = bind_endpoint(&server_key.seed(), LOOPBACK).await.unwrap();
    let client = bind_endpoint(&KeyPair::generate().unwrap().seed(), LOOPBACK)
        .await
        .unwrap();
    tokio::spawn(serve(server.clone(), &[ALPN_SESSION], echo));
    let other = KeyPair::generate().unwrap().public();
    let addr = lan_addr(&other, server.bound_sockets()[0]).unwrap();
    assert!(RpcClient::connect(&client, addr, ALPN_SESSION)
        .await
        .is_err());
}
