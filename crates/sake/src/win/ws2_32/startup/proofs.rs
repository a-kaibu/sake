//! WSAStartup の版の決め方 (`negotiate`) の性質。Windows 実機との照合は guest/wsastart.c の縦断試験。

use super::negotiate;

/// 測った版だけを受け、使う版は 2.2 を超えず、1.1 だけがソケットの最大数を持ち、主の版 0 だけが扱えない。
#[kani::proof]
#[kani::unwind(1)]
fn ws2_startup_versions() {
    let requested: u16 = kani::any();
    let Some(negotiated) = negotiate(requested) else {
        assert!(!matches!(requested, 0x0000 | 0x0101 | 0x0002 | 0x0202 | 0x0303));
        return;
    };
    assert!(matches!(requested, 0x0000 | 0x0101 | 0x0002 | 0x0202 | 0x0303));
    assert_eq!(negotiated.supported, requested != 0);
    assert!(negotiated.version == 0x0101 || negotiated.version == 0x0002 || negotiated.version == 0x0202);
    assert_eq!(negotiated.max_sockets != 0, requested == 0x0101);
    assert_eq!(negotiated.max_udp != 0, requested == 0x0101);
}
