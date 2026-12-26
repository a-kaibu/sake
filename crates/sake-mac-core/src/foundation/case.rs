//! `NSString` の `uppercaseString` と `lowercaseString`: 地域に依らない大小文字の対応と、語末のシグマ。
//!
//! 対応の表とシグマの周りの見方は macOS 26 の実機の記録から作った `table`。Unicode の表とは違う: 新しい版の組が無く、
//! シグマの前は、読み飛ばすものだけで先頭に着いても語末になる。

mod table;

use sake_num::{Absent, OrAbsent as _};

/// `first` から `last` まで `step` おきの符号位置を、`delta` だけ離れた符号位置に移す。
struct Run {
    first: u32,
    last: u32,
    step: u32,
    delta: i32,
}

/// 何文字かになる符号位置と、その UTF-16。
struct Many {
    code: u32,
    units: &'static [u16],
}

/// 符号位置の一つ分。対にならないサロゲートは、その値の符号位置。
pub(super) fn points(units: &[u16]) -> Vec<u32> {
    let mut points = Vec::new();
    let mut high = None;
    for unit in units.iter().map(|unit| u32::from(*unit)) {
        if let Some(first) = high.take() {
            if (0xDC00..0xE000).contains(&unit) {
                points.push(0x1_0000_u32.wrapping_add((first & 0x3FF) << 10).wrapping_add(unit & 0x3FF));
                continue;
            }
            points.push(first);
        }
        if (0xD800..0xDC00).contains(&unit) { high = Some(unit) } else { points.push(unit) }
    }
    points.extend(high);
    points
}

/// 符号位置の UTF-16 を足す。
fn put(point: u32, units: &mut Vec<u16>) {
    let [a, b, c, d] = point.to_le_bytes();
    if c == 0 && d == 0 {
        units.push(u16::from_le_bytes([a, b]));
    } else {
        let rest = point.wrapping_sub(0x1_0000);
        for (base, ten) in [(0xD800_u32, rest >> 10), (0xDC00, rest)] {
            let [a, b, ..] = (base | (ten & 0x3FF)).to_le_bytes();
            units.push(u16::from_le_bytes([a, b]));
        }
    }
}

/// `point` を `runs` と `many` で移して足す。
fn map(point: u32, runs: &[Run], many: &[Many], units: &mut Vec<u16>) {
    if let Some(found) = many.iter().find(|entry| entry.code == point) {
        units.extend_from_slice(found.units);
        return;
    }
    // (範囲は先頭の順に並び、重なりは一つおきの範囲どうしだけ)
    let after = runs.partition_point(|run| run.first <= point);
    let run = runs.get(..after).absent_default(Absent::PastEnd).iter().rev().take(2).find(|run| point <= run.last && point.wrapping_sub(run.first).checked_rem(run.step) == Some(0));
    // (どの範囲にも無ければ変わらない)
    put(point.wrapping_add_signed(run.map(|run| run.delta).absent(Absent::NotFound, 0)), units);
}

/// `point` が `ranges` にあるか。
fn within(point: u32, ranges: &[(u32, u32)]) -> bool {
    let after = ranges.partition_point(|(first, _)| *first <= point);
    after.checked_sub(1).and_then(|at| ranges.get(at)).is_some_and(|(_, last)| point <= *last)
}

/// `before` と `after` に挟まれたシグマが語末の形になるか: 前に何かがあり、読み飛ばすものを飛ばすと先頭か文字で、後ろは
/// 読み飛ばすものを飛ばすと末尾か文字でないもの。
fn last_in_word(before: &[u32], after: &[u32]) -> bool {
    let seen = |point: &&u32| !within(**point, &table::PASSED);
    let cased = |point: &u32| within(*point, &table::CASED);
    !before.is_empty() && before.iter().rev().find(seen).is_none_or(cased) && !after.iter().find(seen).is_some_and(cased)
}

/// `uppercaseString` の文字の並び。
///
/// # 契約
/// - 後: 全ての符号位置で macOS と同じ @test(sake-mac-core foundation::case::tests::every_code_point_maps_as_on_macos)
///
/// 篩型で絞らない: どの並びでも (対にならないサロゲートは残る)
#[must_use]
pub fn uppercase(units: &[u16]) -> Vec<u16> {
    let mut answer = Vec::new();
    for point in points(units) {
        map(point, &table::UPPER, &table::UPPER_MANY, &mut answer);
    }
    answer
}

/// `lowercaseString` の文字の並び。
///
/// # 契約
/// - 後: 全ての符号位置で macOS と同じ @test(sake-mac-core foundation::case::tests::every_code_point_maps_as_on_macos)
/// - 後: 語末の Σ は ς、他は σ @test(sake-mac-core foundation::case::tests::sentences_map_as_on_macos)
///
/// 篩型で絞らない: どの並びでも (対にならないサロゲートは残る)
#[must_use]
pub fn lowercase(units: &[u16]) -> Vec<u16> {
    let points = points(units);
    let mut answer = Vec::new();
    for (at, point) in points.iter().enumerate() {
        let before = points.get(..at).absent_default(Absent::PastEnd);
        let after = points.get(at.saturating_add(1)..).absent_default(Absent::PastEnd);
        if *point == 0x03A3 && last_in_word(before, after) {
            answer.push(0x03C2);
        } else {
            map(*point, &table::LOWER, &table::LOWER_MANY, &mut answer);
        }
    }
    answer
}

#[cfg(test)]
mod tests;
