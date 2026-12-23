use linor_core::consts::DISCOVERY_REPLIES_PER_SEC;
use linor_core::crypto::{org_hash, KeyPair, Pk};
use linor_core::proto::{AgentState, Here};
use linor_net::discovery::{DiscoveryClient, DiscoveryResponder, HereInfo};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tokio::sync::mpsc::Receiver;

fn loopback() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

async fn responder(state: AgentState, org_pk: Option<Pk>) -> DiscoveryResponder {
    let agent_pk = KeyPair::generate().unwrap().public();
    DiscoveryResponder::spawn(loopback(), move || HereInfo {
        agent_pk: agent_pk.clone(),
        lan_port: 47801,
        state,
        room_id: None,
        pc_name: "PC".into(),
        ver: "0.0.0".into(),
        org_pk: org_pk.clone(),
    })
    .await
    .unwrap()
}

async fn count(rx: &mut Receiver<(Here, IpAddr)>) -> usize {
    let mut n = 0;
    while let Ok(Some((here, ip))) =
        tokio::time::timeout(Duration::from_millis(300), rx.recv()).await
    {
        assert_eq!(here.pc_name, "PC");
        assert!(ip.is_loopback());
        n += 1;
    }
    n
}

#[tokio::test]
async fn answers_only_its_organization() {
    let org = KeyPair::generate().unwrap().public();
    let other = KeyPair::generate().unwrap().public();
    let r = responder(AgentState::Active, Some(org.clone())).await;
    let (client, mut rx) = DiscoveryClient::bind(loopback()).await.unwrap();
    client
        .probe(&org_hash(&other), &[r.local_addr()])
        .await
        .unwrap();
    assert_eq!(count(&mut rx).await, 0);
    client
        .probe(&org_hash(&org), &[r.local_addr()])
        .await
        .unwrap();
    client
        .probe_more(&org_hash(&org), r.local_addr())
        .await
        .unwrap();
    assert_eq!(count(&mut rx).await, 2);
}

#[tokio::test]
async fn unpaired_answers_everyone() {
    let r = responder(AgentState::Unpaired, None).await;
    let (client, mut rx) = DiscoveryClient::bind(loopback()).await.unwrap();
    client
        .probe("0011223344556677", &[r.local_addr()])
        .await
        .unwrap();
    assert_eq!(count(&mut rx).await, 1);
}

#[tokio::test]
async fn at_most_five_replies_per_second() {
    let r = responder(AgentState::Unpaired, None).await;
    let (client, mut rx) = DiscoveryClient::bind(loopback()).await.unwrap();
    client
        .probe("0011223344556677", &vec![r.local_addr(); 20])
        .await
        .unwrap();
    assert_eq!(count(&mut rx).await, DISCOVERY_REPLIES_PER_SEC);
}

#[tokio::test]
async fn reply_with_an_old_nonce_is_dropped() {
    // A fake agent that answers with a nonce nobody sent.
    let socket = tokio::net::UdpSocket::bind(loopback()).await.unwrap();
    let addr = socket.local_addr().unwrap();
    let pk = KeyPair::generate().unwrap().public();
    let (client, mut rx) = DiscoveryClient::bind(loopback()).await.unwrap();
    client.probe("0011223344556677", &[addr]).await.unwrap();
    let mut buf = [0u8; 1500];
    let (_, from) = socket.recv_from(&mut buf).await.unwrap();
    let reply = format!(
        r#"{{"t":"linor-here","v":1,"nonce":"ffffffffffffffff","agent_pk":"{pk}","lan_port":1,"state":"active","room_id":null,"pc_name":"PC","ver":"1"}}"#
    );
    socket.send_to(reply.as_bytes(), from).await.unwrap();
    assert_eq!(count(&mut rx).await, 0);
}

#[tokio::test]
async fn oversized_datagrams_do_not_delay_probes() {
    let r = responder(AgentState::Unpaired, None).await;
    let (client, mut rx) = DiscoveryClient::bind(loopback()).await.unwrap();
    let noise = tokio::net::UdpSocket::bind(loopback()).await.unwrap();
    // Together less than the 64 KiB that Windows keeps for a socket, so nothing is dropped.
    for _ in 0..40 {
        noise.send_to(&[b'x'; 1300], r.local_addr()).await.unwrap();
    }
    let sent = std::time::Instant::now();
    client
        .probe("0011223344556677", &[r.local_addr()])
        .await
        .unwrap();
    let reply = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await;
    assert!(reply.unwrap().is_some());
    // A pause after each of them would take at least 800 ms.
    assert!(sent.elapsed() < Duration::from_millis(500));
}
