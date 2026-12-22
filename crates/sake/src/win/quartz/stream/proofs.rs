//! 動画の時刻と溜まりの計算の性質。復号と Windows 実機との照合は guest/dsmovie.c・guest/dstimes.c の縦断試験。

use sake_mpeg1::Ticks;

use super::{Moment, PICTURES_AHEAD, SOUNDS_AHEAD, bit_rate, enough};

/// 33 ビットの全ての時刻の組で: 答えは 1000/9 倍の四捨五入で、必ず有る。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(cadical)]
fn quartz_movie_moments() {
    let (from, count): (u64, u64) = kani::any();
    kani::assume(from < 1 << 33 && count < 1 << 33);
    let (Some(origin), Some(at)) = (Ticks::default().after(from), Ticks::default().after(count)) else { panic!("33 ビットの時刻は作れる") };
    let Some(Moment(moment)) = Moment::between(origin, at) else { panic!("33 ビットの時刻の差は 64 ビットに収まる") };
    let rest = (count.cast_signed() - from.cast_signed()) * 1_000 + 500 - moment * 9;
    assert!((0..9).contains(&rest));
}

/// 開いた復号器の全ての組と長さで: 足りるのは、一つは開いていて、足りない復号器が無いときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn quartz_movie_enough() {
    let (pictures, sounds): (Option<usize>, Option<usize>) = kani::any();
    let hungry = matches!(pictures, Some(unread) if unread <= PICTURES_AHEAD) || matches!(sounds, Some(unread) if unread <= SOUNDS_AHEAD);
    assert_eq!(enough(pictures, sounds), !hungry && (pictures.is_some() || sounds.is_some()));
}

/// 4 MiB までの一枚と測った七つの一枚の時間で: 四捨五入したビット数になる。正でない時間は拒む。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(cadical)]
fn quartz_movie_bit_rate() {
    let bytes: u32 = kani::any();
    kani::assume(bytes <= 0x40_0000);
    let period = match kani::any::<u8>() % 7 {
        0 => 417_083_u32,
        1 => 416_666,
        2 => 400_000,
        3 => 333_667,
        4 => 333_333,
        5 => 200_000,
        _ => 166_833,
    };
    let exact = u64::from(bytes) * 80_000_000;
    let twice = 2 * exact + u64::from(period);
    match bit_rate(bytes, Moment(i64::from(period))) {
        Some(rate) => {
            let rounded = 2 * u64::from(rate) * u64::from(period);
            // 一枚の時間が偶数なら半分ちょうどは上へ、奇数なら半分は現れない。
            assert!(rounded <= twice && twice < rounded + 2 * u64::from(period) + 1);
        }
        None => assert!(twice >= 2 * u64::from(period) * (1 << 32) - 1),
    }
    assert!(bit_rate(bytes, Moment(0)).is_none() && bit_rate(bytes, Moment(-1)).is_none());
}
