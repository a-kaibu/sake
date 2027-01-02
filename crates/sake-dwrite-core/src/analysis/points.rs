//! 範囲の文章の、単位ごとの折り返し (DWRITE_LINE_BREAKPOINT)。
//!
//! Windows 実機 (guest/dwlbr.golden) に一致する規則:
//! - 範囲の中の折り返しは、範囲の文章だけで決まる。前後の文章は、範囲の端だけに効く。
//! - 初めの単位の前は、文章の初めなら折り返さず、前の文字が改行なら必ず (CR と LF の間を除く)、他は決まらない。
//! - 終わりの単位の後は、改行なら必ず、文章の終わりなら折り返せて、他は決まらない。
//! - 代用対の内側は折り返さない。
//! - 空白の印は Unicode の White_Space、ハイフンの印は U+00AD。

use sake_num::{Absent, OrAbsent as _};

use crate::breaks::{After, Class, breaks, class_of, mandatory};
use crate::units::character;

/// DWRITE_BREAK_CONDITION_NEUTRAL。
const NEUTRAL: u8 = 0;
/// DWRITE_BREAK_CONDITION_CAN_BREAK。
const CAN: u8 = 1;
/// DWRITE_BREAK_CONDITION_MAY_NOT_BREAK。
const MAY_NOT: u8 = 2;
/// DWRITE_BREAK_CONDITION_MUST_BREAK。
const MUST: u8 = 3;
/// isWhitespace の位。
const SPACE: u8 = 0x10;
/// isSoftHyphen の位。
const SOFT: u8 = 0x20;
/// 弱いハイフン。
const SOFT_HYPHEN: u32 = 0xAD;

/// 範囲の終わりが、後の文章を尋ねずに決まる改行か。CR は後の LF と組になりうるので尋ねる。
///
/// # 契約
/// - 後: 終わりの単位が CR でない改行の分類なら真 @test(tests::a_range_that_ends_a_line_needs_no_following_text)
#[must_use]
pub fn ends_line(units: &[u16]) -> bool {
    units.last().is_some_and(|unit| {
        let class = class_of(u32::from(*unit));
        mandatory(class) && class != Class::Cr
    })
}

/// 文字 `point` の単位の数と印。
fn flags(point: u32) -> u8 {
    let space = char::from_u32(point).is_some_and(char::is_whitespace);
    match (space, point == SOFT_HYPHEN) {
        (true, true) => SPACE | SOFT,
        (true, false) => SPACE,
        (false, true) => SOFT,
        (false, false) => 0,
    }
}

/// 初めの単位の前の折り返し。
fn opening(prior: Option<u16>, first: Option<Class>) -> u8 {
    let Some(prior) = prior else { return MAY_NOT };
    let prior = class_of(u32::from(prior));
    if mandatory(prior) && !(prior == Class::Cr && first == Some(Class::Lf)) { MUST } else { NEUTRAL }
}

/// 範囲の単位 `units` の折り返し。`prior` は範囲の前の単位 (文章の初めなら `None`)、`ended` は文章が範囲で終わるか。
///
/// # 契約
/// - 後: 単位ごとに一つの値。初めと終わりはモジュールの規則 @test(tests::every_unit_has_a_breakpoint) @test(sake::guests dwlbr::the_default_host_matches_windows)
#[must_use]
pub fn breakpoints(units: &[u16], prior: Option<u16>, ended: bool) -> Vec<u8> {
    let (mut points, mut classes) = (Vec::new(), Vec::new());
    let mut rest = units;
    while let Some((point, width)) = character(rest) {
        points.push((point, width));
        classes.push(class_of(point));
        rest = rest.get(width..).absent(Absent::PastEnd, &[]);
    }
    let after = breaks(&classes);
    let mut before = opening(prior, classes.first().copied());
    let mut bytes = Vec::new();
    let mut left = points.len();
    for ((point, width), after) in points.iter().zip(after) {
        left = left.saturating_sub(1);
        let own = match after {
            After::Must => MUST,
            After::Can | After::May if left == 0 && !ended => NEUTRAL,
            After::Can => CAN,
            After::May => MAY_NOT,
        };
        for unit in 0..*width {
            let front = if unit == 0 { before } else { MAY_NOT };
            let back = if unit.saturating_add(1) == *width { own } else { MAY_NOT };
            bytes.push(front | (back << 2) | flags(*point));
        }
        before = own;
    }
    bytes
}

#[cfg(test)]
mod tests;
