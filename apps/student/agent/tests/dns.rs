//! DNS answers in the order of F.4 and the server around them (2.3).

use hickory_proto::op::{Message, MessageType, OpCode, Query, ResponseCode};
use hickory_proto::rr::rdata::{A, AAAA, CNAME};
use hickory_proto::rr::{DNSClass, Name, RData, Record, RecordType};
use linor_agent::dns::handler::{Handler, Rules};
use linor_agent::dns::server::Listeners;
use linor_agent::dns::stats::Stats;
use linor_agent::dns::upstream::{read_frame, write_frame, Resolver, Upstream};
use linor_core::policy::{Action, BasePolicy, Decision, Engine};
use serde_json::{json, Value};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use uuid::Uuid;

const LOOPBACK: (Ipv4Addr, u16) = (Ipv4Addr::LOCALHOST, 0);
const REAL: Ipv4Addr = Ipv4Addr::new(93, 184, 216, 34);

fn engine(guard: Value) -> Arc<Engine> {
    let base: BasePolicy = serde_json::from_value(json!({
        "serial": 1, "room_id": Uuid::nil(), "issued_ms": 0, "guard": guard
    }))
    .unwrap();
    Arc::new(Engine::build(&base, None, None))
}

struct TestRules {
    engine: Mutex<Arc<Engine>>,
    stats: Stats,
    seen: Mutex<Vec<(String, Action)>>,
}

impl Rules for TestRules {
    fn engine(&self) -> Option<Arc<Engine>> {
        Some(self.engine.lock().unwrap().clone())
    }
    fn stats(&self) -> &Stats {
        &self.stats
    }
    fn seen(&self, host: &str, decision: &Decision) {
        let entry = (host.to_owned(), decision.action);
        self.seen.lock().unwrap().push(entry);
    }
}

/// Answers every address query with an alias and one address that lives for an hour.
#[derive(Default)]
struct FakeUpstream {
    asked: Mutex<Vec<(String, RecordType, bool)>>,
    dead: AtomicBool,
}

fn real_answer(packet: &[u8]) -> Vec<u8> {
    let request = Message::from_vec(packet).unwrap();
    let mut response = Message::response(request.metadata.id, request.metadata.op_code);
    response.metadata.authentic_data = true;
    response.queries.clone_from(&request.queries);
    if let [query] = request.queries.as_slice() {
        let alias = Name::from_ascii("edge.example.net.").unwrap();
        let data = match query.query_type {
            RecordType::A => Some(RData::A(A(REAL))),
            RecordType::AAAA => Some(RData::AAAA(AAAA(Ipv6Addr::LOCALHOST))),
            _ => None,
        };
        if let Some(data) = data {
            let cname = RData::CNAME(CNAME(alias.clone()));
            response.add_answer(Record::from_rdata(query.name.clone(), 30, cname));
            response.add_answer(Record::from_rdata(alias, 3600, data));
        }
    }
    response.to_vec().unwrap()
}

impl Resolver for FakeUpstream {
    async fn query(&self, packet: &[u8], tcp: bool) -> Option<Vec<u8>> {
        if self.dead.load(Ordering::SeqCst) {
            return None;
        }
        let request = Message::from_vec(packet).unwrap();
        for query in &request.queries {
            let entry = (query.name.to_ascii(), query.query_type, tcp);
            self.asked.lock().unwrap().push(entry);
        }
        Some(real_answer(packet))
    }
}

struct Fx {
    rules: Arc<TestRules>,
    upstream: Arc<FakeUpstream>,
    handler: Arc<Handler<TestRules, FakeUpstream>>,
}

impl Fx {
    fn new(guard: Value) -> Self {
        let rules = Arc::new(TestRules {
            engine: Mutex::new(engine(guard)),
            stats: Stats::default(),
            seen: Mutex::default(),
        });
        let upstream = Arc::new(FakeUpstream::default());
        Self {
            handler: Arc::new(Handler::new(rules.clone(), upstream.clone())),
            rules,
            upstream,
        }
    }

    async fn ask(&self, name: &str, kind: RecordType) -> Message {
        let reply = self.handler.handle(&packet(name, kind), false).await;
        Message::from_vec(&reply.unwrap()).unwrap()
    }

    fn asked(&self) -> usize {
        self.upstream.asked.lock().unwrap().len()
    }

    fn seen(&self) -> Vec<(String, Action)> {
        self.rules.seen.lock().unwrap().clone()
    }
}

fn question(name: &str, kind: RecordType) -> Message {
    let mut message = Message::new(0x1234, MessageType::Query, OpCode::Query);
    message.metadata.recursion_desired = true;
    message.add_query(Query::query(Name::from_ascii(name).unwrap(), kind));
    message
}

fn packet(name: &str, kind: RecordType) -> Vec<u8> {
    question(name, kind).to_vec().unwrap()
}

fn data(message: &Message) -> Vec<RData> {
    message.answers.iter().map(|r| r.data.clone()).collect()
}

#[tokio::test]
async fn block_answers() {
    let fx = Fx::new(json!({"block": ["example.com"]}));
    let a = fx.ask("WWW.Example.com.", RecordType::A).await;
    assert_eq!(a.metadata.id, 0x1234);
    assert_eq!(a.metadata.message_type, MessageType::Response);
    assert!(a.metadata.recursion_desired && a.metadata.recursion_available);
    assert_eq!(a.metadata.response_code, ResponseCode::NoError);
    assert_eq!(data(&a), [RData::A(A(Ipv4Addr::UNSPECIFIED))]);
    assert_eq!(a.answers[0].ttl, 10);
    assert_eq!(a.queries.len(), 1);
    let aaaa = fx.ask("example.com.", RecordType::AAAA).await;
    assert_eq!(data(&aaaa), [RData::AAAA(AAAA(Ipv6Addr::UNSPECIFIED))]);
    for kind in [RecordType::HTTPS, RecordType::TXT, RecordType::MX] {
        let other = fx.ask("example.com.", kind).await;
        assert_eq!(other.metadata.response_code, ResponseCode::NoError);
        assert!(other.answers.is_empty(), "{kind}");
    }
    assert_eq!(fx.asked(), 0);
    assert_eq!(fx.rules.stats.blocked_total.load(Ordering::SeqCst), 5);
    assert_eq!(fx.seen()[0], ("www.example.com".to_owned(), Action::Block));
}

#[tokio::test]
async fn canary_does_not_exist() {
    let fx = Fx::new(json!({}));
    for kind in [RecordType::A, RecordType::AAAA] {
        let reply = fx.ask("use-application-dns.net.", kind).await;
        assert_eq!(reply.metadata.response_code, ResponseCode::NXDomain);
    }
    assert_eq!(fx.asked(), 0);
}

#[tokio::test]
async fn local_names_pass_without_the_policy() {
    let fx = Fx::new(json!({"mode": "allowlist"}));
    let names = [
        "printer.",
        "localhost.",
        "server.local.",
        "nas.lan.",
        "a.home.arpa.",
        "1.0.168.192.in-addr.arpa.",
        "1.ip6.arpa.",
    ];
    for name in names {
        let reply = fx.ask(name, RecordType::A).await;
        assert_eq!(reply.answers.len(), 2, "{name}");
    }
    assert_eq!(fx.asked(), names.len());
    assert!(fx.seen().is_empty());
    // A name that only looks local.
    let reply = fx.ask("notlocal.example.", RecordType::A).await;
    assert_eq!(data(&reply), [RData::A(A(Ipv4Addr::UNSPECIFIED))]);
}

#[tokio::test]
async fn upstream_answer_is_kept_with_lower_lifetimes() {
    let fx = Fx::new(json!({}));
    let request = packet("Example.com.", RecordType::A);
    let reply = fx.handler.handle(&request, false).await.unwrap();
    let mut expected = Message::from_vec(&real_answer(&request)).unwrap();
    expected.answers[1].ttl = 60;
    assert_eq!(Message::from_vec(&reply).unwrap(), expected);
    assert_eq!(reply.len(), real_answer(&request).len());
    assert_eq!(fx.seen(), [("example.com".to_owned(), Action::Allow)]);
}

#[tokio::test]
async fn safe_search_answers_under_the_asked_name() {
    let fx = Fx::new(json!({"youtube": "strict"}));
    for (host, target) in [
        ("www.google.com.", "forcesafesearch.google.com."),
        ("duckduckgo.com.", "safe.duckduckgo.com."),
        ("m.youtube.com.", "restrict.youtube.com."),
    ] {
        let reply = fx.ask(host, RecordType::A).await;
        assert_eq!(data(&reply), [RData::A(A(REAL))], "{host}");
        assert_eq!(reply.answers[0].name.to_ascii(), host);
        assert_eq!(reply.answers[0].ttl, 60);
        let asked = fx.upstream.asked.lock().unwrap().last().unwrap().clone();
        assert_eq!(asked, (target.to_owned(), RecordType::A, false));
    }
    // The second time comes from memory, for another name of the same engine as well.
    let before = fx.asked();
    fx.ask("google.co.uz.", RecordType::A).await;
    assert_eq!(fx.asked(), before);
    fx.ask("google.co.uz.", RecordType::AAAA).await;
    assert_eq!(fx.asked(), before + 1);

    for kind in [RecordType::HTTPS, RecordType::SVCB] {
        let reply = fx.ask("www.google.com.", kind).await;
        assert_eq!(reply.metadata.response_code, ResponseCode::NoError);
        assert!(reply.answers.is_empty());
    }
    assert_eq!(fx.asked(), before + 1);
    fx.ask("www.google.com.", RecordType::MX).await;
    assert_eq!(fx.asked(), before + 2);
}

#[tokio::test]
async fn a_blocked_search_engine_stays_blocked() {
    let fx = Fx::new(json!({"block": ["bing.com"]}));
    let reply = fx.ask("www.bing.com.", RecordType::A).await;
    assert_eq!(data(&reply), [RData::A(A(Ipv4Addr::UNSPECIFIED))]);
}

#[tokio::test]
async fn unusual_queries_are_refused_and_garbage_gets_no_answer() {
    let fx = Fx::new(json!({"block": ["example.com"]}));
    let mut chaos = question("example.com.", RecordType::A);
    chaos.queries[0].query_class = DNSClass::CH;
    let mut two = question("example.com.", RecordType::A);
    two.add_query(chaos.queries[0].clone());
    for message in [chaos, two] {
        let reply = fx.handler.handle(&message.to_vec().unwrap(), false).await;
        let reply = Message::from_vec(&reply.unwrap()).unwrap();
        assert_eq!(reply.metadata.response_code, ResponseCode::NotImp);
    }
    assert_eq!(fx.asked(), 0);
    let response = real_answer(&packet("example.com.", RecordType::A));
    for garbage in [&b""[..], &[0; 5], &[0xFF; 40], &response] {
        assert!(fx.handler.handle(garbage, false).await.is_none());
    }
}

#[tokio::test]
async fn no_upstream_is_a_server_failure() {
    let fx = Fx::new(json!({}));
    fx.upstream.dead.store(true, Ordering::SeqCst);
    for host in ["example.com.", "www.google.com."] {
        let reply = fx.ask(host, RecordType::A).await;
        assert_eq!(reply.metadata.response_code, ResponseCode::ServFail);
        assert_eq!(reply.metadata.id, 0x1234);
    }
    assert_eq!(fx.rules.stats.upstream_fail_total.load(Ordering::SeqCst), 2);
    // A failure is not remembered.
    fx.upstream.dead.store(false, Ordering::SeqCst);
    let reply = fx.ask("www.google.com.", RecordType::A).await;
    assert_eq!(reply.answers.len(), 1);
}

async fn ask_udp(server: SocketAddr, packet: &[u8]) -> Message {
    let socket = UdpSocket::bind(LOOPBACK).await.unwrap();
    socket.send_to(packet, server).await.unwrap();
    let mut buf = [0; 4096];
    let received = tokio::time::timeout(Duration::from_secs(5), socket.recv(&mut buf));
    let len = received.await.expect("no answer").unwrap();
    Message::from_vec(&buf[..len]).unwrap()
}

#[tokio::test]
async fn server_answers_over_udp_and_tcp() {
    let fx = Fx::new(json!({"block": ["example.com"]}));
    let addr = SocketAddr::from(LOOPBACK);
    let listeners = Listeners::open(&[addr], fx.handler.clone()).await.unwrap();
    let server = listeners.addrs[0];
    let (blocked, open) = (
        packet("example.com.", RecordType::A),
        packet("example.org.", RecordType::A),
    );
    // Garbage does not stop the server.
    let socket = UdpSocket::bind(LOOPBACK).await.unwrap();
    socket.send_to(b"garbage", server).await.unwrap();
    drop(socket);
    let reply = ask_udp(server, &blocked).await;
    assert_eq!(data(&reply), [RData::A(A(Ipv4Addr::UNSPECIFIED))]);
    assert_eq!(ask_udp(server, &open).await.answers.len(), 2);

    let mut stream = TcpStream::connect(server).await.unwrap();
    for (request, answers) in [(&blocked, 1), (&open, 2)] {
        write_frame(&mut stream, request).await.unwrap();
        let reply = read_frame(&mut stream).await.unwrap();
        assert_eq!(Message::from_vec(&reply).unwrap().answers.len(), answers);
    }
    // The query that came over TCP goes on over TCP.
    let asked = fx.upstream.asked.lock().unwrap().clone();
    assert_eq!(asked.iter().map(|a| a.2).collect::<Vec<_>>(), [false, true]);
    write_frame(&mut stream, b"garbage").await.unwrap();
    assert!(read_frame(&mut stream).await.is_err());

    // The port is free again after the server is dropped.
    assert!(Listeners::open(&[server], fx.handler.clone())
        .await
        .is_err());
    drop((listeners, stream));
    tokio::time::sleep(Duration::from_millis(100)).await;
    UdpSocket::bind(server).await.unwrap();
}

/// A DNS server that sends an answer with a wrong id before the right one.
async fn real_server() -> SocketAddr {
    // Windows may keep the port of one protocol from the other.
    let (tcp, udp) = loop {
        let tcp = TcpListener::bind(LOOPBACK).await.unwrap();
        if let Ok(udp) = UdpSocket::bind(tcp.local_addr().unwrap()).await {
            break (tcp, udp);
        }
    };
    let addr = tcp.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0; 4096];
        loop {
            let (len, from) = udp.recv_from(&mut buf).await.unwrap();
            let mut answer = real_answer(&buf[..len]);
            answer[0] ^= 0xFF;
            udp.send_to(&answer, from).await.unwrap();
            answer[0] ^= 0xFF;
            // The right id, but another question.
            let mut other = Message::from_vec(&answer).unwrap();
            other.queries = question("evil.example.", RecordType::A).queries;
            udp.send_to(&other.to_vec().unwrap(), from).await.unwrap();
            udp.send_to(&answer, from).await.unwrap();
        }
    });
    tokio::spawn(async move {
        loop {
            let (mut stream, _) = tcp.accept().await.unwrap();
            tokio::spawn(async move {
                let request = read_frame(&mut stream).await.unwrap();
                write_frame(&mut stream, &real_answer(&request))
                    .await
                    .unwrap();
                let _ = read_frame(&mut stream).await;
            });
        }
    });
    addr
}

/// A DNS server that answers every query with a failure.
async fn broken_server() -> SocketAddr {
    let udp = UdpSocket::bind(LOOPBACK).await.unwrap();
    let addr = udp.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0; 4096];
        loop {
            let (len, from) = udp.recv_from(&mut buf).await.unwrap();
            let mut answer = Message::from_vec(&buf[..len]).unwrap();
            answer.metadata.message_type = MessageType::Response;
            answer.metadata.response_code = ResponseCode::ServFail;
            udp.send_to(&answer.to_vec().unwrap(), from).await.unwrap();
        }
    });
    addr
}

#[tokio::test]
async fn upstream_asks_the_server_that_works() {
    let server = real_server().await;
    let silent = UdpSocket::bind(LOOPBACK).await.unwrap();
    let request = packet("example.com.", RecordType::A);

    let upstream = Arc::new(Upstream::new([server]));
    let many: Vec<_> = (0..64)
        .map(|_| {
            let (upstream, request) = (upstream.clone(), request.clone());
            tokio::spawn(async move { upstream.ask(&request, false).await })
        })
        .collect();
    for task in many {
        assert_eq!(task.await.unwrap(), Some(real_answer(&request)));
    }
    // Many connections, one after another.
    for i in 0..40 {
        let answer = upstream.ask(&request, true).await;
        assert_eq!(answer, Some(real_answer(&request)), "{i}");
    }

    // The next server is asked when the first one is silent.
    let start = std::time::Instant::now();
    upstream.set_servers(vec![silent.local_addr().unwrap(), server]);
    assert!(upstream.ask(&request, false).await.is_some());
    assert!(start.elapsed() >= Duration::from_secs(2));
    // The next queries do not wait for the silent one.
    let start = std::time::Instant::now();
    assert!(upstream.ask(&request, false).await.is_some());
    assert!(start.elapsed() < Duration::from_secs(1));

    // A failure of one server is not the answer while another one can help.
    let broken = broken_server().await;
    upstream.set_servers(vec![broken, server]);
    let answer = upstream.ask(&request, false).await;
    assert_eq!(answer, Some(real_answer(&request)));
    upstream.set_servers(vec![broken]);
    let answer = upstream.ask(&request, false).await.unwrap();
    let code = Message::from_vec(&answer).unwrap().metadata.response_code;
    assert_eq!(code, ResponseCode::ServFail);
    upstream.set_servers(vec![]);
    assert!(upstream.ask(&request, false).await.is_none());
}
