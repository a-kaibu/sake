//! 性質の試験の入力。

use sake_num::{Absent, OrAbsent as _};
use proptest::prelude::{Strategy, any};

/// 桁の大きさがばらばらの数 (小さな数から 32 ビットの端まで)。
pub fn wide() -> impl Strategy<Value = u32> {
    (0u32..32, any::<u32>()).prop_map(|(shift, bits)| bits >> shift)
}

/// 選べる番号の数。
#[derive(Clone, Copy, Debug)]
pub struct Among(pub u32);

/// `among` 個の番号の一つ。
pub fn turn(number: u32, among: Among) -> u32 {
    number.checked_rem(among.0).absent(Absent::DividedByZero, 0)
}
