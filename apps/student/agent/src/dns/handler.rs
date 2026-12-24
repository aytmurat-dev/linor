//! Answers one DNS query in the order of F.4.

use super::stats::{count, Stats};
use super::upstream::Resolver;
use crate::app::lock;
use hickory_proto::op::{Message, MessageType, OpCode, Query, ResponseCode};
use hickory_proto::rr::rdata::{A, AAAA};
use hickory_proto::rr::{DNSClass, Name, RData, Record, RecordType};
use linor_core::consts::{DNS_BLOCK_TTL, DNS_CANARY, DNS_LOCAL_SUFFIXES, DNS_MAX_TTL};
use linor_core::policy::{Action, Decision, Engine};
use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TYPE_OPT: u16 = 41;
const TARGET_CACHE: Duration = Duration::from_secs(60);

/// What the handler needs from the rest of the agent.
pub trait Rules: Send + Sync + 'static {
    fn engine(&self) -> Option<Arc<Engine>>;
    fn stats(&self) -> &Stats;
    /// Called for every host that was decided by the policy.
    fn seen(&self, host: &str, decision: &Decision);
}

type TargetCache = HashMap<(&'static str, RecordType), (Instant, Vec<RData>)>;

pub struct Handler<R, U> {
    rules: Arc<R>,
    upstream: Arc<U>,
    targets: Mutex<TargetCache>,
}

/// Lower case, without the trailing dot.
fn host_of(name: &Name) -> String {
    let mut host = name.to_lowercase().to_ascii();
    if host.ends_with('.') {
        host.pop();
    }
    host
}

/// A name of the local network, which the policy does not touch.
pub(crate) fn is_local(host: &str) -> bool {
    !host.contains('.') || DNS_LOCAL_SUFFIXES.iter().any(|s| host.ends_with(s))
}

fn answer(request: &Message, code: ResponseCode, records: Vec<Record>) -> Option<Vec<u8>> {
    let mut response = Message::response(request.metadata.id, request.metadata.op_code);
    response.metadata.recursion_desired = request.metadata.recursion_desired;
    response.metadata.recursion_available = true;
    response.metadata.response_code = code;
    response.queries.clone_from(&request.queries);
    response.answers = records;
    response
        .to_vec()
        .inspect_err(|e| tracing::error!("DNS answer: {e}"))
        .ok()
}

/// End of the name that starts at `at`.
fn skip_name(packet: &[u8], mut at: usize) -> Option<usize> {
    loop {
        match *packet.get(at)? {
            0 => return Some(at + 1),
            len if len & 0xC0 == 0xC0 => return Some(at + 2),
            len => at += 1 + usize::from(len),
        }
    }
}

/// Lowers every lifetime above `max` in place, so the rest of the answer stays as it came.
/// Returns `None` when the packet is not complete.
fn clamp_ttls(packet: &mut [u8], max: u32) -> Option<()> {
    let u16_at = |p: &[u8], at: usize| Some(u16::from_be_bytes([*p.get(at)?, *p.get(at + 1)?]));
    let questions = u16_at(packet, 4)?;
    let records = [6, 8, 10]
        .iter()
        .try_fold(0u32, |sum, at| Some(sum + u32::from(u16_at(packet, *at)?)))?;
    let mut at = 12;
    for _ in 0..questions {
        at = skip_name(packet, at)? + 4;
    }
    for _ in 0..records {
        at = skip_name(packet, at)?;
        let kind = u16_at(packet, at)?;
        let ttl: &mut [u8; 4] = packet.get_mut(at + 4..at + 8)?.try_into().ok()?;
        // In an OPT record these bytes are flags.
        if kind != TYPE_OPT && u32::from_be_bytes(*ttl) > max {
            *ttl = max.to_be_bytes();
        }
        at += 10 + usize::from(u16_at(packet, at + 8)?);
    }
    Some(())
}

impl<R: Rules, U: Resolver> Handler<R, U> {
    pub fn new(rules: Arc<R>, upstream: Arc<U>) -> Self {
        Self {
            rules,
            upstream,
            targets: Mutex::default(),
        }
    }

    /// Returns `None` for a packet that is not a query: it gets no answer.
    pub async fn handle(&self, packet: &[u8], tcp: bool) -> Option<Vec<u8>> {
        let request = Message::from_vec(packet).ok()?;
        if request.metadata.message_type != MessageType::Query {
            return None;
        }
        count(&self.rules.stats().queries_total);

        // 1
        let query = match request.queries.as_slice() {
            [query]
                if query.query_class == DNSClass::IN
                    && request.metadata.op_code == OpCode::Query =>
            {
                query
            }
            // No ordinary program asks so; passed on, it would get around the policy.
            _ => return answer(&request, ResponseCode::NotImp, Vec::new()),
        };
        // 2, 3
        let host = host_of(&query.name);
        if host == DNS_CANARY {
            return answer(&request, ResponseCode::NXDomain, Vec::new());
        }
        // 4. The running query keeps this engine even if the policy changes meanwhile.
        let engine = match self.rules.engine() {
            Some(engine) if !is_local(&host) => engine,
            _ => return self.forward(&request, packet, tcp).await,
        };
        // 5
        let decision = engine.decide(&host);
        self.rules.seen(&host, &decision);
        if decision.action == Action::Block {
            count(&self.rules.stats().blocked_total);
            let data = match query.query_type {
                RecordType::A => Some(RData::A(A(Ipv4Addr::UNSPECIFIED))),
                RecordType::AAAA => Some(RData::AAAA(AAAA(Ipv6Addr::UNSPECIFIED))),
                _ => None,
            };
            let records = data
                .map(|data| Record::from_rdata(query.name.clone(), DNS_BLOCK_TTL, data))
                .into_iter()
                .collect();
            return answer(&request, ResponseCode::NoError, records);
        }
        // 6
        if let Some(target) = engine.safe_search_target(&host) {
            match query.query_type {
                RecordType::A | RecordType::AAAA => {
                    return self.answer_with_target(&request, query, target).await;
                }
                RecordType::HTTPS | RecordType::SVCB => {
                    return answer(&request, ResponseCode::NoError, Vec::new());
                }
                _ => {}
            }
        }
        // 7
        self.forward(&request, packet, tcp).await
    }

    /// Passes the packet on unchanged; only the lifetimes in the answer are lowered (8).
    async fn forward(&self, request: &Message, packet: &[u8], tcp: bool) -> Option<Vec<u8>> {
        let Some(mut response) = self.upstream.query(packet, tcp).await else {
            return self.failure(request);
        };
        if clamp_ttls(&mut response, DNS_MAX_TTL).is_none() {
            tracing::debug!("incomplete DNS answer");
        }
        Some(response)
    }

    fn failure(&self, request: &Message) -> Option<Vec<u8>> {
        count(&self.rules.stats().upstream_fail_total);
        answer(request, ResponseCode::ServFail, Vec::new())
    }

    /// The addresses of `target` under the name that was asked.
    async fn answer_with_target(
        &self,
        request: &Message,
        query: &Query,
        target: &'static str,
    ) -> Option<Vec<u8>> {
        let Some(addresses) = self.target_addresses(target, query.query_type).await else {
            return self.failure(request);
        };
        let records = addresses
            .into_iter()
            .map(|data| Record::from_rdata(query.name.clone(), DNS_MAX_TTL, data))
            .collect();
        answer(request, ResponseCode::NoError, records)
    }

    async fn target_addresses(&self, target: &'static str, kind: RecordType) -> Option<Vec<RData>> {
        let key = (target, kind);
        if let Some((at, addresses)) = lock(&self.targets).get(&key) {
            if at.elapsed() < TARGET_CACHE {
                return Some(addresses.clone());
            }
        }
        let mut question = Message::query();
        question.metadata.recursion_desired = true;
        question.add_query(Query::query(Name::from_ascii(target).ok()?, kind));
        let response = self.upstream.query(&question.to_vec().ok()?, false).await?;
        let response = Message::from_vec(&response).ok()?;
        if response.metadata.response_code != ResponseCode::NoError {
            return None;
        }
        // The answer may start with aliases; only the addresses are kept.
        let addresses: Vec<RData> = response
            .answers
            .into_iter()
            .filter(|record| record.record_type() == kind)
            .map(|record| record.data)
            .collect();
        lock(&self.targets).insert(key, (Instant::now(), addresses.clone()));
        Some(addresses)
    }
}
