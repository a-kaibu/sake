//! 線の書式と描画の状態の方法 (guest/d2dfact.golden の style.*・block.* の行)。

use super::D2d1;
use super::state::{Exchange, exchanged, handed_params};
use super::object::{Body, Object, made, stranger};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;

/// 描画の状態 `block` の値と描画の設定を `held` にして、前の設定を返す。
///
/// # 契約
/// - 拒む: 描画の状態でなければ `End`
/// - 後: 値と設定を持ち替える。参照の数は呼ぶ側が合わせる @test(sake::guests d2dstateparams::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, ([u32; 12], u32)) -> Result<u32, End>)]
pub(super) fn hold_state(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, block: u32, (state, params): ([u32; 12], u32)) -> Result<u32, End> {
    match ctx.dll_mut().objects.kind_mut(block) {
        Some(Object::Made(_, Body::Block(held, old))) => {
            *held = state;
            Ok(core::mem::replace(old, params))
        }
        _ => Err(stranger(api)),
    }
}

/// ID2D1DrawingStateBlock1::SetTextRenderingParams。
///
/// # 契約
/// - 拒む: 描画の状態のポインタでなければ `End`
/// - 後: 設定を持ち替える。新しい設定の参照を一つ足してから、前の設定の参照を返す @test(sake::guests d2dstateparams::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_block_params(ctx: &mut Ctx<'_, '_, D2d1>, (this, params): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DrawingStateBlock1::SetTextRenderingParams";
    let params = params.get();
    let (_, Body::Block(state, _)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let state = *state;
    let old = hold_state(ctx, API, this.0, (state, params))?;
    exchanged(ctx, Exchange { new: params, old, refs: 1 })
}

/// ID2D1DrawingStateBlock1::GetTextRenderingParams。
///
/// # 契約
/// - 拒む: その物のポインタでないか、NULL の出力先なら `End`
/// - 後: 持っている描画の設定 (無ければ NULL) を書き、設定があれば参照を一つ足す @test(sake::guests d2dfact::the_default_host_matches_windows) @test(sake::guests d2dstateparams::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_text_rendering_params(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1DrawingStateBlock1::GetTextRenderingParams";
    let (_, Body::Block(_, params)) = made(ctx.dll(), API, this.0)? else { return Err(stranger(API)) };
    let params = *params;
    handed_params(ctx, API, out, params)
}
