//! 行ごとの画素 ([`Rows`]) を面へ書く。

use super::{Area, Pixels, band_of, band_range, read_target_band, write_band};
use sake::end::End;
use sake::guest::host_len;
use sake::win::ctx::Ctx;
use crate::{Bitmap, Format, Gdi, Hgdi};
use crate::surface::Depth;
use sake_gdi32_core::rows::{Rows, Strip, overlay};
use sake_geom::Point;
use sake_gdi32_core::transfer::{Grid, cells, fills_band, height_of, width_of};
use sake_num::Clamped;
use crate::windowed::Pane;
use sake::win::state;

/// カラー装置ビットマップの矩形を `rows` の画素にする。
///
/// # 契約
/// - 前: `pixels` と `bitmap` は同じ装置ビットマップで、`area` は空でない矩形
/// - 拒む: 矩形が面の外、行が足りない、ビットマップが無いなら `End`
/// - 後: 矩形の画素だけを `rows` の対応する値の色にし、その画素の上の 8 ビットも値の上の 8 ビットにする @test(replaced_rows_match_pointwise) @test(sake::guests ddbtops::the_default_host_matches_windows)
/// - 失敗: 変えうる gdi — 矩形・行・面の大きさは書く前に全て確かめるので、面の画素と上の 8 ビットの数が食い違うときだけ、書けた行まで変わる
#[flux_rs::spec(fn(&mut Gdi, &Pixels, Hgdi, Area, &Rows) -> Result<(), End>)]
pub(super) fn replace_color_device(gdi: &mut Gdi, pixels: &Pixels, bitmap: Hgdi, area: Area, rows: &Rows<'_>) -> Result<(), End> {
    let column = |value: i64| usize::try_from(value).map_err(|_| state("面の外の画素"));
    let (left, right) = (column(area.left)?, column(area.right)?);
    let width = host_len(pixels.layout().width());
    if left >= right || right > width {
        return Err(state("面の外の画素"));
    }
    let columns = left..right;
    let (top, bottom) = (column(area.top)?, column(area.bottom)?);
    // 書く前に、面の行と画素の行が全て揃っていることを見る。
    band_of(pixels, area)?;
    if (0..host_len(u32::clamped(height_of(area)))).any(|at| rows.row(at).is_none_or(|row| row.len() != columns.len())) {
        return Err(state("転送元の画素の数"));
    }
    if !matches!(gdi.bitmap(bitmap), Some(Bitmap::Device(device)) if bottom.checked_mul(width).is_some_and(|end| end <= device.pixels.len())) {
        return Err(state("装置のビットマップか、その中の帯が無い"));
    }
    let Some(device) = gdi.device_mut(bitmap) else { return Ok(()) };
    for (at, y) in (top..bottom).enumerate() {
        let run = Grid(width).cells(y, columns.clone());
        let row = rows.row(at).ok_or(state("転送元の画素の数"))?;
        device.write_raws(run.start, row).ok_or(state("32 ビットの装置のビットマップの外の行"))?;
    }
    Ok(())
}

/// 転送先の面の中の空でない矩形 `area` を、`rows` の画素で置き換える。
///
/// # 契約
/// - 前: `area` は面の中の空でない矩形 @caller
/// - 拒む: 行か列の足りない `rows`、面の外の矩形、書けない面なら `End` (内部の不変条件の違反)
/// - 後: 矩形の画素は `rows` の対応する値で、他は前のまま。[`super::paint`] で転送先の値を使わずに同じ値を書いたのと同じ @test(replaced_rows_match_pointwise) @test(sake::guests gdistretch::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Pixels, Area, &Rows) -> Result<(), End>)]
pub(super) fn replace(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, area: Area, rows: &Rows<'_>) -> Result<(), End> {
    let band = band_of(pixels, area)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    let (left, right, top, bottom) = (coord(area.left)?, coord(area.right)?, coord(area.top)?, coord(area.bottom)?);
    let painted = cells(area);
    ctx.env().drew(painted);
    let row = |at: usize| rows.row(at).filter(|row| row.len() == host_len(u32::clamped(width_of(area)))).ok_or(state("転送元の画素の数"));
    if let Pixels::Window { pane: Pane::Client(hwnd), layout } = pixels && layout.depth() == Depth::Rgb32 && layout.top_down() {
        if right > layout.width() {
            return Err(state("面の外の画素"));
        }
        for at in 0..host_len(u32::clamped(height_of(area))) {
            row(at)?;
        }
        let (top, left) = (host_len(top), host_len(left));
        return ctx.dll_mut().windows.cover(*hwnd, |y, from, line| {
            if let Some(row) = y.checked_sub(top).and_then(|at| rows.row(at)) {
                overlay(line.as_chunks_mut::<4>().0, from, Strip { from: left, row });
            }
        }).ok_or(state("DC のウィンドウが無い"));
    }
    if let Pixels::Device { bitmap, format: Format::Screen, .. } = pixels {
        return replace_color_device(ctx.dll_mut(), pixels, *bitmap, area, rows);
    }
    // 帯の全てのバイトを書くなら、前の内容は読まない。
    let whole = pixels.layout().depth() == Depth::Rgb32 && fills_band(band.len, painted);
    let mut bytes = if whole { vec![0; band_range(band)?.len()] } else { read_target_band(ctx, pixels, band)? };
    for (at, y) in (top..bottom).enumerate() {
        band.write_row(&mut bytes, Point { x: left, y }, row(at)?).ok_or(state("帯の外の画素"))?;
    }
    write_band(ctx, pixels, band, &bytes)
}
