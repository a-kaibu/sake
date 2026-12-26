//! uxtheme が他の DLL に頼むこと。uxtheme の処理の関数が自分の状態 ([`super::Uxtheme`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_gdi32::Gdi;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake_gdi32::buffer::{self, Buffer};
use sake_gdi32::look::{self, Op};
use sake_gdi32::surface::{Area, Depth};
use sake::win::geom::{Point, Rect, Size};

use super::Uxtheme;

/// 描画のバッファを gdi32 に作る ([`buffer::open`])。
///
/// # 契約
/// - 拒む: [`buffer::open`] の拒むもの
/// - 後: 画素 0 のバッファ @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`buffer::open`] に従う
///
/// 篩型で絞らない: 大きさはどの値でも (作れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, Point<i32>, Size<i32>, Depth) -> Result<Buffer, End>)]
pub(super) fn open_buffer(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, origin: Point<i32>, size: Size<i32>, depth: Depth) -> Result<Buffer, End> {
    buffer::open(&mut ctx.on::<Gdi>(), api, origin, size, depth)
}

/// バッファの四角を写す先の DC へ写す ([`buffer::show`])。
///
/// # 契約
/// - 拒む: [`buffer::show`] の拒むもの
/// - 後: `area` の画素を写すか混ぜる @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`buffer::show`] に従う
///
/// 篩型で絞らない: 座標はどの値でも (描く側が切る)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, &Buffer, u32, Rect<i32>, Option<u32>) -> Result<(), End>)]
pub(super) fn show_buffer(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, shown: &Buffer, target: u32, area: Rect<i32>, blend: Option<u32>) -> Result<(), End> {
    buffer::show(&mut ctx.on::<Gdi>(), api, shown, target, area, blend)
}

/// バッファを消す ([`buffer::close`])。
///
/// # 契約
/// - 拒む: [`buffer::close`] の拒むもの
/// - 後: バッファの DC・ビットマップ・画素のメモリが無い @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`buffer::close`] に従う
pub(super) fn close_buffer(ctx: &mut Ctx<'_, '_, Uxtheme>, closed: Buffer) -> Result<(), End> {
    buffer::close(&mut ctx.on::<Gdi>(), closed)
}

/// `dc` が生きた DC のハンドルか。
///
/// # 契約
/// - 後: 生きた DC なら真 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(super) fn is_dc(ctx: &Ctx<'_, '_, Uxtheme>, dc: u32) -> bool {
    ctx.under().dc_ref(sake_gdi32::Hgdi(dc)).is_some()
}

/// DC `dc` の論理の矩形 `rect` (左・上・右・下) の、描く面の矩形 ([`look::device`])。
///
/// # 契約
/// - 拒む: [`look::device`] の拒むもの
/// - 後: 描く面の矩形 @test(sake::wizard themebtn_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を引くために借りる
///
/// 篩型で絞らない: 座標はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, u32, [i32; 4]) -> Result<Area, End>)]
pub(super) fn device(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, dc: u32, rect: [i32; 4]) -> Result<Area, End> {
    look::device(&ctx.on::<Gdi>(), api, dc, rect)
}

/// DC `dc` に部品の絵 `ops` を描く ([`look::draw`])。
///
/// # 契約
/// - 拒む: [`look::draw`] の拒むもの
/// - 後: [`look::draw`] と同じ @test(sake::wizard themebtn_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: 絵の部分の並びはどの長さでも (描くだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, u32, &[Op]) -> Result<(), End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, dc: u32, ops: &[Op]) -> Result<(), End> {
    look::draw(&mut ctx.on::<Gdi>(), api, dc, ops)
}
