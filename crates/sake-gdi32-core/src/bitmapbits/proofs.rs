//! 装置のビットマップのビット列の Kani ハーネス。

use sake_raster::color::Rgb;

use crate::state::{Device, Format, Spare};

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
