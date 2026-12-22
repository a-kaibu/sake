//! GDI の描画先の Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

/// 装置のビットマップの描画先: 上の 8 ビットを残したビットマップ (LoadBitmapA の 32 ビット BI_RGB) は
/// 描く前に `KeptSpareBytes` で断り、残していないものは 32 ビットの上から下への並びと形式をそのまま返す。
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
    match super::device_pixels("SetPixel", Hgdi(handle), &device) {
        Err(End::Unsupported(Unsupported::Api { api, case: Case::Gdi32(Gdi32Case::KeptSpareBytes) })) => {
            assert!(kept);
            assert_eq!(api, "SetPixel");
        }
        Ok(super::Pixels::Device { bitmap, layout, format: got }) => {
            assert!(!kept);
            assert_eq!(bitmap, Hgdi(handle));
            assert_eq!(got, format);
            assert_eq!((layout.width(), layout.height(), layout.top_down()), (width, height, true));
        }
        _ => panic!("装置のビットマップの描画先が契約の外"),
    }
}

/// SetDIBitsToDevice の写す走査線はどれも画像の範囲とバッファの範囲に入り、バッファの行は範囲の中で走査線ごとに違う。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_scan_lines() {
    use super::dib_blit::{buffer_row, scan_lines};
    let (ys, height, start, lines): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let scan = scan_lines((ys, height), (start, lines));
    assert!(scan.answer <= lines);
    let (one, other): (u32, u32) = (kani::any(), kani::any());
    let flipped: bool = kani::any();
    let inside = |line: u32| scan.first <= line && line < scan.end;
    if inside(one) {
        assert!(one >= ys && one - ys < height);
        let Some(row) = buffer_row(one, (start, lines), flipped) else { panic!("写す走査線がバッファに無い") };
        assert!(row < lines);
        if inside(other) && one < other {
            let Some(next) = buffer_row(other, (start, lines), flipped) else { panic!("写す走査線がバッファに無い") };
            assert_eq!(if flipped { row.checked_sub(next) } else { next.checked_sub(row) }, Some(other - one));
        }
    }
}

/// BitBlt が描く矩形は、転送先の矩形の点のうち、ずらした先が転送元の範囲にある点だけを全て含む。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_blit_within_source() {
    use crate::win::geom::Rect;
    let value = || {
        let value: i64 = kani::any();
        kani::assume(value > -(1 << 34) && value < 1 << 34);
        value
    };
    let area = Rect { left: value(), top: value(), right: value(), bottom: value() };
    let bounds = Rect { left: value(), top: value(), right: value(), bottom: value() };
    let (dx, dy, x, y) = (value(), value(), value(), value());
    let inside = |rect: Rect<i64>, x: i64, y: i64| rect.left <= x && x < rect.right && rect.top <= y && y < rect.bottom;
    let drawn = super::blit::within_source(area, bounds, (dx, dy));
    assert_eq!(inside(drawn, x, y), inside(area, x, y) && inside(bounds, x + dx, y + dy));
}

use crate::end::{End, Unsupported};
use crate::win::cases::{Case, Gdi32Case};
use crate::win::gdi32::{Device, Format, Hgdi, Spare};

/// 原点の POINT: 任意の座標が x・y の順の二つの語に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_origin_bytes() {
    let (x, y): (i32, i32) = kani::any();
    let bytes = super::clip::origin_bytes((x, y));
    assert_eq!(u64::from_le_bytes(bytes), u64::from(y.cast_unsigned()) << 32 | u64::from(x.cast_unsigned()));
}
