//! 視野の範囲の Kani の証明。

use super::super::image::Shape;
use super::{Viewport, texture_memory_left};

/// 視野の範囲は、視野と面の両方に入る画素の全て。面の全体の視野は面の全ての画素。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_viewport_areas() {
    let (width, height): (u32, u32) = kani::any();
    let shape = Shape { format: 22, usage: 1, pool: 0, width, height };
    let words: [u32; 6] = kani::any();
    let whole = Viewport { words: [0, 0, width, height, 0, 1.0f32.to_bits()] };
    let (x, y): (u32, u32) = kani::any();
    let on = x < width && y < height;
    let within = |at: u32, start: u32, len: u32| {
        let (at, start) = (i64::from(at), i64::from(start.cast_signed()));
        at >= start && at < start + i64::from(len)
    };
    let seen = within(x, words[0], words[2]) && within(y, words[1], words[3]);
    assert_eq!(Viewport { words }.area(shape).contains(x, y), on && seen);
    let outside = words[0] > i32::MAX as u32 || words[1] > i32::MAX as u32;
    assert_eq!(Viewport { words }.drawn(shape).contains(x, y), on && seen && !outside);
    assert_eq!(whole.area(shape).contains(x, y), on);
    let cornered = Viewport { words }.cornered(shape);
    assert!(!cornered || Viewport { words }.drawn(shape).contains(x, y) == (x < words[2] && y < words[3]));
    assert!(whole.cornered(shape));
}

/// 答えは 1 MiB の倍数で、装置の 4 GiB から使った量を引いた量との差は半歩以内 (収まる最大の倍数で止まるときを除く)。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_texture_memory() {
    let used: u64 = kani::any();
    let answer = texture_memory_left(used);
    assert_eq!(answer & 0xF_FFFF, 0);
    let left = (1u64 << 32).saturating_sub(used);
    let away = u64::from(answer).abs_diff(left);
    assert!(away <= 1 << 19 || (answer == 0xFFF0_0000 && left >= 0xFFF8_0000));
}
