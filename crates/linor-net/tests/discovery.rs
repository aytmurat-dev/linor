use linor_core::consts::DISCOVERY_REPLIES_PER_SEC;
use linor_core::crypto::{org_hash, KeyPair, Pk};
use linor_core::proto::{AgentState, Discovery, Here, Kept, Probe};
use linor_net::discovery::{DiscoveryClient, DiscoveryResponder, HereInfo};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tokio::sync::mpsc::Receiver;

fn loopback() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

async fn responder(state: AgentState, org_pk: Option<Pk>) -> DiscoveryResponder {
    let key = KeyPair::generate().unwrap();
    DiscoveryResponder::spawn(loopback(), move || HereInfo {
        key: key.clone(),
        lan_port: 47801,
        state,
        room_id: None,
        pc_name: "PC".into(),
        ver: "0.0.0".into(),
        kept: Kept::default(),
        org_pk: org_pk.clone(),
        lesson_of: Some("Karim".into()),
        asks_install: false,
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
        assert!(here.lesson_of.is_none_or(|name| name == "Karim"));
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
    // The second reply to the same cycle tells nothing new.
    client
        .probe_more(&org_hash(&org), r.local_addr())
        .await
        .unwrap();
    assert_eq!(count(&mut rx).await, 1);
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
    let socket = tokio::net::UdpSocket::bind(loopback()).await.unwrap();
    let probe = Discovery::Probe(Probe {
        v: 1,
        nonce: "0011223344556677".into(),
        org: "0011223344556677".into(),
    });
    let probe = serde_json::to_vec(&probe).unwrap();
    for _ in 0..20 {
        socket.send_to(&probe, r.local_addr()).await.unwrap();
    }
    let mut buf = [0u8; 1500];
    let mut replies = 0;
    let wait = Duration::from_millis(300);
    while let Ok(Ok(_)) = tokio::time::timeout(wait, socket.recv_from(&mut buf)).await {
        replies += 1;
    }
    assert_eq!(replies, DISCOVERY_REPLIES_PER_SEC);
}

/// A fake agent changes a good reply before it goes out. Returns whether it was taken.
async fn taken(change: impl Fn(&mut Here, &KeyPair)) -> bool {
    let socket = tokio::net::UdpSocket::bind(loopback()).await.unwrap();
    let (client, mut rx) = DiscoveryClient::bind(loopback()).await.unwrap();
    let addr = socket.local_addr().unwrap();
    client.probe("0011223344556677", &[addr]).await.unwrap();
    let mut buf = [0u8; 1500];
    let (len, from) = socket.recv_from(&mut buf).await.unwrap();
    let Ok(Discovery::Probe(probe)) = serde_json::from_slice(&buf[..len]) else {
        panic!("not a probe");
    };
    let key = KeyPair::generate().unwrap();
    let mut here = Here {
        v: 1,
        nonce: probe.nonce,
        agent_pk: key.public(),
        lan_port: 1,
        state: AgentState::Active,
        room_id: None,
        pc_name: "PC".into(),
        ver: "1".into(),
        kept: Kept::default(),
        ip: addr.ip(),
        sig: String::new(),
        lesson_of: None,
        asks_install: false,
    };
    here.sign(&key);
    change(&mut here, &key);
    let reply = serde_json::to_vec(&Discovery::Here(here)).unwrap();
    socket.send_to(&reply, from).await.unwrap();
    count(&mut rx).await == 1
}

#[tokio::test]
async fn forged_replies_are_dropped() {
    assert!(taken(|_, _| {}).await);
    // A nonce that nobody sent.
    assert!(
        !taken(|here, key| {
            here.nonce = "ffffffffffffffff".into();
            here.sign(key);
        })
        .await
    );
    // Somebody else's key.
    let victim = KeyPair::generate().unwrap().public();
    assert!(!taken(|here, _| here.agent_pk = victim.clone()).await);
    assert!(!taken(|here, _| here.sig.clear()).await);
    assert!(!taken(|here, _| here.lan_port = 2).await);
    // A real reply that another computer sends on.
    assert!(
        !taken(|here, key| {
            here.ip = "10.0.0.9".parse().unwrap();
            here.sign(key);
        })
        .await
    );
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
