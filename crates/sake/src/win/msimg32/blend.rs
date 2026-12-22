//! msimg32 の AlphaBlend・TransparentBlt・GradientFill。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;

use super::Msimg32;
use super::needs::{self, Mesh, Transfer};

/// msimg32 の関数。
pub static APIS: [Api; 3] = [
    api!(Msimg32, "AlphaBlend", alpha_blend),
    api!(Msimg32, "GradientFill", gradient_fill),
    api!(Msimg32, "TransparentBlt", transparent_blt),
];

/// # 契約
/// - 拒む: gdi32 の GdiAlphaBlend の拒むもの
/// - 後: gdi32 の GdiAlphaBlend と同じ答え @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の GdiAlphaBlend に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (gdi32 へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msimg32>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn alpha_blend(ctx: &mut Ctx<'_, '_, Msimg32>, args: Transfer) -> Result<Reply, End> {
    needs::alpha_blend(ctx, args)
}

/// # 契約
/// - 拒む: gdi32 の GdiGradientFill の拒むもの
/// - 後: gdi32 の GdiGradientFill と同じ答え @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の GdiGradientFill に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (gdi32 へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msimg32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn gradient_fill(ctx: &mut Ctx<'_, '_, Msimg32>, args: Mesh) -> Result<Reply, End> {
    needs::gradient_fill(ctx, args)
}

/// # 契約
/// - 拒む: gdi32 の GdiTransparentBlt の拒むもの
/// - 後: gdi32 の GdiTransparentBlt と同じ答え @test(sake::guests msimg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — gdi32 の GdiTransparentBlt に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (gdi32 へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msimg32>, (u32, u32, u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn transparent_blt(ctx: &mut Ctx<'_, '_, Msimg32>, args: Transfer) -> Result<Reply, End> {
    needs::transparent_blt(ctx, args)
}
