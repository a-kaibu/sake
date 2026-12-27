//! 描画先の状態 (変換、滑らかさ、印、一インチの点の数、大きさ) を読み書きする方法。
//!
//! 状態を変える方法は、描いている間でなくてもよく、誤りを返さない。知らない番号は黙って捨てる (guest/d2dtarget.golden の
//! antialias・dots・matrix の行と、guest/d2dbegin.golden の saved・restored の行)。

use super::D2d1;
use super::factory::answer;
use sake_d2d1_core::state::State;
use super::object::{Body, given, made, stranger};
use super::target::{Target, change, target};
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::args::{ComObject, EnumNumber, Offset};
use sake::win::ctx::Ctx;

mod lettering;
mod surface;
pub(super) use lettering::{set_text_antialias_mode, get_text_antialias_mode, set_text_rendering_params, Exchange, exchanged, handed_params, get_text_rendering_params};
pub(super) use surface::{get_pixel_format, set_dpi, get_dpi, write_dots, get_size, get_pixel_size, get_maximum_bitmap_size, is_supported};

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

/// 番地 `from` の `N` 語を読み、描画先 `this` の状態を `change` で変える。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `NotObject`、NULL の番地は `NullPointer`
/// - 後: 読めれば `set` の変えた状態を持ち、触れられなければ access violation @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn<F>(&mut Ctx<D2d1>, &str, (u32, Va), F) -> Result<Reply, End>)]
fn set_words<F: FnOnce(&mut Target, [u32; N]), const N: usize>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, from): (u32, Va), set: F) -> Result<Reply, End>
where
    [u32; N]: sake::win::abi::Layout,
{
    target(ctx.dll(), api, this)?;
    given(api, &[from])?;
    match ctx.read_or_raise::<[u32; N]>(from)? {
        Ok(words) => {
            set(change(ctx, api, this)?, words);
            Ok(Reply::Return(0))
        }
        Err(raised) => Ok(raised),
    }
}

/// ID2D1RenderTarget::SetTransform。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 行列をそのまま持つ (NaN や無限大も) @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, matrix): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetTransform";
    set_words(ctx, API, (this.0, matrix), |target, matrix| target.state.matrix = matrix)
}

/// ID2D1RenderTarget::GetTransform。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 6 個の数を書く @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_transform(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetTransform";
    let matrix = target(ctx.dll(), API, this.0)?.state.matrix;
    answer(ctx, API, out, &matrix)
}

/// ID2D1RenderTarget::SetAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 0 か 1 なら滑らかさを変え、他は変えない @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this, mode): (ComObject, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetAntialiasMode";
    let target = change(ctx, API, this.0)?;
    target.state = target.state.smoothed(mode.0);
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 滑らかさ @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetAntialiasMode";
    Ok(Reply::Return(target(ctx.dll(), API, this.0)?.state.smoothing))
}

/// ID2D1RenderTarget::SetTags。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 二つの 64 ビットの印を持つ @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Offset, Offset, Offset, Offset)) -> Result<Reply, End>)]
pub(super) fn set_tags(ctx: &mut Ctx<'_, '_, D2d1>, (this, a, b, c, d): (ComObject, Offset, Offset, Offset, Offset)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetTags";
    change(ctx, API, this.0)?.state.tags = [a.0, b.0, c.0, d.0];
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetTags。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: NULL でない出力先に、二つの印をそれぞれ書く @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_tags(ctx: &mut Ctx<'_, '_, D2d1>, (this, first, second): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetTags";
    let tags = target(ctx.dll(), API, this.0)?.state.tags;
    Ok(Reply::after(write_tags(ctx, [first, second], tags)?, Reply::Return(0)))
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
