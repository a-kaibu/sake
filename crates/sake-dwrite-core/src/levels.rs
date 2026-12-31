//! 右から読むレイアウトの、左から書く文字の並び方 (Unicode の双方向の決まり UAX #9 のうち、右から書く文字の無い文章に当たるもの)。
//!
//! Windows 実機 (guest/dwturn.golden) に一致する規則: 字と、字の後の数字は左から並ぶ。空白は、改行とタブで区切った中で字に挟まれれば字と同じ、
//! 他と行の終わりでは右から並ぶ。改行とタブは右から並ぶ。

use sake_num::{Absent, OrAbsent as _};

use super::wrap::Role;

/// 双方向の決まりでの、文字の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 左から書く字。
    Letter,
    /// 数字。
    Digit,
    /// 空白。
    Blank,
    /// 文章を区切る、改行とタブ。
    Cut,
}

/// 役割 `role` の文字 `point` の種類。
///
/// # 契約
/// - 拒む: 記号・右から書く字・種類の違う改行 (U+2028 と U+000C) など、他の決まりの要る文字は `None`
/// - 後: ラテン・ギリシャ・キリル文字、かな、漢字、ハングルは [`Side::Letter`]、ASCII の数字は [`Side::Digit`] @kani(dwrite_levels_sides) @test(sake::guests dwturn::the_default_host_matches_windows)
#[must_use]
pub const fn side_of(point: u32, role: Role) -> Option<Side> {
    match point {
        0x09..=0x0B | 0x0D | 0x85 | 0x2029 => return Some(Side::Cut),
        0x30..=0x39 => return Some(Side::Digit),
        0x41..=0x5A | 0x61..=0x7A | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0x2B8 | 0x391..=0x3F5 | 0x400..=0x482 | 0x48A..=0x52F | 0x3005..=0x3007 | 0x3041..=0x3096 | 0x30A1..=0x30FA | 0x30FC..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7A3 | 0xFF66..=0xFF9F | 0x2_0000..=0x3_23AF => return Some(Side::Letter),
        0xA0 | 0x202F => return None,
        _ => {}
    }
    match role {
        Role::Space => Some(Side::Blank),
        Role::Plain | Role::Tab | Role::Return | Role::Newline | Role::SoftHyphen => None,
    }
}

/// 右から読む文章の、行ごとのまとまりの数が `lines` のまとまり `clusters` (初めの文字と役割) が、それぞれ右から並ぶか。
///
/// # 契約
/// - 拒む: [`side_of`] の知らない文字か、区切りの中で字より前の数字が在れば `None`
/// - 後: まとまりごとの向き @test(blanks_turn_outside_the_letters) @test(sake::guests dwturn::the_default_host_matches_windows)
#[must_use]
pub fn turned(clusters: &[(u32, Role)], lines: &[usize]) -> Option<Vec<bool>> {
    let mut turned = vec![true; clusters.len()];
    let mut before = None;
    for (index, (point, role)) in clusters.iter().enumerate() {
        match (side_of(*point, *role)?, before) {
            (Side::Letter, None) | (Side::Letter | Side::Digit, Some(_)) => {
                for place in turned.iter_mut().take(index.saturating_add(1)).skip(before.absent(Absent::Omitted, index)) {
                    *place = false;
                }
                before = Some(index);
            }
            (Side::Digit, None) => return None,
            (Side::Blank, _) => {}
            (Side::Cut, _) => before = None,
        }
    }
    let mut end = 0_usize;
    for count in lines {
        let first = end;
        end = end.saturating_add(*count);
        for (place, (_, role)) in turned.iter_mut().zip(clusters).take(end).skip(first).rev() {
            if *role != Role::Space {
                break;
            }
            *place = true;
        }
    }
    Some(turned)
}

/// 双方向の階層。`turned` は右から読むレイアウトでの並びの向き (左から読むなら `None`)。
///
/// # 契約
/// - 後: 左から読むなら 0、右から読むときは右から並べば 1、左から並べば 2 @test(a_level_follows_the_direction)
#[must_use]
pub const fn level_of(turned: Option<bool>) -> u32 {
    match turned {
        None => 0,
        Some(true) => 1,
        Some(false) => 2,
    }
}

/// 行ごとのまとまりの数が `lines` の、まとまりの向き `turned` の深さ (DWRITE_TEXT_METRICS::maxBidiReorderingDepth)。
///
/// # 契約
/// - 後: 一つの行の、同じ向きの続く並びの数の、最も大きいもの (1 以上) @test(blanks_turn_outside_the_letters) @test(sake::guests dwturn::the_default_host_matches_windows)
#[must_use]
pub fn depth(turned: &[bool], lines: &[usize]) -> u32 {
    let (mut deepest, mut rest) = (1_u32, turned);
    for count in lines {
        let (line, after) = rest.split_at_checked(*count).absent(Absent::PastEnd, (rest, &[]));
        rest = after;
        let mut runs = 1_u32;
        for (now, next) in line.iter().zip(line.iter().skip(1)) {
            runs = runs.saturating_add(u32::from(now != next));
        }
        deepest = deepest.max(runs);
    }
    deepest
}

/// 右から読む文字か、文字の向きを決める印か (Unicode の Bidi_Class の R・AL・AN と、向きの印。割り当ての無い文字も、右から読む文字の範囲に含む)。
///
/// # 契約
/// - 後: 右から読む文字の範囲に入れば真 @kani(dwrite_layout_wrapping)
#[must_use]
pub const fn is_backward(point: u32) -> bool {
    matches!(point, 0x590..=0x8FF | 0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069 | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFE | 0x1_0800..=0x1_0FFF | 0x1_E800..=0x1_EFFF)
}

#[cfg(test)]
mod tests;
