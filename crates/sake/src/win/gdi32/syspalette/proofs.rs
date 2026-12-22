//! 画面の装置のパレットと近い色の証明。

use super::{nearest_entry, system_entry};
use crate::win::gdi32::colorref::{BLACK, Named, drawn, named};
use crate::win::gdi32::palette::DEFAULT_ENTRIES;
use crate::win::gdi32::surface::Rgb;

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

/// 最も近い項目: 三つの任意の項目で、選んだ項目より近い項目は無く、同じ距離なら前の項目。
#[kani::proof]
#[kani::unwind(4)]
#[kani::solver(cadical)]
fn gdi_nearest_entry() {
    let entries: [u32; 3] = kani::any();
    let wanted = Rgb { red: kani::any(), green: kani::any(), blue: 0 };
    kani::assume(entries.iter().all(|entry| entry & 0x00FF_0000 == 0));
    let found = nearest_entry(&entries, wanted, false).unwrap() as usize;
    let distance = |entry: u32| {
        let part = |shift: u32, value: u8| (i32::from((entry >> shift) as u8) - i32::from(value)).pow(2);
        part(0, wanted.red) + part(8, wanted.green)
    };
    for at in 0..entries.len() {
        assert!(distance(entries[found]) <= distance(entries[at]));
        assert!(at >= found || distance(entries[at]) > distance(entries[found]));
    }
}

/// COLORREF の種類: 任意の値で、上の 16 ビットだけで決まり、番号と色は下のビットそのまま。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_colorref_kinds() {
    let color: u32 = kani::any();
    match named(color) {
        Named::Direct(rgb) => {
            assert!(color >> 24 & 1 == 0 && !(color >> 28 & 1 == 1 && color >> 16 & 0xFF == 0xFF));
            assert_eq!(rgb.colorref(), color & 0x00FF_FFFF);
        }
        Named::Entry(index) => {
            assert_eq!(color >> 24 & 1, 1);
            assert_eq!(u32::from(index), color & 0xFFFF);
        }
        Named::Table(index, rgb) => {
            assert!(color >> 24 & 1 == 0 && color >> 28 & 1 == 1 && color >> 16 & 0xFF == 0xFF);
            assert_eq!(u32::from(index), color & 0xFFFF);
            assert_eq!(rgb.colorref(), color & 0x00FF_FFFF);
        }
    }
}

/// DC のブラシとペンの色: 直の色は下の 24 ビット、パレットの外の番号と色表の番号は黒。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_colorref_drawn() {
    let entries: [u32; 2] = kani::any();
    let color: u32 = kani::any();
    let got = drawn(color, &entries);
    match (color >> 24 & 1, color & 0x10FF_0000 == 0x10FF_0000) {
        (1, _) if color & 0xFFFF < 2 => assert_eq!(got.colorref(), entries[(color & 0xFFFF) as usize] & 0x00FF_FFFF),
        (0, false) => assert_eq!(got.colorref(), color & 0x00FF_FFFF),
        _ => assert_eq!(got, BLACK),
    }
}
