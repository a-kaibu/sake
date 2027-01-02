//! ビットマップ (ID2D1Bitmap) の作り方と、読む方法、写す方法 (guest/d2dbitmap.golden と、guest/d2dpaint.golden の bitmap.changed・child.* の行)。

use sake_d2d1_core::surface::CANNOT_DRAW;
use sake_d2d1_core::places::per_dip;
use sake_save::Save;
use super::D2d1;
use super::image::Image;
use sake_d2d1_core::shelf::Stored;
use super::object::{Object, Thing, owned, stranger};
use sake::end::End;
use sake::win::api::unsupported;
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;

pub(super) mod view;


/// ビットマップ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Bitmap {
    /// 画素の在り処。
    pub(super) image: Stored,
    /// 1/96 インチあたりの画素の数。
    pub(super) scale: [Real; 2],
    /// 横と縦の一インチの点の数。
    pub(super) dots: [Real; 2],
    /// 装置の文脈で作ったビットマップの D2D1_BITMAP_OPTIONS。他の作り方は測っていないので `None`。
    pub(super) options: Option<u32>,
    /// Map 中の画素を写した、呼んだプログラムのメモリの区画。
    pub(super) mapped: Option<u32>,
}

impl Bitmap {
    /// 画素 `image` を持ち、一インチの点の数が `dots` のビットマップ。
    pub(super) fn plain(image: Image, dots: [Real; 2]) -> Bitmap {
        Bitmap { image: Stored::Own(image), scale: per_dip(dots), dots, options: None, mapped: None }
    }
}

/// 方法 `api` を呼んだビットマップ `this`。
pub(super) fn bitmap<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<&'c Bitmap, End> {
    held_bitmap(dll, this).map_err(|case| unsupported(api, case))
}

/// ビットマップ `this`。
///
/// # 契約
/// - 拒む: ビットマップでなければ `NotObject`、面のビットマップは `SurfacePixels`
/// - 後: その番地の物 @test(sake::guests d2dbitmap::the_default_host_matches_windows)
fn held_bitmap(dll: &D2d1, this: u32) -> Result<&Bitmap, D2d1Case> {
    match owned(dll, this)?.1 {
        Thing::Bitmap(bitmap) => Ok(bitmap),
        Thing::Shared(_) => Err(D2d1Case::SurfacePixels),
        Thing::Target(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Layer(_) | Thing::List(_) | Thing::Effect(_) => Err(D2d1Case::NotObject),
    }
}

/// 描く源にするビットマップ `this`。CANNOT_DRAW のビットマップを描いた答えは測っていない。
///
/// # 契約
/// - 拒む: [`held_bitmap`] の断る物と、CANNOT_DRAW のビットマップ (`UnmeasuredOptions`)
/// - 後: その番地の物 @test(sake::guests d2dbitmap::the_default_host_matches_windows)
pub(super) fn drawn_from(dll: &D2d1, this: u32) -> Result<&Bitmap, D2d1Case> {
    if let Some((_, held)) = dll.snapshot.iter().find(|(at, _)| *at == this) {
        return Ok(held);
    }
    let held = held_bitmap(dll, this)?;
    if held.options.is_some_and(|options| options & CANNOT_DRAW != 0) {
        return Err(D2d1Case::UnmeasuredOptions);
    }
    Ok(held)
}

/// ビットマップ `held` の画素。
pub(super) fn pixels_of<'a>(dll: &'a D2d1, held: &'a Bitmap) -> Result<&'a Image, D2d1Case> {
    dll.shelf.image(&held.image).ok_or(D2d1Case::NotObject)
}

/// ビットマップ `this` の画素を変えるために借りる。
pub(super) fn pixels_mut<'c>(ctx: &'c mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<&'c mut Image, End> {
    let D2d1 { objects, shelf, .. } = ctx.dll_mut();
    match objects.kind_mut(this) {
        Some(Object::Owned(_, Thing::Bitmap(bitmap))) => shelf.image_mut(&mut bitmap.image).ok_or_else(|| stranger(api)),
        Some(Object::Owned(_, Thing::Shared(_))) => Err(unsupported(api, D2d1Case::SurfacePixels)),
        _ => Err(stranger(api)),
    }
}
