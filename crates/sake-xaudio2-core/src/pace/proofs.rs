//! 拍の進みの計算の性質。Windows との一致は guest/xaudiocb.golden が確かめる。

use super::*;

/// 0 以上 1 未満の任意の単精度。
fn part() -> f32 {
    let part: f32 = kani::any();
    kani::assume((0.0..1.0).contains(&part));
    part
}

#[kani::proof]
#[kani::unwind(1)]
fn xaudio2_steps_keep_the_fraction() {
    let (whole, index, part_of): (i32, i32, f32) = (kani::any(), kani::any(), part());
    kani::assume((0..=1 << 20).contains(&whole) && (-1..=1 << 20).contains(&index));
    let mut going = Going { fraction: part(), index, done: 0, places: Vec::new() };
    let before = going.fraction;
    going.one(whole, part_of);
    assert!((0.0..1.0).contains(&going.fraction) && going.done == 1);
    assert_eq!(going.index, index + whole + i32::from(before + part_of >= 1.0));
}

#[kani::proof]
#[kani::unwind(3)]
fn xaudio2_ticks_keep_24_bits() {
    let fraction = part();
    for nearest in [false, true] {
        let ticks = ticks(fraction, nearest);
        assert_eq!(ticks & 0xFF, 0);
        let back = f64::from(ticks >> 8) - f64::from(fraction) * 16_777_216.0;
        assert!(if nearest { (-0.5..=0.5).contains(&back) } else { back > -1.0 && back <= 0.0 });
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn xaudio2_needs_reach_the_end() {
    let (from, step) = (Position { fraction: part(), lead: kani::any() }, kani::any::<f32>());
    kani::assume((-1..=4_096).contains(&from.lead) && (0.0..=204_800.0).contains(&step));
    for frames in [480, 441] {
        let pace = Pace { frames: Frames(frames), step, walk: Walk::Single };
        let need = pace.need(from).0;
        if step == 1.0 {
            assert_eq!(need, frames);
        } else {
            let end = f64::from(from.fraction) + f64::from(frames) * f64::from(step);
            let reached = f64::from(need.cast_signed() - from.lead);
            assert!(reached > end && (reached <= end + 1.0 || need == 0));
        }
    }
}
