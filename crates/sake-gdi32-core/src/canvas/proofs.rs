//! 描く先の Kani ハーネス。

use crate::dc::Hgdi;
use crate::state::{Device, Format, Spare};

/// 装置のビットマップの描画先: 上の 8 ビットを覚えていてもいなくても、32 ビットの上から下への並びと形式をそのまま返す。
#[kani::proof]
#[kani::unwind(10)]
fn gdi_device_pixels_spare() {
    let width: u32 = kani::any();
    let height: u32 = kani::any();
    kani::assume(width >= 1 && width <= 4 && height >= 1 && height <= 4);
    let kept: bool = kani::any();
    let format = if kani::any() { Format::Screen } else { Format::Mono };
    let device = Device { width, height, format, pixels: Vec::new(), spare: if kept { Spare::Kept(Vec::new()) } else { Spare::Zero } };
    let handle: u32 = kani::any();
    match super::device_pixels(Hgdi(handle), &device) {
        Ok(super::Pixels::Device { bitmap, layout, format: got }) => {
            assert_eq!(bitmap, Hgdi(handle));
            assert_eq!(got, format);
            assert_eq!((layout.width(), layout.height(), layout.top_down()), (width, height, true));
        }
        _ => panic!("装置のビットマップの描画先が契約の外"),
    }
}
