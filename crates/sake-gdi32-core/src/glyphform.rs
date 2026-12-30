//! 命令を実行した輪郭を走査して字の形にする (GetGlyphOutlineW のビットマップの形式と、滑らかな文字の描画)。

use crate::scaling::Rows;
use sake_font::bytecode::Ppem;
use sake_font::cleartype::{Dropout, Point, Scan};
use sake_font::sysface::Hinted;
use sake_geom::Size;
use sake_num::{Absent, OrAbsent};
use sake_ordered::BTreeMap;
use sake_raster::division::floor_div;

use crate::letters::{Raster, pixels};

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

/// msgothic.ttc の面を em が `size` 画素の大きさで `shade` の形に描く規則を確かめたか。
///
/// 濃さの形は guest/glyphsizes.golden・glyphlarge.golden の高さ (命令の働きの変わる 255 と 256 を含む) と、
/// guest/glyphwidths.golden の高さと幅の組。GGO_BITMAP は、埋め込みのビットマップのある 22 画素までは
/// 輪郭の形と違い (20 で測った)、幅を指定した形は測っていない。
///
/// # 契約
/// - 後: 濃さの形は縦が 7 から 256 で横が 8 から 256 か縦と同じ、GGO_BITMAP は横と縦が同じ 23 から 64 なら真 @kani(gdi_form_sizes)
#[must_use]
pub fn is_measured(shade: Shade, size: Ppem) -> bool {
    let square = size.wide == size.tall;
    match shade {
        Shade::Bit => square && (23..=64).contains(&size.tall),
        Shade::Of4 | Shade::Of16 | Shade::Of64 => (7..=256).contains(&size.tall) && (square || (8..=256).contains(&size.wide)),
    }
}

/// 灰色の滑らかさの命令の実行 ([`sake_font::sysface::FontFile::gray_hinted`]) で描いた字が Windows と同じと確かめた大きさか。
///
/// guest/glyphindex.golden の四つの面と、同じ面の 9 から 72 画素の ExtTextOutW の画素で同じだった。gasp が灰色にしない大きさの
/// Microsoft Sans Serif の 13 画素は 1 標本違うので断る (埋め込みのビットマップのある MS Gothic は同じ)。太字は測っていない。
///
/// # 契約
/// - 後: 横と縦が同じ 9 から 72 画素で太字でなく、gasp が灰色にする (`grays`) か埋め込みのビットマップのある (`strikes`) 大きさなら真 @kani(gdi_form_gray_sizes)
#[must_use]
pub fn is_gray_measured(size: Ppem, bold: bool, smoothing: Smoothing) -> bool {
    size.wide == size.tall && (9..=72).contains(&size.tall) && !bold && smoothing != Smoothing::Plain
}

/// 面がその大きさに持つ滑らかさの手段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Smoothing {
    /// gasp が灰色にする。
    Gray,
    /// 灰色にしないが、埋め込みのビットマップがある。
    Strike,
    /// どちらも無い。
    Plain,
}

/// 画素の値の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shade {
    /// GGO_BITMAP: 1 ビット。
    Bit,
    /// GGO_GRAY2_BITMAP: 0 から 4。
    Of4,
    /// GGO_GRAY4_BITMAP: 0 から 16。
    Of16,
    /// GGO_GRAY8_BITMAP: 0 から 64。
    Of64,
}

impl Shade {
    /// GGO の形式の番号から。
    ///
    /// # 契約
    /// - 拒む: 1・4・5・6 の他は `None`
    /// - 後: 番号の形 @kani(gdi_form_shades)
    #[must_use]
    pub const fn of(format: u32) -> Option<Shade> {
        match format {
            1 => Some(Shade::Bit),
            4 => Some(Shade::Of4),
            5 => Some(Shade::Of16),
            6 => Some(Shade::Of64),
            _ => None,
        }
    }

    /// 1 画素の縦と横の標本の数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8 @kani(gdi_form_shades)
    #[must_use]
    pub const fn samples(self) -> i64 {
        match self {
            Shade::Bit => 1,
            Shade::Of4 => 2,
            Shade::Of16 => 4,
            Shade::Of64 => 8,
        }
    }

    /// 濃さの上限。
    ///
    /// # 契約
    /// - 後: 標本の数の 2 乗 @kani(gdi_form_shades)
    #[must_use]
    pub const fn full(self) -> u8 {
        match self {
            Shade::Bit => 1,
            Shade::Of4 => 4,
            Shade::Of16 => 16,
            Shade::Of64 => 64,
        }
    }

    /// 幅 `width` 画素の行のバイト数。
    ///
    /// # 契約
    /// - 後: 画素を入れる DWORD の数の 4 倍 @kani(gdi_form_stride)
    #[must_use]
    pub const fn stride(self, width: usize) -> usize {
        let per_dword = match self {
            Shade::Bit => 32,
            Shade::Of4 | Shade::Of16 | Shade::Of64 => 4,
        };
        width.div_ceil(per_dword).saturating_mul(4)
    }

    /// 長さ `rows` の行の並びの、1 行のバイト数と全体のバイト数。行の長さは最初の行のもの。
    ///
    /// # 契約
    /// - 後: 1 行は [`Shade::stride`]、全体はその行の数倍 @kani(gdi_shade_need) @test(sake::guests glyphbits::the_default_host_matches_windows)
    #[must_use]
    pub fn need(self, rows: impl ExactSizeIterator<Item = usize>) -> (usize, usize) {
        let count = rows.len();
        let mut rows = rows;
        let stride = self.stride(rows.next().absent(Absent::Empty, 0));
        (stride, stride.saturating_mul(count))
    }
}

/// 1/64 の標本の座標 `low` から `high` までの点の範囲の標本の範囲 [始まり, 終わり)。
///
/// # 契約
/// - 前: `low` ≦ `high`
/// - 後: 真ん中が範囲の中 (両端を含む) にある標本。無ければ、すぐ上の標本一つだけ @kani(gdi_form_covered)
fn covered(low: i64, high: i64) -> (i64, i64) {
    let first = floor_div(low.saturating_add(31), 64);
    (first, floor_div(high.saturating_add(32), 64).max(first.saturating_add(1)))
}

/// 灯りの範囲を標本の範囲 `covered` に収める。
///
/// 穴埋めの標本は、輪郭が黒い箱の左か下の端で細いとき、箱の一つ外になる。Windows は箱の端の標本を灯す。
///
/// # 契約
/// - 前: `covered` は空でなく、`span` も空でない
/// - 後: 範囲の外の標本を最も近い端の標本に替えた範囲 @kani(gdi_form_clamped)
fn clamped(span: (i64, i64), covered: (i64, i64)) -> (i64, i64) {
    let start = span.0.max(covered.0).min(covered.1.saturating_sub(1));
    (start, span.1.min(covered.1).max(start.saturating_add(1)))
}

/// 行の箱の縁 (上向きの画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineBox {
    /// 下の縁。
    pub bottom: i64,
    /// 上の縁。
    pub top: i64,
}

/// 字の形: 黒い箱の画素の濃さ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    /// 黒い箱の左の画素。
    pub left: i64,
    /// 行の箱で切った黒い箱の上の縁 (上向き)。
    pub top: i64,
    /// 黒い箱の幅。
    pub width: i64,
    /// 行の箱で切った黒い箱の高さ。
    pub height: i64,
    /// `rows` の頭の、行の箱の上にはみ出す行の数。
    pub above: i64,
    /// 切らない行ごとの濃さ (上から)。
    pub rows: Vec<Vec<u8>>,
}

impl Form {
    /// 行の箱の中の行 (黒い箱の行) の濃さ。
    ///
    /// # 契約
    /// - 拒む: 黒い箱の行が `rows` の外なら `None`
    /// - 後: 行の箱の上で切った行を除いた、黒い箱の高さの行 @test(sake_gdi32::the_boxes_and_pixels_are_those_of_windows)
    #[must_use]
    pub fn visible(&self) -> Option<&[Vec<u8>]> {
        let above = usize::try_from(self.above).ok()?;
        self.rows.get(above..above.checked_add(usize::try_from(self.height).ok()?)?)
    }
}

/// 点が 1/64 画素の輪郭 `contours` を、一画素に横 `across`、縦 `down` の標本で走査する。細い所は `dropout` で補う。
///
/// # 契約
/// - 拒む: 点の無い輪郭と、走査変換できない輪郭 ([`Scan::contour`]・[`Scan::spans`]) なら `None`
/// - 後: 黒い箱は点の範囲の標本 ([`covered`])。箱の外に補う標本は、箱の端で灯る @test(the_letters_are_the_measured_ones)
#[must_use]
pub fn raster(contours: &[Vec<Point>], Size { width: across, height: down }: Size<i64>, dropout: Dropout) -> Option<Raster> {
    let placed: Vec<Vec<Point>> = contours.iter().map(|contour| contour.iter().map(|point| Point { x: sampled(point.x, across), y: sampled(point.y, down), on: point.on }).collect()).collect();
    let range = |of: fn(&Point) -> i64| {
        let all = || placed.iter().flatten().map(of);
        all().min().zip(all().max())
    };
    let ((left, right), (bottom, top)) = (range(|point| point.x)?, range(|point| point.y)?);
    let (columns, rows) = (covered(left, right), covered(bottom, top));
    let mut scan = Scan::filling(dropout);
    for contour in &placed {
        scan.contour(contour)?;
    }
    let mut by_row: BTreeMap<i64, Vec<(i64, i64)>> = BTreeMap::new();
    for (row, spans) in scan.spans(dropout)? {
        let (row, _) = clamped((row, row.saturating_add(1)), rows);
        by_row.entry(row).or_default().extend(spans.into_iter().map(|span| clamped(span, columns)));
    }
    Some(Raster { columns: columns.0..columns.1, rows: rows.0..rows.1, lit: by_row.into_iter().map(|(row, spans)| (row, lit(spans))).collect() })
}

/// 命令を実行した輪郭の座標 `units` (1/64 画素) の、1 画素を `samples` に分けた標本の座標 (1/64 の標本)。
///
/// # 契約
/// - 後: `units` の `samples` 倍。32 ビットの座標なら端数も溢れも無く、元の座標へちょうど戻る @kani(gdi_hinted_units)
const fn sampled(units: i64, samples: i64) -> i64 {
    units.saturating_mul(samples)
}

/// 命令を実行した輪郭 `glyph` の形。
///
/// # 契約
/// - 拒む: 点の無い輪郭、走査変換できない輪郭、行の箱に掛からない輪郭なら `None`
/// - 後: 上の規則の形 @test(the_letters_are_the_measured_ones)
#[must_use]
pub fn form(glyph: &Hinted, shade: Shade, bold: bool, lines: LineBox) -> Option<Form> {
    let samples = shade.samples();
    let raster = raster(&glyph.contours, Size { width: samples, height: samples }, glyph.dropout)?;
    let (across, down) = (pixels(&raster.columns, samples), pixels(&raster.rows, samples));
    let ((left, right), (bottom, top)) = ((across.start, across.end), (down.start, down.end));
    let (floor, ceiling) = (bottom.max(lines.bottom), top.min(lines.top));
    let width = right.checked_sub(left)?.checked_add(i64::from(bold))?;
    let height = ceiling.checked_sub(floor).filter(|height| *height > 0)?;
    let mut rows = vec![vec![0u8; usize::try_from(width).ok()?]; usize::try_from(top.checked_sub(bottom)?).ok()?];
    for (row, columns) in raster.lit {
        let down = top.checked_sub(1)?.checked_sub(floor_div(row, samples))?;
        let line = rows.get_mut(usize::try_from(down).ok()?)?;
        for column in columns {
            let across = usize::try_from(floor_div(column, samples).checked_sub(left)?).ok()?;
            let cell = line.get_mut(across)?;
            *cell = cell.saturating_add(1);
        }
    }
    if bold {
        for line in &mut rows {
            smear(line, shade.full());
        }
    }
    Some(Form { left, top: ceiling, width, height, above: top.checked_sub(ceiling)?, rows })
}

/// 灯りの範囲 (重なってもよい) の列。
///
/// # 契約
/// - 後: どれかの範囲に入る列を一度ずつ小さい順に @test(overlapping_spans_light_a_column_once)
fn lit(mut spans: Vec<(i64, i64)>) -> Vec<i64> {
    spans.sort_unstable();
    let mut columns: Vec<i64> = Vec::new();
    for (start, end) in spans {
        let from = columns.last().map(|last| start.max(last.saturating_add(1))).absent(Absent::Empty, start);
        columns.extend(from..end);
    }
    columns
}

/// 太字の合成: 画素の濃さに左の画素の濃さを足す。
///
/// # 契約
/// - 後: 画素ごとに、元の濃さと左の画素の元の濃さの和 (`full` で止める) @kani(gdi_form_smear)
#[flux_rs::spec(fn(&mut [u8], u8))]
fn smear(line: &mut [u8], full: u8) {
    let mut before = 0u8;
    for cell in line {
        let now = *cell;
        *cell = now.saturating_add(before).min(full);
        before = now;
    }
}

/// 行の濃さを `stride` バイトの行にする。
///
/// # 契約
/// - 後: GGO_BITMAP は濃さが 0 でない画素を左から上の位のビットに、他は濃さを 1 バイトずつ、残りは 0 @kani(gdi_form_packed)
#[must_use]
pub fn packed(line: &[u8], shade: Shade, stride: usize) -> Vec<u8> {
    let mut bytes = match shade {
        Shade::Bit => line.chunks(8).map(|eight| eight.iter().zip([0x80u8, 0x40, 0x20, 0x10, 8, 4, 2, 1]).fold(0, |byte, (cell, bit)| if *cell == 0 { byte } else { byte | bit })).collect(),
        Shade::Of4 | Shade::Of16 | Shade::Of64 => line.to_vec(),
    };
    bytes.resize(stride, 0);
    bytes
}

impl From<Rows> for LineBox {
    fn from(rows: Rows) -> LineBox {
        LineBox { bottom: rows.bottom(), top: i64::from(rows.ascent) }
    }
}
