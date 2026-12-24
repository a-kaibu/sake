//! msimg32 が gdi32 に頼むこと。msimg32 の処理の関数が自分の状態 ([`super::Msimg32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::args::{Blend, Color, Coord, DataLength, Extent, Hdc, Number};
use crate::win::ctx::Ctx;
use crate::win::gdi32::draw;

use super::Msimg32;

/// gdi32 のアルファとキーの転送の引数。
pub(super) type Transfer<L> = (Hdc, Coord, Coord, Extent, Extent, Hdc, Coord, Coord, Extent, Extent, L);

/// 頂点と要素の引数。
pub(super) type Mesh = (Hdc, Va, DataLength, Va, DataLength, Number);

/// gdi32 の GdiAlphaBlend と同じ描画 (`alpha_blend`) を AlphaBlend として頼む。
///
/// # 契約
/// - 拒む: gdi32 の `alpha_blend` の拒むもの
/// - 後: gdi32 の `alpha_blend` の答え @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `alpha_blend` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (gdi32 へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msimg32>, Transfer<Blend>) -> Result<Reply, End>)]
pub(super) fn alpha_blend(ctx: &mut Ctx<'_, '_, Msimg32>, args: Transfer<Blend>) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    draw::alpha_blend(&mut Ctx::new(win, env, at), "AlphaBlend", args)
}

/// gdi32 の GdiGradientFill と同じ描画 (`fill_gradient`) を GradientFill として頼む。
///
/// # 契約
/// - 拒む: gdi32 の `fill_gradient` の拒むもの
/// - 後: gdi32 の `fill_gradient` の答え @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `fill_gradient` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (gdi32 へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msimg32>, Mesh) -> Result<Reply, End>)]
pub(super) fn gradient_fill(ctx: &mut Ctx<'_, '_, Msimg32>, args: Mesh) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    draw::fill_gradient(&mut Ctx::new(win, env, at), "GradientFill", args)
}

/// gdi32 の GdiTransparentBlt と同じ描画 (`transparent_blt`) を TransparentBlt として頼む。
///
/// # 契約
/// - 拒む: gdi32 の `transparent_blt` の拒むもの
/// - 後: gdi32 の `transparent_blt` の答え @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `transparent_blt` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (gdi32 へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msimg32>, Transfer<Color>) -> Result<Reply, End>)]
pub(super) fn transparent_blt(ctx: &mut Ctx<'_, '_, Msimg32>, args: Transfer<Color>) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    draw::transparent_blt(&mut Ctx::new(win, env, at), "TransparentBlt", args)
}
