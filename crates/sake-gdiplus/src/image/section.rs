//! 描く先に合わせた絵と、絵から作る GDI のビットマップ。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake_gdiplus_core::image::create;
use sake_gdiplus_core::image::from_gdi::{CreateFromBitmap, FromGdi};
use sake_gdiplus_core::image::from_icon::{CreateFromIcon, FromIcon};
use sake_gdiplus_core::image::to_icon::{self, ToIcon};
use sake_gdiplus_core::image::handle::{CreateBitmapHandle, Handles};

use crate::Gdiplus;
use crate::image::view;
use crate::paint::{Lent, lent};

/// `GdipCreateHBITMAPFromBitmap` が借りる状態。
fn handles<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> Handles<'a> {
    let Lent { image, gdi, tables: _, system_hint: _, user: _ } = lent(ctx);
    Handles { image, table: gdi }
}

/// `GdipCreateBitmapFromHBITMAP` が借りる状態。
fn from_gdi<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> FromGdi<'a> {
    let Lent { image, gdi, tables: _, system_hint: _, user: _ } = lent(ctx);
    FromGdi { image, gdi }
}

/// `GdipCreateBitmapFromHICON` が借りる状態。
fn from_icon<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> FromIcon<'a> {
    let Lent { image, gdi: _, tables: _, system_hint: _, user } = lent(ctx);
    FromIcon { image, icons: sake_user32::iconinfo::reading(user) }
}

/// `GdipCreateHICONFromBitmap` が借りる状態。
fn to_icon<'a>(ctx: &'a mut Ctx<'_, '_, Gdiplus>) -> ToIcon<'a> {
    let Lent { image, gdi: _, tables: _, system_hint: _, user } = lent(ctx);
    ToIcon { image, icons: sake_user32::iconinfo::icon_table(user) }
}

/// 絵とビットマップの関数。
pub static APIS: [Api; 5] = [
    api!(Gdiplus, "GdipCreateBitmapFromGraphics", narrow step(view) create::CreateFromGraphics),
    api!(Gdiplus, "GdipCreateHBITMAPFromBitmap", narrow step(handles) CreateBitmapHandle),
    api!(Gdiplus, "GdipCreateBitmapFromHBITMAP", narrow step(from_gdi) CreateFromBitmap),
    api!(Gdiplus, "GdipCreateBitmapFromHICON", narrow step(from_icon) CreateFromIcon),
    api!(Gdiplus, "GdipCreateHICONFromBitmap", narrow pure(to_icon) to_icon::create),
];
