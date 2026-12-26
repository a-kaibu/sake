use super::{Asked, Peer, Setting, peer, setting, shutdown, sockaddr};

/// どの番地と port も、`sockaddr_in` に書いて読むと元に戻る。
#[kani::proof]
fn an_address_comes_back() {
    let given = Peer { address: kani::any(), port: kani::any() };
    assert_eq!(peer(&sockaddr(given)), Some(given));
}

/// どの 16 バイトも、家族が `AF_INET` のときだけ読め、port はネットワークの順。
#[kani::proof]
fn only_inet_is_read() {
    let bytes: [u8; 16] = kani::any();
    match peer(&bytes) {
        Some(found) => {
            assert_eq!(bytes[1], 2);
            assert_eq!(found.port, u16::from(bytes[2]) << 8 | u16::from(bytes[3]));
        }
        None => assert!(bytes[1] != 2),
    }
}

/// どの階層と名前でも、扱う設定は `SOL_SOCKET` の三つだけ。
#[kani::proof]
fn only_three_settings() {
    let asked = Asked { level: kani::any(), name: kani::any() };
    let expected = match (asked.level, asked.name) {
        (0xFFFF, 4) => Some(Setting::Reuse),
        (0xFFFF, 0x1007) => Some(Setting::Error),
        (0xFFFF, 0x1008) => Some(Setting::Kind),
        _ => None,
    };
    assert_eq!(setting(asked), expected);
}

/// `shutdown` は 0 から 2 だけで、少なくとも一つの向きを閉じる。
#[kani::proof]
fn a_shutdown_closes_something() {
    let how: i32 = kani::any();
    let closed = shutdown(how);
    assert_eq!(closed.is_some(), (0..=2).contains(&how));
    if let Some(closed) = closed {
        assert!(closed.read || closed.write);
        assert_eq!(closed.read, how != 1);
        assert_eq!(closed.write, how != 0);
    }
}
