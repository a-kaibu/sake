//! 描画先の状態 (変換、滑らかさ、印、一インチの点の数、大きさ) を読み書きする方法。
//!
//! 状態を変える方法は、描いている間でなくてもよく、誤りを返さない。知らない番号は黙って捨てる (guest/d2dtarget.golden の
//! antialias・dots・matrix の行と、guest/d2dbegin.golden の saved・restored の行)。

use sake_num::{Absent, OrAbsent as _};
use super::D2d1;
use super::factory::{DPI, answer, raw};
use super::form::{self, LARGEST};
use sake_d2d1_core::state::{State, supports};
use super::object::{Body, given, made, stranger};
use super::target::{Place, Target, change, target};
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::series::{Method, methods};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber, Offset};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake_vector::real::Real;

/// 構造体を返す方法の答え: 番地 `out` へ語の並び `values` を書き、書いた番地を返す。
///
/// # 契約
/// - 拒む: NULL の番地は `NullPointer`
/// - 後: 書ければ `out`、触れられなければ access violation @test(sake::guests d2dpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetAntialiasMode";
    Ok(Reply::Return(target(ctx.dll(), API, this.0)?.state.smoothing))
}

/// ID2D1RenderTarget::SetTextAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 0 から 3 なら文字の滑らかさを変え、他は変えない @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(super) fn set_text_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this, mode): (ComObject, EnumNumber)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetTextAntialiasMode";
    let target = change(ctx, API, this.0)?;
    target.state = target.state.lettered(mode.0);
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetTextAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 文字の滑らかさ @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_text_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetTextAntialiasMode";
    Ok(Reply::Return(target(ctx.dll(), API, this.0)?.state.text))
}

/// ID2D1RenderTarget::SetTextRenderingParams。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`。設定の表を読めなければ access violation
/// - 後: 設定を持ち替える。新しい設定の参照を二つ足してから、前の設定の参照を二つ返す @test(sake::guests d2dparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn set_text_rendering_params(ctx: &mut Ctx<'_, '_, D2d1>, (this, params): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetTextRenderingParams";
    let params = params.get();
    let old = core::mem::replace(&mut change(ctx, API, this.0)?.params, params);
    exchanged(ctx, Exchange { new: params, old, refs: 2 })
}

/// 描画の設定の持ち替え: 新しい設定 (無ければ 0)、前の設定 (無ければ 0)、持ち主が一つの設定に持つ参照の数。
pub(super) struct Exchange {
    /// 新しい設定。
    pub(super) new: u32,
    /// 前の設定。
    pub(super) old: u32,
    /// 持ち主の参照の数 (描画先は 2、描画の状態は 1)。
    pub(super) refs: usize,
}

/// 持ち替え `exchange` の後の呼び出し。新しい設定の参照を足してから、前の設定の参照を返す。
///
/// # 契約
/// - 後: 0 でない新しい設定の AddRef と、0 でない前の設定の Release を、持つ参照の数だけ順に呼んで 0 @test(sake::guests d2dstateparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストの呼び出しの途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (並べるだけ)
pub(super) fn exchanged(ctx: &mut Ctx<'_, '_, D2d1>, Exchange { new, old, refs }: Exchange) -> Result<Reply, End> {
    let taken = (new != 0).then(|| core::iter::repeat_n(Method::add_ref(new), refs));
    let given = (old != 0).then(|| core::iter::repeat_n(Method::release(old), refs));
    methods(ctx, taken.into_iter().flatten().chain(given.into_iter().flatten()).collect(), 0)
}

/// 持っている描画の設定 `params` (無ければ 0) を出力先 `out` に書き、設定があれば参照を一つ足す。
///
/// # 契約
/// - 拒む: NULL の出力先なら `End`
/// - 後: 設定のポインタを書く @test(sake::guests d2dstateparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (写すだけ)
pub(super) fn handed_params(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, out: Va, params: u32) -> Result<Reply, End> {
    let answered = answer(ctx, api, out, &[params])?;
    if params == 0 || !matches!(answered, Reply::Return(_)) {
        return Ok(answered);
    }
    methods(ctx, vec![Method::add_ref(params)], 0)
}

/// ID2D1RenderTarget::GetTextRenderingParams。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 持っている設定 (無ければ NULL) を書き、設定があれば参照を一つ足す @test(sake::guests d2dparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_text_rendering_params(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetTextRenderingParams";
    let params = target(ctx.dll(), API, this.0)?.params;
    handed_params(ctx, API, out, params)
}

/// ID2D1RenderTarget::SetTags。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 二つの 64 ビットの印を持つ @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画の状態を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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

/// ID2D1RenderTarget::GetPixelFormat。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 形式と透けの扱いを書いて、書いた番地 @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pixel_format(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetPixelFormat";
    let format = target(ctx.dll(), API, this.0)?.format;
    structure(ctx, API, out, &[format.code, format.alpha])
}

/// ID2D1RenderTarget::SetDpi。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: どちらも 0 なら 96、どちらも正なら渡した一インチの点の数を持ち、他は変えない @kani(d2d_dots) @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Real, Real)) -> Result<Reply, End>)]
pub(super) fn set_dpi(ctx: &mut Ctx<'_, '_, D2d1>, (this, across, down): (ComObject, Real, Real)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetDpi";
    let target = change(ctx, API, this.0)?;
    target.dots = form::dots([across, down], [DPI; 2]).absent(Absent::OutOfRange, target.dots);
    Ok(Reply::Return(0))
}

/// ID2D1RenderTarget::GetDpi。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 横と縦の一インチの点の数を書く @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_dpi(ctx: &mut Ctx<'_, '_, D2d1>, (this, across, down): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetDpi";
    let dots = target(ctx.dll(), API, this.0)?.dots;
    write_dots(ctx, API, [across, down], dots)
}

/// 一インチの点の数 `dots` (横、縦) を、二つの出力先 `outs` に書く。
///
/// # 契約
/// - 拒む: NULL の番地なら `NullPointer`
/// - 後: 書ければ戻り、触れられなければ access violation @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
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

/// ID2D1RenderTarget::GetSize。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 1/96 インチの幅と高さを書いて、書いた番地 @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_size(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetSize";
    let held = target(ctx.dll(), API, this.0)?;
    let ([width, height], [across, down]) = (held.pixels, held.dots);
    let size = raw([form::dips(width, across), form::dips(height, down)]);
    structure(ctx, API, out, &size)
}

/// ID2D1RenderTarget::GetPixelSize。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の番地なら `End`
/// - 後: 画素の幅と高さを書いて、書いた番地 @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_pixel_size(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetPixelSize";
    let pixels = target(ctx.dll(), API, this.0)?.pixels;
    structure(ctx, API, out, &pixels)
}

/// ID2D1RenderTarget::GetMaximumBitmapSize。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 8388608 @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_maximum_bitmap_size(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetMaximumBitmapSize";
    target(ctx.dll(), API, this.0)?;
    Ok(Reply::Return(LARGEST))
}

/// ID2D1RenderTarget::IsSupported。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、NULL の記述か、合わせた描画先か、使い方か機能の度合いを頼む記述なら `End`
/// - 後: [`supports`] なら 1、他は 0 @kani(d2d_supported_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn is_supported(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::IsSupported";
    given(API, &[properties])?;
    let held = target(ctx.dll(), API, this.0)?;
    let Place::Window { kind, .. } = held.place else { return Err(unsupported(API, D2d1Case::UnmeasuredSupport)) };
    let held = (kind, held.format);
    match ctx.read_or_raise::<[u32; 7]>(properties)? {
        Ok([kind, code, alpha, _, _, 0, 0]) => Ok(Reply::Return(u32::from(supports(held, [kind, code, alpha])))),
        Ok(_) => Err(unsupported(API, D2d1Case::UnmeasuredSupport)),
        Err(raised) => Ok(raised),
    }
}

/// 二つの出力先 `outs` のうち NULL でない方に、印 `tags` の 64 ビットをそれぞれ書く。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `Ok`、触れられなければ access violation の答え @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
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
