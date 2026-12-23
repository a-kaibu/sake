//! 転送先の画素を見ない転送 (SRCCOPY) の、行ごとの書き込み。
//!
//! 画素ごとに ROP と伸縮の写像を計算する [`super::paint`] を通さず、転送元の行をそのまま面の行へ写す。動画のように画面の
//! 大きさの絵を毎回出すゲームでは、転送がほとんどの時間を占める (docs/measurements.md)。

use std::borrow::Cow;
use std::ops::Range;

use super::{Area, Pixels, ScaledBlit, band_of, band_range, read_target_band, scaled_span, write_band};
use crate::end::End;
use crate::guest::host_len;
use crate::win::ctx::Ctx;
use crate::win::gdi32::{Bitmap, Format, Gdi, Hgdi};
use crate::win::gdi32::surface::{Depth, Rgb};
use crate::win::state;

/// 転送先の矩形の行ごとの、転送先の形式の画素。
pub(super) struct Rows<'a> {
    pixels: Cow<'a, [u32]>,
    /// 上の行から、行の画素の `pixels` の中の範囲 (同じ転送元の行を何度使ってもよい)。
    rows: Vec<Range<usize>>,
}

impl<'a> Rows<'a> {
    /// 幅 `width` の行が隙間なく並ぶ `pixels`。
    ///
    /// # 契約
    /// - 後: 上から `width` 画素ずつの行 (端数の画素は使わない)。`width` が 0 なら行は無い @test(replaced_rows_match_pointwise)
    ///
    /// 篩型で絞らない: 幅はどの値でも
    #[flux_rs::spec(fn(&[u32], usize) -> Rows)]
    pub(super) fn packed(pixels: &'a [u32], width: usize) -> Rows<'a> {
        let count = pixels.len().checked_div(width).unwrap_or(0);
        let rows = (0..count).map(|at| at.saturating_mul(width)..at.saturating_add(1).saturating_mul(width)).collect();
        Rows { pixels: Cow::Borrowed(pixels), rows }
    }

    /// 伸縮の注文 `job` の、転送先の部分 `part` に写す画素。軸ごとの写像は一度だけ求め、等倍なら転送元の行をそのまま使い、
    /// 他は転送元の行ごとに一度だけ組み立てる。
    ///
    /// # 契約
    /// - 拒む: 転送元が sw × sh の並びでないか、転送先の画素のどれかが転送元の一画素に決まらなければ (畳む縮小) `None`
    /// - 後: 部分の画素ごとに `scaled_pixel` と同じ値 @test(scaled_rows_match_pointwise)
    #[flux_rs::spec(fn(&ScaledBlit, Area) -> Option<Rows>)]
    pub(super) fn scaled(job: &ScaledBlit<'a>, part: Area) -> Option<Rows<'a>> {
        let (width, height) = (usize::try_from(job.sw).ok()?, usize::try_from(job.sh).ok()?);
        if job.pixels.len() != width.checked_mul(height)? {
            return None;
        }
        let columns = (part.left..part.right).map(|x| mapped(x.checked_sub(job.area.left)?, job.sw, job.dw, job.mode, job.sh == job.dh)).collect::<Option<Vec<_>>>()?;
        let lines = (part.top..part.bottom).map(|y| mapped(y.checked_sub(job.area.top)?, job.sh, job.dh, job.mode, job.sw == job.dw)).collect::<Option<Vec<_>>>()?;
        let first = columns.first().copied().unwrap_or(0);
        if columns.iter().zip(first..).all(|(column, at)| *column == at) {
            let rows = lines.iter().map(|line| {
                let start = line.checked_mul(width)?.checked_add(first)?;
                Some(start..start.checked_add(columns.len())?)
            });
            return Some(Rows { pixels: Cow::Borrowed(job.pixels), rows: rows.collect::<Option<_>>()? });
        }
        let mut pixels = Vec::new();
        let mut rows: Vec<Range<usize>> = Vec::with_capacity(lines.len());
        let mut previous = None;
        for line in lines {
            if previous != Some(line) {
                let start = line.checked_mul(width)?;
                let source = job.pixels.get(start..start.checked_add(width)?)?;
                for column in &columns {
                    pixels.push(*source.get(*column)?);
                }
                previous = Some(line);
            }
            rows.push(pixels.len().saturating_sub(columns.len())..pixels.len());
        }
        Some(Rows { pixels: Cow::Owned(pixels), rows })
    }

    /// 上から `at` 番目の行。
    ///
    /// # 契約
    /// - 拒む: 行が無ければ `None`
    /// - 後: 行の画素の並び @test(replaced_rows_match_pointwise)
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ拒む)
    #[flux_rs::spec(fn(&Self, usize) -> Option<&[u32]>)]
    pub(super) fn row(&self, at: usize) -> Option<&[u32]> {
        self.pixels.get(self.rows.get(at)?.clone())
    }

    /// 組み立てた画素の数 (転送元をそのまま使うなら 0)。
    #[cfg(test)]
    pub(super) const fn built(&self) -> usize {
        match &self.pixels {
            Cow::Borrowed(_) => 0,
            Cow::Owned(pixels) => pixels.len(),
        }
    }
}

/// 転送先の一つの軸の位置 `at` に写る、転送元のただ一つの位置。
///
/// # 契約
/// - 拒む: 指定先が範囲外か、通常の写像が一画素を選べなければ None
/// - 後: 通常の伸縮転送と同じ転送元の画素番号 @test(scaled_rows_match_pointwise)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i64, i64, i64, u32, bool) -> Option<usize>)]
fn mapped(at: i64, src: i64, dst: i64, mode: u32, other_unscaled: bool) -> Option<usize> {
    if !(0..dst).contains(&at) {
        return None;
    }
    let span = scaled_span(at, src, dst, mode, other_unscaled).ok()?;
    if !(0..src).contains(&span.start) || span.end.checked_sub(span.start)? != 1 {
        return None;
    }
    usize::try_from(span.start).ok()
}

/// 面の一行の列 `left` からの 32 ビットの画素 `line` のうち、列 `from` からの `row` と重なる所を `row` の画素にする。
///
/// # 契約
/// - 後: 重なる列の画素は `row` の対応する値、他は前のまま @test(an_overlaid_row_changes_only_the_shared_columns)
/// - 変える: line
///
/// 篩型で絞らない: 列はどの値でも (重ならなければ何もしない)
#[flux_rs::spec(fn(&mut [[u8; 4]], usize, &[u32], usize) -> ())]
pub(super) fn overlay(line: &mut [[u8; 4]], left: usize, row: &[u32], from: usize) {
    let shown = row.get(left.saturating_sub(from)..).unwrap_or_default();
    for (quad, raw) in line.iter_mut().skip(from.saturating_sub(left)).zip(shown) {
        *quad = raw.to_le_bytes();
    }
}

/// カラー装置ビットマップの矩形を `rows` の画素にする。
///
/// # 契約
/// - 前: `pixels` と `bitmap` は同じ装置ビットマップで、`area` は空でない矩形
/// - 拒む: 矩形が面の外、行が足りない、ビットマップが無いなら `End`
/// - 後: 矩形の画素だけを `rows` の対応する値の色にし、その画素の上の 8 ビットも値の上の 8 ビットにする @test(replaced_rows_match_pointwise) @test(sake::guests ddbtops::the_default_host_matches_windows)
/// - 変える: gdi
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 矩形はどの値でも (面の外は断る)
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
    if (0..bottom.saturating_sub(top)).any(|at| rows.row(at).is_none_or(|row| row.len() != columns.len())) {
        return Err(state("転送元の画素の数"));
    }
    if !matches!(gdi.bitmap(bitmap), Some(Bitmap::Device(device)) if bottom.checked_mul(width).is_some_and(|end| end <= device.pixels.len())) {
        return Err(state("装置のビットマップか、その中の帯が無い"));
    }
    let Some(device) = gdi.device_mut(bitmap) else { return Ok(()) };
    let mut line = Vec::with_capacity(columns.len().saturating_mul(4));
    for (at, y) in (top..bottom).enumerate() {
        let start = y.saturating_mul(width);
        let cells = start.saturating_add(left)..start.saturating_add(right);
        if let (Some(slots), Some(row)) = (device.pixels.get_mut(cells), rows.row(at)) {
            for (slot, raw) in slots.iter_mut().zip(row) {
                let [blue, green, red, _] = raw.to_le_bytes();
                *slot = Rgb { red, green, blue };
            }
            line.clear();
            line.extend(row.iter().flat_map(|raw| raw.to_le_bytes()));
            device.write_spare(start.saturating_add(left), &line);
        }
    }
    Ok(())
}

/// 転送先の面の中の空でない矩形 `area` を、`rows` の画素で置き換える。
///
/// # 契約
/// - 前: `area` は面の中の空でない矩形 @caller
/// - 拒む: 行か列の足りない `rows`、面の外の矩形、書けない面なら `End` (内部の不変条件の違反)
/// - 後: 矩形の画素は `rows` の対応する値で、他は前のまま。[`super::paint`] で転送先の値を使わずに同じ値を書いたのと同じ @test(replaced_rows_match_pointwise) @test(sake::guests gdistretch::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 帯を借りるか、書く途中で止まる
///
/// 篩型で絞らない: 矩形はどの値でも (面の外は断る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Pixels, Area, &Rows) -> Result<(), End>)]
pub(super) fn replace(ctx: &mut Ctx<'_, '_, Gdi>, pixels: &Pixels, area: Area, rows: &Rows<'_>) -> Result<(), End> {
    let band = band_of(pixels, area)?;
    let coord = |value: i64| u32::try_from(value).map_err(|_| state("面の外の画素"));
    let (left, right, top, bottom) = (coord(area.left)?, coord(area.right)?, coord(area.top)?, coord(area.bottom)?);
    let row = |at: usize| rows.row(at).filter(|row| row.len() == host_len(right.saturating_sub(left))).ok_or(state("転送元の画素の数"));
    if let Pixels::Window { hwnd, layout } = pixels && layout.depth() == Depth::Rgb32 && layout.top_down() {
        if right > layout.width() {
            return Err(state("面の外の画素"));
        }
        for at in 0..host_len(bottom.saturating_sub(top)) {
            row(at)?;
        }
        let (top, left) = (host_len(top), host_len(left));
        return crate::win::gdi32::needs::cover_window(ctx, *hwnd, |y, from, line| {
            if let Some(row) = y.checked_sub(top).and_then(|at| rows.row(at)) {
                overlay(line.as_chunks_mut::<4>().0, from, row, left);
            }
        });
    }
    if let Pixels::Device { bitmap, format: Format::Screen, .. } = pixels {
        return replace_color_device(ctx.dll_mut(), pixels, *bitmap, area, rows);
    }
    // 帯の全てのバイトを書くなら、前の内容は読まない。
    let cells = u64::from(right.saturating_sub(left)).saturating_mul(u64::from(bottom.saturating_sub(top)));
    let whole = pixels.layout().depth() == Depth::Rgb32 && u64::from(band.len) == cells.saturating_mul(4);
    let mut bytes = if whole { vec![0; band_range(band)?.len()] } else { read_target_band(ctx, pixels, band)? };
    for (at, y) in (top..bottom).enumerate() {
        band.write_row(&mut bytes, y, left, row(at)?).ok_or(state("帯の外の画素"))?;
    }
    write_band(ctx, pixels, band, &bytes)
}
