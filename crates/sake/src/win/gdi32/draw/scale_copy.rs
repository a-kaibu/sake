//! ウィンドウへ拡大する SRCCOPY では、軸ごとの写像と同じ転送元の行を再利用する。

use std::ops::Range;

use super::{Area, Depth, Layout, Pixels, SRCCOPY, ScaledBlit, band_range, scaled_span};
use crate::guest::host_len;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// # 契約
/// - 前: `part` は転送先の矩形と clip の重なり
/// - 後: 対応する拡大転送では書き込みと描画印を付けて真、それ以外は偽
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(super) fn copy_window(ctx: &mut Ctx<'_, '_, Gdi>, job: &ScaledBlit<'_>, part: Area) -> bool {
    let Pixels::Window { hwnd, layout } = job.target.pixels else { return false };
    let Some(plan) = CopyRows::new(job, part, layout) else { return false };
    crate::win::gdi32::needs::try_draw_window(ctx, hwnd, |surface| plan.apply(surface))
}

/// 各軸の写像と書き込める範囲を先に確かめた 32 ビット面の行転送。
pub(super) struct CopyRows<'a> {
    size: usize,
    stride: usize,
    destination: Range<usize>,
    horizontal: Range<usize>,
    columns: Vec<usize>,
    rows: Vec<&'a [u32]>,
}

impl<'a> CopyRows<'a> {
    /// # 契約
    /// - 前: `part` は通常の伸縮転送で描く領域
    /// - 拒む: SRCCOPY 以外、縮小、不正な座標、上から下の 32 ビット面以外なら None
    /// - 後: 各軸に一度だけ通常の写像を使った行転送の計画 @test(window_copy_rows_match_pointwise)
    pub(super) fn new(job: &ScaledBlit<'a>, part: Area, layout: Layout) -> Option<Self> {
        if job.code != SRCCOPY || job.sw <= 0 || job.sh <= 0 || job.dw < job.sw || job.dh < job.sh ||
            !layout.top_down() || layout.depth() != Depth::Rgb32
        {
            return None;
        }
        let width = usize::try_from(job.sw).ok()?;
        let height = usize::try_from(job.sh).ok()?;
        if job.pixels.len() != width.checked_mul(height)? {
            return None;
        }
        let left = u32::try_from(part.left).ok()?;
        let right = u32::try_from(part.right).ok()?;
        let top = u32::try_from(part.top).ok()?;
        let bottom = u32::try_from(part.bottom).ok()?;
        if left >= right || right > layout.width() {
            return None;
        }
        let destination = band_range(layout.band(top, bottom)?).ok()?;
        let horizontal = host_len(left.checked_mul(4)?)..host_len(right.checked_mul(4)?);
        let stride = host_len(layout.stride());
        let size = host_len(layout.bytes());
        if horizontal.end > stride || destination.end > size {
            return None;
        }
        let columns = (part.left..part.right).map(|x| {
            mapped(x.checked_sub(job.area.left)?, job.sw, job.dw, job.mode, job.sh == job.dh)
        }).collect::<Option<Vec<_>>>()?;
        let rows = (part.top..part.bottom).map(|y| {
            let row = mapped(y.checked_sub(job.area.top)?, job.sh, job.dh, job.mode, job.sw == job.dw)?;
            let start = row.checked_mul(width)?;
            job.pixels.get(start..start.checked_add(width)?)
        }).collect::<Option<Vec<_>>>()?;
        Some(Self { size, stride, destination, horizontal, columns, rows })
    }

    /// # 契約
    /// - 前: `self` は検証済みの計画
    /// - 拒む: 既存の面が空でも正しい大きさでもなければ偽
    /// - 後: 同じ転送元の連続した行は一度だけ組み立て、指定範囲に書く @test(window_copy_rows_match_pointwise)
    /// - 変える: surface
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self, &mut Vec<u8>) -> bool)]
    pub(super) fn apply(&self, surface: &mut Vec<u8>) -> bool {
        if !surface.is_empty() && surface.len() != self.size {
            return false;
        }
        surface.resize(self.size, 0);
        // 帯と列の範囲は計画作成時に並びの中であることを確認済み。
        let mut bytes = Vec::with_capacity(self.horizontal.len());
        let mut previous: Option<&[u32]> = None;
        let Some(band) = surface.get_mut(self.destination.clone()) else { return false };
        for (line, src) in band.chunks_exact_mut(self.stride).zip(&self.rows) {
            if previous.is_none_or(|row| !std::ptr::eq(row, *src)) {
                bytes.clear();
                for &column in &self.columns {
                    bytes.extend_from_slice(&src.get(column).copied().unwrap_or(0).to_le_bytes());
                }
                previous = Some(src);
            }
            let Some(dst) = line.get_mut(self.horizontal.clone()) else { return false };
            dst.copy_from_slice(&bytes);
        }
        true
    }

    #[cfg(test)]
    pub(super) fn work(&self) -> (usize, usize) {
        let distinct = self.rows.chunk_by(|a, b| std::ptr::eq(*a, *b)).count();
        (self.columns.len().saturating_add(self.rows.len()), self.columns.len().saturating_mul(distinct))
    }
}

/// # 契約
/// - 拒む: 指定先が範囲外か、通常の写像が一画素を選べなければ None
/// - 後: 通常の伸縮転送と同じ転送元の画素番号 @test(window_copy_rows_match_pointwise)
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
