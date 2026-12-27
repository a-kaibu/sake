//! RestoreDC の深さの Kani ハーネス。

/// 有効な深さの必要十分条件を、符号つきの広い整数で照合する。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_restore_index() {
    let depth: usize = kani::any();
    let level: i32 = kani::any();
    let n = i128::from(level);
    let len = i128::try_from(depth).unwrap();
    let wanted = if n > 0 { n - 1 } else { len + n };
    let index = super::restore_index(depth, level);
    assert_eq!(index.is_some(), wanted >= 0 && wanted < len);
    if let Some(i) = index {
        assert_eq!(i128::try_from(i).unwrap(), wanted);
    }
}
