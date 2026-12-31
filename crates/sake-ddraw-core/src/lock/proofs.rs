//! Lock と DC の規則の証明。

use sake_raster::surface::plane::Rect;

use super::dc::{quad_of_rgb, returnable};
use super::{lock_flags, lockable};

/// Lock の矩形: 全ての 32 ビットの矩形で、受けるのは面の中にあって裏返しでないものだけ。左上の角はどれも面の中にある。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lock_rectangles() {
    let area = kani::any::<Rect>();
    let full = Rect { left: 0, top: 0, right: kani::any(), bottom: kani::any() };
    kani::assume(full.right > 0 && full.bottom > 0);
    let inside = |x: i32, y: i32| 0 <= x && x <= full.right && 0 <= y && y <= full.bottom;
    let expected = inside(area.left, area.top) && inside(area.right, area.bottom) && area.left <= area.right && area.top <= area.bottom;
    assert_eq!(lockable(area, full), expected);
}
/// Lock の旗: 任意の旗で、断るのは測った八つの旗のほかのビットがあるときだけ。
#[kani::proof]
#[kani::unwind(9)]
fn ddraw_lock_flags() {
    const TAKEN: [u32; 8] = [0, 4, 5, 11, 12, 13, 14, 16];
    let (flags, bit): (u32, u32) = kani::any();
    kani::assume(bit < 32);
    // 受けない旗のビットが一つでもあれば断る。
    if flags >> bit & 1 == 1 && !TAKEN.contains(&bit) {
        assert!(!lock_flags(flags));
    }
    // 受ける八つの旗のどの組も受ける。
    let mut set = 0u32;
    for at in TAKEN {
        set |= flags & 1 << at;
    }
    assert!(lock_flags(set));
}
/// 貸した DC の有無とハンドルの全ての組。記録と同じ数値で照合する (DDERR_NODC・DDERR_INVALIDPARAMS)。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_returnable_dc() {
    let lent: Option<u32> = kani::any();
    let hdc: u32 = kani::any();
    let expected = match lent {
        None => Err(0x8876_024A),
        Some(dc) => if dc == hdc { Ok(()) } else { Err(0x8007_0057) },
    };
    assert_eq!(returnable(lent, hdc), expected);
}
/// 標準の 256 色の一つから DIB の色へ: 任意の 32 ビットの値で、三つの色はそれぞれの桁に残り、余りは 0。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_standard_colors_keep_their_channels() {
    let color: u32 = kani::any();
    let quad = quad_of_rgb(color);
    assert_eq!((u32::from(quad.red), u32::from(quad.green), u32::from(quad.blue)), (color >> 16 & 0xFF, color >> 8 & 0xFF, color & 0xFF));
    assert_eq!(quad.reserved, 0);
}
