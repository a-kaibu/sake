//! wsprintfA・wsprintfW の幅の詰め方 (`fill_of`) と、整数の書式で測っていない組 (`integer_unmeasured`) の全ての入力についての
//! 性質。書式の読み方、引数の読み込み、数字の作り方と Windows 実機との照合は guest/trialmisc.c の縦断試験。

use super::{Encoding, Fill, Spec, ascii, character, fill_of, integer_unmeasured};

fn any_spec() -> Spec {
    Spec {
        left: kani::any(),
        zero: kani::any(),
        prefix: kani::any(),
        width: kani::any(),
        precision: if kani::any() { Some(kani::any()) } else { None },
        short: kani::any(),
        long: kani::any(),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn printf_fill_and_refusal() {
    let spec = any_spec();
    let length: usize = kani::any();
    let (place, fill) = fill_of(spec, length);
    // 書く長さは幅と元の長さの大きい方。
    assert_eq!(length.saturating_add(fill), length.max(spec.width).max(length));
    assert_eq!(fill == 0, spec.width <= length);
    assert_eq!(place == Fill::After, spec.left);
    assert_eq!(place == Fill::Zeros, !spec.left && spec.zero);
    let kind: u8 = kani::any();
    kani::assume(matches!(kind, b'd' | b'i' | b'u' | b'x' | b'X'));
    let value: u32 = kani::any();
    let unmeasured = integer_unmeasured(kind, spec, value);
    // 測った組: 精度が無く、# は幅も 0 埋めも無い 16 進だけ、0 埋めは左寄せでなく負でない数、h は 16 ビットの値。
    let signed = kind == b'd' || kind == b'i';
    let fits_short = value <= 0xFFFF || (signed && value >= 0xFFFF_8000);
    let measured = spec.precision.is_none()
        && !(spec.prefix && (spec.width != 0 || spec.zero || kind == b'd' || kind == b'i' || kind == b'u'))
        && !(spec.zero && spec.left)
        && !(spec.short && !fits_short)
        && !(spec.zero && signed && value >= 0x8000_0000);
    assert_eq!(unmeasured, !measured);
}

/// 文字の単位: ASCII は 128 より小さい単位だけ、`%c` は A 版が 1 バイト、W 版が一単位に収まる引数だけをそのまま渡す。任意の値。
#[kani::proof]
#[kani::unwind(1)]
fn printf_units() {
    let unit: u16 = kani::any();
    assert_eq!(ascii(unit).map(u16::from), (unit < 128).then_some(unit));
    let value: u32 = kani::any();
    assert_eq!(character(Encoding::Ansi, value).map(u32::from), (value < 0x100).then_some(value));
    assert_eq!(character(Encoding::Wide, value).map(u32::from), (value < 0x1_0000).then_some(value));
}
