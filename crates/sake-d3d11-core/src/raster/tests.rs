//! 描く範囲と切り抜きの境。

use super::{scissor, viewport, from_ten, to_ten};

/// 範囲の一つの語を境の外へ動かすと、範囲を受けないか、測っていない大きさになる。
#[test]
fn a_viewport_ends_at_its_limits() {
    let base = [0.0f32, 0.0, 640.0, 480.0, 0.0, 1.0];
    let with = |at: usize, value: f32| {
        let mut words = base.map(f32::to_bits);
        words[at] = value.to_bits();
        viewport(words)
    };
    assert_eq!(viewport(base.map(f32::to_bits)), Some(true));
    for (at, value) in [(0, -32769.0), (1, 32769.0), (2, 0.0), (3, 32769.0), (2, -0.0), (4, 1.0), (5, 0.0)] {
        assert_eq!(with(at, value), Some(true), "{at} 番目が {value}");
    }
    for (at, value) in [(2, -1.0), (3, -0.5), (4, -0.25), (5, 1.0625), (4, 1.5), (5, -1.0)] {
        assert_eq!(with(at, value), Some(false), "{at} 番目が {value}");
    }
    assert_eq!([0, 1, 2, 3].map(|at| with(at, 32770.0)), [None; 4]);
    assert_eq!([0, 1, 2, 3, 4, 5].map(|at| with(at, f32::NAN)), [Some(false); 6]);
    // 数でない語は、大き過ぎる語より先に見る。
    assert_eq!(viewport([f32::NAN, 1e9, 1.0, 1.0, 0.0, 1.0].map(f32::to_bits)), Some(false));
}

/// 四角は、負の座標でも、終わりが始まりより前でなければ受ける。
#[test]
fn a_scissor_may_be_empty_but_not_reversed() {
    let taken = |words: [i32; 4]| scissor(words.map(i32::cast_unsigned));
    assert!(taken([0, 0, 0, 0]) && taken([-5, -6, -5, 7]) && taken([i32::MIN, 0, i32::MAX, 1]));
    assert!(!taken([1, 0, 0, 5]) && !taken([0, 5, 9, 4]) && !taken([0, 0, -1, 1]));
}

/// 測っている大きさの整数の D3D10 の範囲は、D3D11 の float にして戻しても変わらない。
#[test]
fn a_ten_viewport_survives_the_round_trip() {
    let words = [(-3i32).cast_unsigned(), 2, 640, 480, 0.25f32.to_bits(), 0.75f32.to_bits()];
    assert_eq!(from_ten(words).map(f32::from_bits), [-3.0, 2.0, 640.0, 480.0, 0.25, 0.75]);
    proptest::proptest!(|(left in -32769i32..=32769, top in -32769i32..=32769, width in 0u32..=32769, height in 0u32..=32769, near: u32, far: u32)| {
        let ten = [left.cast_unsigned(), top.cast_unsigned(), width, height, near, far];
        proptest::prop_assert_eq!(to_ten(from_ten(ten)), ten);
    });
}
