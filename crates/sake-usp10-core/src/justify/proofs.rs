//! 幅の割り振りの証明。

use super::{Share, portion};

/// 任意の幅を 4 個までに前から順に分けると、足して元の幅になり、どの分も最初の分と 1 より離れないこと。
#[kani::proof]
#[kani::unwind(6)]
fn usp10_portions_add_up() {
    let whole: i32 = kani::any();
    for count in 1..=4 {
        let first = portion(Share { rest: whole, left: count });
        let mut rest = whole;
        for taken in 0..count {
            let part = portion(Share { rest, left: count - taken });
            assert!(part.abs_diff(first) <= 1);
            rest -= part;
        }
        assert_eq!(rest, 0);
    }
    assert_eq!(portion(Share { rest: whole, left: 0 }), 0);
}
