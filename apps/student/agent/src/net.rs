//! The endpoint for the internet (6.2). It exists only while the room document names a relay.

use crate::app::App;
use crate::conn::{handle, Connections};
use crate::ops::Via;
use crate::run::{backoff, BIND_RETRY_MAX};
use linor_core::consts::{ALPN_SESSION, PORT_NET};
use linor_core::doc::RoomDoc;
use linor_net::endpoint::{build_net_endpoint, watch_relay, EndpointError};
use linor_net::iroh::Endpoint;
use linor_net::rpc::serve;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::sync::watch;

pub type Building<'a> = Pin<Box<dyn Future<Output = Result<Endpoint, EndpointError>> + Send + 'a>>;

/// Makes the endpoint; tests replace it.
pub trait NetEndpoints: Send + Sync {
    fn build<'a>(&'a self, seed: [u8; 32], relay_url: &'a str) -> Building<'a>;
}

pub struct RelayEndpoints;

impl NetEndpoints for RelayEndpoints {
    fn build<'a>(&'a self, seed: [u8; 32], relay_url: &'a str) -> Building<'a> {
        Box::pin(async move { build_net_endpoint(&seed, PORT_NET, relay_url).await })
    }
}

type Rooms = watch::Receiver<Option<Arc<RoomDoc>>>;

fn relay_of(room: &Option<Arc<RoomDoc>>) -> Option<String> {
    room.as_ref()?.relay_url.clone()
}

/// Ends when the relay of the room is no longer `relay`.
async fn relay_changes(rooms: &mut Rooms, relay: Option<&str>) {
    // The sender lives in `app`, so this cannot fail.
    let _ = rooms.wait_for(|r| relay_of(r).as_deref() != relay).await;
}

/// Keeps the endpoint equal to the room document. Ends after a stop request.
pub async fn net_loop(app: Arc<App>, conns: Arc<Connections>) {
    let mut rooms = app.rooms();
    let mut shutdown = app.shutdown.subscribe();
    let mut failures = 0;
    loop {
        let relay = relay_of(&rooms.borrow_and_update());
        let endpoint = match &relay {
            Some(relay) => match app.cfg.net.build(*app.identity.seed(), relay).await {
                Ok(endpoint) => {
                    failures = 0;
                    Some(endpoint)
                }
                Err(e) => {
                    tracing::error!("internet endpoint: {e}");
                    failures += 1;
                    None
                }
            },
            None => None,
        };
        let retry = relay.is_some() && endpoint.is_none();
        let work = async {
            match &endpoint {
                Some(endpoint) => run(&app, &conns, endpoint).await,
                None => std::future::pending().await,
            }
        };
        let stop = tokio::select! {
            () = work => false,
            () = relay_changes(&mut rooms, relay.as_deref()) => { failures = 0; false }
            _ = shutdown.wait_for(|stop| *stop) => true,
            () = tokio::time::sleep(backoff(failures, BIND_RETRY_MAX)), if retry => false,
        };
        app.net_up.store(false, Ordering::Relaxed);
        if let Some(endpoint) = endpoint {
            endpoint.close().await;
        }
        if stop {
            return;
        }
    }
}

async fn run(app: &Arc<App>, conns: &Arc<Connections>, endpoint: &Endpoint) {
    app.net_up.store(true, Ordering::Relaxed);
    // `linor/admin/1` is never offered here: this keeps it on the local network (E.1).
    let accept = {
        let (app, conns) = (app.clone(), conns.clone());
        serve(endpoint.clone(), &[ALPN_SESSION], move |conn, _alpn| {
            handle(app.clone(), conns.clone(), conn, Via::Net)
        })
    };
    let report = |online| match online {
        true => tracing::info!("connected to the relay"),
        false => tracing::warn!("not connected to the relay"),
    };
    tokio::select! {
        () = accept => {}
        () = watch_relay(endpoint, report) => {}
    }
}
