//! 標本の数え方と太字の縦の合成の証明: 任意の 6 標本。

use super::{Six, folded, level};

/// 任意の 6 標本。
fn any_six() -> Six {
    let cell: u8 = kani::any();
    kani::assume(cell <= Six::ALL.0);
    Six(cell)
}

/// `cell` の左から `at` 番目の標本が灯るか。
fn lit(cell: Six, at: u32) -> bool {
    cell.0 >> at & 1 == 1
}

/// 任意の範囲で、番号が `start` 以上 `end` 未満の標本だけが灯る。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_six_span() {
    let (start, end): (i64, i64) = (kani::any(), kani::any());
    let at: u32 = kani::any();
    kani::assume(at < 6);
    let cell = Six::span(start, end);
    assert!(cell.0 <= Six::ALL.0);
    assert_eq!(lit(cell, at), start <= i64::from(at) && i64::from(at) < end);
}

/// 任意の三つの画素で、色ごとの数が、2 標本ずつずらした 6 標本の灯りの数になる。
#[kani::proof]
#[kani::unwind(7)]
fn gdi_six_windows() {
    let cells = [any_six(), any_six(), any_six()];
    let [before, now, after] = cells;
    let got = Six::windows(before, now, after);
    for (count, first) in got.into_iter().zip([4u32, 6, 8]) {
        let mut want = 0;
        for at in first..first + 6 {
            want += u32::from(lit(cells[(at / 6) as usize], at % 6));
        }
        assert_eq!(count, want);
    }
}

/// 任意の標本で、番号が 2 標本ずつの灯りの数の三進の 3 桁になり、同じ番号の標本は、隣がどうでも三色の数が同じ。
#[kani::proof]
#[kani::unwind(13)]
fn gdi_six_pairs() {
    let cell = any_six();
    let pair = |at: u32| u32::from(lit(cell, at)) + u32::from(lit(cell, at + 1));
    assert_eq!(cell.pairs(), pair(0) * 9 + pair(2) * 3 + pair(4));
    let (same, before, after) = (any_six(), any_six(), any_six());
    kani::assume(same.pairs() == cell.pairs());
    assert_eq!(Six::windows(before, cell, after), Six::windows(before, same, after));
    assert_eq!(Six::windows(cell, before, after), Six::windows(same, before, after));
    assert_eq!(Six::windows(before, after, cell), Six::windows(before, after, same));
}

/// 任意の二つの標本で、答えはどちらかで番号は大きい方、片方がもう片方を含めば含む方と同じ番号。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_six_raised() {
    let (cell, under) = (any_six(), any_six());
    let got = cell.raised(under);
    assert!(got == cell || got == under);
    assert!(got.pairs() >= cell.pairs() && got.pairs() >= under.pairs());
    if cell.or(under) == cell {
        assert_eq!(got.pairs(), cell.pairs());
    }
}

/// 任意の重みつきの数で、濃さは 6 倍して 216 で割った最も近い整数 (半分は大きい方) で、6 を超えない。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_coverage_level() {
    let sum: u32 = kani::any();
    let want = (u64::from(sum) * 6 + 108) / 216;
    assert_eq!(u64::from(level(sum)), want.min(6));
}

/// 0 から 6 の任意の三色で、四つの組だけが近い組に変わり、五つの組だけを断る。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_folded_levels() {
    let levels: [u8; 3] = kani::any();
    kani::assume(levels[0] <= 6 && levels[1] <= 6 && levels[2] <= 6);
    let refused = matches!(levels, [0, 2, 1] | [1, 2, 0] | [1, 3, 1] | [2, 4, 2] | [5, 3, 5]);
    let Some(got) = folded(levels) else {
        assert!(refused);
        return;
    };
    assert!(!refused);
    let moved = matches!(levels, [0, 1, 0] | [6, 5, 6] | [5, 4, 6] | [6, 4, 5]);
    assert_eq!(got != levels, moved);
    // 動くのは一つの色の 1 段だけ。
    let steps: u32 = (0..3).map(|at| u32::from(levels[at] - got[at])).sum();
    assert_eq!(steps, u32::from(moved));
}
