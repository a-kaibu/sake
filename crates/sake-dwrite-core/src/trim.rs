//! 切り詰めた行の、描くまとまりを決める規則。
//!
//! Windows 実機 (guest/dwtrim.golden・dwinline.golden・dwjustcl.golden) に一致する規則:
//! - 切ってよい所 (文字ごとならどのまとまりの後も、単語ごとなら折り返せる所) までの、幅に入る最も広い初めを残す。切り口の空白とタブは
//!   幅に数えず、少なくとも初めの一つのまとまりを残す。
//! - 区切りの文字と数が 0 でなければ、終わりから数だけの区切り (足りなければ最も遠い区切り) の後ろを残す。区切りの後ろが幅に入れば、
//!   残りの幅に初めの部分を入れる (何も入らなくてもよい)。入らなければ、切ってよい所から始まる、幅に入る最も広い終わりを残し、初めの
//!   空白は数えない。

use sake_num::{Absent, OrAbsent as _};

use crate::wrap::{Cluster, Role};

/// 切る単位 (DWRITE_TRIMMING_GRANULARITY)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutAt {
    /// 文字ごと (CHARACTER)。
    Character,
    /// 単語ごと (WORD)。
    Word,
}

/// 切り方。
#[derive(Clone, Copy, Debug)]
pub struct Trim {
    /// 切る単位。
    pub grain: CutAt,
    /// 残す部分の始まりの文字 (UTF-32)。0 は無し。
    pub delimiter: u32,
    /// 末から数える始まりの文字の数。
    pub count: u32,
}

/// 切り詰めで見る、一つのまとまり。
#[derive(Clone, Copy, Debug)]
pub struct Unit {
    /// 行分けの寸法。
    pub cluster: Cluster,
    /// 初めの文字。
    pub point: u32,
}

/// 切り詰めた行の描くまとまり: 初めの `head` 個と、`tail` 個目からの全て。間に切り詰めの印が入る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    /// 初めからの描くまとまりの数。
    pub head: usize,
    /// 終わりの部分の初めのまとまり。
    pub tail: usize,
}

/// まとまりの並びの、後ろの空白 (タブを除く) の前までの数。
///
/// # 契約
/// - 後: 後ろの、空白・CR・改行のまとまりを除いた数 @test(trailing_white_is_not_inked_but_a_tab_is) @test(sake::guests dwjustcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの並びでも (数えるだけ)
#[must_use]
pub fn inked<'a>(clusters: impl DoubleEndedIterator<Item = &'a Cluster> + ExactSizeIterator) -> usize {
    let count = clusters.len();
    let white = clusters.rev().take_while(|cluster| cluster.is_white() && cluster.role != Role::Tab).count();
    count.saturating_sub(white)
}

/// まとまり `before` の後ろで切ってよいか。
const fn splits(before: &Unit, grain: CutAt) -> bool {
    matches!(grain, CutAt::Character) || before.cluster.wraps
}

/// 行 `units` の、幅 `side` に入る初めからのまとまりの数と幅 (後ろの空白とタブを除く)。切ってよい所まで入らなければ無し。`whole` で
/// なければ、全て入る並びは最後の一つを除く。
fn headed(units: &[Unit], side: f32, grain: CutAt, whole: bool) -> (usize, f32) {
    let (mut across, mut shown, mut kept) = (0.0, (0, 0.0), (0, 0.0));
    let last = units.len().saturating_sub(1);
    for (index, unit) in units.iter().enumerate() {
        across += unit.cluster.width;
        let before = shown;
        if !unit.cluster.is_white() {
            shown = (index.saturating_add(1), across);
        }
        if shown.1 > side {
            break;
        }
        if splits(unit, grain) {
            kept = if whole || index < last { shown } else { before };
        }
    }
    kept
}

/// 行 `units` (空でない) の、幅 `side` に入る終わりまでのまとまりの初めと幅 (前の空白とタブを除く)。入る所が無ければ最後の一つ。
fn tailed(units: &[Unit], side: f32, grain: CutAt) -> (usize, f32) {
    let (mut across, mut shown) = (0.0, (units.len(), 0.0));
    let mut kept = (units.len().saturating_sub(1), units.last().map(|unit| unit.cluster.width).absent(Absent::Empty, 0.0));
    let mut rest = units;
    while let Some((unit, before)) = rest.split_last() {
        across += unit.cluster.width;
        if across > side {
            break;
        }
        if !unit.cluster.is_white() {
            shown = (before.len(), across);
        }
        if shown.1 > 0.0 && before.last().is_none_or(|before| splits(before, grain)) {
            kept = shown;
        }
        rest = before;
    }
    kept
}

/// 箱の幅 `side` で行 `units` を `trim` で切った、描くまとまりとその幅。
///
/// # 契約
/// - 後: 末から数えた区切りの文字 (足りなければ最も前のもの) があれば、そこから終わりまでと、余りに入る初めの部分。そこから終わりまでが
///   入らなければ終わりの部分、区切りが無ければ初めの部分で、少なくとも一つのまとまりを残す @test(lines_are_cut_as_measured) @test(a_cut_keeps_a_prefix_and_a_suffix_within_the_width) @test(sake::guests dwtrim::the_default_host_matches_windows) @test(sake::guests dwjustcl::the_default_host_matches_windows) @test(sake::guests dwinline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[must_use]
pub fn cut(units: &[Unit], side: f32, trim: Trim) -> (Kept, f32) {
    let (mut left, mut first) = (trim.count, None);
    for (index, unit) in units.iter().enumerate().rev() {
        if trim.delimiter != 0 && left > 0 && unit.point == trim.delimiter {
            left = left.saturating_sub(1);
            first = Some(index);
        }
    }
    let Some((before, after)) = first.and_then(|first| units.split_at_checked(first)) else {
        let (head, width) = headed(units, side, trim.grain, false);
        let (head, width) = if width > 0.0 { (head, width) } else { (1.min(units.len()), units.first().map(|unit| unit.cluster.width).absent(Absent::Empty, 0.0)) };
        return (Kept { head, tail: units.len() }, width);
    };
    let tail: f32 = after.iter().map(|unit| unit.cluster.width).sum();
    if tail > side {
        let (tail, width) = tailed(units, side, trim.grain);
        return (Kept { head: 0, tail }, width);
    }
    let (head, width) = headed(before, side - tail, trim.grain, true);
    (Kept { head, tail: before.len() }, tail + width)
}

#[cfg(test)]
mod tests;
