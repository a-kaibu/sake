//! GetGlyphOutlineW: 機械のフォントの字の形 (GGO_BITMAP と GGO_GRAY2_BITMAP・GGO_GRAY4_BITMAP・GGO_GRAY8_BITMAP)。
//!
//! Windows (guest/glyphhash.golden・glyphforms.golden の CP932 の全ての字、guest/fonttrial.golden・guest/fontbold.golden の字の画素) で
//! 測った規則:
//! - 命令を実行した輪郭 ([`super::bytecode`]) を縦横 k 倍 (GRAY2・4・8 は 2・4・8、GGO_BITMAP は 1) の標本の升目に置いて走査し
//!   ([`super::cleartype::Scan`])、画素の濃さは灯った標本の数 (0 から k²)。細い所の標本はフォントの選ぶ SCANTYPE で補う。
//! - 黒い箱は輪郭の点 (制御点も) の範囲の標本を含む画素。GLYPHMETRICS の高さと原点は行の箱 (上がりと下がり) の外を切った値で、
//!   必要な大きさと書かれる行は切らない。
//! - 太さ 700 は濃さを右へ 1 画素ずらして足し、k² で止める。黒い箱も 1 画素広がる。
//! - 行は DWORD に揃え、GGO_BITMAP は左の画素が上の位の 1 ビット、他は 1 画素 1 バイト。
//! - 輪郭の無い字は必要な大きさ 0、黒い箱は原点 (0, 0) の 1 × 1。
//! - NULL の DC と、既定のビットマップのフォントと、足りないバッファは何も書かずに GDI_ERROR。大きさ 0 かバッファ NULL なら
//!   GLYPHMETRICS だけを書く。大きいバッファは渡した大きさの全体を書く (形の後ろは 0)。最後のエラーは変えない。

use super::bytecode::Ppem;
use super::cleartype::{Dropout, Point, Scan};
use super::sysface::Hinted;
use super::{default_font, memfont_of, sysfont_of, system, system_error, wire};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::division::{ceil_div, floor_div};
use crate::win::gdi32::Gdi;
use crate::win::gdi32::api::dc_ref_of;
use std::collections::BTreeMap;
use system::SystemError;

/// 字の形の関数。
pub static APIS: [Api; 1] = [api!(Gdi32, "GetGlyphOutlineW", get_glyph_outline_w)];

/// GetGlyphOutline の失敗の答え。
const GDI_ERROR: u32 = u32::MAX;
/// MAT2 の単位行列 (FIXED は小数の 16 ビットが先)。
const IDENTITY: [u32; 4] = [0x0001_0000, 0, 0, 0x0001_0000];

/// msgothic.ttc の面を em が `size` 画素の大きさで `shade` の形に描く規則を確かめたか。
///
/// 濃さの形は guest/glyphsizes.golden・glyphlarge.golden の高さ (命令の働きの変わる 255 と 256 を含む) と、
/// guest/glyphwidths.golden の高さと幅の組。GGO_BITMAP は、埋め込みのビットマップのある 22 画素までは
/// 輪郭の形と違い (20 で測った)、幅を指定した形は測っていない。
///
/// # 契約
/// - 後: 濃さの形は縦が 7 から 256 で横が 8 から 256 か縦と同じ、GGO_BITMAP は横と縦が同じ 23 から 64 なら真 @kani(gdi_form_sizes)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Shade, Ppem) -> bool)]
fn is_measured(shade: Shade, size: Ppem) -> bool {
    let square = size.wide == size.tall;
    match shade {
        Shade::Bit => square && (23..=64).contains(&size.tall),
        Shade::Of4 | Shade::Of16 | Shade::Of64 => (7..=256).contains(&size.tall) && (square || (8..=256).contains(&size.wide)),
    }
}

/// 画素の値の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shade {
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
    ///
    /// 篩型で絞らない: 番号は比べるだけ
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    const fn of(format: u32) -> Option<Shade> {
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
    ///
    /// 篩型で絞らない: 形ごとの数を選ぶだけ
    #[flux_rs::spec(fn(Self) -> i64)]
    const fn samples(self) -> i64 {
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
    ///
    /// 篩型で絞らない: 形ごとの数を選ぶだけ
    #[flux_rs::spec(fn(Self) -> u8)]
    const fn full(self) -> u8 {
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
    ///
    /// 篩型で絞らない: 幅はどの値でも (溢れは止める)
    #[flux_rs::spec(fn(Self, usize) -> usize)]
    pub(super) const fn stride(self, width: usize) -> usize {
        let per_dword = match self {
            Shade::Bit => 32,
            Shade::Of4 | Shade::Of16 | Shade::Of64 => 4,
        };
        width.div_ceil(per_dword).saturating_mul(4)
    }
}

/// 1/64 の標本の座標 `low` から `high` までの点の範囲の標本の範囲 [始まり, 終わり)。
///
/// # 契約
/// - 前: `low` ≦ `high`
/// - 後: 真ん中が範囲の中 (両端を含む) にある標本。無ければ、すぐ上の標本一つだけ @kani(gdi_form_covered)
///
/// 篩型で絞らない: 座標はどの値でも (溢れは止める)
#[flux_rs::spec(fn(i64, i64) -> (i64, i64))]
fn covered(low: i64, high: i64) -> (i64, i64) {
    let first = floor_div(low.saturating_add(31), 64);
    (first, floor_div(high.saturating_add(32), 64).max(first.saturating_add(1)))
}

/// 標本の範囲 `covered` を含む画素の範囲 [始まり, 終わり)。
///
/// # 契約
/// - 前: `samples` は 1 以上
/// - 後: どちらの端も標本の範囲を含む最も狭い画素の範囲 @kani(gdi_form_pixels)
///
/// 篩型で絞らない: 番号はどの値でも (割るだけ)
#[flux_rs::spec(fn((i64, i64), i64) -> (i64, i64))]
pub(super) fn pixels(covered: (i64, i64), samples: i64) -> (i64, i64) {
    (floor_div(covered.0, samples), ceil_div(covered.1, samples))
}

/// 灯りの範囲を標本の範囲 `covered` に収める。
///
/// 穴埋めの標本は、輪郭が黒い箱の左か下の端で細いとき、箱の一つ外になる。Windows は箱の端の標本を灯す。
///
/// # 契約
/// - 前: `covered` は空でなく、`span` も空でない
/// - 後: 範囲の外の標本を最も近い端の標本に替えた範囲 @kani(gdi_form_clamped)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn((i64, i64), (i64, i64)) -> (i64, i64))]
fn clamped(span: (i64, i64), covered: (i64, i64)) -> (i64, i64) {
    let start = span.0.max(covered.0).min(covered.1.saturating_sub(1));
    (start, span.1.min(covered.1).max(start.saturating_add(1)))
}

/// 字の形: 黒い箱の画素の濃さ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Form {
    /// 黒い箱の左の画素。
    pub(super) left: i64,
    /// 行の箱で切った黒い箱の上の縁 (上向き)。
    pub(super) top: i64,
    /// 黒い箱の幅。
    pub(super) width: i64,
    /// 行の箱で切った黒い箱の高さ。
    pub(super) height: i64,
    /// 切らない行ごとの濃さ (上から)。
    pub(super) rows: Vec<Vec<u8>>,
}

/// 輪郭を走査した標本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Raster {
    /// 黒い箱の標本の列 [始まり, 終わり)。
    pub(super) columns: (i64, i64),
    /// 黒い箱の標本の行 (上向き) [始まり, 終わり)。
    pub(super) rows: (i64, i64),
    /// 灯る標本の行 (下から) と、その小さい順の列。どれも黒い箱の中。
    pub(super) lit: Vec<(i64, Vec<i64>)>,
}

/// 点が 1/64 画素の輪郭 `contours` を、一画素に横 `across`、縦 `down` の標本で走査する。細い所は `dropout` で補う。
///
/// # 契約
/// - 拒む: 点の無い輪郭と、走査変換できない輪郭 ([`Scan::contour`]・[`Scan::spans`]) なら `None`
/// - 後: 黒い箱は点の範囲の標本 ([`covered`])。箱の外に補う標本は、箱の端で灯る @test(the_letters_are_the_measured_ones)
///
/// 篩型で絞らない: 輪郭はどの形でも (走査するだけ)
#[flux_rs::spec(fn(&[Vec<Point>], (i64, i64), Dropout) -> Option<Raster>)]
pub(super) fn raster(contours: &[Vec<Point>], (across, down): (i64, i64), dropout: Dropout) -> Option<Raster> {
    let placed: Vec<Vec<Point>> = contours.iter().map(|contour| contour.iter().map(|point| Point { x: sampled(point.x, across), y: sampled(point.y, down), on: point.on }).collect()).collect();
    let range = |of: fn(&Point) -> i64| {
        let all = || placed.iter().flatten().map(of);
        all().min().zip(all().max())
    };
    let ((left, right), (bottom, top)) = (range(|point| point.x)?, range(|point| point.y)?);
    let (columns, rows) = (covered(left, right), covered(bottom, top));
    let mut scan = Scan::default();
    for contour in &placed {
        scan.contour(contour)?;
    }
    let mut by_row: BTreeMap<i64, Vec<(i64, i64)>> = BTreeMap::new();
    for (row, spans) in scan.spans(dropout)? {
        let (row, _) = clamped((row, row.saturating_add(1)), rows);
        by_row.entry(row).or_default().extend(spans.into_iter().map(|span| clamped(span, columns)));
    }
    Some(Raster { columns, rows, lit: by_row.into_iter().map(|(row, spans)| (row, lit(spans))).collect() })
}

/// 命令を実行した輪郭の座標 `units` (1/64 画素) の、1 画素を `samples` に分けた標本の座標 (1/64 の標本)。
///
/// # 契約
/// - 後: `units` の `samples` 倍。32 ビットの座標なら端数も溢れも無く、元の座標へちょうど戻る @kani(gdi_hinted_units)
///
/// 篩型で絞らない: 座標はどの値でも (溢れは止める)
#[flux_rs::spec(fn(i64, i64) -> i64)]
const fn sampled(units: i64, samples: i64) -> i64 {
    units.saturating_mul(samples)
}

/// 命令を実行した輪郭 `glyph` の形。
///
/// # 契約
/// - 前: `lines` は行の箱の (下の縁, 上の縁)
/// - 拒む: 点の無い輪郭、走査変換できない輪郭、行の箱に掛からない輪郭なら `None`
/// - 後: 上の規則の形 @test(the_letters_are_the_measured_ones)
///
/// 篩型で絞らない: 輪郭はどの形でも (走査するだけ)
#[flux_rs::spec(fn(&Hinted, Shade, bool, (i64, i64)) -> Option<Form>)]
pub(super) fn form(glyph: &Hinted, shade: Shade, bold: bool, lines: (i64, i64)) -> Option<Form> {
    let samples = shade.samples();
    let raster = raster(&glyph.contours, (samples, samples), glyph.dropout)?;
    let ((left, right), (bottom, top)) = (pixels(raster.columns, samples), pixels(raster.rows, samples));
    let (floor, ceiling) = (bottom.max(lines.0), top.min(lines.1));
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
    Some(Form { left, top: ceiling, width, height, rows })
}

/// 灯りの範囲 (重なってもよい) の列。
///
/// # 契約
/// - 後: どれかの範囲に入る列を一度ずつ小さい順に @test(overlapping_spans_light_a_column_once)
///
/// 篩型で絞らない: 範囲はどれでも (並べて重なりを除くだけ)
#[flux_rs::spec(fn(Vec<(i64, i64)>) -> Vec<i64>)]
fn lit(mut spans: Vec<(i64, i64)>) -> Vec<i64> {
    spans.sort_unstable();
    let mut columns: Vec<i64> = Vec::new();
    for (start, end) in spans {
        let from = columns.last().map_or(start, |last| start.max(last.saturating_add(1)));
        columns.extend(from..end);
    }
    columns
}

/// 太字の合成: 画素の濃さに左の画素の濃さを足す。
///
/// # 契約
/// - 後: 画素ごとに、元の濃さと左の画素の元の濃さの和 (`full` で止める) @kani(gdi_form_smear)
/// - 変える: line
///
/// 篩型で絞らない: 濃さはどの値でも (溢れは止める)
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
///
/// 篩型で絞らない: 幅はどの値でも (入らない画素は捨てる)
#[flux_rs::spec(fn(&[u8], Shade, usize) -> Vec<u8>)]
fn packed(line: &[u8], shade: Shade, stride: usize) -> Vec<u8> {
    let mut bytes = match shade {
        Shade::Bit => line.chunks(8).map(|eight| eight.iter().zip([0x80u8, 0x40, 0x20, 0x10, 8, 4, 2, 1]).fold(0, |byte, (cell, bit)| if *cell == 0 { byte } else { byte | bit })).collect(),
        Shade::Of4 | Shade::Of16 | Shade::Of64 => line.to_vec(),
    };
    bytes.resize(stride, 0);
    bytes
}

/// 引数で渡された MAT2 が単位行列か。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 4 つの FIXED が単位行列なら真 @test(sake::guests fonttrial::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — メモリを読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32) -> Result<bool, End>)]
fn is_identity(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, matrix: u32) -> Result<bool, End> {
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(matrix), 16).or_unsupported(api, Gdi32Case::OtherGlyphMatrix)?;
    Ok(bytes == IDENTITY.map(u32::to_le_bytes).concat())
}

/// 機械のフォントの字の形と進み。
///
/// # 契約
/// - 拒む: [`system::metrics`] の拒むもの、下線か打ち消し線、測っていない大きさは `Unmeasured`、[`system::draws_own_glyph`] でない文字は `Linked`、面に無い文字は `MissingGlyph`、
///   読めないか走査変換できない輪郭は `Undrawable`
/// - 後: 形 (輪郭の無い字は `None`) と進み @test(sake::guests glyphhash::the_default_host_matches_windows) @test(sake::guests glyphforms::the_default_host_matches_windows) @test(sake::guests glyphbits::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Gdi, system::SystemFace, &super::font::Font, u32, Shade) -> Result<(Option<Form>, i32), SystemError>)]
fn drawn(gdi: &Gdi, face: system::SystemFace, logical: &super::font::Font, code: u32, shade: Shade) -> Result<(Option<Form>, i32), SystemError> {
    let metrics = system::metrics(&gdi.system, face, logical)?;
    let found = system::sized(&gdi.system, face, logical)?;
    if !is_measured(shade, found.size) {
        return Err(SystemError::Unmeasured);
    }
    let (glyph, spaced) = match found.placed(code) {
        Err(SystemError::MissingGlyph) if system::is_undefined(code) => found.undefined()?,
        placed => placed?,
    };
    if !system::draws_own_glyph(found.face, code, face.code_page) {
        return Err(SystemError::Linked);
    }
    let hinted = found.file.hinted(found.face, glyph, found.size).ok_or(SystemError::Undrawable)?;
    let advance = found.outlined(glyph, hinted.advance, spaced)?;
    let lines = (i64::from(metrics.descent).saturating_neg(), i64::from(metrics.ascent));
    if hinted.contours.iter().all(Vec::is_empty) {
        return Ok((None, advance));
    }
    Ok((Some(form(&hinted, shade, found.bold, lines).ok_or(SystemError::Undrawable)?), advance))
}

/// `GetGlyphOutlineW(DC, 文字, 形式, GLYPHMETRICS, 大きさ, バッファ, MAT2)`。
///
/// # 契約
/// - 拒む: [`answered`] の拒むもの、メモリのフォントなら `End`
/// - 後: [`answered`] の答え @test(sake::guests fonttrial::the_default_host_matches_windows) @test(sake::guests glyphhash::the_default_host_matches_windows) @test(sake::guests glyphforms::the_default_host_matches_windows) @test(sake::guests glyphsizes::the_default_host_matches_windows) @test(sake::guests glyphwidths::the_default_host_matches_windows) @test(sake::guests glyphlarge::the_default_host_matches_windows) @test(sake::guests glyphwhole::the_default_host_matches_windows) @test(sake::guests glyphdense::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_glyph_outline_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, code, format, metrics, size, buffer, matrix): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    answered(ctx, "GetGlyphOutlineW", code, Asked { dc, format, metrics, size, buffer, matrix })
}

/// GetGlyphOutline の、文字の他の引数。
#[derive(Clone, Copy, Debug)]
pub(super) struct Asked {
    /// DC。
    pub(super) dc: u32,
    /// GGO の形式。
    pub(super) format: u32,
    /// GLYPHMETRICS の番地。
    pub(super) metrics: u32,
    /// バッファの大きさ。
    pub(super) size: u32,
    /// バッファの番地。
    pub(super) buffer: u32,
    /// MAT2 の番地。
    pub(super) matrix: u32,
}

/// 文字 `code` (Unicode の符号位置) の形を答える。
///
/// # 契約
/// - 拒む: DC でないハンドル、メモリのフォント、[`Shade::of`] に無い形式、単位行列でない MAT2、[`drawn`] の拒むもの、輪郭の無い字への空でないバッファ、書けない出力先なら `End`
/// - 後: NULL の DC と既定のフォントと足りないバッファは何も書かずに GDI_ERROR。他は GLYPHMETRICS を書き、バッファがあれば渡した大きさまで形 (後ろは 0) を書き、
///   形の大きさを返す。最後のエラーは変えない @test(sake::guests fonttrial::the_default_host_matches_windows) @test(sake::guests glyphhash::the_default_host_matches_windows) @test(sake::guests glyphforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, Asked) -> Result<Reply, End>)]
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, code: u32, Asked { dc, format, metrics, size, buffer, matrix }: Asked) -> Result<Reply, End> {
    let shade = Shade::of(format).ok_or(unsupported(api, Gdi32Case::OtherGlyphFormat))?;
    if !is_identity(ctx, api, matrix)? {
        return Err(unsupported(api, Gdi32Case::OtherGlyphMatrix));
    }
    if dc == 0 {
        return Ok(Reply::Return(GDI_ERROR));
    }
    dc_ref_of(ctx.dll(), api, dc)?;
    if memfont_of(ctx.dll(), dc).is_some() {
        return Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont));
    }
    let Some((face, logical)) = sysfont_of(ctx.dll(), dc) else {
        default_font(ctx.dll(), api, dc)?;
        return Ok(Reply::Return(GDI_ERROR));
    };
    let (form, advance) = drawn(ctx.dll(), face, logical, code, shade).map_err(|error| system_error(api, error))?;
    let (stride, need) = form.as_ref().map_or((0, 0), |form| {
        let stride = shade.stride(form.rows.first().map_or(0, Vec::len));
        (stride, stride.saturating_mul(form.rows.len()))
    });
    let room = host_len(size);
    let filled = buffer != 0 && room != 0;
    if filled && room < need {
        return Ok(Reply::Return(GDI_ERROR));
    }
    if filled && form.is_none() {
        return Err(unsupported(api, Gdi32Case::BlankGlyphBuffer));
    }
    let (width, height, left, top) = form.as_ref().map_or((1, 1, 0, 0), |form| (form.width, form.height, form.left, form.top));
    let bytes = wire::glyphmetrics_bytes(width, height, left, top, i64::from(advance));
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(metrics), &bytes).or_unsupported(api, Gdi32Case::UnwritableGlyphMetrics)?;
    if filled {
        let mut bytes: Vec<u8> = form.iter().flat_map(|form| &form.rows).flat_map(|line| packed(line, shade, stride)).collect();
        bytes.resize(room, 0);
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &bytes).or_unsupported(api, Gdi32Case::UnwritableBitmap)?;
    }
    Ok(Reply::Return(u32::try_from(need).map_err(|_| unsupported(api, Gdi32Case::TooWide))?))
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
