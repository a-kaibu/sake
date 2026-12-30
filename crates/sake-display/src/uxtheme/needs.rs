//! uxtheme が他の DLL に頼むこと。uxtheme の処理の関数が自分の状態 ([`super::Uxtheme`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_uxtheme_core::themes::Themes;
use sake_gdi32::Gdi;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake_gdi32::buffer::{self, Buffer};
use sake_gdi32::look::{self, Op};
use sake_gdi32::surface::Area;
use sake::win::geom::Rect;
use sake::win::state;
use sake_uxtheme_core::buffered::calls::Wanted;

use super::Uxtheme;

/// 描画のバッファを gdi32 に作る ([`buffer::open`])。
///
/// # 契約
/// - 拒む: [`buffer::open`] の拒むもの
/// - 後: 画素 0 のバッファ @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`buffer::open`] に従う
pub(super) fn open_buffer(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, wanted: Wanted) -> Result<Buffer, End> {
    buffer::open(&mut ctx.on::<Gdi>(), api, wanted.origin, wanted.size, wanted.depth)
}

/// ハンドル `paint` のバッファの四角を写す先の DC へ写す ([`buffer::show`])。
///
/// # 契約
/// - 拒む: 終えていないバッファでなければ内部の障害。[`buffer::show`] の拒むもの
/// - 後: `area` の画素を写すか混ぜる @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`buffer::show`] に従う
pub(super) fn show_buffer(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, paint: u32, area: Rect<i32>) -> Result<(), End> {
    let taken = ctx.dll_mut().buffered.take(paint).map_err(|_| state("写すバッファが無い"))?;
    let shown = buffer::show(&mut ctx.on::<Gdi>(), api, taken.surface().buffer(), taken.target(), area, taken.blend());
    ctx.dll_mut().buffered.put_back(paint, taken);
    shown
}

/// ハンドル `paint` のバッファを記録から外して消す ([`buffer::close`])。
///
/// # 契約
/// - 拒む: 終えていないバッファでなければ内部の障害。[`buffer::close`] の拒むもの
/// - 後: バッファの DC・ビットマップ・画素のメモリが無い @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`buffer::close`] に従う
pub(super) fn close_buffer(ctx: &mut Ctx<'_, '_, Uxtheme>, paint: u32) -> Result<(), End> {
    let taken = ctx.dll_mut().buffered.take(paint).map_err(|_| state("消すバッファが無い"))?;
    buffer::close(&mut ctx.on::<Gdi>(), taken.into_surface().into_buffer())
}

/// `dc` が生きた DC のハンドルか。
///
/// # 契約
/// - 後: 生きた DC なら真 @test(sake::guests bufpaint::the_default_host_matches_windows)
pub(super) fn is_dc(ctx: &Ctx<'_, '_, Uxtheme>, dc: u32) -> bool {
    ctx.under().dc_ref(sake_gdi32::Hgdi(dc)).is_some()
}

/// DC `dc` の論理の矩形 `rect` (左・上・右・下) の、描く面の矩形 ([`look::device`])。
///
/// # 契約
/// - 拒む: [`look::device`] の拒むもの
/// - 後: 描く面の矩形 @test(sake::guests japan::themebtn::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を引くために借りる
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, u32, [i32; 4]) -> Result<Area, End>)]
pub(super) fn device(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, dc: u32, rect: [i32; 4]) -> Result<Area, End> {
    look::device(&ctx.on::<Gdi>(), api, dc, rect)
}

/// DC `dc` に部品の絵 `ops` を描く ([`look::draw`])。
///
/// # 契約
/// - 拒む: [`look::draw`] の拒むもの
/// - 後: [`look::draw`] と同じ @test(sake::guests japan::themebtn::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, u32, &[Op]) -> Result<(), End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, dc: u32, ops: &[Op]) -> Result<(), End> {
    look::draw(&mut ctx.on::<Gdi>(), api, dc, ops)
}

/// テーマの有無の問いと暗い色の状態。
pub(super) fn themes<'a>(ctx: &'a mut Ctx<'_, '_, Uxtheme>) -> &'a mut Themes {
    &mut ctx.dll_mut().themes
}

/// 状態を使わない関数の借りるもの。
pub(super) const fn stateless(_: &mut Ctx<'_, '_, Uxtheme>) {}
