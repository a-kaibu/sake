//! GDI で描いた文字の覚え ([`Written`]) を、描いた面に残し、転送で写す。
//!
//! ウィンドウの面の覚えは [`crate::windowed::WindowSurfaces`] が、ビットマップ (裏の画面) の覚えは表が持つ。裏の画面に
//! 描いた文字は、等倍の SRCCOPY の転送で写した先へ覚えも写す。

use sake_geom::{Point, Rect};
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::blt::{Mix, Placing, source_pixels};
use crate::canvas::{Pixels, Target};
use crate::cases::Gdi32Case;
use crate::clipping::{Table, drawn};
use crate::dc::Hgdi;
use crate::figures::moved_back;
use crate::state::Surface;
use crate::surface::Area;
use crate::windowed::written::{Written, add, crosses, digest, start};

/// ビットマップの文字の覚えを持つ表。
pub trait Remembering: Table {
    /// `StretchDIBits` が画素を読む置き場。
    fn scanned(&mut self) -> &mut crate::blt::Scanned;

    /// ビットマップ `bitmap` の覚え。
    fn memory_texts(&self, bitmap: Hgdi) -> &[Written];

    /// ビットマップ `bitmap` の書き換える覚え。
    fn memory_texts_mut(&mut self, bitmap: Hgdi) -> &mut Vec<Written>;
}

/// 面の長方形を 32 ビットにする。
fn narrow(area: Area) -> Result<Rect<i32>, Halt> {
    let long = |place: i64| i32::try_from(place).map_err(|_| Halt::Refused(Gdi32Case::PositionOutOfRange.into()));
    Ok(Rect { left: long(area.left)?, top: long(area.top)?, right: long(area.right)?, bottom: long(area.bottom)? })
}

/// 覚えの長方形を面の座標にする。
fn widened(area: Rect<i32>) -> Area {
    Area { left: i64::from(area.left), top: i64::from(area.top), right: i64::from(area.right), bottom: i64::from(area.bottom) }
}

/// ビットマップ `pixels` の `area` の画素の要約。面の外にはみ出せば `None`。
fn sum(table: &mut dyn Remembering, guest: &mut Guest<'_>, pixels: &Pixels, area: Area) -> Result<Option<u64>, Halt> {
    if area.intersect(pixels.layout().bounds()) != area || area.left >= area.right || area.top >= area.bottom {
        return Ok(None);
    }
    let values = source_pixels(table, guest, pixels, area, (pixels, Mix::Same, Placing::Copied)).map_err(drawn)?;
    Ok(Some(values.iter().fold(start(), |total, value| digest(total, &value.to_le_bytes()))))
}

/// 面 `surface` (画素は `pixels`) の `area` に文字 `units` を描き終えた。ウィンドウのクライアントかビットマップの面なら覚える。
///
/// # Errors
///
/// 32 ビットに収まらない長方形、読めない画素。
pub fn remember(table: &mut dyn Remembering, guest: &mut Guest<'_>, (surface, pixels): (Surface, &Pixels), area: Area, units: Option<Vec<u16>>) -> Result<(), Halt> {
    let rect = narrow(area)?;
    match surface {
        Surface::Window(hwnd) => table.surfaces_mut().wrote(hwnd, rect, units),
        Surface::Bitmap(bitmap) => {
            let Some(total) = sum(table, guest, pixels, area)? else { return Ok(()) };
            // 重なる覚えのうち、画素が変わったものは捨てる。
            let mut lost = Vec::new();
            for old in table.memory_texts(bitmap).to_vec() {
                if crosses(old.area(), rect) && sum(table, guest, pixels, widened(old.area()))? != Some(old.sum()) {
                    lost.push(old);
                }
            }
            add(table.memory_texts_mut(bitmap), Written::new(rect, units, total), |old| !lost.contains(old));
        }
        Surface::Frame(_) | Surface::Screen => {}
    }
    Ok(())
}

/// `areas` の全てを囲む長方形。無ければ `None`。
#[must_use]
pub fn around(areas: &[Area]) -> Option<Area> {
    areas.iter().copied().reduce(|one, other| Area { left: one.left.min(other.left), top: one.top.min(other.top), right: one.right.max(other.right), bottom: one.bottom.max(other.bottom) })
}

/// 写す覚えの一つ。
pub struct Carried {
    /// 転送先の面の座標の長方形。
    area: Area,
    /// 文字。
    units: Option<Vec<u16>>,
}

/// 転送元 `source` の見えている文字のうち、`shift` だけずらすと転送先の矩形 `area` の描ける所に収まるもの。書く前に読む。
///
/// # Errors
///
/// 読めない画素。
pub fn carried(table: &mut dyn Remembering, guest: &mut Guest<'_>, source: &Target, (target, area): (&Target, Area), by: Point<i64>) -> Result<Vec<Carried>, Halt> {
    let texts = match source.dc.surface() {
        Surface::Window(hwnd) => table.surfaces_mut().legible_of(hwnd),
        Surface::Bitmap(bitmap) => {
            let mut seen = Vec::new();
            for text in table.memory_texts(bitmap).to_vec() {
                if sum(table, guest, &source.pixels, widened(text.area()))? == Some(text.sum()) {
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
        let to = moved_back(widened(text.area()), by);
        // 直接描くときと同じに、一部が写れば、写った所を囲む長方形の文字とする。
        if let Some(area) = around(reach.intersect(to).areas()) {
            found.push(Carried { area, units: text.units });
        }
    }
    Ok(found)
}

/// [`carried`] の覚えを、書き終えた転送先 `target` に残す。
///
/// # Errors
///
/// [`remember`] の拒むもの。
pub fn carry(table: &mut dyn Remembering, guest: &mut Guest<'_>, target: &Target, texts: Vec<Carried>) -> Result<(), Halt> {
    for text in texts {
        remember(table, guest, (target.dc.surface(), &target.pixels), text.area, text.units)?;
    }
    Ok(())
}
