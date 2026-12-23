//! uxtheme が他の DLL に頼むこと。uxtheme の処理の関数が自分の状態 ([`super::Uxtheme`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::gdi32::buffer::{self, Buffer};
use crate::win::gdi32::surface::Depth;
use crate::win::geom::Rect;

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
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, &str, (i32, i32), (i32, i32), Depth) -> Result<Buffer, End>)]
pub(super) fn open_buffer(ctx: &mut Ctx<'_, '_, Uxtheme>, api: &'static str, origin: (i32, i32), size: (i32, i32), depth: Depth) -> Result<Buffer, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    buffer::open(&mut Ctx::new(win, env, at), api, origin, size, depth)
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
    let at = ctx.at();
    let (win, env) = ctx.whole();
    buffer::show(&mut Ctx::new(win, env, at), api, shown, target, area, blend)
}

/// バッファを消す ([`buffer::close`])。
///
/// # 契約
/// - 拒む: [`buffer::close`] の拒むもの
/// - 後: バッファの DC・ビットマップ・画素のメモリが無い @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`buffer::close`] に従う
pub(super) fn close_buffer(ctx: &mut Ctx<'_, '_, Uxtheme>, closed: Buffer) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    buffer::close(&mut Ctx::new(win, env, at), closed)
}

/// `dc` が生きた DC のハンドルか。
///
/// # 契約
/// - 後: 生きた DC なら真 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Uxtheme>, u32) -> bool)]
pub(super) fn is_dc(ctx: &Ctx<'_, '_, Uxtheme>, dc: u32) -> bool {
    ctx.view().gdi32.dc_ref(crate::win::gdi32::Hgdi(dc)).is_some()
}
