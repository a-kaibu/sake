//! 色の表の規則。

use super::uncolored;

/// 色の表をどれも持たない書体だけが、色の字は無いと答える。
#[kani::proof]
#[kani::unwind(5)]
fn dwrite_color_tables() {
    let held: [bool; 4] = kani::any();
    let colored = held.iter().any(|held| *held);
    assert_eq!(uncolored(held), if colored { None } else { Some(0x8898_500C) });
}
