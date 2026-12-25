//! Binding a computer to a room with a short code instead of a file (8.4).

use crate::consts::{AAD_PAIR, NONCE_LEN, PIN_M_KIB, PIN_P, PIN_T, SALT_LEN};
use crate::crypto::{derive_key, open, random_bytes, seal, Pk};
use crate::doc::SignedDoc;
use crate::error::Result;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// Without the characters that look alike.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CODE_LEN: usize = 8;
const PAIR_NONCE_LEN: usize = 8;
/// Largest datagram of either side.
pub const PAIR_MAX_BYTES: usize = 1_400;
/// Answers to one address.
const ANSWER_EVERY: Duration = Duration::from_secs(1);
/// Different questions of one address, and of all of them during one code. A computer repeats
/// one question for two minutes and gets the same answer every time.
const MAX_QUESTIONS: usize = 10;
const MAX_ANSWERS: usize = 200;

const REQ: &str = "linor-pair-req";
const RES: &str = "linor-pair-res";

#[derive(Debug, Serialize, Deserialize)]
struct Request {
    t: String,
    v: u32,
    nonce: String,
    agent_pk: Pk,
}

#[derive(Debug, Serialize, Deserialize)]
struct Response {
    t: String,
    v: u32,
    nonce: String,
    salt: String,
    aead_nonce: String,
    ct: String,
}

/// Eight random characters, without a dash.
pub fn new_code() -> Result<String> {
    let bytes = random_bytes::<CODE_LEN>()?;
    // 256 is a multiple of 32, so every character is equally likely.
    let chars = bytes.iter().map(|b| ALPHABET[usize::from(*b) % 32]);
    Ok(chars.map(char::from).collect())
}

/// `XXXX-XXXX`
pub fn show_code(code: &str) -> String {
    let (a, b) = code.split_at(code.len() / 2);
    format!("{a}-{b}")
}

/// The code as a person types it; `None` when it cannot be one.
pub fn parse_code(text: &str) -> Option<String> {
    let code: String = text
        .chars()
        .filter(|c| *c != '-' && !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let ok = code.len() == CODE_LEN && code.bytes().all(|b| ALPHABET.contains(&b));
    ok.then_some(code)
}

fn key(code: &str, salt: &[u8]) -> Result<zeroize::Zeroizing<[u8; 32]>> {
    derive_key(code.as_bytes(), salt, PIN_M_KIB, PIN_T, PIN_P)
}

fn aad(nonce: &[u8]) -> Vec<u8> {
    [AAD_PAIR, nonce].concat()
}

/// The teacher's side while one code is shown.
pub struct Responder {
    key: zeroize::Zeroizing<[u8; 32]>,
    salt: String,
    doc: Vec<u8>,
    answered: HashMap<IpAddr, Answered>,
    count: usize,
}

struct Answered {
    at: Instant,
    nonce: Vec<u8>,
    answer: Vec<u8>,
    questions: usize,
}

impl Responder {
    /// `None`: the answer would not fit into a datagram.
    pub fn new(code: &str, room: &SignedDoc) -> Result<Option<Self>> {
        let salt = random_bytes::<SALT_LEN>()?;
        let this = Self {
            key: key(code, &salt)?,
            salt: hex::encode(salt),
            doc: serde_json::to_vec(room)?,
            answered: HashMap::new(),
            count: 0,
        };
        let size = this.seal(&[0; PAIR_NONCE_LEN])?.len();
        Ok((size <= PAIR_MAX_BYTES).then_some(this))
    }

    fn seal(&self, nonce: &[u8]) -> Result<Vec<u8>> {
        let (aead_nonce, ct) = seal(&self.key, &aad(nonce), &self.doc)?;
        Ok(serde_json::to_vec(&Response {
            t: RES.into(),
            v: 1,
            nonce: hex::encode(nonce),
            salt: self.salt.clone(),
            aead_nonce: hex::encode(aead_nonce),
            ct: STANDARD.encode(ct),
        })?)
    }

    /// No other computer gets an answer: the teacher has to make a new code.
    pub fn is_full(&self) -> bool {
        self.count >= MAX_ANSWERS
    }

    /// The datagram to send back, if any.
    pub fn answer(&mut self, datagram: &[u8], from: IpAddr, now: Instant) -> Option<Vec<u8>> {
        if datagram.len() > PAIR_MAX_BYTES {
            return None;
        }
        let request: Request = serde_json::from_slice(datagram).ok()?;
        let nonce = hex::decode(&request.nonce).ok()?;
        if request.t != REQ || request.v != 1 || nonce.len() != PAIR_NONCE_LEN {
            return None;
        }
        // The same request comes several times: over every broadcast address.
        let mut questions = 1;
        if let Some(last) = self.answered.get_mut(&from) {
            if now.saturating_duration_since(last.at) < ANSWER_EVERY {
                return None;
            }
            if last.nonce == nonce {
                last.at = now;
                return Some(last.answer.clone());
            }
            questions += last.questions;
        }
        if self.is_full() || questions > MAX_QUESTIONS {
            return None;
        }
        let answer = self.seal(&nonce).ok()?;
        self.count += 1;
        let last = Answered {
            at: now,
            nonce,
            answer: answer.clone(),
            questions,
        };
        self.answered.insert(from, last);
        Some(answer)
    }
}

/// The student's side: one question, repeated until the right answer comes.
pub struct Asker {
    code: String,
    nonce: [u8; PAIR_NONCE_LEN],
    pub request: Vec<u8>,
}

impl Asker {
    pub fn new(code: &str, agent_pk: &Pk) -> Result<Self> {
        let nonce = random_bytes()?;
        Ok(Self {
            code: code.to_owned(),
            nonce,
            request: serde_json::to_vec(&Request {
                t: REQ.into(),
                v: 1,
                nonce: hex::encode(nonce),
                agent_pk: agent_pk.clone(),
            })?,
        })
    }

    /// The room document as JSON; `None` for another code or a foreign datagram.
    pub fn open(&self, datagram: &[u8]) -> Option<Vec<u8>> {
        let answer: Response = serde_json::from_slice(datagram).ok()?;
        if answer.t != RES || answer.v != 1 || answer.nonce != hex::encode(self.nonce) {
            return None;
        }
        let salt = hex::decode(&answer.salt).ok()?;
        let nonce = hex::decode(&answer.aead_nonce).ok()?;
        let nonce: [u8; NONCE_LEN] = nonce.try_into().ok()?;
        if salt.len() != SALT_LEN {
            return None;
        }
        let ct = STANDARD.decode(&answer.ct).ok()?;
        open(
            &*key(&self.code, &salt).ok()?,
            &aad(&self.nonce),
            &nonce,
            &ct,
        )
        .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::KeyPair;
    use crate::doc::{sign_doc, DocKind, RoomDoc};
    use uuid::Uuid;

    fn room(org_name: &str) -> SignedDoc {
        let org = KeyPair::generate().unwrap();
        let room = RoomDoc {
            org_pk: org.public(),
            org_name: org_name.into(),
            room_id: Uuid::new_v4(),
            room_name: "9-xona".into(),
            relay_url: None,
            created_ms: 0,
            issued_ms: 0,
            recovery_pk: None,
        };
        sign_doc(DocKind::Room, &room, &org, None).unwrap()
    }

    fn ip(last: u8) -> IpAddr {
        [192, 0, 2, last].into()
    }

    #[test]
    fn codes() {
        for _ in 0..200 {
            let code = new_code().unwrap();
            assert_eq!(parse_code(&show_code(&code)), Some(code));
        }
        assert_eq!(parse_code(" abcd-2345 ").as_deref(), Some("ABCD2345"));
        // `O`, `0`, `I` and `1` are not used.
        for bad in [
            "",
            "ABCD-234",
            "ABCD-23456",
            "OBCD-2345",
            "ABCD-2340",
            "ABCD-234Ж",
        ] {
            assert_eq!(parse_code(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_the_right_code_opens_the_answer() {
        let doc = room("Maktab");
        let pk = KeyPair::generate().unwrap().public();
        let now = Instant::now();
        let mut teacher = Responder::new("ABCD2345", &doc).unwrap().unwrap();
        let asker = Asker::new("ABCD2345", &pk).unwrap();
        let answer = teacher.answer(&asker.request, ip(1), now).unwrap();
        assert!(answer.len() <= PAIR_MAX_BYTES);
        let got: SignedDoc = serde_json::from_slice(&asker.open(&answer).unwrap()).unwrap();
        assert_eq!(got, doc);

        let mut wrong = Asker::new("ABCD2346", &pk).unwrap();
        wrong.nonce = asker.nonce;
        assert_eq!(wrong.open(&answer), None);
        // An answer to another question.
        let other = Asker::new("ABCD2345", &pk).unwrap();
        assert_eq!(other.open(&answer), None);
        for bad in [&b"{}"[..], b"\xff", &asker.request] {
            assert_eq!(asker.open(bad), None);
        }
        let garbage = teacher.answer(b"{}", ip(2), now);
        assert!(garbage.is_none() && teacher.answer(&answer, ip(2), now).is_none());
    }

    #[test]
    fn long_names_do_not_fit() {
        assert!(Responder::new("ABCD2345", &room(&"x".repeat(80)))
            .unwrap()
            .is_some());
        assert!(Responder::new("ABCD2345", &room(&"x".repeat(600)))
            .unwrap()
            .is_none());
    }

    #[test]
    fn answers_are_limited() {
        let mut teacher = Responder::new("ABCD2345", &room("M")).unwrap().unwrap();
        let pk = KeyPair::generate().unwrap().public();
        let question = || Asker::new("ABCD2345", &pk).unwrap().request;
        let ask = question();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert!(teacher.answer(&ask, ip(1), at(0)).is_some());
        assert!(teacher.answer(&ask, ip(1), at(999)).is_none());
        assert!(teacher.answer(&ask, ip(2), at(999)).is_some());
        assert!(teacher.answer(&ask, ip(1), at(1_000)).is_some());
        // A mistyped code asks for two minutes and takes one place.
        assert!((2..122).all(|s| teacher.answer(&ask, ip(3), at(s * 1_000)).is_some()));
        assert_eq!(teacher.count, 3);
        let many = (0..30).filter(|s| {
            let asked = question();
            teacher.answer(&asked, ip(4), at(s * 1_000)).is_some()
        });
        assert_eq!(many.count(), MAX_QUESTIONS);
        for last in 10..=255 {
            teacher.answer(&question(), ip(last), at(0));
        }
        assert!(teacher.is_full() && teacher.count == MAX_ANSWERS);
        assert!(teacher.answer(&question(), ip(5), at(0)).is_none());
        assert!(teacher.answer(&ask, ip(1), at(200_000)).is_some());
    }
}
