//! 描く先の画素の値を行のまま出し入れする口 (opengl32 が自分で描いた面を、DIB やウィンドウに置く)。

use core::ops::Range;

use super::{Area, band_of, draw_target, paint, read_target_band};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::gdi32::{Gdi, Hgdi};
use crate::win::state;

/// DC `dc` の描く先の、上から数えた行 `rows` の画素の値。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC、読めない画素なら `End`
/// - 後: 上の行からの、左からの画素の値。面の外の行は無い @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: どの行でも (面の外は除く)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, Range<u32>) -> Result<Vec<Vec<u32>>, End>)]
pub(in crate::win) fn raw_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, rows: Range<u32>) -> Result<Vec<Vec<u32>>, End> {
    let pixels = draw_target(ctx, api, dc.0)?.pixels;
    let layout = pixels.layout();
    let rows = rows.start..rows.end.min(layout.height());
    if rows.is_empty() || layout.width() == 0 {
        return Ok(Vec::new());
    }
    let band = band_of(&pixels, Area { left: 0, top: i64::from(rows.start), right: i64::from(layout.width()), bottom: i64::from(rows.end) })?;
    let bytes = read_target_band(ctx, &pixels, band)?;
    rows.map(|y| {
        let mut row = Vec::new();
        band.read_row(&bytes, y, 0..layout.width(), &mut row).ok_or(state("帯の外の画素"))?;
        Ok(row)
    })
    .collect()
}

/// DC `dc` の描く先の、上から数えた行 `top` からの行を、画素の値 `rows` にする。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC、読み書きできない画素なら `End`
/// - 後: 面の中の、値のある画素だけがその値になる @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: どの行でも (面の外は除く)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, u32, &[Vec<u32>]) -> Result<(), End>)]
pub(in crate::win) fn put_raw_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, top: u32, rows: &[Vec<u32>]) -> Result<(), End> {
    let pixels = draw_target(ctx, api, dc.0)?.pixels;
    let layout = pixels.layout();
    let bottom = (top..layout.height()).zip(rows).fold(top, |_, (y, _)| y.saturating_add(1));
    if bottom <= top || layout.width() == 0 {
        return Ok(());
    }
    let mut values = rows.iter().flat_map(|row| (0..layout.width()).zip(row.iter().copied().map(Some).chain(core::iter::repeat(None))).map(|(_, value)| value));
    let area = Area { left: 0, top: i64::from(top), right: i64::from(layout.width()), bottom: i64::from(bottom) };
    paint(ctx, &pixels, area, |_, _, held| Ok(values.next().flatten().unwrap_or(held)))
}
