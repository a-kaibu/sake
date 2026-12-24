//! 倍精度の数の比べ方の証明。

use super::*;

/// 全てのビット列: 順序は IEEE の比べ方と同じで、NaN はどの数とも比べられず、大きい方と小さい方は比べられなければ相手の数になる。
#[kani::proof]
#[kani::unwind(1)]
fn double_orders() {
    let (a, b): (u64, u64) = (kani::any(), kani::any());
    let (first, second) = (Double(a), Double(b));
    let size = |bits: u64| bits & 0x7FFF_FFFF_FFFF_FFFF;
    let nan = |bits: u64| size(bits) > 0x7FF0_0000_0000_0000;
    let place = |bits: u64| if bits >> 63 == 0 { i128::from(size(bits)) } else { -i128::from(size(bits)) };
    let ordered = !nan(a) && !nan(b);
    assert!(first.below(second) == (ordered && place(a) < place(b)));
    assert!(first.at_most(second) == (ordered && place(a) <= place(b)));
    assert!(first.equals(second) == (ordered && place(a) == place(b)));
    assert!(first.abs().0 == size(a) && first.is_finite() == (size(a) < 0x7FF0_0000_0000_0000));
    assert!(first.larger(second) == if ordered && place(a) > place(b) { first } else { second });
    assert!(first.smaller(second) == if ordered && place(a) < place(b) { first } else { second });
}
