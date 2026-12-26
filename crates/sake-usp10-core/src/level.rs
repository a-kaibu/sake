//! 数字の扱い (SCRIPT_STATE を渡したときの uBidiLevel): 左から右の段落の中の数字と、数字と一つに数える記号。
//!
//! Unicode の双方向の規則 (W4 と W5) に近いが、見えない制御文字を挟んでも数字を探す所などは Windows 実機
//! (guest/uspitem.golden) で測った。

use crate::kinds::{Kind, Way};

/// 数字の並びの uBidiLevel。他の文字は 0。
pub const DIGITS: u16 = 2;

/// 挟まっていても、隣の数字を探すときに飛ばす文字か。
///
/// # 契約
/// - 後: 見えない制御文字と部分の区切りなら真 @test(signs_join_the_digits_beside_them)
const fn is_skipped(way: Way) -> bool {
    matches!(way, Way::Silent | Way::Segment)
}

/// `sign` の並びを一つずつ、数字の並びに加えるかを決める。
///
/// # 契約
/// - 後: 間の [`is_skipped`] を飛ばした `sign` の並びごとに、前と後ろの数字の有無と並びの長さを `joins` が真とすれば、並びの記号を数字にする @test(signs_join_the_digits_beside_them) @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 変える: ways
///
/// 篩型で絞らない: 並びの長さはどの値でも (`joins` に渡すだけ)
#[flux_rs::spec(fn(&mut [Way], Way, F))]
fn join<F: Fn(bool, bool, usize) -> bool>(ways: &mut [Way], sign: Way, joins: F) {
    let mut at = 0usize;
    while at < ways.len() {
        if ways.get(at) != Some(&sign) {
            at = at.saturating_add(1);
            continue;
        }
        let (mut end, mut count) = (at, 0usize);
        while let Some(way) = ways.get(end).filter(|way| **way == sign || is_skipped(**way)) {
            count = count.saturating_add(usize::from(*way == sign));
            end = end.saturating_add(1);
        }
        let before = ways.iter().take(at).rev().find(|way| !is_skipped(**way)) == Some(&Way::Digit);
        let after = ways.get(end) == Some(&Way::Digit);
        if joins(before, after, count) {
            for way in ways.iter_mut().take(end).skip(at) {
                if *way == sign {
                    *way = Way::Digit;
                }
            }
        }
        at = end;
    }
}

/// 文字ごとの、数字の並びに入るか。
///
/// # 契約
/// - 後: 数字と、二つの数字の間の一つの区切り (`,` など)、二つの数字の間の符号の並び、数字の隣の単位の並びは真 @test(signs_join_the_digits_beside_them) @test(sake::guests uspitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字の種類はどの値でも (並びを見るだけ)
#[must_use]
#[flux_rs::spec(fn(&[Kind]) -> Vec<bool>)]
pub(crate) fn numeric(kinds: &[Kind]) -> Vec<bool> {
    let mut ways: Vec<Way> = kinds.iter().map(|kind| kind.way).collect();
    join(&mut ways, Way::Separator, |before, after, count| before && after && count == 1);
    join(&mut ways, Way::Sign, |before, after, _| before && after);
    join(&mut ways, Way::Terminator, |before, after, _| before || after);
    ways.iter().map(|way| *way == Way::Digit).collect()
}

/// 文字ごとの、数字がその前の文字の書き方に従うか (fContextDigits)。
///
/// # 契約
/// - 後: 段落の区切りと見えない制御文字より後に、強い文字があれば真 @test(signs_join_the_digits_beside_them) @test(sake::guests uspitem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字の種類はどの値でも (並びを見るだけ)
#[must_use]
#[flux_rs::spec(fn(&[Kind]) -> Vec<bool>)]
pub(crate) fn after_letters(kinds: &[Kind]) -> Vec<bool> {
    let mut seen = false;
    let mut found = Vec::with_capacity(kinds.len());
    for kind in kinds {
        match kind.way {
            Way::Letter => seen = true,
            Way::Paragraph | Way::Silent => seen = false,
            Way::Digit | Way::Terminator | Way::Sign | Way::Separator | Way::Segment | Way::Neutral => {}
        }
        found.push(seen);
    }
    found
}

#[cfg(test)]
mod tests;
