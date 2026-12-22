//! 装置のビットマップの Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

use crate::win::gdi32::surface::Rgb;
use crate::win::gdi32::{Device, Format, Spare};

/// GetBitmapBits の 32 ビットの並び: 画素ごとに青・緑・赤と、残した上の 8 ビット (無ければ 0) の 4 バイト。
#[kani::proof]
#[kani::unwind(10)]
fn gdi_screen_bits_spare() {
    let colors: [(u8, u8, u8); 2] = kani::any();
    let spare: [u8; 2] = kani::any();
    let kept: bool = kani::any();
    let pixels = colors.iter().map(|&(red, green, blue)| Rgb { red, green, blue }).collect();
    let device = Device { width: 2, height: 1, format: Format::Screen, pixels, spare: if kept { Spare::Kept(spare.to_vec()) } else { Spare::Zero } };
    let bytes = super::screen_bits(&device).unwrap();
    assert_eq!(bytes.len(), 8);
    for index in 0..2 {
        let (red, green, blue) = colors[index];
        let top = if kept { spare[index] } else { 0 };
        assert_eq!(bytes[index * 4..index * 4 + 4], [blue, green, red, top]);
    }
}

/// 写す行の数: 始めの走査線から画像の上の端までに収め、上から下の SetDIBits だけが渡した行の数をバッファの行の数にする。
/// 任意の画像の高さ・始めの走査線・行の数・向き。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_dibits_rows() {
    use super::dibits::{Direction, transfer_rows};
    use crate::win::gdi32::surface::{Depth, Layout};
    let (height, start, lines): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let (read, down): (bool, bool) = (kani::any(), kani::any());
    let direction = if read { Direction::Read } else { Direction::Write };
    let Some(layout) = Layout::new(1, if down { -1 } else { 1 }, Depth::Rgb32) else { unreachable!() };
    let (count, rows) = transfer_rows(direction, layout, height, start, lines);
    assert!(count <= lines && u64::from(start) + u64::from(count) <= u64::from(height.max(start)));
    assert!(count == lines || u64::from(start) + u64::from(count) == u64::from(height) || (count == 0 && start >= height));
    assert_eq!(rows, if !read && down { lines } else { count });
}

/// 塗った画素だけが塗った値になり、測っていない描画で書いた画素だけが分からなくなり、残した値と白黒のビットマップは変わらないこと。
#[kani::proof]
#[kani::unwind(6)]
fn gdi_spare_painted() {
    const COUNT: usize = 3;
    let black = Rgb { red: 0, green: 0, blue: 0 };
    let format = if kani::any() { Format::Screen } else { Format::Mono };
    let mut device = Device { width: 3, height: 1, format, pixels: vec![black; COUNT], spare: Spare::Zero };
    let range = || {
        let (start, end): (usize, usize) = (kani::any(), kani::any());
        kani::assume(start <= end && end <= COUNT);
        start..end
    };
    let (first, second) = (range(), range());
    let top: u8 = kani::any();
    device.paint_spare(first.clone(), top);
    let painted = matches!(device.spare, Spare::Painted(_));
    assert_eq!(painted, format == Format::Screen && top != 0);
    device.forget_spare(second.clone());
    for index in 0..COUNT {
        let wanted = if !painted {
            Some(0)
        } else if second.contains(&index) {
            None
        } else {
            Some(if first.contains(&index) { top } else { 0 })
        };
        assert_eq!(device.spare_of(index), wanted);
    }
}

/// 画面の大きさの番号は画面の画素の数、長さの番号は 96 DPI での mm (四捨五入)、他の番号は測った値のまま。任意の番号と値。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_caps_follow_the_screen() {
    use crate::run::Screen;
    let index: i32 = kani::any();
    let value: i32 = kani::any();
    let screen = if kani::any() { Screen::Xga } else { Screen::Hd };
    let (width, height) = screen.size();
    let got = super::caps_on(screen, index, value);
    let rounds = |length: i32, pixels: i32| (length * 960 - pixels * 254).abs() * 2 <= 960;
    match index {
        8 | 118 => assert_eq!(got, width),
        10 | 117 => assert_eq!(got, height),
        4 => assert!(rounds(got, width)),
        6 => assert!(rounds(got, height)),
        _ => assert_eq!(got, value),
    }
}
