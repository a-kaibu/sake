//! 標本の数え方と太字の縦の合成の証明: 任意の 6 標本。

use super::{Six, level};
use super::shades::{PAIRED, apart, listed, nearer, shade};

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
    let cell = Six::span(start..end);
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

/// 番号の任意の組は表にあり、任意の三色の二つの組の近い方は、その片方で、どちらより遠くなく、並べば順で先。
/// [`folded`](super::folded) はこの一歩を全ての番号でくり返す (343 通りの全ての入力は試験 every_level_goes_to_the_nearest_shade)。
#[kani::proof]
#[kani::unwind(8)]
fn gdi_folded_levels() {
    let code: u32 = kani::any();
    kani::assume(code < PAIRED);
    let other = shade(code);
    assert!(listed(other));
    let (levels, one): ([u8; 3], [u8; 3]) = (kani::any(), kani::any());
    kani::assume(levels.iter().chain(&one).all(|level| *level <= 6));
    let got = nearer(levels, one, other);
    assert!(got == one || got == other);
    assert!((apart(levels, got), got) <= (apart(levels, one), one));
    assert!((apart(levels, got), got) <= (apart(levels, other), other));
}
