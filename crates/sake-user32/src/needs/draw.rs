//! ビットマップとブラシを gdi32 に頼む所。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake_gdi32::{Gdi, Hgdi};
use sake_gdi32::draw::{Copied, Grain};
use crate::User;

/// gdi32 の DC `dc` でクライアント (`width` × `height`) をクラスのブラシ `brush` (ハンドルか、システムの色の番号 + 1) で塗る (WM_ERASEBKGND の既定の処理)。
///
/// # 契約
/// - 拒む: [`sake_gdi32::erase_background`] の拒むもの
/// - 後: システムの色の番号 + 1 ならその色で、他は [`sake_gdi32::erase_background`] と同じ @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`sake_gdi32::erase_background`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, u32, sake_gdi32::ClassBrush, i32, i32) -> Result<(), End>)]
pub(crate) fn erase_background(ctx: &mut Ctx<'_, '_, User>, dc: u32, brush: sake_gdi32::ClassBrush, width: i32, height: i32) -> Result<(), End> {
    sake_gdi32::erase_background(&mut ctx.on::<Gdi>(), dc, brush, sake_geom::Size { width, height })
}

/// 色 `colors` (白か黒) の白黒の装置のビットマップを gdi32 に作る (GetIconInfo)。
///
/// # 契約
/// - 拒む: [`sake_gdi32::device::insert_mono`] の拒むもの
/// - 後: 新しいビットマップのハンドル @test(sake::guests iconinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, Vec<sake_gdi32::surface::Rgb>) -> Result<u32, End>)]
pub(crate) fn mono_bitmap(ctx: &mut Ctx<'_, '_, User>, width: u32, height: u32, colors: Vec<sake_gdi32::surface::Rgb>) -> Result<u32, End> {
    sake_gdi32::device::insert_mono(&mut ctx.on::<Gdi>(), sake_geom::Size { width, height }, colors)
}

/// ビットマップ `source` の全体を、形 `grain` へ写した画素 ([`sake_gdi32::draw::copied_bitmap`])。
///
/// # 契約
/// - 拒む: [`sake_gdi32::draw::copied_bitmap`] の拒むもの
/// - 後: 画素。無いハンドルなら `None` @test(sake::guests iconmade::the_default_host_matches_windows)
pub(crate) fn copied_bitmap(ctx: &mut Ctx<'_, '_, User>, api: &'static str, source: Hgdi, grain: Grain) -> Result<Option<Copied>, End> {
    sake_gdi32::draw::copied_bitmap(&mut ctx.on::<Gdi>(), api, source, grain)
}

/// システムのカーソルの色の面の写しのビットマップを gdi32 に作る (GetIconInfo)。
///
/// # 契約
/// - 拒む: [`sake_gdi32::artwork::insert_artwork`] の拒むもの
/// - 後: 新しいビットマップのハンドル @test(sake::guests iconinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<u32, End>)]
pub(crate) fn artwork_bitmap(ctx: &mut Ctx<'_, '_, User>, width: u32, height: u32) -> Result<u32, End> {
    sake_gdi32::artwork::insert_artwork(&mut ctx.on::<Gdi>(), sake_geom::Size { width, height })
}

/// 詰めた DIB から読んだ画素 `pixels` の 32 ビットの装置のビットマップを gdi32 に作る (LoadBitmapA)。
///
/// # 契約
/// - 拒む: [`sake_gdi32::device::insert_packed`] の拒むもの
/// - 後: 新しいビットマップのハンドル @test(sake::guests loadbitmap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, sake_gdi32::packed::Pixels) -> Result<u32, End>)]
pub(crate) fn packed_bitmap(ctx: &mut Ctx<'_, '_, User>, width: u32, height: u32, pixels: sake_gdi32::packed::Pixels) -> Result<u32, End> {
    sake_gdi32::device::insert_packed(&mut ctx.on::<Gdi>(), sake_geom::Size { width, height }, pixels)
}

/// システムの色の番号 `index` のブラシのハンドル。
///
/// # 契約
/// - 後: 番号ごとに同じ、DeleteObject で消えないブラシ @test(sake::guests ctlpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u8) -> u32)]
pub(crate) fn system_brush(ctx: &mut Ctx<'_, '_, User>, index: u8) -> u32 {
    ctx.under_mut().system_brush(index, crate::syscolor::system_color(index)).0
}

/// ブラシ `brush` の単色。
///
/// # 契約
/// - 拒む: ブラシでないか単色でないか、番号の色なら `None`
/// - 後: ブラシの色 @test(sake::guests japan::wizpaint::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> Option<sake_gdi32::surface::Rgb>)]
pub(crate) fn solid_brush(ctx: &Ctx<'_, '_, User>, brush: u32) -> Option<sake_gdi32::surface::Rgb> {
    ctx.under().plain_brush(Hgdi(brush))
}

/// DC `dc` の論理の矩形の、描く面の矩形 ([`sake_gdi32::look::device`])。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::device`] の拒むもの
/// - 後: [`sake_gdi32::look::device`] と同じ @test(sake::guests tabpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, [i32; 4]) -> Result<sake_gdi32::surface::Area, End>)]
pub(crate) fn logical_area(ctx: &mut Ctx<'_, '_, User>, api: &'static str, dc: u32, rect: [i32; 4]) -> Result<sake_gdi32::surface::Area, End> {
    sake_gdi32::look::device(&ctx.on::<Gdi>(), api, dc, rect)
}

/// DC `dc` にコントロールの絵 `ops` を描く ([`sake_gdi32::look::draw`])。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::draw`] の拒むもの
/// - 後: [`sake_gdi32::look::draw`] と同じ @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`sake_gdi32::look::draw`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, &[sake_gdi32::look::Op]) -> Result<(), End>)]
pub(crate) fn draw_look(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, ops: &[sake_gdi32::look::Op]) -> Result<(), End> {
    sake_gdi32::look::draw(&mut ctx.on::<Gdi>(), sake_gdi32::look::API, dc.0, ops)
}

/// DC `dc` の長方形 (論理の左上と幅と高さ) の画素を、今の色から `pixel` の決める色に替える ([`sake_gdi32::control::merge`])。
///
/// # 契約
/// - 拒む: [`sake_gdi32::control::merge`] の拒むもの
/// - 後: [`sake_gdi32::control::merge`] と同じ @test(sake::guests seldir::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`sake_gdi32::control::merge`] に従う
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hgdi, ((i32, i32), (u32, u32)), F) -> Result<(), End>)]
pub(crate) fn merge<F: FnMut((u32, u32), sake_gdi32::surface::Rgb) -> Option<sake_gdi32::surface::Rgb>>(ctx: &mut Ctx<'_, '_, User>, api: &'static str, dc: Hgdi, place: ((i32, i32), (u32, u32)), pixel: F) -> Result<(), End> {
    sake_gdi32::control::merge(&mut ctx.on::<Gdi>(), api, dc, (sake_geom::Point { x: place.0.0, y: place.0.1 }, sake_geom::Size { width: place.1.0, height: place.1.1 }), pixel)
}
