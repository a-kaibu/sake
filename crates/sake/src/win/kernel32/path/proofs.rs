//! 名前の長さの規則の性質。Windows 実機との照合は guest/attrlong.c。

use super::joined_fits;

/// 任意の長さの組で、収まるのは足した長さが 259 単位以下のときだけで、長くすると収まらない方へしか変わらないこと。
#[kani::proof]
#[kani::unwind(1)]
fn path_joined_fits() {
    let (rest, place): (usize, usize) = (kani::any(), kani::any());
    let rooted: bool = kani::any();
    let whole = if rooted { rest.checked_add(2) } else { rest.checked_add(place).and_then(|sum| sum.checked_add(3)) };
    assert_eq!(joined_fits(rest, rooted, place), whole.is_some_and(|whole| whole <= 259));
    if rest < usize::MAX && joined_fits(rest + 1, rooted, place) {
        assert!(joined_fits(rest, rooted, place));
    }
}
