//! ビットマップを引く位置と、二つの画素を混ぜる式の証明。

use super::super::ramp::split;
use super::*;

/// 全ての歩き: 初めの画素の位置から 16 画素のどこでも、一画素ごとに同じだけ進む。全ての位置で、重みは 1/256 に丸めた小数の部分。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_walks() {
    let walk = Walk { start: kani::any(), step: kani::any(), first: kani::any() };
    let past: u8 = kani::any();
    let at = walk.first.wrapping_add(u32::from(past & 15));
    assert!(walk.position(walk.first) == walk.start);
    assert!(walk.position(at.wrapping_add(1)) == walk.position(at).wrapping_add(walk.step));
    let (whole, weight) = walk.weighted(walk.first);
    let rounded = walk.start.wrapping_add(128) >> 8;
    assert!((whole, weight) == split(rounded));
    assert!(whole * 256 + i32::from(weight) == rounded);
}

/// 全てのバイトと重み: 重み 0 は初めの画素のままで、混ぜたバイトは二つの間にあり、正確な平均から半分までしか離れない。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_weighted_bytes() {
    let (a, b, weight): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
    let [first, second, third, fourth] = between([a, b, a, a], [b, a, a, 0], weight);
    let exact = i32::from(a) * (256 - i32::from(weight)) + i32::from(b) * i32::from(weight);
    assert!((i32::from(first) * 256 - exact).abs() <= 128);
    assert!((a.min(b)..=a.max(b)).contains(&first) && (a.min(b)..=a.max(b)).contains(&second));
    assert!(third == a && fourth <= a);
    if weight == 0 {
        assert!(first == a && second == b);
    }
}
