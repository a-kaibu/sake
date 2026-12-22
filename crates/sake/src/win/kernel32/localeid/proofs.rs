//! 地域の番号と名前の形の見分け方の証明。Windows 実機との照合は guest/localeids.c と guest/localetab.c の縦断試験。

use super::{Place, folded, is_default, joined, next_place};

/// 既定の地域を指す番号は、実機で既定の地域になった 17 個だけ。
#[kani::proof]
#[kani::unwind(18)]
fn default_locale_ids() {
    const DEFAULTS: [u32; 17] = [0, 0x400, 0x800, 0xC00, 0x1000, 0x2000, 0x2400, 0x2800, 0x2C00, 0x3000, 0x3400, 0x3800, 0x3C00, 0x4000, 0x4400, 0x4800, 0x4C00];
    let id: u32 = kani::any();
    assert!(is_default(id) == DEFAULTS.contains(&id));
}

/// 比べる形は、英字の大小と `_`・`-` だけを同じにする。
#[kani::proof]
#[kani::unwind(1)]
fn folded_name_units() {
    let (one, two): (u16, u16) = (kani::any(), kani::any());
    let letter = |unit: u16| u8::try_from(unit).is_ok_and(|byte| byte.is_ascii_alphabetic());
    let joiner = |unit: u16| unit == 0x2D || unit == 0x5F;
    let same = one == two || (letter(one) && letter(two) && one ^ two == 0x20) || (joiner(one) && joiner(two));
    assert!((folded(one) == folded(two)) == same);
}

/// 全ての所と部分: 置ける部分は RFC 5646 の並びだけで、一文字の部分だけが続きを要る。
#[kani::proof]
#[kani::unwind(1)]
fn locale_name_places() {
    let place = match kani::any::<u8>() {
        0 => Place::Start,
        1 => Place::Language,
        2 => Place::Script,
        3 => Place::Single,
        _ => Place::Open,
    };
    let (len, letters, digits): (usize, bool, bool) = (kani::any(), kani::any(), kani::any());
    kani::assume(!(letters && digits) || len == 0);
    let next = next_place(place, len, letters, digits);
    let free = matches!(place, Place::Single | Place::Open);
    assert_eq!(next.is_some(), match place {
        Place::Single | Place::Open => len >= 1 && len <= 8,
        Place::Start => letters && len >= 1 && len <= 3,
        Place::Language => letters && matches!(len, 1 | 2 | 4) || digits && len == 3,
        Place::Script => letters && matches!(len, 1 | 2) || digits && len == 3,
    });
    if let Some(next) = next {
        assert_eq!(next == Place::Single, !free && len == 1);
        assert_eq!(next == Place::Language, place == Place::Start && len > 1);
        assert_eq!(next == Place::Script, place == Place::Language && len == 4);
    }
}

/// 全ての所と区切り: `-` はどこにでも、`_` は言語と文字の種類の後の他に置けて、他の字は区切りにならない。
#[kani::proof]
#[kani::unwind(1)]
fn locale_name_joiners() {
    let place = match kani::any::<u8>() {
        0 => Place::Start,
        1 => Place::Language,
        2 => Place::Script,
        3 => Place::Single,
        _ => Place::Open,
    };
    let joiner: u16 = kani::any();
    let good = joined(place, joiner);
    assert!(!good || folded(joiner) == 0x2D);
    assert!(joiner != 0x2D || good);
    assert!(joiner != 0x5F || good == (place == Place::Single || place == Place::Open));
}
