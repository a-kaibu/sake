//! 性質の試験の入力。

use proptest::prelude::{Strategy, any};

/// 桁の大きさがばらばらの数 (小さな数から 32 ビットの端まで)。
pub fn wide() -> impl Strategy<Value = u32> {
    (0u32..32, any::<u32>()).prop_map(|(shift, bits)| bits >> shift)
}
