//! 描く先の画素の値を行のまま出し入れする口 (opengl32 が自分で描いた面を、DIB やウィンドウに置く)。
//!
//! 行は opengl32 の数え方で数える: DIB は (上から並ぶものも) メモリの順、他は下から。

use core::ops::Range;

use super::{Area, Pixels, band_of, draw_target, paint, read_target_band};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::gdi32::{Gdi, Hgdi};
use crate::win::state;

/// 画素 `pixels` の、opengl32 の数える行 `rows` の、上から数えた行の続きと、逆の順か。
///
/// # 契約
/// - 後: 面の中の行だけ。上から並ぶ DIB はそのまま、他は裏返す @test(sake::guests gldib::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの行でも (面の外は除く)
#[flux_rs::spec(fn(&Pixels, Range<u32>) -> (Range<u32>, bool))]
fn placed(pixels: &Pixels, rows: Range<u32>) -> (Range<u32>, bool) {
    let height = pixels.layout().height();
    let (start, end) = (rows.start.min(height), rows.end.min(height));
    let kept = match pixels {
        Pixels::Guest(dib) => dib.layout.top_down(),
        Pixels::Window { .. } | Pixels::Device { .. } => false,
    };
    if kept { (start..end, false) } else { (height.saturating_sub(end)..height.saturating_sub(start), true) }
}

/// DC `dc` の描く先の、行 `rows` の画素の値。
///
/// # 契約
/// - 拒む: [`draw_target`] の拒む DC、読めない画素なら `End`
/// - 後: 行の順の、左からの画素の値。面の外の行は無い @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: どの行でも (面の外は除く)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, Range<u32>) -> Result<Vec<Vec<u32>>, End>)]
pub(in crate::win) fn raw_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, rows: Range<u32>) -> Result<Vec<Vec<u32>>, End> {
    let pixels = draw_target(ctx, api, dc.0)?.pixels;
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
/// - 拒む: [`draw_target`] の拒む DC、読み書きできない画素なら `End`
/// - 後: 面の中の、値のある画素だけがその値になる @test(sake::guests gldib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: どの行でも (面の外は除く)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Hgdi, u32, &[Vec<u32>]) -> Result<(), End>)]
pub(in crate::win) fn put_raw_rows(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hgdi, first: u32, lines: &[Vec<u32>]) -> Result<(), End> {
    let pixels = draw_target(ctx, api, dc.0)?.pixels;
    let width = pixels.layout().width();
    let last = lines.iter().fold(first, |last, _| last.saturating_add(1));
    let (rows, reversed) = placed(&pixels, first..last);
    if rows.is_empty() || width == 0 {
        return Ok(());
    }
    // 面の外にはみ出した行は、`lines` の終わりにある。
    let mut inside: Vec<_> = rows.clone().zip(lines).map(|(_, line)| line).collect();
    if reversed {
        inside.reverse();
    }
    let mut values = inside.into_iter().flat_map(|line| (0..width).zip(line.iter().copied().map(Some).chain(core::iter::repeat(None))).map(|(_, value)| value));
    let area = Area { left: 0, top: i64::from(rows.start), right: i64::from(width), bottom: i64::from(rows.end) };
    paint(ctx, &pixels, area, |_, _, held| Ok(values.next().flatten().unwrap_or(held)))
}
