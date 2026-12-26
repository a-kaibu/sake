//! GDI で描いた文字の覚え ([`Written`]) を、描いた面に残し、転送で写す。
//!
//! ウィンドウの面の覚えは [`crate::windowed::WindowSurfaces`] が、ビットマップ (裏の画面) の覚えは [`Gdi`] が持つ。裏の画面に
//! 描いた文字は、等倍の SRCCOPY の転送で写した先へ覚えも写す。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::geom::Rect;

use super::pixel::{Mix, Placing};
use super::{Pixels, Target, source_pixels};
use crate::cases::Gdi32Case;
use crate::surface::Area;
use crate::windowed::written::{Written, add, crosses, digest, start};
use crate::{Gdi, Surface};

/// 面の長方形を 32 ビットにする。
fn narrow(api: &'static str, area: Area) -> Result<Rect<i32>, End> {
    let long = |place: i64| i32::try_from(place).map_err(|_| unsupported(api, Gdi32Case::PositionOutOfRange));
    Ok(Rect { left: long(area.left)?, top: long(area.top)?, right: long(area.right)?, bottom: long(area.bottom)? })
}

/// 覚えの長方形を面の座標にする。
fn widened(area: Rect<i32>) -> Area {
    Area { left: i64::from(area.left), top: i64::from(area.top), right: i64::from(area.right), bottom: i64::from(area.bottom) }
}

/// ビットマップ `pixels` の `area` の画素の要約。面の外にはみ出せば `None`。
fn sum(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, pixels: &Pixels, area: Area) -> Result<Option<u64>, End> {
    if area.intersect(pixels.layout().bounds()) != area || area.left >= area.right || area.top >= area.bottom {
        return Ok(None);
    }
    let values = source_pixels(ctx, api, pixels, area, (pixels, Mix::Same, Placing::Copied))?;
    Ok(Some(values.iter().fold(start(), |total, value| digest(total, &value.to_le_bytes()))))
}

/// 面 `surface` (画素は `pixels`) の `area` に文字 `units` を描き終えた。
///
/// # 契約
/// - 拒む: 長方形が 32 ビットに収まらないか、画素を読めなければ `End`
/// - 後: ウィンドウのクライアントかビットマップの面なら覚える @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 長方形はどの値でも (面の外は覚えない)
pub(crate) fn remember(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, surface: Surface, pixels: &Pixels, area: Area, units: Option<Vec<u16>>) -> Result<(), End> {
    let rect = narrow(api, area)?;
    match surface {
        Surface::Window(hwnd) => ctx.dll_mut().windows.wrote(hwnd, rect, units),
        Surface::Bitmap(bitmap) => {
            let Some(total) = sum(ctx, api, pixels, area)? else { return Ok(()) };
            // 重なる覚えのうち、画素が変わったものは捨てる。
            let mut lost = Vec::new();
            for old in ctx.dll().memory_texts.get(&bitmap).into_iter().flatten().cloned().collect::<Vec<_>>() {
                if crosses(old.area(), rect) && sum(ctx, api, pixels, widened(old.area()))? != Some(old.sum()) {
                    lost.push(old);
                }
            }
            let texts = ctx.dll_mut().memory_texts.entry(bitmap).or_default();
            add(texts, Written::new(rect, units, total), |old| !lost.contains(old));
        }
        Surface::Frame(_) | Surface::Screen => {}
    }
    Ok(())
}

/// `areas` の全てを囲む長方形。無ければ `None`。
pub(crate) fn around(areas: &[Area]) -> Option<Area> {
    areas.iter().copied().reduce(|one, other| Area { left: one.left.min(other.left), top: one.top.min(other.top), right: one.right.max(other.right), bottom: one.bottom.max(other.bottom) })
}

/// 写す覚えの一つ。
pub(super) struct Carried {
    /// 転送先の面の座標の長方形。
    area: Area,
    /// 文字。
    units: Option<Vec<u16>>,
}

/// 転送元 `source` の見えている文字のうち、`shift` だけずらすと転送先の矩形 `area` の描ける所に収まるもの。書く前に読む。
pub(super) fn carried(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, source: &Target, (target, area): (&Target, Area), (dx, dy): (i64, i64)) -> Result<Vec<Carried>, End> {
    let texts = match source.dc.surface() {
        Surface::Window(hwnd) => ctx.dll_mut().windows.legible_of(hwnd),
        Surface::Bitmap(bitmap) => {
            let mut seen = Vec::new();
            for text in ctx.dll().memory_texts.get(&bitmap).into_iter().flatten().cloned().collect::<Vec<_>>() {
                if sum(ctx, api, &source.pixels, widened(text.area()))? == Some(text.sum()) {
                    seen.push(text);
                }
            }
            seen
        }
        Surface::Frame(_) | Surface::Screen => Vec::new(),
    };
    let reach = target.clip.intersect(area);
    let mut found = Vec::new();
    for text in texts {
        let from = widened(text.area());
        let to = Area { left: from.left.saturating_sub(dx), top: from.top.saturating_sub(dy), right: from.right.saturating_sub(dx), bottom: from.bottom.saturating_sub(dy) };
        // 直接描くときと同じに、一部が写れば、写った所を囲む長方形の文字とする。
        if let Some(area) = around(reach.intersect(to).areas()) {
            found.push(Carried { area, units: text.units });
        }
    }
    Ok(found)
}

/// [`carried`] の覚えを、書き終えた転送先 `target` に残す。
pub(super) fn carry(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, texts: Vec<Carried>) -> Result<(), End> {
    for text in texts {
        remember(ctx, api, target.dc.surface(), &target.pixels, text.area, text.units)?;
    }
    Ok(())
}

impl Gdi {
    /// ビットマップ `bitmap` の文字の覚えを捨てる。
    pub(crate) fn forget_texts(&mut self, bitmap: crate::Hgdi) {
        self.memory_texts.remove(&bitmap);
    }
}
