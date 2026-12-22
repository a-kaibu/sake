//! 飛ばし読みの Kani の証明。

use super::{Groups, Reading};

/// 見える行は求めた行か、それより上の、組の中で同じ位置の行。続けて読むなら必ず求めた行。
#[kani::proof]
#[kani::unwind(1)]
fn skipped_rows_are_above() {
    let tall = if kani::any() { 2 } else { 4 };
    let groups = Groups { tall, unit: tall * 8 };
    let (first, second): (u16, u16) = kani::any();
    let (first, second) = (u32::from(first), u32::from(second));
    let (row, reading) = groups.read(Reading::default(), first);
    assert!(row == first && reading.next() == first + 1);
    let (row, reading) = groups.read(reading, second);
    assert!(row <= second && row % tall == second % tall && reading.next() == second + 1);
    assert!(second != first + 1 || row == second);
    assert!(second > first || row == second);
    assert!(Reading::after(second).next() == second + 1);
}
