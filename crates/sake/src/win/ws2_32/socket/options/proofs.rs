//! ソケットの設定の答え (`option_of`・`got`・`swapped`) の性質。Windows 実機との照合は guest/sockopen.c・sockend.c の縦断試験。

use super::{Got, Kind, SocketOption, got, option_of, swapped};

/// 全ての長さで、値を書くのは入れ物に収まるときだけで、入れ替えは二度で元の 16 ビットに戻る。
#[kani::proof]
#[kani::unwind(5)]
fn ws2_option_answers() {
    let level: u32 = kani::any();
    let name: u32 = kani::any();
    let length: u32 = kani::any();
    let kind = if kani::any() { Kind::Stream { nodelay: kani::any() } } else { Kind::Datagram };
    if let Some(option) = option_of(level, name) {
        assert_eq!(option == SocketOption::NoDelay, level == 6);
        match got(kind, option, length) {
            Got::Byte(byte) => assert!(length >= 1 && byte <= 1 && level == 6),
            Got::Word(word) => assert!(length >= 4 && word <= 2 && level == 0xFFFF),
            Got::Refused(error, told) => {
                assert!(matches!(error.number(), 10014 | 10022));
                assert_eq!(told.is_some(), error.number() == 10022);
            }
        }
    }
    let value: u32 = kani::any();
    assert_eq!(swapped(swapped(value)), value & 0xFFFF);
    assert_eq!(swapped(0x1234), 0x3412);
}
