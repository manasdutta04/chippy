//! The short code that pairs two laptops on the same network.
//!
//! One laptop shows it and someone types it on the other. It is never sent, and neither is
//! anything it could be worked out from. Both laptops put it through SPAKE2 together with both
//! of their keys, then prove to each other that they got the same result. Whoever is on the
//! other end learns only whether one guess was right.

use std::{fmt, str::FromStr, time::Duration};

use chippy_core::Time;
use hkdf::Hkdf;
use iroh::EndpointId;
use rand::RngExt;
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};
use subtle::ConstantTimeEq;

use crate::{clock, pairing::PairError, wire::Secret};

/// How long a code works.
pub const CODE_LIFETIME: Duration = Duration::from_secs(2 * 60);
const WRONG_TRIES: u8 = 3;

const LENGTH: usize = 7;
/// No 0, 1, I, L or O, which are easy to mistake for each other. The same as in
/// `src/core/pairing-code.ts`.
const ALPHABET: &[u8; 31] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";

#[derive(Clone, PartialEq, Eq)]
pub struct Code([u8; LENGTH]);

impl Code {
    /// A random code with at least one letter and one digit.
    pub fn generate() -> Self {
        let mut rng = rand::rng();
        loop {
            let code: [u8; LENGTH] =
                std::array::from_fn(|_| ALPHABET[rng.random_range(0..ALPHABET.len())]);
            let digits = code.iter().filter(|byte| byte.is_ascii_digit()).count();
            if (1..LENGTH).contains(&digits) {
                return Code(code);
            }
        }
    }
}

impl FromStr for Code {
    type Err = PairError;

    /// Takes exactly what a code is made of. Tidying up what was typed is the UI's job.
    fn from_str(text: &str) -> Result<Self, PairError> {
        let code: [u8; LENGTH] = text
            .as_bytes()
            .try_into()
            .map_err(|_| PairError::WrongCode)?;
        if code.iter().all(|byte| ALPHABET.contains(byte)) {
            Ok(Code(code))
        } else {
            Err(PairError::WrongCode)
        }
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|&byte| write!(f, "{}", char::from(byte)))
    }
}

/// Never prints the code.
impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Code(hidden)")
    }
}

/// Why a code was turned down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// There is no such code any more.
    Expired,
    Wrong,
    /// Wrong once too often. The code no longer works.
    Locked,
}

/// The code this laptop is showing.
pub struct CodeOffer {
    pub code: Code,
    expires: Time,
    tries_left: u8,
}

impl CodeOffer {
    pub fn new(code: Code) -> Self {
        CodeOffer {
            code,
            expires: Time(clock::now().0 + CODE_LIFETIME),
            tries_left: WRONG_TRIES,
        }
    }

    pub fn has_expired(&self, now: Time) -> bool {
        now >= self.expires
    }

    /// Judges one try. `code` is the one that was showing when the other laptop connected.
    pub fn judge(&mut self, code: &Code, matches: bool, now: Time) -> Result<(), Refusal> {
        // Without this, tries made while an earlier code was showing would count here.
        if self.code != *code || self.has_expired(now) {
            return Err(Refusal::Expired);
        }
        if matches {
            return Ok(());
        }
        self.tries_left = self.tries_left.saturating_sub(1);
        Err(if self.tries_left == 0 {
            Refusal::Locked
        } else {
            Refusal::Wrong
        })
    }
}

/// Which laptop this is. The two prove themselves differently, so that neither can pass by
/// repeating what the other said.
#[derive(Clone, Copy)]
enum Role {
    Typed,
    Showed,
}

impl Role {
    fn label(self) -> &'static [u8] {
        match self {
            Role::Typed => b"chippy/pair/1 typed the code",
            Role::Showed => b"chippy/pair/1 showed the code",
        }
    }
}

/// An exchange that is waiting for the other laptop's half.
pub struct Exchange {
    spake: Spake2<Ed25519Group>,
    role: Role,
}

/// What each laptop has to send to show that it knows the code.
pub struct Proofs {
    pub mine: Secret<32>,
    theirs: Secret<32>,
}

impl Exchange {
    /// For the laptop where the code was typed. Also returns the half to send.
    pub fn typed(code: &Code, me: EndpointId, them: EndpointId) -> (Self, Vec<u8>) {
        let (spake, half) = Spake2::start_a(&password(code), &identity(me), &identity(them));
        let role = Role::Typed;
        (Exchange { spake, role }, half)
    }

    /// For the laptop that shows the code.
    pub fn showed(code: &Code, me: EndpointId, them: EndpointId) -> (Self, Vec<u8>) {
        let (spake, half) = Spake2::start_b(&password(code), &identity(them), &identity(me));
        let role = Role::Showed;
        (Exchange { spake, role }, half)
    }

    /// `None` when the other half makes no sense.
    pub fn finish(self, their_half: &[u8]) -> Option<Proofs> {
        let key = self.spake.finish(their_half).ok()?;
        let key = Hkdf::<Sha256>::new(None, &key);
        let proof = |role: Role| {
            let mut proof = [0; 32];
            key.expand(role.label(), &mut proof).ok()?;
            Some(Secret(proof))
        };
        let (typed, showed) = (proof(Role::Typed)?, proof(Role::Showed)?);
        Some(match self.role {
            Role::Typed => Proofs {
                mine: typed,
                theirs: showed,
            },
            Role::Showed => Proofs {
                mine: showed,
                theirs: typed,
            },
        })
    }
}

impl Proofs {
    /// Whether the other laptop knows the same code.
    pub fn match_with(&self, proof: &Secret<32>) -> bool {
        self.theirs.0.ct_eq(&proof.0).into()
    }
}

fn password(code: &Code) -> Password {
    Password::new(code.0)
}

/// Ties the result to both keys, so nobody can stand in the middle with keys of their own.
fn identity(id: EndpointId) -> Identity {
    Identity::new(id.as_bytes())
}

#[cfg(test)]
mod tests {
    use iroh::SecretKey;
    use proptest::prelude::*;

    use super::*;

    fn code(text: &str) -> Code {
        text.parse().unwrap()
    }

    fn id() -> EndpointId {
        SecretKey::generate().public()
    }

    #[test]
    fn codes_are_seven_letters_and_digits() {
        for _ in 0..2_000 {
            let text = Code::generate().to_string();
            assert_eq!(text.len(), 7);
            assert!(!text.contains(['0', '1', 'I', 'L', 'O']));
            assert!(text.contains(|c: char| c.is_ascii_digit()));
            assert!(text.contains(|c: char| c.is_ascii_uppercase()));
            assert_eq!(code(&text).to_string(), text);
        }
        for wrong in ["", "K7M4QX", "K7M4QXPP", "K7M4QX0", "k7m4qxp", "K7M4Qé"] {
            assert!(wrong.parse::<Code>().is_err());
        }
        assert_eq!(format!("{:?}", code("K7M4QXP")), "Code(hidden)");
    }

    #[test]
    fn both_laptops_accept_each_other_only_with_the_same_code() {
        let (a, b) = (id(), id());
        let run = |typed: &str| {
            let (typing, half) = Exchange::typed(&code(typed), a, b);
            let (showing, other_half) = Exchange::showed(&code("K7M4QXP"), b, a);
            let typing = typing.finish(&other_half).unwrap();
            let showing = showing.finish(&half).unwrap();
            // Repeating the other laptop's proof back to it must not work.
            assert!(!showing.match_with(&showing.mine));
            (
                showing.match_with(&typing.mine),
                typing.match_with(&showing.mine),
            )
        };
        assert_eq!(run("K7M4QXP"), (true, true));
        assert_eq!(run("K7M4QXR"), (false, false));
    }

    /// Someone in the middle passes messages along, but each laptop sees the middle's key.
    #[test]
    fn the_right_code_is_not_enough_with_someone_in_the_middle() {
        let (a, b, middle) = (id(), id(), id());
        let right = code("K7M4QXP");
        let (typing, half) = Exchange::typed(&right, a, middle);
        let (showing, other_half) = Exchange::showed(&right, b, middle);
        let typing = typing.finish(&other_half).unwrap();
        let showing = showing.finish(&half).unwrap();
        assert!(!showing.match_with(&typing.mine));
        assert!(!typing.match_with(&showing.mine));
    }

    #[test]
    fn a_code_allows_two_wrong_tries_and_two_minutes() {
        let shown = code("K7M4QXP");
        let mut offer = CodeOffer::new(shown.clone());
        let now = clock::now();
        let judge = |offer: &mut CodeOffer, matches| offer.judge(&shown, matches, now);
        assert_eq!(judge(&mut offer, false), Err(Refusal::Wrong));
        assert_eq!(judge(&mut offer, false), Err(Refusal::Wrong));
        assert_eq!(judge(&mut offer, true), Ok(()));
        assert_eq!(judge(&mut offer, false), Err(Refusal::Locked));

        let mut offer = CodeOffer::new(shown.clone());
        let later = Time(now.0 + CODE_LIFETIME + Duration::from_secs(1));
        assert_eq!(offer.judge(&shown, true, later), Err(Refusal::Expired));
        // A try that began while another code was showing neither passes nor counts.
        let earlier = code("R4T9WHK");
        for matches in [true, false, false, false] {
            assert_eq!(offer.judge(&earlier, matches, now), Err(Refusal::Expired));
        }
        assert_eq!(offer.judge(&shown, true, now), Ok(()));
    }

    proptest! {
        // Curve arithmetic is slow in test builds.
        #![proptest_config(ProptestConfig::with_cases(48))]
        #[test]
        fn no_half_makes_the_exchange_panic(half in prop::collection::vec(any::<u8>(), 0..70), side in prop::sample::select(vec![0x41u8, 0x42])) {
            let (a, b) = (id(), id());
            let _ = Exchange::typed(&code("K7M4QXP"), a, b).0.finish(&half);
            // The right length and side, so that the point itself is looked at.
            let mut half = half;
            half.resize(33, 7);
            half[0] = side;
            let _ = Exchange::typed(&code("K7M4QXP"), a, b).0.finish(&half);
            let _ = Exchange::showed(&code("K7M4QXP"), a, b).0.finish(&half);
        }
    }
}
