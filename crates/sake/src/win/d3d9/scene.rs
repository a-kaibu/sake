//! 場面: BeginScene と EndScene。
//!
//! 実機 (guest/d3d9state.golden): 二つは組で、入れ子にも、始めずに終えることもできない (D3DERR_INVALIDCALL)。

use crate::win::args::ComObject;
use super::{D3D_OK, D3d9, INVALIDCALL};
use crate::end::End;
use crate::win::Reply;
use crate::win::ctx::Ctx;

/// 場面の中かを `inside` へ変える。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 既に `inside` なら変わらず INVALIDCALL、他は `inside` で D3D_OK @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, bool) -> Result<Reply, End>)]
fn turn_scene(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, inside: bool) -> Result<Reply, End> {
    let state = &mut ctx.dll_mut().device_mut(api, this)?.state;
    let before = std::mem::replace(&mut state.scene, inside);
    Ok(Reply::Return(if before == inside { INVALIDCALL } else { D3D_OK }))
}

/// IDirect3DDevice9::BeginScene。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 場面の中。既に中なら INVALIDCALL @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn begin_scene(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    turn_scene(ctx, "IDirect3DDevice9::BeginScene", this.0, true)
}

/// IDirect3DDevice9::EndScene。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 場面の外。既に外なら INVALIDCALL @test(sake::guests d3d9state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn end_scene(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    turn_scene(ctx, "IDirect3DDevice9::EndScene", this.0, false)
}
