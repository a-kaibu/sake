//! 計算の種類の性質。Windows 実機との照合は guest/varadd.c などの縦断試験。

use super::{Grade, Sum};

/// どの二つの種類のどの計算でも、種類は VT_EMPTY にならず、左右を入れ替えても同じ。DECIMAL の和・差・積・商は DECIMAL、整数の商と余りは整数。
#[kani::proof]
#[kani::unwind(1)]
fn oleaut_grades() {
    let (sum, left, right): (Sum, Grade, Grade) = (kani::any(), kani::any(), kani::any());
    let found = left.with(sum, right);
    assert!(found != Grade::Empty);
    assert_eq!(found, right.with(sum, left));
    if matches!(sum, Sum::Whole | Sum::Rest) {
        assert!(found <= Grade::Huge);
        assert_eq!(found == Grade::Huge, left == Grade::Huge || right == Grade::Huge);
    } else {
        assert_eq!(found == Grade::Decimal, left == Grade::Decimal || right == Grade::Decimal);
    }
}
