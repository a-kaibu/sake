//! `socket` の引数の決め方 (`choose`) の性質。Windows 実機との照合は guest/sockopen.c の縦断試験。

use super::{Asked, Choice, Got, Kind, Named, Refusal, SocketOption, choose, got, option_of};

/// 全ての引数で、作るのは IPv4 と IPv6 の TCP と UDP だけで、測った誤りは測ったエラーになる。
#[kani::proof]
#[kani::unwind(1)]
fn socket_choices() {
    let family: u32 = kani::any();
    let kind: u32 = kani::any();
    let protocol: u32 = kani::any();
    match choose(Asked { family, kind, protocol }) {
        Choice::Make(Kind::Stream { nodelay }) => {
            assert!(!nodelay && (kind == 1 && (protocol == 0 || protocol == 6) || kind == 0 && (protocol == 0 || protocol == 6)));
            assert!(family == 2 || family == 23 || family == 0 && protocol != 0);
        }
        Choice::Make(Kind::Datagram) => {
            assert!(kind == 2 && (protocol == 0 || protocol == 17) || kind == 0 && protocol == 17);
            assert!(family == 2 || family == 23 || family == 0 && protocol != 0);
        }
        Choice::Refuse(refusal) => assert!(refusal != Refusal::Fault),
        Choice::Unmeasured => {}
    }
    assert!(choose(Asked { family: 77, kind: 1, protocol: 0 }) == Choice::Refuse(Refusal::FamilyNotSupported));
    assert!(choose(Asked { family: 2, kind: 77, protocol: 0 }) == Choice::Refuse(Refusal::KindNotSupported));
    assert!(choose(Asked { family: 2, kind: 1, protocol: 17 }) == Choice::Refuse(Refusal::ProtocolNotSupported));
    assert!(choose(Asked { family: 0, kind: 0, protocol: 0 }) == Choice::Refuse(Refusal::Invalid));
    assert!(choose(Asked { family: 0, kind: 1, protocol: 0 }) == Choice::Refuse(Refusal::Invalid));
}

/// 全ての長さで、値を書くのは入れ物に収まるときだけ。
#[kani::proof]
#[kani::unwind(5)]
fn option_answers() {
    let level: u32 = kani::any();
    let name: u32 = kani::any();
    let length: u32 = kani::any();
    let kind = if kani::any() { Kind::Stream { nodelay: kani::any() } } else { Kind::Datagram };
    if let Some(option) = option_of(Named { level, name }) {
        assert_eq!(option == SocketOption::NoDelay, level == 6);
        match got(kind, option, length) {
            Got::Byte(byte) => assert!(length >= 1 && byte <= 1 && level == 6),
            Got::Word(word) => assert!(length >= 4 && word <= 2 && level == 0xFFFF),
            Got::Refused(refusal, told) => {
                assert!(matches!(refusal, Refusal::Invalid | Refusal::Fault));
                assert_eq!(told.is_some(), refusal == Refusal::Invalid);
            }
        }
    }
}
