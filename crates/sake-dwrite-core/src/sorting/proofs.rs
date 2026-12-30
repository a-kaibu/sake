//! 並べ替えの性質。

use super::{inserted, split};

/// 値と、初めの番号を持つ要素。値だけで比べる。
type Marked = (u8, u8);

/// `items` が、番号を付けた値 `values` の並べ替えか。
fn shuffled(items: &[Marked], values: &[u8]) -> bool {
    let mark: usize = kani::any();
    kani::assume(mark < values.len());
    let mut found = 0;
    for (value, known) in items {
        if usize::from(*known) == mark {
            assert_eq!(*value, values[mark]);
            found += 1;
        }
    }
    found == 1
}

/// 四つの要素を差し込んだ並びは、同じ要素の並べ替えで、小さい順で、同じ値は初めの順。
#[kani::proof]
#[kani::unwind(6)]
fn dwrite_match_sort() {
    let values: [u8; 4] = kani::any();
    kani::assume(values.iter().all(|value| *value < 4));
    let mut items: [Marked; 4] = [(values[0], 0), (values[1], 1), (values[2], 2), (values[3], 3)];
    inserted(&mut items, &|(a, _): Marked, (b, _): Marked| a < b);
    assert!(shuffled(&items, &values));
    for pair in items.windows(2) {
        assert!(pair[0] < pair[1]);
    }
}

/// 五つの要素を分けた並びは、同じ要素の並べ替えで、範囲の前は軸より小さく、中は同じで、後は大きい。
#[kani::proof]
#[kani::unwind(7)]
fn dwrite_match_split() {
    let values: [u8; 5] = kani::any();
    kani::assume(values.iter().all(|value| *value < 5));
    let mut items: [Marked; 5] = [(values[0], 0), (values[1], 1), (values[2], 2), (values[3], 3), (values[4], 4)];
    let same = split(&mut items, &|(a, _): Marked, (b, _): Marked| a < b);
    assert!(shuffled(&items, &values));
    assert!(same.start < same.end && same.end <= items.len());
    let (pivot, _) = items[same.start];
    for (at, (value, _)) in items.iter().enumerate() {
        assert!(if at < same.start { *value < pivot } else if at < same.end { *value == pivot } else { *value > pivot });
    }
}
