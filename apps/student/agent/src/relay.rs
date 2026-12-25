//! A demonstration from outside the school: the teacher sends one stream to one computer of
//! the room, and that computer passes it on over the local network (6.6).

use crate::app::{lock, App};
use crate::commands::{check_caller, data, empty, parse, CmdError, Reply};
use crate::conn::ConnCtx;
use crate::demo::{PeerOut, PeerOutput};
use crate::ops::Via;
use linor_core::consts::{ALPN_PEER, PEER_SEARCH_MS, PORT_DISCOVERY};
use linor_core::crypto::{org_hash, Pk};
use linor_core::doc::{Role, SignedDoc};
use linor_core::permit::GrantCheck;
use linor_core::proto::{
    DemoArgs, ErrCode, PeerHelloArgs, RelayStartArgs, RelayStartData, Request,
};
use linor_net::discovery::DiscoveryClient;
use linor_net::endpoint::lan_addr;
use linor_net::iroh::endpoint::{Connection, ConnectionError, SendStream};
use linor_net::iroh::Endpoint;
use linor_net::rpc::{RpcClient, RpcError};
use linor_net::tiles::write_tile_frame;
use serde_json::Value;
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use uuid::Uuid;

const MAX_TARGETS: usize = 64;
const PROBE_EVERY: Duration = Duration::from_millis(1000);
const CONNECT_LIMIT: Duration = Duration::from_secs(5);
/// A computer that does not take a frame for this time is connected again.
const WRITE_LIMIT: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_secs(3);
const REPLACED: &[u8] = b"replaced";

struct Running {
    demo_id: Uuid,
    /// Dropped to stop the tasks of the targets.
    _stop: watch::Sender<()>,
}

#[derive(Default)]
pub struct Relay {
    endpoint: Mutex<Option<Endpoint>>,
    running: Mutex<Option<Running>>,
    /// The distributor that shows its stream on this computer.
    source: Mutex<Option<Connection>>,
}

impl Relay {
    pub(crate) fn set_endpoint(&self, endpoint: Endpoint) {
        *lock(&self.endpoint) = Some(endpoint);
    }

    /// Only one distributor at a time. The newest one wins: the teacher chooses another one
    /// when the old one is gone, and its connection may still look open here.
    pub(crate) fn accept(&self, conn: &Connection) {
        if let Some(old) = lock(&self.source).replace(conn.clone()) {
            old.close(1u32.into(), REPLACED);
        }
    }

    /// Stops the distribution of this demonstration, or any with `None`.
    pub(crate) fn stop(&self, demo_id: Option<Uuid>) {
        let mut running = lock(&self.running);
        if demo_id.is_none_or(|id| running.as_ref().is_some_and(|r| r.demo_id == id)) {
            *running = None;
        }
    }
}

/// `hello` of a distributor. It acts in the name of the lesson's owner from now on.
pub(crate) fn hello(app: &App, req: Request, peer: Pk, via: Via) -> Result<ConnCtx, CmdError> {
    let unauthorized = |msg: &str| CmdError::new(ErrCode::Unauthorized, msg);
    if req.op != "hello" || via != Via::Lan {
        return Err(unauthorized("hello expected"));
    }
    let args: PeerHelloArgs = parse(req.args)?;
    let room = app.room().ok_or_else(|| unauthorized("no room"))?;
    let mut inner = app.inner();
    let lesson = app.current_lesson(&mut inner);
    let check = GrantCheck {
        org_pk: &room.org_pk,
        owner_pk: lesson.as_ref().map(|l| &l.owner_pk),
        peer_pk: &peer,
        room_id: room.room_id,
        now_ms: app.clock.now_ms(),
        revoked: &app.revoked().revoked,
    };
    let (grant, serial) = check.run(&args.grant).map_err(unauthorized)?;
    let owner = lesson.ok_or_else(|| unauthorized("not_owner"))?;
    Ok(ConnCtx {
        peer_pk: owner.owner_pk.clone(),
        holder_name: owner.owner_name.clone(),
        roles: vec![Role::Teacher],
        serial,
        via,
        alpn: ALPN_PEER,
        not_after_ms: grant.not_after_ms,
        demo_id: Some(grant.demo_id),
        log_told: Arc::default(),
        thumbs: Arc::new(watch::Sender::new(Uuid::nil())),
    })
}

/// Asks the local network where the targets are, for `PEER_SEARCH_MS` at most.
async fn search(app: &App, org: &str, wanted: &[Pk]) -> HashMap<Pk, SocketAddr> {
    let mut found = HashMap::new();
    let any = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0).into();
    let (client, mut replies) = match DiscoveryClient::bind(any).await {
        Ok(client) => client,
        Err(e) => {
            tracing::error!("distributor, discovery: {e}");
            return found;
        }
    };
    let targets = app.probe_targets();
    let run = async {
        let mut every = tokio::time::interval(PROBE_EVERY);
        while found.len() < wanted.len() {
            tokio::select! {
                _ = every.tick() => {
                    if let Err(e) = client.probe(org, &targets).await {
                        tracing::error!("distributor, probe: {e}");
                    }
                }
                reply = replies.recv() => {
                    let Some((here, ip)) = reply else { return };
                    // Not trusted: the connection proves the key.
                    if wanted.contains(&here.agent_pk) {
                        found.insert(here.agent_pk, SocketAddr::new(ip, here.lan_port));
                    }
                }
            }
        }
    };
    let _ = timeout(Duration::from_millis(PEER_SEARCH_MS), run).await;
    found
}

impl App {
    fn probe_targets(&self) -> Vec<SocketAddr> {
        let all = [Ipv4Addr::BROADCAST]
            .into_iter()
            .chain(self.platform.broadcasts());
        let mut targets: Vec<SocketAddr> = all
            .map(|ip| SocketAddrV4::new(ip, PORT_DISCOVERY).into())
            .collect();
        targets.extend(&self.cfg.peers);
        targets
    }
}

/// The teacher has chosen another distributor for this computer.
fn is_replaced(rpc: &RpcClient) -> bool {
    let reason = rpc.connection().close_reason();
    matches!(reason, Some(ConnectionError::ApplicationClosed(c)) if c.reason == REPLACED)
}

/// One computer behind this one.
struct Target {
    app: Arc<App>,
    endpoint: Endpoint,
    pk: Pk,
    addr: SocketAddr,
    grant: SignedDoc,
}

impl Target {
    async fn connect(&self) -> Result<RpcClient, RpcError> {
        let addr = lan_addr(&self.pk, self.addr).map_err(RpcError::transport)?;
        let run = async {
            let rpc = RpcClient::connect(&self.endpoint, addr, ALPN_PEER).await?;
            let args = PeerHelloArgs {
                grant: self.grant.clone(),
            };
            rpc.call::<Value>("hello", &args).await?;
            Ok(rpc)
        };
        timeout(CONNECT_LIMIT, run)
            .await
            .map_err(|_| RpcError::Timeout)?
    }

    /// Repeats the demonstration of this computer until an error. A slow target loses
    /// frames in between, never its place: every one has its own `TileSender`.
    async fn repeat(&self, rpc: &RpcClient, demo_id: Uuid) -> Result<(), RpcError> {
        let mut output = PeerOutput::default();
        let mut changed = self.app.demo.watch();
        let mut frames: Option<SendStream> = None;
        loop {
            changed.borrow_and_update();
            while let Some(next) = output.next(&self.app.demo, demo_id) {
                match next {
                    PeerOut::Start(args) => {
                        rpc.call::<Value>("demo.start", &args).await?;
                        let args = DemoArgs { demo_id };
                        frames = Some(rpc.upload("demo.frames", &args).await?.into_stream());
                    }
                    PeerOut::Tiles(frame) => {
                        let Some(send) = &mut frames else { break };
                        let write = write_tile_frame(send, &frame);
                        timeout(WRITE_LIMIT, write)
                            .await
                            .map_err(|_| RpcError::Timeout)?
                            .map_err(RpcError::transport)?;
                    }
                    PeerOut::Stop(args) => {
                        frames = None;
                        rpc.call::<Value>("demo.stop", &args).await?;
                    }
                }
            }
            tokio::select! {
                // The sender lives in `app`, so this cannot fail.
                _ = changed.changed() => {}
                e = rpc.connection().closed() => return Err(RpcError::transport(e)),
            }
        }
    }

    /// Works until the distribution stops; a lost computer is connected again.
    async fn run(self, first: RpcClient, demo_id: Uuid, mut stop: watch::Receiver<()>) {
        let mut rpc = Some(first);
        let work = async {
            loop {
                let connected = match rpc.take() {
                    Some(rpc) => Ok(rpc),
                    None => self.connect().await,
                };
                let result = match connected {
                    Ok(new) => self.repeat(rpc.insert(new), demo_id).await,
                    Err(e) => Err(e),
                };
                if let Err(e) = result {
                    tracing::warn!(target = %self.pk, "distributor: {e}");
                }
                if let Some(rpc) = rpc.take() {
                    let replaced = is_replaced(&rpc);
                    rpc.close();
                    if replaced {
                        return;
                    }
                }
                sleep(RETRY).await;
            }
        };
        tokio::select! {
            // Only a drop of the sender ends this wait.
            _ = stop.changed() => {}
            () = work => {}
        }
        if let Some(rpc) = rpc {
            let _ = timeout(RETRY, rpc.call::<Value>("demo.stop", &DemoArgs { demo_id })).await;
            rpc.close();
        }
    }
}

pub async fn start(app: &Arc<App>, ctx: &ConnCtx, args: Value) -> Reply {
    const OP: &str = "relay.start";
    let args: RelayStartArgs = parse(args)?;
    let bad = |msg: &str| CmdError::new(ErrCode::BadRequest, msg);
    let me = app.agent_pk();
    if args.targets.len() > MAX_TARGETS || args.targets.contains(&me) {
        return Err(bad("targets"));
    }
    let room = crate::policy::room(app)?;
    let endpoint = lock(&app.relay.endpoint).clone();
    let endpoint = endpoint.ok_or_else(|| CmdError::internal("no LAN endpoint"))?;
    // The old one must not send its frames while the new one is being built.
    app.relay.stop(None);

    let found = search(app, &org_hash(&room.org_pk), &args.targets).await;
    let mut attempts = JoinSet::new();
    for (pk, addr) in found {
        let target = Target {
            app: app.clone(),
            endpoint: endpoint.clone(),
            pk,
            addr,
            grant: args.grant.clone(),
        };
        attempts.spawn(async move { target.connect().await.map(|rpc| (target, rpc)) });
    }
    let mut ready = Vec::new();
    while let Some(attempt) = attempts.join_next().await {
        match attempt {
            Ok(Ok(target)) => ready.push(target),
            Ok(Err(e)) => tracing::warn!("distributor: {e}"),
            Err(e) => tracing::error!("distributor: {e}"),
        }
    }
    let mut result = RelayStartData::default();
    for pk in args.targets {
        let connected = ready.iter().any(|(t, _)| t.pk == pk);
        let list = match connected {
            true => &mut result.connected,
            false => &mut result.failed,
        };
        list.push(pk);
    }

    // The lesson may have ended during the search.
    check_caller(app, ctx, OP)?;
    let (stop, stopped) = watch::channel(());
    *lock(&app.relay.running) = Some(Running {
        demo_id: args.demo_id,
        _stop: stop,
    });
    tracing::info!(
        connected = result.connected.len(),
        failed = result.failed.len(),
        "distributor"
    );
    for (target, rpc) in ready {
        tokio::spawn(target.run(rpc, args.demo_id, stopped.clone()));
    }
    data(&result)
}

pub fn stop(app: &App, ctx: &ConnCtx, args: Value) -> Reply {
    check_caller(app, ctx, "relay.stop")?;
    let args: DemoArgs = parse(args)?;
    app.relay.stop(Some(args.demo_id));
    empty()
}
