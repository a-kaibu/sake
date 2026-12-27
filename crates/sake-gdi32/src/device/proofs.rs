//! 装置のビットマップの Kani ハーネス。

use sake_gdi32_core::surface::Rgb;
use sake_gdi32_core::state::{Device, Format, Spare};

/// GetBitmapBits の 32 ビットの並び: 画素ごとに青・緑・赤と、残した上の 8 ビット (無ければ 0) の 4 バイト。
#[kani::proof]
#[kani::unwind(10)]
fn gdi_screen_bits_spare() {
    let colors: [(u8, u8, u8); 2] = kani::any();
    let spare: [u8; 2] = kani::any();
    let kept: bool = kani::any();
    let pixels = colors.iter().map(|&(red, green, blue)| Rgb { red, green, blue }).collect();
    let device = Device { width: 2, height: 1, format: Format::Screen, pixels, spare: if kept { Spare::Kept(spare.to_vec()) } else { Spare::Zero } };
    let bytes = super::screen_bits(&device);
    assert_eq!(bytes.len(), 8);
    for index in 0..2 {
        let (red, green, blue) = colors[index];
        let top = if kept { spare[index] } else { 0 };
        assert_eq!(bytes[index * 4..index * 4 + 4], [blue, green, red, top]);
    }
}

/// 画面の大きさの番号は画面の画素の数、長さの番号は 96 DPI での mm (四捨五入)、他の番号は測った値のまま。任意の番号と値。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_caps_follow_the_screen() {
    use sake::run::Screen;
    let index: i32 = kani::any();
    let value: i32 = kani::any();
    let screen: Screen = kani::any();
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
