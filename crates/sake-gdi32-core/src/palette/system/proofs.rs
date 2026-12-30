//! 装置のパレットと近い色の証明。

use super::system_entry;
use crate::colorref::{BLACK, ColorRef};
use crate::surface::Quad;

/// 装置のパレット: 任意の番号で、前の 10 個と後ろの 10 個だけが標準のパレットの色。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_palette() {
    let standard: [u32; 20] = kani::any();
    let index: u32 = kani::any();
    let expected = match index {
        0..=9 => standard[index as usize],
        246..=255 => standard[index as usize - 236],
        _ => 0,
    };
    assert_eq!(system_entry(&standard, index), expected);
}

/// 描く色: 直の色は下の 24 ビット、パレットの外の番号と色表の無い転送先の番号は黒、色表の外の番号は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_colorref_drawn() {
    let entries: [u32; 2] = kani::any();
    let table = [Quad { blue: 1, green: 2, red: 3, reserved: 0 }, Quad { blue: 4, green: 5, red: 6, reserved: 0 }];
    let color: u32 = kani::any();
    let empty: bool = kani::any();
    let got = ColorRef::new(color).color(&entries, if empty { &[] } else { &table });
    let index = (color & 0xFFFF) as usize;
    match (color >> 24 & 1, color & 0x10FF_0000 == 0x10FF_0000) {
        (1, _) if index < 2 => assert!(got.is_ok_and(|got| got.colorref() == entries[index] & 0x00FF_FFFF)),
        (0, false) => assert!(got.is_ok_and(|got| got.colorref() == color & 0x00FF_FFFF)),
        (0, true) if !empty && index < 2 => assert!(got.is_ok_and(|got| got == table[index].rgb())),
        (0, true) if !empty => assert!(got.is_err()),
        _ => assert!(got.is_ok_and(|got| got == BLACK)),
    }
}
