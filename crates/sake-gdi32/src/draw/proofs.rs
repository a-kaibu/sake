//! GDI の描画先の Kani ハーネス。

use sake::win::Reply;
use crate::{Device, Format, Hgdi, Spare};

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

/// 原点の POINT: 任意の座標が x・y の順の二つの語に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_origin_bytes() {
    let (x, y): (i32, i32) = kani::any();
    let bytes = super::clip::origin_bytes((x, y));
    assert_eq!(u64::from_le_bytes(bytes), u64::from(y.cast_unsigned()) << 32 | u64::from(x.cast_unsigned()));
}

/// 白黒と色の間の画素: 任意の値と色で、白黒から色は白だけが背景の色で他は文字の色、色から白黒は背景と等しい値だけが白。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_mixed_pixel() {
    use super::pixel::Mix;
    let (raw, text, back): (u32, u32, u32) = kani::any();
    assert_eq!(Mix::Same.apply(raw), raw);
    let painted = Mix::Painted { text, back }.apply(raw);
    assert_eq!(painted, if raw == 0x00FF_FFFF { back } else { text });
    let matched = Mix::Matched(back).apply(raw);
    assert_eq!(matched == 0x00FF_FFFF, raw == back);
    assert!(matched == 0 || matched == 0x00FF_FFFF);
}

/// PolyPolyline の点の数: 任意の 3 つの数で、どれかが 2 より少ないときだけ断り、他は並びのまま。
#[kani::proof]
#[kani::unwind(4)]
fn gdi_point_counts() {
    let words: [[u8; 4]; 3] = kani::any();
    let counts = words.map(u32::from_le_bytes);
    match super::line::point_counts(&words) {
        Some(found) => {
            let at: usize = kani::any();
            kani::assume(at < 3);
            assert!(found.len() == 3 && found[at] == counts[at] && counts[at] >= 2);
        }
        None => assert!(counts[0] < 2 || counts[1] < 2 || counts[2] < 2),
    }
}

/// GetWindowOrgEx は、DC と書き先のどちらも在るときだけ、その原点を書く。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_window_origin() {
    let origin = kani::any::<Option<(i32, i32)>>().map(|(x, y)| sake_raster::geom::Point { x, y });
    let out: u32 = kani::any();
    let written = super::clip::written_origin(origin, out);
    assert!(written.is_some() == (origin.is_some() && out != 0));
    if written.is_some() {
        assert!(written == origin);
    }
}

/// 伸縮する転送 (StretchBlt・PlgBlt) の始めの答え: 任意の DC と大きさで、NULL の DC は FALSE、0 か負の大きさは TRUE、他は転送する。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_nothing_to_stretch() {
    let (dc, width, height): (u32, i32, i32) = kani::any();
    let answer = super::blit::nothing_to_stretch(dc, width.cast_unsigned(), height.cast_unsigned());
    let transferring = dc != 0 && width > 0 && height > 0;
    match answer {
        Some(Reply::Return(value)) => assert!(!transferring && value == u32::from(dc != 0)),
        None => assert!(transferring),
        Some(_) => unreachable!(),
    }
}
