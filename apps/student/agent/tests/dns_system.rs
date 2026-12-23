//! DNS setting of the computer: what is replaced, saved and asked (2.4).
mod common;

use common::{ok, TestAgent};
use linor_core::consts::{
    COUNTERS_FILE, DNS_PORT, HEARTBEAT_FILE, STATE_DIR, TMP_DIR, UPSTREAM_DNS_FILE,
};
use linor_core::dnscfg::{needs_proxy, Adapter};
use linor_core::doc::{sign_doc, DocKind, Role::Admin};
use linor_core::time::now_ms;
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::time::Duration;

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

async fn wait_for(what: &str, ready: impl Fn() -> bool) {
    for _ in 0..200 {
        if ready() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("{what}");
}

fn json_file(path: &Path) -> Value {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

async fn put_policy(a: &TestAgent, serial: u64, guard: Value) {
    let payload = json!({
        "serial": serial, "room_id": a.room.room_id, "issued_ms": now_ms(), "guard": guard
    });
    let doc = sign_doc(DocKind::PolicyBase, &payload, &a.org, None).unwrap();
    let t = a.teacher("A", &[Admin]).await;
    ok(&a.admin(&t).await, "policy.put", json!({ "doc": doc })).await;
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

    // The agent shows a sign of life, but without a policy it does not touch the setting.
    let heartbeat = a.dir.join(TMP_DIR).join(HEARTBEAT_FILE);
    wait_for("heartbeat", || heartbeat.exists()).await;
    let time: i64 = std::fs::read_to_string(&heartbeat)
        .unwrap()
        .parse()
        .unwrap();
    assert!(now_ms().abs_diff(time) < 60_000);
    assert!(!done() && saved().is_null());

    put_policy(&a, 1, json!({"fail_mode": "open"})).await;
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

    // Someone changes the setting: it is replaced again and the first original stays.
    let changed = Ipv4Addr::new(9, 9, 9, 9);
    a.platform.adapters.lock().unwrap()[0].dns_v4 = vec![changed];
    a.platform.adapters.lock().unwrap()[0].static_v4 = vec![changed];
    put_policy(&a, 2, json!({"upstream": ["1.2.3.4"]})).await;
    wait_for("the change stays", done).await;
    wait_for("servers of the policy", || {
        servers() == [server(Ipv4Addr::new(1, 2, 3, 4))]
    })
    .await;
    assert_eq!(saved(), file);
    assert_eq!(counters()["fail_mode"], "closed");
}
