//! 走査線の位置の Kani の証明。

use super::{SHOWN, beam};

/// CI の Windows の更新の速さ (毎秒 64 枚) で、どの時刻でも、答えは帰線の間なら走査線 0、他は見える走査線の内で、
/// 一枚ごとに同じ値を繰り返す。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_raster_wraps() {
    const FRAME: u64 = 15_625_000;
    let at: u32 = kani::any();
    kani::assume(u64::from(at) < FRAME);
    let Some((blank, line)) = beam(u64::from(at), 64) else { panic!("速さは 0 でない") };
    assert!(if blank { line == 0 } else { u64::from(line) < SHOWN });
    assert!(beam(u64::from(at) + FRAME, 64) == Some((blank, line)));
    let later: u32 = kani::any();
    kani::assume(at <= later && u64::from(later) < FRAME);
    let Some((blank_later, line_later)) = beam(u64::from(later), 64) else { panic!("速さは 0 でない") };
    assert!(blank_later || (!blank && line <= line_later));
}
