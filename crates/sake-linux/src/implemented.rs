//! 実装しているシステムコールの数 (進み具合の報告が数える)。

use crate::abi::Abi;
use crate::calls::numbers::numbered;

/// `abi` で実装しているシステムコールの番号の数。
#[must_use]
pub fn implemented(abi: Abi) -> usize {
    (0..1000).filter(|number| numbered(abi, *number).is_some()).count()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{implemented, numbered};
    use crate::abi::Abi;

    proptest! {
        #[test]
        fn the_count_covers_every_numbered_call(below in 0..1000_u32) {
            for abi in [Abi::I386, Abi::Arm64, Abi::X64] {
                let some = (0..below).filter(|number| numbered(abi, *number).is_some()).count();
                prop_assert!(some <= implemented(abi));
            }
        }
    }
}
