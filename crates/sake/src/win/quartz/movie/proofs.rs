//! ゲストの quartz.dll への答えと番号の性質。Windows 実機との照合は guest/dsmovie.c・guest/dstimes.c の縦断試験。

use super::{MADE_ONE, bottom_up, following, made};
use crate::win::quartz::stream::Progress;

/// 全ての進みで: 出せたものはそのまま、他は guest/crt/quartz/movie.h の番号で、出せた印の 1 とは重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn quartz_movie_answers() {
    let value: u32 = kani::any();
    assert_eq!(made(Progress::Made(value)), Ok(value));
    assert_eq!(made::<u32>(Progress::Wants), Err(0));
    assert_eq!(made::<u32>(Progress::Over), Err(2));
    assert_eq!(made::<u32>(Progress::Cut), Err(3));
    assert_eq!(MADE_ONE, 1);
}

/// 全ての番号で: 次の番号は 0 でなく、一つ大きく、使い切ったときだけ無い。
#[kani::proof]
#[kani::unwind(1)]
fn quartz_movie_numbers() {
    let last: u32 = kani::any();
    match following(last) {
        Some(next) => assert!(next != 0 && next - 1 == last),
        None => assert_eq!(last, u32::MAX),
    }
}

/// 幅 1 画素・高さ 2 行の全ての画素で: 24 ビットも 32 ビットも下の行から並び、24 ビットは画素の後の 1 バイトが 0。
#[kani::proof]
#[kani::unwind(6)]
fn quartz_movie_rows() {
    let whole: [u8; 8] = kani::any();
    let [a, b, c, x, d, e, f, y] = whole;
    let deep = bottom_up(&whole, 1, 4);
    let packed = bottom_up(&whole, 1, 3);
    let (Some(&deep), Some(&packed)) = (deep.as_array::<8>(), packed.as_array::<8>()) else { panic!("二行で 8 バイト") };
    let at: usize = kani::any();
    kani::assume(at < 8);
    assert_eq!(deep[at], [d, e, f, y, a, b, c, x][at]);
    assert_eq!(packed[at], [d, e, f, 0, a, b, c, 0][at]);
}
