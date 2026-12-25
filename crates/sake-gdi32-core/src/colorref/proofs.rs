//! COLORREF の証明。

use super::{ColorRef, Kind};

/// COLORREF の印の意味は、値の全てで測った規則のとおり。色から作った COLORREF はその色のまま戻る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_colorref_kinds() {
    let word: u32 = kani::any();
    let color = ColorRef::new(word);
    assert!(color.word() == word);
    let index = word & 0xFFFF;
    match color.kind() {
        Kind::Table(got, rgb) => assert!(word & 0x11FF_0000 == 0x10FF_0000 && u32::from(got) == index && rgb.colorref() == word & 0x00FF_FFFF),
        Kind::Palette(got) => assert!(word >> 24 & 1 == 1 && u32::from(got) == index),
        Kind::Rgb(rgb) => assert!(word >> 24 & 1 == 0 && word & 0x10FF_0000 != 0x10FF_0000 && ColorRef::of(rgb).word() == word & 0x00FF_FFFF),
    }
    match (color.plain(), color.kind()) {
        (Some(plain), Kind::Rgb(rgb)) => assert!(plain == rgb),
        (None, Kind::Palette(_) | Kind::Table(..)) => {}
        _ => panic!("赤・緑・青の色だけを答える"),
    }
}
