//! 描画先の状態 (変換、滑らかさ、印、一インチの点の数、大きさ) を読み書きする方法。
//!
//! 状態を変える方法は、描いている間でなくてもよく、誤りを返さない。知らない番号は黙って捨てる (guest/d2dtarget.golden の
//! antialias・dots・matrix の行と、guest/d2dbegin.golden の saved・restored の行)。

use super::D2d1;
use sake_d2d1_core::state::State;
use super::object::{Body, given, made, stranger};
use super::target::{change, target};
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::args::ComObject;
use sake_vector::real::Real;
use sake::win::ctx::Ctx;

mod lettering;
pub(super) mod view;
pub(super) use lettering::{set_text_rendering_params, Exchange, exchanged, handed_params, get_text_rendering_params};

/// 構造体を返す方法の答え: 番地 `out` へ語の並び `values` を書き、書いた番地を返す。
///
/// # 契約
/// - 拒む: NULL の番地は `NullPointer`
/// - 後: 書ければ `out`、触れられなければ access violation @test(sake::guests d2dpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, &[u32]) -> Result<Reply, End>)]
pub(super) fn structure(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, out: Va, values: &[u32]) -> Result<Reply, End> {
    given(api, &[out])?;
    Ok(Reply::after(ctx.write_or_raise(out, &le_bytes(values))?, Reply::Return(out.get())))
}

/// ID2D1RenderTarget::SaveDrawingState。
///
/// # 契約
/// - 拒む: 描画先か描画の状態のポインタでなければ `End`
/// - 後: 描画先の状態と描画の設定を描画の状態へ写す。設定の参照を一つ足してから、前の設定の参照を返す @test(sake::guests d2dbegin::the_default_host_matches_windows) @test(sake::guests d2dstateparams::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画の状態を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn save_drawing_state(ctx: &mut Ctx<'_, '_, D2d1>, (this, block): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SaveDrawingState";
    let target = target(ctx.dll(), API, this.0)?;
    let (words, params) = (target.state.words(), target.params);
    let old = super::style::hold_state(ctx, API, block.0, (words, params))?;
    exchanged(ctx, Exchange { new: params, old, refs: 1 })
}

/// ID2D1RenderTarget::RestoreDrawingState。
///
/// # 契約
/// - 拒む: 描画先か描画の状態のポインタでなければ `End`
/// - 後: 描画の状態を [`State::restored`] で描画先へ写し、描画の設定は SetTextRenderingParams と同じに持ち替える @test(sake::guests d2dbegin::the_default_host_matches_windows) @test(sake::guests d2dstateparams::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn restore_drawing_state(ctx: &mut Ctx<'_, '_, D2d1>, (this, block): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::RestoreDrawingState";
    target(ctx.dll(), API, this.0)?;
    let (_, Body::Block(words, params)) = made(ctx.dll(), API, block.0)? else { return Err(stranger(API)) };
    let (state, params) = (State::new(*words), *params);
    let target = change(ctx, API, this.0)?;
    target.state = target.state.restored(state);
    let old = core::mem::replace(&mut target.params, params);
    exchanged(ctx, Exchange { new: params, old, refs: 2 })
}

/// 二つの出力先 `outs` のうち NULL でない方に、印 `tags` の 64 ビットをそれぞれ書く。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `Ok`、触れられなければ access violation の答え @test(sake::guests d2dbegin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, [Va; 2], [u32; 4]) -> Result<Result<(), Reply>, End>)]
pub(super) fn write_tags(ctx: &mut Ctx<'_, '_, D2d1>, [first, second]: [Va; 2], [a, b, c, d]: [u32; 4]) -> Result<Result<(), Reply>, End> {
    for (out, tag) in [(first, [a, b]), (second, [c, d])] {
        if out.get() == 0 {
            continue;
        }
        if let Err(raised) = ctx.write_or_raise(out, &le_bytes(&tag))? {
            return Ok(Err(raised));
        }
    }
    Ok(Ok(()))
}

/// 一インチの点の数 `dots` (横、縦) を、二つの出力先 `outs` に書く。
///
/// # 契約
/// - 拒む: NULL の番地なら `NullPointer`
/// - 後: 書ければ戻り、触れられなければ access violation @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, [Va; 2], [Real; 2]) -> Result<Reply, End>)]
pub(super) fn write_dots(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, outs: [Va; 2], dots: [Real; 2]) -> Result<Reply, End> {
    given(api, &outs)?;
    for (out, dots) in outs.into_iter().zip(dots) {
        if let Err(raised) = ctx.write_or_raise(out, &dots.bits().to_le_bytes())? {
            return Ok(raised);
        }
    }
    Ok(Reply::Return(0))
}
