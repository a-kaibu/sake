//! 頂点の列の分け方の証明。

/// 三角形の並びは (n + 1) / 3 個の三角形の頂点を使い、渡した数より多く使うのは 3 で割って 2 余るときの一つだけ。索引つきの点は描かない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lists_read_whole_triangles() {
    use crate::figures::Reading;
    let (kind, count, picks, at): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(count < u32::MAX && picks < u32::MAX);
    let used = |given: u32| if kind == 4 { if given % 3 == 2 { given + 1 } else { given - given % 3 } } else { given };
    match Reading::of(kind, count, None) {
        Some(reading) => assert!((1..=6).contains(&kind) && (reading.count, reading.used, reading.indices) == (count, used(count), None)),
        None => assert!(!(1..=6).contains(&kind)),
    }
    match Reading::of(kind, count, Some((at, picks))) {
        Some(reading) => assert!((2..=6).contains(&kind) && (reading.count, reading.used, reading.indices) == (count, count, Some((at, used(picks))))),
        None => assert!(!(2..=6).contains(&kind)),
    }
}
