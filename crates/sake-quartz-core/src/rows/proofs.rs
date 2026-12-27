//! 絵の画素の並びの Kani の証明。

use super::{Row, bottom_up};

/// 幅 1 画素・高さ 2 行の全ての画素で: 24 ビットも 32 ビットも下の行から並び、24 ビットは画素の後の 1 バイトが 0。
#[kani::proof]
#[kani::unwind(6)]
fn quartz_movie_rows() {
    let whole: [u8; 8] = kani::any();
    let [a, b, c, x, d, e, f, y] = whole;
    let deep = bottom_up(&whole, Row { width: 1, kept: 4 });
    let packed = bottom_up(&whole, Row { width: 1, kept: 3 });
    let (Some(&deep), Some(&packed)) = (deep.as_array::<8>(), packed.as_array::<8>()) else { panic!("二行で 8 バイト") };
    let at: usize = kani::any();
    kani::assume(at < 8);
    assert_eq!(deep[at], [d, e, f, y, a, b, c, x][at]);
    assert_eq!(packed[at], [d, e, f, 0, a, b, c, 0][at]);
}
