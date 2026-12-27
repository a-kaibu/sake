//! メニュー全体の欄の、任意の値についての性質。

use super::{Header, Mim, Whole, sound, usable};

/// 任意の欄と旗: 旗のある欄だけが替わり、語との行き来で何も失わない。並べ方を変えない欄は番号とデータだけ。
#[kani::proof]
#[kani::unwind(6)]
fn user_menu_whole_fields() {
    let (old, new, mask): ([u32; 5], [u32; 5], u32) = kani::any();
    let kept = Whole::of(old).words();
    let got = Whole::of(old).replaced(Whole::of(new), mask).words();
    // dwStyle・cyMax・hbrBack・dwContextHelpID・dwMenuData の旗。
    for (at, flag) in [0x10u32, 0x01, 0x02, 0x04, 0x08].into_iter().enumerate() {
        assert_eq!(kept[at], old[at]);
        assert_eq!(got[at], if mask & flag == 0 { old[at] } else { new[at] });
    }
    assert_eq!(Whole::of(old).plain(), old[0] == 0 && old[1] == 0 && old[2] == 0);
}

/// 任意の頭: 通るのは、大きさが 28 で、旗が 0x8000001F の中にあり、様式を書くなら様式が上の 6 ビットだけのとき。
#[kani::proof]
#[kani::unwind(1)]
fn user_menu_whole_header() {
    let (size, mask, style): (u32, u32, u32) = kani::any();
    let known = mask % 0x8000_0000 < 0x20;
    let styled = mask / 0x10 % 2 == 1;
    assert_eq!(sound(Header { size, mask: Mim(mask), style }), size == 28 && known && (!styled || style % 0x0400_0000 == 0));
}

/// 任意の状態と旗: 灰色か選べない項目を答えるのは、GMDI_USEDISABLED のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_menu_default_usable() {
    let (state, flags): (u32, u32) = kani::any();
    assert_eq!(usable(state, flags), state % 4 == 0 || flags % 2 == 1);
}
