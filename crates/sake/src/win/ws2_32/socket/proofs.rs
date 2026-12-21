//! `socket` の引数の決め方 (`choose`) の性質。Windows 実機との照合は guest/sockopen.c の縦断試験。

use super::{Choice, Kind, choose};
use crate::win::error::WinError;

/// 全ての引数で、作るのは IPv4 と IPv6 の TCP と UDP だけで、測った誤りは測ったエラーになる。
#[kani::proof]
#[kani::unwind(1)]
fn ws2_socket_choices() {
    let family: u32 = kani::any();
    let kind: u32 = kani::any();
    let protocol: u32 = kani::any();
    match choose(family, kind, protocol) {
        Choice::Make(Kind::Stream { nodelay }) => {
            assert!(!nodelay && kind == 1 && (protocol == 0 || protocol == 6));
            assert!(family == 2 || family == 23);
        }
        Choice::Make(Kind::Datagram) => {
            assert!(kind == 2 && (protocol == 0 || protocol == 17));
            assert!(family == 2 || family == 23);
        }
        Choice::Refuse(error) => assert!(matches!(error.number(), 10022 | 10043 | 10044 | 10047)),
        Choice::Unmeasured => {}
    }
    assert!(choose(77, 1, 0) == Choice::Refuse(WinError::WSA_FAMILY_NOT_SUPPORTED));
    assert!(choose(2, 77, 0) == Choice::Refuse(WinError::WSA_KIND_NOT_SUPPORTED));
    assert!(choose(2, 1, 17) == Choice::Refuse(WinError::WSA_PROTOCOL_NOT_SUPPORTED));
    assert!(choose(0, 0, 0) == Choice::Refuse(WinError::WSA_INVALID));
    assert!(choose(0, 1, 0) == Choice::Refuse(WinError::WSA_INVALID));
}
