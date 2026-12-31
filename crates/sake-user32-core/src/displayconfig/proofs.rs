//! 画面の構成の関数の証明。Windows 実機との照合は guest/dispcfg.c の縦断試験。

use super::{MODES, Read, path, read_flags};

/// 旗は下の三つのビットがちょうど一つのときだけ問いになり、仮想の形は 0x10。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn user_display_config_flags() {
    let flags: u32 = kani::any();
    let low = flags & 7;
    match read_flags(flags) {
        Read::Asked(request) => {
            assert!(low == 1 || low == 2 || low == 4);
            assert_eq!(flags & !0x37, 0);
            assert_eq!(request.aware, flags & 0x10 != 0);
        }
        Read::Invalid => assert!(low != 1 && low != 2 && low != 4),
        Read::Unmeasured => assert!(flags & !0x37 != 0),
    }
}

/// 経路の形の番号は、その形が入るときだけ書く。任意の入れ物の数。
#[kani::proof]
#[kani::unwind(1)]
fn user_display_config_path() {
    let room: u32 = kani::any();
    let words = path(room, kani::any());
    assert_eq!(words[3].is_some(), room >= MODES);
    assert_eq!(words[8].is_some(), room >= 1);
}

/// 大きい番号は知らない種類で、測った番号は大きさを持つ照会。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_display_config_kind() {
    super::device::kind_is_total(kani::any());
}
