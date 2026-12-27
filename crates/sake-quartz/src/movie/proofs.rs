//! ゲストの quartz.dll への答えと番号の性質。Windows 実機との照合は guest/dsmovie.c・guest/dstimes.c の縦断試験。

use super::{MADE_ONE, following, made};
use sake_quartz_core::stream::Progress;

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
