//! 画面の装置のパレットと近い色の証明。

use super::{animated, nearest_entry, resized, system_entry};
use crate::win::gdi32::colorref::{BLACK, ColorRef};
use crate::win::gdi32::palette::DEFAULT_ENTRIES;
use crate::win::gdi32::surface::{Quad, Rgb};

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

/// 描く色: 直の色は下の 24 ビット、パレットの外の番号と色表の無い転送先の番号は黒、色表の外の番号は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_colorref_drawn() {
    let entries: [u32; 2] = kani::any();
    let table = [Quad { blue: 1, green: 2, red: 3, reserved: 0 }, Quad { blue: 4, green: 5, red: 6, reserved: 0 }];
    let color: u32 = kani::any();
    let empty: bool = kani::any();
    let got = ColorRef(color).color(&entries, if empty { &[] } else { &table });
    let index = (color & 0xFFFF) as usize;
    match (color >> 24 & 1, color & 0x10FF_0000 == 0x10FF_0000) {
        (1, _) if index < 2 => assert!(got.is_ok_and(|got| got.colorref() == entries[index] & 0x00FF_FFFF)),
        (0, false) => assert!(got.is_ok_and(|got| got.colorref() == color & 0x00FF_FFFF)),
        (0, true) if !empty && index < 2 => assert!(got.is_ok_and(|got| got == table[index].rgb())),
        (0, true) if !empty => assert!(got.is_err()),
        _ => assert!(got.is_ok_and(|got| got == BLACK)),
    }
}

/// AnimatePalette の書き換え: 任意の 4 項目・始まり・2 つの色で、PC_RESERVED の印のある範囲の項目だけが対応する色になる。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_palette_animated() {
    let before: [u32; 4] = kani::any();
    let words: [[u8; 4]; 2] = kani::any();
    let start: usize = kani::any();
    kani::assume(start <= 5);
    let mut after = before;
    animated(&mut after, start, &words);
    let at: usize = kani::any();
    kani::assume(at < 4);
    let reached = at >= start && at - start < 2 && before[at] & super::PC_RESERVED != 0;
    assert_eq!(after[at], if reached { u32::from_le_bytes(words[at - start]) } else { before[at] });
}

/// ResizePalette の数: 2 項目から、0 と上限を超える任意の数では変わらず、1・2・4 では前の項目を残して増えた項目が 0 になる。
#[kani::proof]
#[kani::unwind(9)]
fn gdi_palette_resized() {
    let before: [u32; 2] = kani::any();
    let refused: u32 = kani::any();
    kani::assume(refused == 0 || refused > 1024);
    let mut entries = before.to_vec();
    assert!(!resized(&mut entries, refused) && entries[..] == before[..]);
    for count in [1usize, 2, 4] {
        let mut entries = before.to_vec();
        assert!(resized(&mut entries, count as u32) && entries.len() == count);
        let at: usize = kani::any();
        kani::assume(at < count);
        assert_eq!(entries[at], if at < 2 { before[at] } else { 0 });
    }
}

/// 画面は装置のパレットを持たない: 全ての画面で RASTERCAPS に RC_PALETTE が無く、パレットの使い方の答えは SYSPAL_ERROR。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_no_system_palette() {
    use crate::run::Screen;
    let screen = if kani::any() { Screen::Xga } else { Screen::Hd };
    let raster = crate::win::gdi32::device::told_cap(screen, 38);
    assert!(raster & 0x100 == 0 && super::NO_PALETTE == 0);
}
