//! 描く先の画素の値を行のまま出し入れする口 (opengl32 が自分で描いた面を、DIB やウィンドウに置く。gdiplus は
//! DC やウィンドウの画素を借りて塗る)。
//!
//! 行は opengl32 の数え方で数える: DIB は (上から並ぶものも) メモリの順、他は下から。

use sake_gdi32_core::figures::Rowed;
use sake_num::{Absent, OrAbsent};
use core::ops::Range;
use core::slice::ChunksExact;

use super::{Area, Pixels, band_of, source_target, paint, read_target_band, stopped};
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use crate::{Gdi, Hgdi};
use sake::win::step::Guest;
use sake_gdi32_core::lending::{self, Lent, Sheet};

/// 画素 `pixels` の、opengl32 の数える行 `rows` の、上から数えた行の続きと、逆の順か。
///
/// # 契約
/// - 後: 面の中の行だけ。上から並ぶ DIB はそのまま、他は裏返す @test(sake::guests gldib::the_default_host_matches_windows)
fn placed(pixels: &Pixels, rows: Range<u32>) -> (Range<u32>, bool) {
    let height = pixels.layout().height();
    let top_down = match pixels {
        Pixels::Guest(dib) => dib.layout.top_down(),
        Pixels::Window { .. } | Pixels::Device { .. } | Pixels::Nowhere { .. } => false,
    };
    Rowed { height, top_down }.memory_rows(rows)
}

/// DC `dc` の描く先の、行 `rows` の画素の値。
///
/// # 契約
/// - 拒む: [`source_target`] の拒む DC、読めない画素なら `End`
/// - 後: 行の順の、左からの画素の値。面の外の行は無い @test(sake::guests gldib::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, Range<u32>) -> Result<Vec<Vec<u32>>, End>)]
pub fn raw_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, rows: Range<u32>) -> Result<Vec<Vec<u32>>, End> {
    let pixels = source_target(ctx, api, dc.0)?.pixels;
    let width = pixels.layout().width();
    let (rows, reversed) = placed(&pixels, rows);
    if rows.is_empty() || width == 0 {
        return Ok(Vec::new());
    }
    let band = band_of(&pixels, Area { left: 0, top: i64::from(rows.start), right: i64::from(width), bottom: i64::from(rows.end) })?;
    let bytes = read_target_band(ctx, &pixels, band)?;
    let mut lines = Vec::new();
    for y in rows {
        let mut row = Vec::new();
        band.read_row(&bytes, y, 0..width, &mut row).ok_or(state("帯の外の画素"))?;
        lines.push(row);
    }
    if reversed {
        lines.reverse();
    }
    Ok(lines)
}

/// DC `dc` の描く先の、行 `first` からの行を、画素の値 `lines` にする。
///
/// # 契約
/// - 拒む: [`source_target`] の拒む DC、読み書きできない画素なら `End`
/// - 後: 面の中の、値のある画素だけがその値になる @test(sake::guests gldib::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, u32, ChunksExact<u32>) -> Result<(), End>)]
pub fn put_raw_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, first: u32, lines: ChunksExact<'_, u32>) -> Result<(), End> {
    let pixels = source_target(ctx, api, dc.0)?.pixels;
    let width = pixels.layout().width();
    let last = lines.clone().fold(first, |last, _| last.saturating_add(1));
    let (rows, reversed) = placed(&pixels, first..last);
    if rows.is_empty() || width == 0 {
        return Ok(());
    }
    // 面の外にはみ出した行は、`lines` の終わりにある。
    let count = rows.clone().zip(lines.clone()).count();
    let upward = lines.clone().take(if reversed { 0 } else { count });
    let inside = upward.chain(lines.take(if reversed { count } else { 0 }).rev());
    let mut values = inside.flat_map(|line| (0..width).zip(line.iter().copied().map(Some).chain(core::iter::repeat(None))).map(|(_, value)| value));
    let area = Area { left: 0, top: i64::from(rows.start), right: i64::from(width), bottom: i64::from(rows.end) };
    paint(ctx, &pixels, area, |_, _, held| Ok(values.next().flatten().absent(Absent::PastEnd, held)))
}

/// DC `dc` にプログラムが選んでいる切り抜きの、重ならない矩形。選んでいないか DC でなければ無い。
///
/// # 契約
/// - 後: 装置の座標の長方形 @test(sake::guests gdipvis::the_default_host_matches_windows)
#[must_use]
pub fn program_clip(gdi: &Gdi, dc: Hgdi) -> Option<Vec<Area>> {
    gdi.dc_ref(dc)?.selected().map(|region| region.areas().to_vec())
}

/// 描く先 `sheet` を借りる。
///
/// # 契約
/// - 拒む: [`lending::lend`] の拒むもの
/// - 後: [`lending::lend`] の答え @test(sake::guests d2ddc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, Sheet) -> Result<Lent, End>)]
pub fn lend(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, sheet: Sheet) -> Result<Lent, End> {
    lending::lend(ctx.dll(), sheet).map_err(|halt| stopped(api, halt))
}

/// DC のプログラムの切り抜きで切らずに、描く先 `sheet` を借りる。
///
/// # 契約
/// - 拒む: [`lending::lend_unclipped`] の拒むもの
/// - 後: [`lending::lend_unclipped`] の答え @test(sake::guests gdipvis::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, Sheet) -> Result<Lent, End>)]
pub fn lend_unclipped(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, sheet: Sheet) -> Result<Lent, End> {
    lending::lend_unclipped(ctx.dll(), sheet).map_err(|halt| stopped(api, halt))
}

/// 借りた面 `lent` の行 `rows` の画素を読む。
///
/// # 契約
/// - 拒む: [`Lent::read`] の拒むもの
/// - 後: [`Lent::read`] の答え @test(sake::guests gdipddb::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Lent, Range<u32>) -> Result<Vec<u32>, End>)]
pub fn read_lent(ctx: &mut Ctx<'_, '_, Gdi>, lent: &Lent, rows: Range<u32>) -> Result<Vec<u32>, End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    lent.read(gdi, &mut Guest::new(env, process), rows).map_err(|halt| stopped("GDI の描画", halt))
}

/// 借りた面 `lent` の行 `rows` を画素 `values` にする。
///
/// # 契約
/// - 拒む: [`Lent::write`] の拒むもの
/// - 後: [`Lent::write`] の結果 @test(sake::guests gdipddb::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Lent, Range<u32>, &[u32]) -> Result<(), End>)]
pub fn write_lent(ctx: &mut Ctx<'_, '_, Gdi>, lent: &Lent, rows: Range<u32>, values: &[u32]) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    lent.write(gdi, &mut Guest::new(env, process), rows, values).map_err(|halt| stopped("GDI の描画", halt))
}
