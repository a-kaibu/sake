use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;

use super::challenge::{Method, Params, choose};
use super::digest::{Digest, Request};
use super::{Authority, Challenge, Credentials, Login, Offer, Space, Vault};

fn id(number: u32) -> ProcessId {
    ProcessId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

fn credentials() -> Credentials {
    Credentials { user: b"bob".to_vec(), password: b"pw".to_vec() }
}

fn authority(process: u32) -> Authority {
    Authority { process: id(process), host: b"127.0.0.1".to_vec(), port: 8765 }
}

fn space(process: u32, realm: &str) -> Space {
    Space { authority: authority(process), method: Method::Basic, realm: realm.into() }
}

fn basic(realm: &str) -> Challenge {
    Challenge { method: Method::Basic, realm: realm.into(), digest: None, stale: false }
}

fn get(uri: &[u8]) -> Request<'_> {
    Request { verb: b"GET", uri }
}

/// 実機の要求の Authorization (cnonce は実機が送った値)。
#[test]
fn measured_digest_responses() {
    let value = |header: &[u8], uri: &[u8], cnonce: &str, count: u32| {
        let Offer::Use(challenge) = choose(&[header]) else { panic!("問いを読めない") };
        let state = Digest { params: challenge.digest.expect("Digest"), cnonce: cnonce.into(), count };
        String::from_utf8(state.value(&credentials(), &challenge.realm, get(uri))).expect("ASCII")
    };
    assert_eq!(
        value(b"Digest realm=\"d0\", nonce=\"abc123\"", b"/t/digest0/x", "", 1),
        "Digest username=\"bob\",realm=\"d0\",nonce=\"abc123\",uri=\"/t/digest0/x\",response=\"e1955b1983464aeb97846d2026b69182\""
    );
    assert_eq!(
        value(b"Digest realm=\"dq\", nonce=\"n1\", qop=\"auth,auth-int\"", b"/t/digestq/x", "38aa095a68459553ed743565ceccb242", 1),
        "Digest username=\"bob\",realm=\"dq\",nonce=\"n1\",uri=\"/t/digestq/x\",cnonce=\"38aa095a68459553ed743565ceccb242\",nc=00000001,response=\"d75f8d29c5454705b585241e4e6f599e\",qop=\"auth\""
    );
    assert_eq!(
        value(b"Digest realm=\"ds\", nonce=\"n2\", qop=\"auth\", algorithm=MD5-sess", b"/t/digestsess/x", "a1ab9e9f9b4ef441d6b3ad4be10733af", 1),
        "Digest username=\"bob\",realm=\"ds\",nonce=\"n2\",uri=\"/t/digestsess/x\",cnonce=\"a1ab9e9f9b4ef441d6b3ad4be10733af\",nc=00000001,algorithm=MD5-sess,response=\"8fc4f2a00d7152910ed07f7ef3bb559c\",qop=\"auth\""
    );
}

#[test]
fn basic_is_the_base64_pair() {
    let mut vault = Vault::default();
    let space = space(1, "r1");
    vault.challenged(&space, &basic("r1"), &credentials());
    let (value, _) = vault.authorization(&space, &credentials(), get(b"/")).expect("ASCII").expect("覚え");
    assert_eq!(value, b"Basic Ym9iOnB3");
}

#[test]
fn digest_is_preferred_over_basic() {
    let both: [&[u8]; 2] = [b"Basic realm=\"b\"", b"Digest realm=\"d\", nonce=\"n\""];
    for order in [both, [both[1], both[0]]] {
        let Offer::Use(challenge) = choose(&order) else { panic!("問いを読めない") };
        assert_eq!((challenge.method, challenge.realm), (Method::Digest, b"d".to_vec()));
    }
    assert_eq!(choose(&[b"Foo x, Basic realm=\"c\""]), Offer::Nothing);
    assert_eq!(choose(&[b"Digest realm=\"s\", nonce=\"n\", algorithm=SHA-256"]), Offer::Unsupported);
    assert_eq!(choose(&[b"Basic", b"NTLM"]), Offer::Unmeasured);
    assert_eq!(choose(&[b"basic realm=lw"]), Offer::Use(basic("lw")));
}

#[test]
fn the_longest_directory_wins() {
    let mut vault = Vault::default();
    let (outer, inner) = (space(1, "outer"), space(1, "inner"));
    vault.succeeded(&outer, b"/a/x?q=/z/");
    vault.succeeded(&inner, b"/a/b/c");
    assert_eq!(vault.scope(&authority(1), b"/a/y"), Some(outer.clone()));
    assert_eq!(vault.scope(&authority(1), b"/a/b/d/e"), Some(inner));
    assert_eq!(vault.scope(&authority(1), b"/a"), None);
    assert_eq!(vault.scope(&authority(1), b"/A/y"), None);
    assert_eq!(vault.scope(&authority(2), b"/a/y"), None);
}

#[test]
fn a_new_nonce_restarts_the_count() {
    let mut vault = Vault::default();
    let space = space(1, "g");
    let challenge = |nonce: &str| Challenge {
        method: Method::Digest,
        realm: b"g".to_vec(),
        digest: Some(Params { nonce: nonce.into(), opaque: None, qop: true, algorithm: None }),
        stale: false,
    };
    let state = |vault: &Vault| vault.known(&space).and_then(|known| known.digest.clone()).expect("Digest");
    let send = |vault: &mut Vault| vault.authorization(&space, &credentials(), get(b"/")).expect("ASCII").expect("覚え");
    vault.challenged(&space, &challenge("g1"), &credentials());
    send(&mut vault);
    send(&mut vault);
    let first = state(&vault);
    vault.challenged(&space, &challenge("g1"), &credentials());
    assert_eq!(state(&vault), first);
    assert_eq!(first.count, 2);
    vault.challenged(&space, &challenge("g2"), &credentials());
    assert_eq!(state(&vault).count, 0);
    assert_ne!(state(&vault).cnonce, first.cnonce);
}

#[test]
fn a_process_takes_its_memory_with_it() {
    let mut vault = Vault::default();
    for process in [1, 2] {
        vault.challenged(&space(process, "r"), &basic("r"), &credentials());
        vault.succeeded(&space(process, "r"), b"/a/b");
    }
    vault.ended(id(1));
    assert_eq!((vault.known(&space(1, "r")), vault.scope(&authority(1), b"/a/b")), (None, None));
    assert!(vault.known(&space(2, "r")).is_some() && vault.scope(&authority(2), b"/a/b").is_some());
}

proptest! {
    /// 渡された利用者と合言葉は、両方揃っていれば一度だけ未使用として出る。
    #[test]
    fn a_login_is_unused_only_when_complete(user in "[a-z]{0,3}", password in "[a-z]{0,3}") {
        let held = Credentials { user: user.clone().into_bytes(), password: password.clone().into_bytes() };
        let complete = !user.is_empty() && !password.is_empty();
        prop_assert_eq!(held.complete(), complete);
        let login = Login::given(held.clone());
        prop_assert_eq!(login.unused(), complete.then_some(&held));
        let used = Login { fresh: false, ..login };
        prop_assert_eq!(used.unused(), None);
    }

    /// 401 の問いを覚えて通った領域は、その道のディレクトリの下に付く。
    #[test]
    fn a_succeeded_space_covers_its_directory(directories in prop::collection::vec("[a-z]{1,3}", 1..4), below in "[a-z]{0,3}") {
        let mut vault = Vault::default();
        let space = space(1, "r");
        vault.challenged(&space, &basic("r"), &credentials());
        let base = format!("/{}/", directories.join("/"));
        vault.succeeded(&space, format!("{base}page").as_bytes());
        prop_assert_eq!(vault.scope(&authority(1), format!("{base}x/{below}").as_bytes()), Some(space.clone()));
        prop_assert_eq!(vault.scope(&authority(1), b"/"), None);
        let proven = vault.known(&space).is_some_and(|known| known.proven);
        prop_assert!(proven);
    }

    /// どんな値も読めて、選んだ問いは Basic か nonce のある Digest。
    #[test]
    fn any_header_reads(headers in prop::collection::vec("(Basic|Digest|NTLM|x)?[ a-z=\",]{0,30}(nonce=\"[a-z]\")?", 0..4)) {
        let values: Vec<&[u8]> = headers.iter().map(String::as_bytes).collect();
        let offer = choose(&values);
        if let Offer::Use(challenge) = offer {
            let digest = challenge.method == Method::Digest;
            prop_assert_eq!(digest, challenge.digest.is_some());
        }
    }
}
