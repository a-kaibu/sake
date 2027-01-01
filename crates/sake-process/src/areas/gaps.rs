//! 使われている範囲の間の空きを探す。

use core::ops::Range;

use super::Area;

/// 探す空き。
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    /// 要る長さ。
    pub len: u64,
    /// スタックの下に空けておく長さ。
    pub gap: u64,
}

/// 番地の昇順で重ならない `areas` の間で、`within` の、`wanted.len` バイトが入る最も高い空きの、上の端に寄せた先頭。空きのすぐ上が
/// スタックなら、その下の `wanted.gap` は塞がっている。
///
/// # 契約
/// - 前: `areas` は番地の昇順で、重ならない @caller
/// - 拒む: 入る空きが無ければ `None`
/// - 後: 範囲の中で、どの使われている範囲とも、すぐ上のスタックの隙間とも重ならない最も高い先頭 @test(sake-process areas::tests::gaps_match_an_exhaustive_search) @test(sake-process areas::tests::only_the_nearest_area_above_keeps_its_gap) @kani(linux_highest_gap)
#[must_use]
pub fn highest_gap(areas: &[Area], within: &Range<u64>, Wanted { len, gap }: Wanted) -> Option<u64> {
    let (low, high) = (within.start, within.end);
    let mut ceiling = high;
    for area in areas.iter().rev() {
        if let Some(start) = ceiling.checked_sub(len).filter(|start| *start >= area.end.max(low)) {
            return Some(start);
        }
        // Linux が見る隙間は、空きのすぐ上の範囲のものだけ。その上のスタックの隙間が届いていても塞がない。
        ceiling = high.min(area.guarded_start(gap));
    }
    ceiling.checked_sub(len).filter(|start| *start >= low)
}

/// 番地の昇順で重ならない `areas` の間で、`within` の、`wanted.len` バイトが入る最も低い空きの先頭。空きのすぐ上がスタックなら、
/// その下の `wanted.gap` は塞がっている。
///
/// # 契約
/// - 前: `areas` は番地の昇順で、重ならない @caller
/// - 拒む: 入る空きが無ければ `None`
/// - 後: 範囲の中で、どの使われている範囲とも、すぐ上のスタックの隙間とも重ならない最も低い先頭 @test(sake-process areas::tests::gaps_match_an_exhaustive_search) @test(sake-process areas::tests::only_the_nearest_area_above_keeps_its_gap)
#[must_use]
pub fn lowest_gap(areas: &[Area], within: &Range<u64>, Wanted { len, gap }: Wanted) -> Option<u64> {
    let (low, high) = (within.start, within.end);
    let mut floor = low;
    for area in areas {
        if floor.checked_add(len).is_some_and(|end| end <= area.guarded_start(gap).min(high)) {
            return Some(floor);
        }
        floor = floor.max(area.end);
    }
    floor.checked_add(len).filter(|end| *end <= high).map(|_| floor)
}
