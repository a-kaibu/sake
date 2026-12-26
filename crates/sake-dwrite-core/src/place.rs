//! 行の高さと位置、レイアウトの全体の寸法 (DWRITE_TEXT_METRICS) の規則。
//!
//! Windows 実機 (guest/dwlines.golden・dwspacing.golden・dwheight.golden) に一致する規則:
//! - 行の高さは、行の書体の最も大きい上がりと下がりの和で、基線は最も大きい上がり。文字の無い行は、続くはずの書式の書体で決まる。
//! - 行の間隔の方法 1 は高さと基線を与えた値にし、方法 2 はそれぞれに掛け、余りを行の前と後ろに分ける。
//! - 切り詰めるなら、全体の高さに入らない行は高さも基線も 0 になる。初めの行は必ず残る。
//! - 行の揃えは後ろの空白を除いた幅で決め、読む向きが右からなら後ろの空白は左に付く。
//! - 幅は行の幅の最も大きいもの、高さは行の高さの和。左の端は行の左の端の最も小さいもので、初めに揃う行の 0 は -0、余りを分けた 0 は +0 (guest/dwinline.golden)。

use core::ops::Range;
use sake_num::{Absent, OrAbsent as _};

/// 行の間隔の決め方と寸法 (IDWriteTextFormat::SetLineSpacing)。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pitch {
    /// 決め方 (DWRITE_LINE_SPACING_METHOD)。
    pub method: u32,
    /// 行の高さ。
    pub height: f32,
    /// 行の上から基線まで。
    pub baseline: f32,
    /// 余りのうち行の前に置く割合。
    pub leading: f32,
}

/// 書体の、基線から上と下の大きさ。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rise {
    /// 上。
    pub ascent: f32,
    /// 下。
    pub descent: f32,
}

impl Rise {
    /// 寸法 `metrics` (幅・高さ・基線・使わない値) の行の中のオブジェクトの上と下。
    ///
    /// # 契約
    /// - 後: 上は基線、下は残りの高さ @test(an_object_stands_on_its_baseline) @test(sake::guests dwinline::the_default_host_matches_windows)
    #[must_use]
    pub fn standing([_, height, baseline, _]: [f32; 4]) -> Self {
        Self { ascent: baseline, descent: height - baseline }
    }

    /// 二つの書体の並ぶ行の上と下。
    ///
    /// # 契約
    /// - 後: それぞれの大きい方 @test(rows_follow_the_measured_spacing) @test(sake::guests dwheight::the_default_host_matches_windows)
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self { ascent: self.ascent.max(other.ascent), descent: self.descent.max(other.descent) }
    }
}

/// 一つの行の縦の寸法 (DWRITE_LINE_METRICS1 の後ろの部分)。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Row {
    /// 高さ。
    pub height: f32,
    /// 行の上から基線まで。
    pub baseline: f32,
    /// 余りのうち行の前。
    pub before: f32,
    /// 余りのうち行の後ろ。
    pub after: f32,
    /// 全体の高さに入るか。
    pub shown: bool,
}

/// 書体の寸法 `rise` の行の、間隔 `pitch` での縦の寸法。
///
/// # 契約
/// - 後: 方法 0 は書体のまま、1 は与えた高さと基線、2 は高さと基線に掛けて、余りの `leading` の割合を基線の前に置く @test(rows_follow_the_measured_spacing) @test(sake::guests dwspacing::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[must_use]
pub fn spaced(rise: Rise, pitch: Pitch) -> Row {
    let Pitch { method, height, baseline, leading } = pitch;
    let (tall, base) = (rise.ascent + rise.descent, rise.ascent);
    match method {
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
#[must_use]
pub fn rows(rises: &[Rise], pitch: Pitch, limit: Option<f32>) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::with_capacity(rises.len());
    let mut bottom = 0.0;
    let mut fits = true;
    for rise in rises {
        let row = spaced(*rise, pitch);
        bottom += row.height;
        fits = fits && (rows.is_empty() || limit.is_none_or(|limit| bottom <= limit));
        rows.push(if fits { row } else { Row::default() });
    }
    rows
}

/// 行の高さを上から順に足して、箱の下の端に掛かる行を見分ける。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Depth {
    /// 箱の高さ。
    tall: f32,
    /// 下の端に掛かる行を見分けるか。
    strict: bool,
    /// ここまでの行の高さの和。
    bottom: f32,
}

impl Depth {
    /// 箱の高さ `tall` の、まだ行の無い並び。`strict` は下の端に掛かる行を見分けるか。
    #[must_use]
    pub const fn new(tall: f32, strict: bool) -> Self {
        Self { tall, strict, bottom: 0.0 }
    }

    /// 高さ `height` の行を足して、その行が下の端に掛かるかを返す。`first` は並びの初めの行か。
    ///
    /// # 契約
    /// - 後: 見分けるときに、下の端が箱の高さに届いた行のうち、上の端が箱の中にある行と初めの行だけが真 @test(only_the_line_on_the_bottom_edge_crosses) @test(sake::guests dwlines::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 小数はどの値でも (計算するだけ)
    #[must_use]
    pub fn crosses(&mut self, height: f32, first: bool) -> bool {
        let above = self.bottom;
        self.bottom += height;
        self.strict && (above < self.tall || first) && self.bottom >= self.tall
    }
}

/// 項目の数 `counts` の順に、並びを続きで分けた範囲。
///
/// # 契約
/// - 後: 範囲は 0 から続き、長さは順に与えた数 (和が `usize` を超える分は無い) @test(parts_follow_one_another)
///
/// 篩型で絞らない: 数はどの値でも (飽和して足すだけ)
#[must_use]
pub fn parts(counts: impl IntoIterator<Item = usize>) -> Vec<Range<usize>> {
    let mut start = 0_usize;
    let part = |count| {
        let range = start..start.saturating_add(count);
        start = range.end;
        range
    };
    counts.into_iter().map(part).collect()
}

/// 切り詰める行の、箱の幅と切り詰めの印。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// 箱の幅。
    pub side: f32,
    /// 切り詰めの印の幅。印が無ければ `None`。
    pub sign: Option<f32>,
}

impl Room {
    /// 幅 `width` の行の余り (はみ出せば負)。
    #[must_use]
    pub fn slack(self, width: f32) -> f32 {
        self.side - width
    }

    /// 印を置いた残りの、まとまりの入る幅。
    ///
    /// # 契約
    /// - 後: 箱の幅から印の幅を引いた幅 @test(the_sign_takes_its_width_out_of_the_box) @test(sake::guests dwinline::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 小数はどの値でも (計算するだけ)
    #[must_use]
    pub fn left(self) -> f32 {
        self.side - self.sign.absent(Absent::Omitted, 0.0)
    }

    /// 残した幅 `kept` の後ろに印を置いた行の幅。
    ///
    /// # 契約
    /// - 後: 残した幅に印の幅を足した幅 @test(the_sign_takes_its_width_out_of_the_box) @test(sake::guests dwinline::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 小数はどの値でも (計算するだけ)
    #[must_use]
    pub fn signed(self, kept: f32) -> f32 {
        kept + self.sign.absent(Absent::Omitted, 0.0)
    }
}

/// 行の左の端。
///
/// # 契約
/// - 後: 揃え `alignment` (DWRITE_TEXT_ALIGNMENT) が末なら余りの分、中央なら半分だけ進み、両端揃えの広がらない行は初めに揃い、読む向きが右から (`backward`) なら初めと末が入れ替わり、後ろの空白の幅だけ左に寄る @test(lines_are_aligned_in_the_box) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[must_use]
pub fn left_of((width, whole): (f32, f32), side: f32, alignment: u32, backward: bool) -> f32 {
    let slack = side - width;
    let start = match (alignment, backward) {
        (2, _) => slack / 2.0,
        (1, false) | (0 | 3, true) => slack,
        _ => -0.0,
    };
    if backward { start - (whole - width) } else { start }
}

/// 行の並びの上の端。
///
/// # 契約
/// - 後: 揃え `alignment` (DWRITE_PARAGRAPH_ALIGNMENT) が末なら余りの分、中央なら半分だけ下がる @test(lines_are_aligned_in_the_box) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (計算するだけ)
#[must_use]
pub fn top_of(height: f32, side: f32, alignment: u32) -> f32 {
    match alignment {
        1 => side - height,
        2 => (side - height) / 2.0,
        _ => 0.0,
    }
}

/// 一つの行の横の寸法。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Across {
    /// 左の端。
    pub left: f32,
    /// 後ろの空白を除く幅。
    pub width: f32,
    /// 後ろの空白も含む幅。
    pub whole: f32,
}

/// 行の並びの、左の端と、空白を除く幅と含む幅。
///
/// # 契約
/// - 後: 左の端の最も小さいもの (-0 は +0 より小さい) と、それぞれの幅の最も大きいもの @test(lines_are_aligned_in_the_box) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (比べるだけ)
#[must_use]
pub fn bounds(lines: &[Across]) -> Across {
    let mut most = Across { left: f32::INFINITY, width: 0.0, whole: 0.0 };
    for line in lines {
        let left = if line.left.total_cmp(&most.left).is_lt() { line.left } else { most.left };
        most = Across { left, width: most.width.max(line.width), whole: most.whole.max(line.whole) };
    }
    most
}

#[cfg(test)]
mod tests;
