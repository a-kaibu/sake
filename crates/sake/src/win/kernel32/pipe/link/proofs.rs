//! 置ける量の性質。中身の規則は試験 a_model_agrees が確かめる。

use super::fits;

/// 空の書き込みはいつでも収まり、他は和が置ける量を超えないときだけ収まる。
#[kani::proof]
#[kani::unwind(1)]
fn pipe_placement() {
    let (held, len, room): (usize, usize, usize) = (kani::any(), kani::any(), kani::any());
    let within = u128::try_from(held).unwrap() + u128::try_from(len).unwrap() <= u128::try_from(room).unwrap();
    assert_eq!(fits(held, len, room), len == 0 || within);
}
