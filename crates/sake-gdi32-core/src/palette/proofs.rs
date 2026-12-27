//! 論理パレットの計算の証明。

use super::{animated, nearest_entry, resized};
use sake_raster::color::Rgb;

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
