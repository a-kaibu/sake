//! 局所ヒープの大きさの Kani の証明。

use super::{GRAIN, room};

/// どの大きさでも、塊は求めたバイトと一つ以上を持ち、刻みに揃い、余りは刻み一つに満たない。
#[kani::proof]
#[kani::unwind(1)]
fn rooms_hold_what_was_asked() {
    let size: u16 = kani::any();
    let asked = if size == 0 { 1 } else { u32::from(size) };
    let made = room(size);
    assert!(made >= asked && made - asked < GRAIN && made % GRAIN == 0);
}
