//! 長方形の縁の線を分ける長方形の証明。

use super::*;

/// 整数の縁の長方形と偶数の太さ: 太い線は外の縁の長方形一つになる。他の線は八つの長方形になり、どの画素も、線の中なら一つの長方形だけに、外なら
/// どれにも入らない。
#[kani::proof]
#[kani::unwind(10)]
fn d2d_frame_tiles() {
    let sides: [u8; 2] = kani::any();
    let half: u8 = kani::any();
    let at: [i8; 2] = kani::any();
    kani::assume(sides.iter().all(|side| *side < 16) && half > 0 && half < 8);
    kani::assume(at.iter().all(|at| (-16..32).contains(at)));
    let ([across, down], half, [x, y]) = (sides.map(i32::from), i32::from(half), at.map(i32::from));
    let real = Real::from_int;
    let made = tiles([Real::ZERO, real(down), real(across), Real::ZERO], real(2 * half));
    let within = |[left, top, right, bottom]: &Edges| left.at_most(real(x)) && real(x).below(*right) && top.at_most(real(y)) && real(y).below(*bottom);
    let outer = x >= -half && x < across + half && y >= -half && y < down + half;
    let inner = x >= half && x < across - half && y >= half && y < down - half;
    let thick = across < 2 * half || down < 2 * half;
    assert!(made.len() == if thick { 1 } else { 8 });
    let mut hits = 0;
    for tile in &made {
        if within(tile) {
            hits += 1;
        }
    }
    assert!(hits == u32::from(outer && (thick || !inner)));
}
