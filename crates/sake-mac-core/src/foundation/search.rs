//! `NSString` の `rangeOfString:options:` と `replaceOccurrencesOfString:withString:options:range:` の探し方。
//!
//! 選び方は実機の記録 (`guest/mac/golden/appkit-string.stdout`)。

use crate::foundation::case;

/// 大文字と小文字の扱い (`NSCaseInsensitiveSearch`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folding {
    /// 区別する。
    Exact,
    /// 区別しない。
    Insensitive,
}

/// 探す向き (`NSBackwardsSearch`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// 前から。
    Forwards,
    /// 後ろから。
    Backwards,
}

/// 探し始める端に付くものだけか (`NSAnchoredSearch`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchoring {
    /// どこでも。
    Anywhere,
    /// 端から続くものだけ。
    Anchored,
}

/// 文字の比べ方 (`NSLiteralSearch`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparing {
    /// 同じ意味の別の並びも同じ文字。
    Canonical,
    /// 符号の並びのまま。
    Literal,
}

/// `NSStringCompareOptions` のうち、探し方に使うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 大文字と小文字。
    pub folding: Folding,
    /// 向き。
    pub direction: Direction,
    /// 端に付くか。
    pub anchoring: Anchoring,
    /// 比べ方。
    pub comparing: Comparing,
}

impl Options {
    /// `NSStringCompareOptions` の値。ほかのビットは記録が無く `None`。
    ///
    /// # 契約
    /// - 後: 1・2・4・8 の組だけ @test(sake-mac-core foundation::search::tests::found_as_recorded)
    #[must_use]
    pub fn from_bits(bits: u64) -> Option<Options> {
        (bits & !15 == 0).then_some(Options {
            folding: if bits & 1 == 0 { Folding::Exact } else { Folding::Insensitive },
            comparing: if bits & 2 == 0 { Comparing::Canonical } else { Comparing::Literal },
            direction: if bits & 4 == 0 { Direction::Forwards } else { Direction::Backwards },
            anchoring: if bits & 8 == 0 { Anchoring::Anywhere } else { Anchoring::Anchored },
        })
    }
}

/// 同じ意味の別の並びを持たない文字の範囲 (結合する文字と、互換の一文字を含まない)。
const PLAIN: [(u16, u16); 9] = [(0, 0x24F), (0x370, 0x482), (0x48A, 0x52F), (0x2000, 0x206F), (0x3000, 0x3029), (0x3040, 0x3098), (0x309B, 0x30FF), (0x4E00, 0x9FFF), (0xFF00, 0xFFEF)];

/// 大文字と小文字を区別しないときの代わりの文字。一文字どうしで対にならないもの (`ß` など) は `None`。
fn folded(unit: u16, folding: Folding) -> Option<u16> {
    if folding == Folding::Exact {
        return Some(unit);
    }
    let lower = case::lowercase(&[unit]);
    let again = case::lowercase(&case::uppercase(&[unit]));
    match lower.as_slice() {
        [only] if again == lower => Some(*only),
        _ => None,
    }
}

/// 比べる形の並び。同じ意味の別の並びがあり得る文字を意味で比べることは、記録が無く `None`。
fn prepared(units: &[u16], options: Options) -> Option<Vec<u16>> {
    let plain = |unit: &u16| PLAIN.iter().any(|(first, last)| (first..=last).contains(&unit));
    if options.comparing == Comparing::Canonical && !units.iter().all(plain) {
        return None;
    }
    units.iter().map(|&unit| folded(unit, options.folding)).collect()
}

/// `haystack` の中の、重ならない `needle` の始まりの位置。探す順に並ぶ。空の `needle` は見つからない。
///
/// # 契約
/// - 後: 実機の記録の通り @test(sake-mac-core foundation::search::tests::found_as_recorded)
/// - 後: 端から順の、重ならない一致 @test(sake-mac-core foundation::search::tests::matches_are_those_of_the_slow_search)
#[must_use]
pub fn matches(haystack: &[u16], needle: &[u16], options: Options) -> Option<Vec<usize>> {
    let (haystack, needle) = (prepared(haystack, options)?, prepared(needle, options)?);
    let mut found = Vec::new();
    let length = needle.len();
    let Some(last) = haystack.len().checked_sub(length).filter(|_| length > 0) else { return Some(found) };
    // (端から `gone` だけ離れた位置を見る)
    let mut gone = 0;
    while gone <= last {
        let at = if options.direction == Direction::Forwards { gone } else { last.saturating_sub(gone) };
        if haystack.get(at..).is_some_and(|rest| rest.starts_with(&needle)) {
            found.push(at);
            gone = gone.saturating_add(length);
        } else if options.anchoring == Anchoring::Anchored {
            break;
        } else {
            gone = gone.saturating_add(1);
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests;
