//! Gets the room document from the teacher's computer with a code (8.4.3–8.4.7).

use crate::fail::{text, Fail, OrFail, Result, PAIR_FAILED};
use crate::room::{self, RoomFile};
use linor_core::crypto::Pk;
use linor_core::pair::{parse_code, Asker, PAIR_MAX_BYTES};
use std::io::Write;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const ASK_EVERY: Duration = Duration::from_secs(2);
const ASK_FOR: Duration = Duration::from_secs(120);

/// Asks the person until the text can be a code.
pub fn read_code() -> Result<String> {
    loop {
        print!("{}", text("setup.pair_code", &[]));
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).or_fail("input")? == 0 {
            return Err(failed());
        }
        if let Some(code) = parse_code(&line) {
            return Ok(code);
        }
        println!("{}", text("setup.pair_bad_code", &[]));
    }
}

fn failed() -> Fail {
    Fail::new(PAIR_FAILED, "setup.pair_failed", &[])
}

pub fn request(code: &str, agent_pk: &Pk, targets: &[SocketAddr]) -> Result<RoomFile> {
    ask(code, agent_pk, targets, ASK_EVERY, ASK_FOR)
}

fn ask(
    code: &str,
    agent_pk: &Pk,
    targets: &[SocketAddr],
    every: Duration,
    limit: Duration,
) -> Result<RoomFile> {
    let asker = Asker::new(code, agent_pk).or_fail("request")?;
    let socket = UdpSocket::bind("0.0.0.0:0").or_fail("UDP")?;
    socket.set_broadcast(true).or_fail("UDP")?;
    let end = Instant::now() + limit;
    let mut buf = [0u8; PAIR_MAX_BYTES + 1];
    while Instant::now() < end {
        for target in targets {
            // One network may be down while the teacher is in another one.
            let _ = socket.send_to(&asker.request, target);
        }
        let next = (Instant::now() + every).min(end);
        loop {
            let left = next.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            socket.set_read_timeout(Some(left)).or_fail("UDP")?;
            match socket.recv_from(&mut buf) {
                Ok((n, _)) => {
                    let bytes = buf.get(..n).and_then(|datagram| asker.open(datagram));
                    if let Some(room) = bytes.and_then(room::parse) {
                        return Ok(room);
                    }
                }
                // The time is over, or a closed port answered an earlier datagram.
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }
    Err(failed())
}

#[cfg(test)]
mod tests {
    use super::*;
    use linor_core::crypto::KeyPair;
    use linor_core::doc::{sign_doc, DocKind, RoomDoc};
    use linor_core::pair::Responder;

    /// Answers with a room that `signer` signed.
    fn teacher(org: &KeyPair, signer: &KeyPair) -> SocketAddr {
        let room = RoomDoc {
            org_pk: org.public(),
            org_name: "Maktab".into(),
            room_id: uuid::Uuid::new_v4(),
            room_name: "9-xona".into(),
            relay_url: None,
            created_ms: 0,
            issued_ms: 0,
            recovery_pk: None,
        };
        let doc = sign_doc(DocKind::Room, &room, signer, None).unwrap();
        let mut responder = Responder::new("ABCD2345", &doc).unwrap().unwrap();
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = socket.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; PAIR_MAX_BYTES];
            while let Ok((n, from)) = socket.recv_from(&mut buf) {
                let _ = socket.send_to(b"noise", from);
                if let Some(answer) = responder.answer(&buf[..n], from.ip(), Instant::now()) {
                    let _ = socket.send_to(&answer, from);
                }
            }
        });
        addr
    }

    #[test]
    fn a_room_for_the_right_code() {
        let org = KeyPair::generate().unwrap();
        let pk = KeyPair::generate().unwrap().public();
        let every = Duration::from_millis(50);
        let ask = |code: &str, addr, limit| {
            // The first address does not answer.
            let targets = ["127.0.0.1:9".parse().unwrap(), addr];
            super::ask(code, &pk, &targets, every, Duration::from_millis(limit))
        };
        let addr = teacher(&org, &org);
        assert_eq!(
            ask("ABCD2345", addr, 20_000).unwrap().room.room_name,
            "9-xona"
        );
        assert_eq!(ask("ABCD2346", addr, 1_500).unwrap_err().code, PAIR_FAILED);
        let forged = teacher(&org, &KeyPair::generate().unwrap());
        assert_eq!(
            ask("ABCD2345", forged, 1_500).unwrap_err().code,
            PAIR_FAILED
        );
    }
}
