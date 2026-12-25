//! DNS setting of the computer: what is replaced, saved and asked (2.4).
mod common;

use common::{wait_for, FakePlatform, TestAgent};
use linor_agent::dns::system::guard_dns_apply;
use linor_core::consts::{
    COUNTERS_FILE, DNS_PORT, HEARTBEAT_FILE, STATE_DIR, TMP_DIR, UPSTREAM_DNS_FILE,
};
use linor_core::dnscfg::{needs_proxy, uses_proxy, Adapter};
use linor_core::time::now_ms;
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::{Duration, Instant};

const DHCP: Ipv4Addr = Ipv4Addr::new(10, 0, 0, 2);
const BY_HAND: Ipv4Addr = Ipv4Addr::new(8, 8, 4, 4);

fn adapter(index: u32) -> Adapter {
    Adapter {
        index,
        guid: format!("{{{index}}}"),
        name: format!("Ethernet {index}"),
        up: true,
        ..Adapter::default()
    }
}

fn json_file(path: &Path) -> Value {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

#[tokio::test]
async fn every_adapter_goes_through_the_proxy() {
    let a = TestAgent::start(true, 120_000).await;
    let dhcp = Adapter {
        dns_v4: vec![DHCP],
        dhcp_dns: vec![DHCP.into()],
        ..adapter(1)
    };
    let by_hand = Adapter {
        dns_v4: vec![BY_HAND],
        static_v4: vec![BY_HAND],
        ..adapter(2)
    };
    *a.platform.adapters.lock().unwrap() = vec![dhcp, by_hand];
    let state = a.dir.join(STATE_DIR);
    let saved = || json_file(&state.join(UPSTREAM_DNS_FILE));
    let done = || !a.platform.adapters.lock().unwrap().iter().any(needs_proxy);

    // The agent shows a sign of life, but without a policy it does not set the proxy.
    let heartbeat = a.dir.join(TMP_DIR).join(HEARTBEAT_FILE);
    wait_for("heartbeat", || heartbeat.exists()).await;
    let time: i64 = std::fs::read_to_string(&heartbeat)
        .unwrap()
        .parse()
        .unwrap();
    assert!(now_ms().abs_diff(time) < 60_000);
    assert!(!done() && saved().is_null());

    a.put_policy(1, json!({"guard": {"fail_mode": "open"}}))
        .await;
    wait_for("the adapters are not replaced", done).await;
    let server = |ip: Ipv4Addr| SocketAddr::new(IpAddr::from(ip), DNS_PORT);
    let servers = || a.app.dns.upstream.servers().to_vec();
    wait_for("servers", || servers() == [server(DHCP), server(BY_HAND)]).await;
    let file = saved();
    assert_eq!(
        file["adapters"],
        json!({
            "{1}": {"static_v4": [], "static_v6": [], "was_dhcp": true},
            "{2}": {"static_v4": ["8.8.4.4"], "static_v6": [], "was_dhcp": false}
        })
    );
    let counters = || json_file(&state.join(COUNTERS_FILE));
    assert_eq!(counters()["fail_mode"], "open");

    // An administrator changes the setting: it is replaced again and the new one is saved.
    let changed = Ipv4Addr::new(9, 9, 9, 9);
    a.platform.adapters.lock().unwrap()[0].dns_v4 = vec![changed];
    a.platform.adapters.lock().unwrap()[0].static_v4 = vec![changed];
    a.put_policy(2, json!({"guard": {"upstream": ["1.2.3.4"]}}))
        .await;
    wait_for("the change stays", done).await;
    wait_for("servers of the policy", || {
        servers() == [server(Ipv4Addr::new(1, 2, 3, 4))]
    })
    .await;
    assert_ne!(saved(), file);
    assert_eq!(saved()["adapters"]["{1}"]["static_v4"], json!(["9.9.9.9"]));
    assert_eq!(counters()["fail_mode"], "closed");
}

/// The computer was moved to a room without a policy: it must not stay without the internet.
#[tokio::test]
async fn without_a_policy_the_old_servers_come_back() {
    let a = TestAgent::start(true, 120_000).await;
    let file = a.dir.join(STATE_DIR).join(UPSTREAM_DNS_FILE);
    std::fs::write(&file, r#"{"adapters":{},"saved_ms":1}"#).unwrap();
    *a.platform.adapters.lock().unwrap() = vec![Adapter {
        dns_v4: vec![Ipv4Addr::LOCALHOST],
        static_v4: vec![Ipv4Addr::LOCALHOST],
        ..adapter(1)
    }];
    guard_dns_apply(&a.app).unwrap();
    assert!(!uses_proxy(&a.platform.adapters.lock().unwrap()[0]));
    assert!(!file.exists());
}

/// Another program has the port of the DNS server.
#[tokio::test]
async fn a_closed_server_opens_the_internet_only_when_allowed() {
    let a = TestAgent::start(true, 120_000).await;
    let stuck = || uses_proxy(&a.platform.adapters.lock().unwrap()[0]);
    a.put_policy(1, json!({"guard": {"fail_mode": "closed"}}))
        .await;
    wait_for("server", || !a.app.dns.listening.borrow().is_empty()).await;
    *a.platform.adapters.lock().unwrap() = vec![Adapter {
        dns_v4: vec![Ipv4Addr::LOCALHOST],
        static_v4: vec![Ipv4Addr::LOCALHOST],
        ..adapter(1)
    }];
    a.app.dns.listening.send_replace(Vec::new());
    let long_ago = Instant::now().checked_sub(Duration::from_secs(61)).unwrap();
    *a.app.dns.closed.lock().unwrap() = Some(long_ago);
    guard_dns_apply(&a.app).unwrap();
    assert!(stuck());
    assert_eq!(a.app.problems(), ["dns_closed"]);
    a.put_policy(2, json!({"guard": {"fail_mode": "open"}}))
        .await;
    wait_for("the internet stays closed", || !stuck()).await;
}

/// A program that took the port while the agent was not running would answer every query.
#[tokio::test]
async fn a_program_of_the_student_on_the_dns_port_is_ended() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = taken.local_addr().unwrap();
    let platform = FakePlatform {
        port_holder: Some(taken).into(),
        ..FakePlatform::default()
    };
    let a = TestAgent::start_on(true, 120_000, platform, json!({})).await;
    a.put_policy(1, json!({})).await;
    wait_for("server", || *a.app.dns.listening.borrow() == [addr]).await;
    let detail = json!({"exe": "dns-game.exe", "source": "dns_port"});
    assert!(a.events().contains(&("app_block".into(), detail)));
}
