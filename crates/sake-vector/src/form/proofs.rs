//! 描画先とビットマップの形式・大きさ・一インチの点の数の規則の、全ての番号と数についての証明。

use super::{Requested, Window};
use super::*;

fn any() -> Real {
    Real::from_bits(kani::any())
}

/// 全ての番号: 作れるウィンドウの描画先の形式は 0・RGBA・BGRA だけで、決まる透けは掛けた色か見ない色。記述の番号は知る印だけ。
#[kani::proof]
#[kani::unwind(12)]
fn d2d_window_targets() {
    let (code, alpha): (u32, u32) = (kani::any(), kani::any());
    match window_format(Requested { code, alpha }) {
        Ok(Ok(format)) => {
            assert!(matches!(code, 0 | RGBA | BGRA) && matches!(alpha, 0 | 1 | 3));
            assert!(format.code == if code == 0 { BGRA } else { code } && format.alpha == if alpha == 0 { IGNORED } else { alpha });
        }
        Ok(Err(failure)) => assert!((failure == E_INVALIDARG) == (alpha > 3) && (failure == E_INVALIDARG || failure == UNSUPPORTED_FORMAT)),
        Err(_) => assert!(!WINDOW_MEASURED.contains(&code)),
    }
    let (kind, usage, level, present): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    assert!(known_window(Window { kind, usage, level, present }) == (kind < 3 && usage < 4 && present < 4 && [0, 0x9100, 0xA000].contains(&level)));
}

/// 全ての番号: DC の描画先は BGRA の掛けた色か見ない色だけ。
#[kani::proof]
#[kani::unwind(12)]
fn d2d_dc_targets() {
    let (code, alpha): (u32, u32) = (kani::any(), kani::any());
    match dc_format(Requested { code, alpha }) {
        Ok(Ok(format)) => assert!(code == BGRA && matches!(alpha, 1 | 3) && format.code == code && format.alpha == alpha),
        Ok(Err(failure)) => assert!(failure == UNSUPPORTED_FORMAT && (code == 0 || code == RGBA || matches!(alpha, 0 | 2))),
        Err(_) => assert!(code != BGRA || alpha > 3),
    }
}

/// 全ての番号: 合わせた描画先は、頼まない形式と透けに親の形式と掛けた色を使い、作れる形式は同じ番号のビットマップにも作れる。
#[kani::proof]
#[kani::unwind(16)]
fn d2d_child_formats() {
    let parent = Format { code: kani::any(), alpha: kani::any() };
    kani::assume(matches!(parent.code, RGBA | BGRA) && matches!(parent.alpha, PREMULTIPLIED | IGNORED));
    let (code, alpha): (u32, u32) = (kani::any(), kani::any());
    match child_format(parent, Requested { code, alpha }) {
        Ok(Ok(format)) => {
            assert!(format.code == if code == 0 { parent.code } else { code });
            assert!(format.alpha == if alpha == 0 { PREMULTIPLIED } else { alpha });
            assert!(bitmap_format([1, 1], Requested { code: format.code, alpha: format.alpha }) == Ok(Ok(format)));
        }
        Ok(Err(failure)) => assert!(failure == UNSUPPORTED_FORMAT && CHILD_MEASURED.contains(&code) && (code != 0 || alpha == 2 || alpha > 3)),
        Err(_) => assert!(!CHILD_MEASURED.contains(&code)),
    }
}

/// 全ての番号と大きさ: 作れる組は頼んだとおりで、一画素は 1 から 16 バイト、色の位置はその中の別々のバイトになる。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_bitmap_formats() {
    let (sides, code, alpha): ([u32; 2], u32, u32) = (kani::any(), kani::any(), kani::any());
    match bitmap_format(sides, Requested { code, alpha }) {
        Ok(Ok(format)) => {
            assert!(format == Format { code, alpha } && (1..=3).contains(&alpha));
            assert!((1..=16).contains(&format.bytes()) && format.order().is_some() == matches!(code, RGBA | BGRA));
            if let Some(order) = format.order() {
                assert!(format.bytes() == 4 && order[0] ^ order[2] == 2 && order[1] == 1 && order[3] == 3);
            }
        }
        Ok(Err(E_INVALIDARG)) => assert!(code == BLOCKS && sides.iter().any(|side| side % 4 != 0)),
        Ok(Err(failure)) => assert!(failure == UNSUPPORTED_FORMAT),
        Err(_) => assert!(code != 0 && !matches!(code, RGBA | BGRA | COVERAGE)),
    }
}

/// 全ての数の組: どちらも 0 なら元の値、どちらも正ならそのまま、他は断る。
#[kani::proof]
#[kani::unwind(3)]
fn d2d_dots() {
    let (across, down) = (any(), any());
    let answer = dots([across, down], [DPI; 2]);
    let positive = |value: Real| value.bits().wrapping_sub(1) < 0x7F80_0000;
    if across.bits() << 1 == 0 && down.bits() << 1 == 0 {
        assert!(answer == Some([DPI; 2]));
    } else {
        assert!(answer == (positive(across) && positive(down)).then_some([across, down]));
    }
}

/// 全ての数: 切り上げは値以上の最小の整数で、範囲の外と NaN は断る。長さを頼まない大きさは画素と親の点の数のままで、負か NaN の長さは断る。
#[kani::proof]
#[kani::unwind(3)]
fn d2d_child_extents() {
    let value = any();
    match raised(value) {
        Some(whole) => {
            assert!(whole <= LARGEST && value.at_most(count(whole)));
            assert!(if whole == 0 { (-Real::ONE).below(value) } else { count(whole - 1).below(value) });
        }
        None => assert!(!(-Real::ONE).below(value) || count(LARGEST).below(value)),
    }
    let (held, asked): (u32, u32) = (kani::any(), kani::any());
    kani::assume(held <= LARGEST);
    let own = |pixels: u32| Extent { pixels, scale: Real::ONE, dots: DPI };
    assert!(extent(Wish { dips: None, pixels: None }, held, DPI) == Ok(own(held)));
    assert!(extent(Wish { dips: None, pixels: Some(asked) }, held, DPI) == if asked > LARGEST { Err(TOO_LARGE) } else { Ok(own(asked)) });
    let negative = any();
    kani::assume(negative.below(Real::ZERO) || !negative.at_most(negative));
    kani::assume(asked <= LARGEST);
    assert!(extent(Wish { dips: Some(negative), pixels: Some(asked) }, held, DPI) == Err(E_INVALIDARG));
}
