//! 固定小数点の整数の、桁をずらす計算と 32 ビットへの寄せ方の証明。

use super::*;

/// 全ての 128 ビットの数: 32 ビットに入る数はそのまま、他は近い方の端になる。大きさは、最小の数を除いて負でなく、符号によらない。桁を上げてから下げれば
/// 元の数で、下げた数は元の数を超えない。
#[kani::proof]
#[kani::unwind(4)]
fn d2d_fine_narrows() {
    let value: Fine = kani::any();
    let narrow = i128::from(value.narrow());
    assert!(narrow == value.0.max(i128::from(i32::MIN)).min(i128::from(i32::MAX)));
    if value.0 != i128::MIN {
        assert!(value.size().0 >= 0 && value.size() == (-value).size());
    }
    let small: i32 = kani::any();
    for by in [8, 32, 64] {
        assert!(Fine::of(small).lifted(by).lowered(by) == Fine::of(small));
        let past = value - value.lowered(by).lifted(by);
        assert!(past.0 >= 0 && past.0 < 1 << by);
    }
}
