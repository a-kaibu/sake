//! 字の描き方の状態。

use crate::d2d1::D2d1;
use crate::d2d1::factory::answer;
use crate::d2d1::target::{change, target};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::series::{Method, methods};
use sake::win::args::{ComObject, EnumNumber};
use sake::win::ctx::Ctx;

/// ID2D1RenderTarget::SetTextAntialiasMode。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 0 から 3 なら文字の滑らかさを変え、他は変えない @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_text_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this, mode): (ComObject, EnumNumber)) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_text_antialias_mode(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetTextAntialiasMode";
    Ok(Reply::Return(target(ctx.dll(), API, this.0)?.state.text))
}

/// ID2D1RenderTarget::SetTextRenderingParams。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`。設定の表を読めなければ access violation
/// - 後: 設定を持ち替える。新しい設定の参照を二つ足してから、前の設定の参照を二つ返す @test(sake::guests d2dparams::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn set_text_rendering_params(ctx: &mut Ctx<'_, '_, D2d1>, (this, params): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::SetTextRenderingParams";
    let params = params.get();
    let old = core::mem::replace(&mut change(ctx, API, this.0)?.params, params);
    exchanged(ctx, Exchange { new: params, old, refs: 2 })
}

/// 描画の設定の持ち替え: 新しい設定 (無ければ 0)、前の設定 (無ければ 0)、持ち主が一つの設定に持つ参照の数。
pub(in crate::d2d1) struct Exchange {
    /// 新しい設定。
    pub(in crate::d2d1) new: u32,
    /// 前の設定。
    pub(in crate::d2d1) old: u32,
    /// 持ち主の参照の数 (描画先は 2、描画の状態は 1)。
    pub(in crate::d2d1) refs: usize,
}

/// 持ち替え `exchange` の後の呼び出し。新しい設定の参照を足してから、前の設定の参照を返す。
///
/// # 契約
/// - 後: 0 でない新しい設定の AddRef と、0 でない前の設定の Release を、持つ参照の数だけ順に呼んで 0 @test(sake::guests d2dstateparams::the_default_host_matches_windows)
pub(in crate::d2d1) fn exchanged(ctx: &mut Ctx<'_, '_, D2d1>, Exchange { new, old, refs }: Exchange) -> Result<Reply, End> {
    let taken = (new != 0).then(|| core::iter::repeat_n(Method::add_ref(new), refs));
    let given = (old != 0).then(|| core::iter::repeat_n(Method::release(old), refs));
    methods(ctx, taken.into_iter().flatten().chain(given.into_iter().flatten()).collect(), 0)
}

/// 持っている描画の設定 `params` (無ければ 0) を出力先 `out` に書き、設定があれば参照を一つ足す。
///
/// # 契約
/// - 拒む: NULL の出力先なら `End`
/// - 後: 設定のポインタを書く @test(sake::guests d2dstateparams::the_default_host_matches_windows)
pub(in crate::d2d1) fn handed_params(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, out: Va, params: u32) -> Result<Reply, End> {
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
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_text_rendering_params(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::GetTextRenderingParams";
    let params = target(ctx.dll(), API, this.0)?.params;
    handed_params(ctx, API, out, params)
}
