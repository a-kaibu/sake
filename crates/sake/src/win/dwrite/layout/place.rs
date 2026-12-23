//! 行の高さと位置、レイアウトの全体の寸法 (DWRITE_TEXT_METRICS) の規則。
//!
//! Windows 実機 (guest/dwlines.golden・dwspacing.golden・dwheight.golden) に一致する規則:
//! - 行の高さは、行の書体の最も大きい上がりと下がりの和で、基線は最も大きい上がり。文字の無い行は、続くはずの書式の書体で決まる。
//! - 行の間隔の方法 1 は高さと基線を与えた値にし、方法 2 はそれぞれに掛け、余りを行の前と後ろに分ける。
//! - 切り詰めるなら、全体の高さに入らない行は高さも基線も 0 になる。初めの行は必ず残る。
//! - 行の揃えは後ろの空白を除いた幅で決め、読む向きが右からなら後ろの空白は左に付く。
//! - 幅は行の幅の最も大きいもの、高さは行の高さの和。左の端は行の左の端の最も小さいもので、0 なら -0 になる。

use super::super::format::Spacing;

/// 書体の、基線から上と下の大きさ。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::win::dwrite) struct Rise {
    /// 上。
    pub(in crate::win::dwrite) ascent: f32,
    /// 下。
    pub(in crate::win::dwrite) descent: f32,
}

impl Rise {
    /// 二つの書体の並ぶ行の上と下。
    ///
    /// # 契約
    /// - 後: それぞれの大きい方 @test(rows_follow_the_measured_spacing) @test(sake::guests dwheight::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, Self) -> Self)]
    pub(in crate::win::dwrite) const fn with(self, other: Self) -> Self {
        Self { ascent: self.ascent.max(other.ascent), descent: self.descent.max(other.descent) }
    }
}

/// 一つの行の縦の寸法 (DWRITE_LINE_METRICS1 の後ろの部分)。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::win::dwrite) struct Row {
    /// 高さ。
    pub(in crate::win::dwrite) height: f32,
    /// 行の上から基線まで。
    pub(in crate::win::dwrite) baseline: f32,
    /// 余りのうち行の前。
    pub(in crate::win::dwrite) before: f32,
    /// 余りのうち行の後ろ。
    pub(in crate::win::dwrite) after: f32,
    /// 全体の高さに入るか。
    pub(in crate::win::dwrite) shown: bool,
}

/// 書体の寸法 `rise` の行の、間隔 `spacing` での縦の寸法。
///
/// # 契約
/// - 後: 方法 0 は書体のまま、1 は与えた高さと基線、2 は高さと基線に掛けて、余りの `leading` の割合を基線の前に置く @test(rows_follow_the_measured_spacing) @test(sake::guests dwspacing::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(Rise, Spacing) -> Row)]
pub(in crate::win::dwrite) fn spaced(rise: Rise, spacing: Spacing) -> Row {
    let (height, baseline, leading) = (f32::from_bits(spacing.height), f32::from_bits(spacing.baseline), f32::from_bits(spacing.leading));
    let (tall, base) = (rise.ascent + rise.descent, rise.ascent);
    match spacing.method {
        1 => Row { height, baseline, before: 0.0, after: 0.0, shown: true },
        2 => {
            let (height, baseline) = (height * tall, baseline * base);
            let extra = height - (baseline + rise.descent);
            let before = extra * leading;
            Row { height, baseline: baseline + before, before, after: extra - before, shown: true }
        }
        _ => Row { height: tall, baseline: base, before: 0.0, after: 0.0, shown: true },
    }
}

/// 行ごとの書体の寸法 `rises` の、縦の寸法。`limit` は切り詰めるときの全体の高さ。
///
/// # 契約
/// - 後: [`spaced`] の寸法。`limit` があれば、二つ目からの行のうち下の端が超えた行とその後ろは、全て 0 で見えない @test(rows_follow_the_measured_spacing) @test(sake::guests dwspacing::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(&[Rise], Spacing, Option<f32>) -> Vec<Row>)]
pub(in crate::win::dwrite) fn rows(rises: &[Rise], spacing: Spacing, limit: Option<f32>) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::with_capacity(rises.len());
    let mut bottom = 0.0;
    let mut fits = true;
    for rise in rises {
        let row = spaced(*rise, spacing);
        bottom += row.height;
        fits = fits && (rows.is_empty() || limit.is_none_or(|limit| bottom <= limit));
        rows.push(if fits { row } else { Row::default() });
    }
    rows
}

/// 行の左の端。
///
/// # 契約
/// - 後: 揃え `alignment` (DWRITE_TEXT_ALIGNMENT) が末なら余りの分、中央なら半分だけ進み、読む向きが右から (`backward`) なら初めと末が入れ替わり、後ろの空白の幅だけ左に寄る @test(lines_are_aligned_in_the_box) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[flux_rs::spec(fn((f32, f32), f32, u32, bool) -> f32)]
pub(in crate::win::dwrite) fn left_of((width, whole): (f32, f32), side: f32, alignment: u32, backward: bool) -> f32 {
    let slack = side - width;
    let start = match (alignment, backward) {
        (2, _) => slack / 2.0,
        (1, false) | (0, true) => slack,
        _ => 0.0,
    };
    if backward { start - (whole - width) } else { start }
}

/// 行の並びの上の端。
///
/// # 契約
/// - 後: 揃え `alignment` (DWRITE_PARAGRAPH_ALIGNMENT) が末なら余りの分、中央なら半分だけ下がる @test(lines_are_aligned_in_the_box) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[flux_rs::spec(fn(f32, f32, u32) -> f32)]
pub(in crate::win::dwrite) fn top_of(height: f32, side: f32, alignment: u32) -> f32 {
    match alignment {
        1 => side - height,
        2 => (side - height) / 2.0,
        _ => 0.0,
    }
}

/// 一つの行の横の寸法。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::win::dwrite) struct Across {
    /// 左の端。
    pub(in crate::win::dwrite) left: f32,
    /// 後ろの空白を除く幅。
    pub(in crate::win::dwrite) width: f32,
    /// 後ろの空白も含む幅。
    pub(in crate::win::dwrite) whole: f32,
}

/// 行の並びの、左の端と、空白を除く幅と含む幅。
///
/// # 契約
/// - 後: 左の端の最も小さいもの (0 なら -0) と、それぞれの幅の最も大きいもの @test(lines_are_aligned_in_the_box) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[Across]) -> Across)]
pub(in crate::win::dwrite) fn bounds(lines: &[Across]) -> Across {
    let mut most = Across { left: f32::INFINITY, width: 0.0, whole: 0.0 };
    for line in lines {
        let left = if line.left < most.left { line.left } else { most.left };
        most = Across { left, width: most.width.max(line.width), whole: most.whole.max(line.whole) };
    }
    if most.left == 0.0 { Across { left: -0.0, ..most } } else { most }
}
