//! 書体の並べ替えの手順。書体の合い方は推移的でない ([`super::matching`]) ので、並びは比べ方だけでなく手順でも決まる。
//!
//! Windows の手順は、32 個以下なら差し込み、それより多ければ、先頭・中央・末の中央値と、合う組・同じ組・合わない組に分けてから、組ごとに
//! 並べる。分けるのは書体の多い家族だけなので、Sitka の 36 の書体の順 (CI の guest/dwtypomatch.golden の 74 番の家族) がこの手順の全ての枝を
//! 決める。手順の違いが出る 41 個までの書体しか表の家族が持たないことは、表を作るビルドが確かめる (build/dwfonts.rs)。

use core::ops::Range;

/// 差し込みだけで並べる最大の数。
const INSERTED: usize = 32;

/// `items` の `b` 番目が `a` 番目より前に来るべきなら `true`。無い番号は比べない。
///
/// # 契約
/// - 後: 二つとも中の番号なら `before` の答え、外の番号があれば `false` @kani(dwrite_match_sort)
///
/// 篩型で絞らない: 番号はどの値でも (外なら false)
#[flux_rs::spec(fn(&[T], usize, usize, &F) -> bool)]
fn goes_before<T: Copy, F: Fn(T, T) -> bool>(items: &[T], b: usize, a: usize, before: &F) -> bool {
    match (items.get(b), items.get(a)) {
        (Some(b), Some(a)) => before(*b, *a),
        (Some(_) | None, Some(_) | None) => false,
    }
}

/// `items` の二つの番号の要素を取り替える。
///
/// # 契約
/// - 変える: items
/// - 後: 二つとも中の番号なら取り替え、外の番号があれば変えない @kani(dwrite_match_sort)
///
/// 篩型で絞らない: 番号はどの値でも (外なら変えない)
#[flux_rs::spec(fn(&mut [T], usize, usize))]
const fn exchange<T: Copy>(items: &mut [T], a: usize, b: usize) {
    if a < items.len() && b < items.len() {
        items.swap(a, b);
    }
}

/// `items` を先頭から順に、先頭より前に来るべきなら先頭へ、他は末から見て前に来るべき間だけ前へ差し込む。
///
/// # 契約
/// - 変える: items
/// - 後: 同じ要素の並べ替えで、比べ方が弱い順序なら、同じ組の順を変えずに小さい順 @kani(dwrite_match_sort) @test(sake::guests dwmatch::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (先頭から順に見るだけ)
#[flux_rs::spec(fn(&mut [T], &F))]
pub(super) fn inserted<T: Copy, F: Fn(T, T) -> bool>(items: &mut [T], before: &F) {
    for taken in 1..items.len() {
        let first = goes_before(items, taken, 0, before);
        let mut at = taken;
        while at > 0 && (first || goes_before(items, at, at.saturating_sub(1), before)) {
            exchange(items, at, at.saturating_sub(1));
            at = at.saturating_sub(1);
        }
    }
}

/// 三つの番号 `low`・`middle`・`high` の要素を、中央値が `middle` に来るように取り替える。
///
/// # 契約
/// - 変える: items
/// - 後: 三つの番号の要素の並べ替えで、比べ方が弱い順序なら小さい順 @kani(dwrite_match_split)
///
/// 篩型で絞らない: 番号はどの値でも (外なら比べず変えない)
#[flux_rs::spec(fn(&mut [T], usize, usize, usize, &F))]
fn centred<T: Copy, F: Fn(T, T) -> bool>(items: &mut [T], low: usize, middle: usize, high: usize, before: &F) {
    if goes_before(items, middle, low, before) {
        exchange(items, middle, low);
    }
    if goes_before(items, high, middle, before) {
        exchange(items, high, middle);
        if goes_before(items, middle, low, before) {
            exchange(items, middle, low);
        }
    }
}

/// `items` を、軸 (先頭・中央・末の中央値) より前の組・軸と同じ組・後の組に分け、同じ組の範囲を返す。
///
/// 軸と同じ組を中央から両側へ広げ、右は末へ、左は先頭へ見ていって、間違った側にある要素を一つずつ取り替える。片側が尽きたら、
/// 同じ組をもう片側へ一つずらして場所を作る。
///
/// # 契約
/// - 変える: items
/// - 後: 同じ要素の並べ替えで、返す範囲は中にあり、比べ方が弱い順序なら、範囲の前は軸より前、中は軸と同じ、後は軸より後 @kani(dwrite_match_split) @test(every_small_list_splits_around_its_middle) @test(sake::guests dwtypomatch::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (空なら空の範囲)
#[flux_rs::spec(fn(&mut [T], &F) -> Range<usize>)]
pub(super) fn split<T: Copy, F: Fn(T, T) -> bool>(items: &mut [T], before: &F) -> Range<usize> {
    let end = items.len();
    let middle = 0_usize.midpoint(end);
    centred(items, 0, middle, end.saturating_sub(1), before);
    let mut same = middle..middle.saturating_add(1).min(end);
    while same.start > 0 && !goes_before(items, same.start.saturating_sub(1), same.start, before) && !goes_before(items, same.start, same.start.saturating_sub(1), before) {
        same.start = same.start.saturating_sub(1);
    }
    while same.end < end && !goes_before(items, same.end, same.start, before) && !goes_before(items, same.start, same.end, before) {
        same.end = same.end.saturating_add(1);
    }
    let (mut right, mut left) = (same.end, same.start);
    loop {
        while right < end {
            if !goes_before(items, same.start, right, before) {
                if goes_before(items, right, same.start, before) {
                    break;
                }
                exchange(items, same.end, right);
                same.end = same.end.saturating_add(1);
            }
            right = right.saturating_add(1);
        }
        while left > 0 {
            let seen = left.saturating_sub(1);
            if !goes_before(items, seen, same.start, before) {
                if goes_before(items, same.start, seen, before) {
                    break;
                }
                same.start = same.start.saturating_sub(1);
                exchange(items, same.start, seen);
            }
            left = seen;
        }
        match (left == 0, right == end) {
            (true, true) => return same,
            (true, false) => {
                if same.end != right {
                    exchange(items, same.start, same.end);
                }
                same.end = same.end.saturating_add(1);
                exchange(items, same.start, right);
                same.start = same.start.saturating_add(1);
                right = right.saturating_add(1);
            }
            (false, true) => {
                left = left.saturating_sub(1);
                same.start = same.start.saturating_sub(1);
                exchange(items, left, same.start);
                same.end = same.end.saturating_sub(1);
                exchange(items, same.start, same.end);
            }
            (false, false) => {
                left = left.saturating_sub(1);
                exchange(items, right, left);
                right = right.saturating_add(1);
            }
        }
    }
}

/// `items` を Windows と同じ手順で、`before` の順に並べる。
///
/// # 契約
/// - 変える: items
/// - 後: 32 個以下は [`inserted`] の並び。多ければ [`split`] で分けた前と後の組を、それぞれ同じ手順で並べる @test(a_long_list_ends_in_order) @test(sake::guests dwtypomatch::the_default_host_matches_windows) @test(sake::guests dwpick::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (分けるたびに短くなる)
#[flux_rs::spec(fn(&mut [T], &F))]
pub(super) fn sorted<T: Copy, F: Fn(T, T) -> bool>(items: &mut [T], before: &F) {
    if items.len() <= INSERTED {
        inserted(items, before);
        return;
    }
    let same = split(items, before);
    if let Some(front) = items.get_mut(..same.start) {
        sorted(front, before);
    }
    if let Some(back) = items.get_mut(same.end..) {
        sorted(back, before);
    }
}

#[cfg(test)]
mod tests {
    use super::{sorted, split};

    /// 長さ 1 から 8 の、三つの値の全ての並びで、分けた後は、範囲の前が軸より小さく、中が同じで、後が大きく、要素を失わない。
    #[test]
    fn every_small_list_splits_around_its_middle() {
        for length in 1..=8 {
            for number in 0..3usize.pow(length) {
                let given: Vec<(usize, u32)> = (0..length).map(|at| (number / 3usize.pow(at) % 3, at)).collect();
                let mut items = given.clone();
                let same = split(&mut items, &|(a, _): (usize, u32), (b, _): (usize, u32)| a < b);
                let (pivot, _) = items[same.start];
                assert!(items[..same.start].iter().all(|(value, _)| *value < pivot), "{given:?}");
                assert!(items[same.clone()].iter().all(|(value, _)| *value == pivot), "{given:?}");
                assert!(items[same.end..].iter().all(|(value, _)| *value > pivot), "{given:?}");
                items.sort_by_key(|(_, at)| *at);
                assert_eq!(items, given);
            }
        }
    }

    /// 32 を超える並びも、分けて差し込んだ後は小さい順。
    #[test]
    fn a_long_list_ends_in_order() {
        let mut items: Vec<usize> = (0..41).map(|at| at * 17 % 41 / 2).collect();
        sorted(&mut items, &|a, b| a < b);
        assert!(items.is_sorted());
    }
}
