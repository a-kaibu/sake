//! 画面の装置のパレットと近い色の証明。

use super::system_entry;
use crate::colorref::{BLACK, ColorRef};
use crate::palette::DEFAULT_ENTRIES;
use crate::surface::{Quad, Rgb};

/// 装置のパレット: 任意の番号で、前の 10 個と後ろの 10 個だけが標準のパレットの色。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_system_palette() {
    let index: u32 = kani::any();
    let expected = match index {
        0..=9 => DEFAULT_ENTRIES[index as usize],
        246..=255 => DEFAULT_ENTRIES[index as usize - 236],
        _ => 0,
    };
    assert_eq!(system_entry(index), expected);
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

/// 画面は装置のパレットを持たない: 全ての画面で RASTERCAPS に RC_PALETTE が無く、パレットの使い方の答えは SYSPAL_ERROR。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_no_system_palette() {
    use sake::run::Screen;
    let screen = if kani::any() { Screen::Xga } else { Screen::Hd };
    let raster = crate::device::told_cap(screen, 38);
    assert!(raster & 0x100 == 0 && super::NO_PALETTE == 0);
}
