//! 描画先の描き始めから書き出しまでと、描画先が持つ画素。

use crate::d2d1::D2d1;
use crate::d2d1::bitmap::Bitmap;
use crate::d2d1::object::{Object, Thing, create, given, hand_over, release, stranger, thing};
use crate::d2d1::scene::{Fault, WRONG_STATE};
use crate::d2d1::state::write_tags;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::series::{Method, methods};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use super::{Place, RECREATE_TARGET, change, target};

/// ID2D1BitmapRenderTarget::GetBitmap。
///
/// # 契約
/// - 拒む: 合わせた描画先のポインタでないか、NULL の出力先なら `End`
/// - 後: 描く先のビットマップの参照を一つ増やしてポインタを書き、S_OK @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn get_bitmap(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1BitmapRenderTarget::GetBitmap";
    given(API, &[out])?;
    match target(ctx.dll(), API, this.0)?.place {
        Place::Bitmap(bitmap) => hand_over(ctx, API, bitmap, out, Reply::Return(S_OK)),
        Place::Window { .. } | Place::Context | Place::Bound(_) | Place::Dc { .. } => Err(stranger(API)),
    }
}

/// 描画先 `this` の描く先のビットマップ。前の版が保存したウィンドウの描画先は、画素をここでビットマップに移す。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `NotObject`
/// - 後: 描く先の無い文脈は `None`、他は画素を持つビットマップ。移した描画先はビットマップの参照を二つ持つ @test(sake::guests d2dpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<Option<u32>, End>)]
pub(in crate::d2d1) fn surface(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<Option<u32>, End> {
    let held = target(ctx.dll(), api, this)?;
    if !matches!(held.place, Place::Window { bitmap: 0, .. }) {
        return Ok(held.place.bitmap());
    }
    let dots = held.dots;
    let Place::Window { inline, .. } = &mut change(ctx, api, this)?.place else { return Err(stranger(api)) };
    let image = inline.take();
    attach(ctx, api, this, Bitmap::plain(image, dots))?;
    Ok(target(ctx.dll(), api, this)?.place.bitmap())
}

/// ウィンドウか DC の描画先 `this` に、新しいビットマップ `made` を描く先として持たせ、元の描く先のポインタを返す。
///
/// # 契約
/// - 拒む: ウィンドウの描画先のポインタでなければ `NotObject`
/// - 後: 描画先は新しいビットマップの参照を二つ持つ。元のビットマップの参照は変わらない @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Bitmap) -> Result<u32, End>)]
fn attach(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, made: Bitmap) -> Result<u32, End> {
    let device = thing(ctx.dll(), api, this)?.0;
    let made = create(ctx, api, Object::Owned(device, Thing::Bitmap(made)))?;
    ctx.dll_mut().objects.add_ref(made, stranger(api))?;
    let (Place::Window { bitmap, .. } | Place::Dc { bitmap, .. }) = &mut change(ctx, api, this)?.place else { return Err(stranger(api)) };
    Ok(core::mem::replace(bitmap, made))
}

/// ウィンドウの描画先 `this` の描く先を、新しいビットマップ `made` に替える。
///
/// # 契約
/// - 拒む: ウィンドウの描画先のポインタでなければ `NotObject`
/// - 後: 描画先は新しいビットマップの参照を二つ持ち、元のビットマップの参照を二つ返す @test(sake::guests d2dtarget::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Bitmap) -> Result<(), End>)]
pub(in crate::d2d1) fn renew(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, made: Bitmap) -> Result<(), End> {
    surface(ctx, api, this)?;
    let old = attach(ctx, api, this, made)?;
    let held = if old == 0 { 0 } else { 2 };
    for _ in 0..held {
        release(ctx, (ComObject(old),))?;
    }
    Ok(())
}

/// ID2D1RenderTarget::BeginDraw。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 描いている間になる。もう描いている間か、DC を結び付けていない DC の描画先なら D2DERR_WRONG_STATE を覚える。DC の描画先は結び付けた画素を写す @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描画先を書き換えるために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn begin_draw(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::BeginDraw";
    if !target(ctx.dll(), API, this.0)?.scene.drawing() {
        crate::d2d1::dc::load(ctx, API, this.0)?;
    }
    let target = change(ctx, API, this.0)?;
    target.scene.begin(target.state.tags);
    if matches!(target.place, Place::Dc { dc: 0, .. }) {
        target.record(WRONG_STATE);
    }
    if target.params == 0 || target.params == target.cached {
        return Ok(Reply::Return(0));
    }
    let old = core::mem::replace(&mut target.cached, target.params);
    let calls = core::iter::once(Method::add_ref(target.params)).chain((old != 0).then(|| Method::release(old))).collect();
    methods(ctx, calls, 0)
}

/// ID2D1RenderTarget::Flush。
///
/// # 契約
/// - 拒む: 描画先のポインタでなければ `End`
/// - 後: 溜めた命令を画素にし、覚えた誤りと、そのときの印を NULL でない出力先に書いて返し、誤りを忘れる。誤りを覚えていれば、残っている切り抜きを全て捨てる。誤りが無ければ S_OK と印の 0 @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn flush(ctx: &mut Ctx<'_, '_, D2d1>, (this, first, second): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::Flush";
    crate::d2d1::draw::settle(ctx, API, this.0)?;
    let target = change(ctx, API, this.0)?;
    if target.scene.fault().is_some() {
        target.queue.abandon();
    }
    let Fault { code, tags } = target.scene.flush(target.state.tags);
    Ok(Reply::after(write_tags(ctx, [first, second], tags)?, Reply::Return(code)))
}

/// ID2D1RenderTarget::EndDraw。
///
/// # 契約
/// - 拒む: 描画先のポインタでないか、ウィンドウが無ければ `End`
/// - 後: 溜めた命令を画素にし、誤りが無ければウィンドウへ見せ、覚えた誤りと、そのときの印を NULL でない出力先に書いて返す。誤りが無ければ S_OK と印の 0、この一枚で積んだ切り抜きが残っていれば D2DERR_PUSH_POP_UNBALANCED で、切り抜きは次の一枚にも残る。その前に誤りを覚えていれば、残っている切り抜きを全て捨てる @kani(d2d_first_error_ends_the_frame) @test(sake::guests d2dbegin::the_default_host_matches_windows)
/// - 順序: 見せてから印を書く
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn end_draw(ctx: &mut Ctx<'_, '_, D2d1>, (this, first, second): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1RenderTarget::EndDraw";
    crate::d2d1::draw::settle(ctx, API, this.0)?;
    let target = change(ctx, API, this.0)?;
    let drawing = target.scene.drawing();
    if target.scene.fault().is_some() {
        target.queue.abandon();
    }
    let Fault { code, tags } = target.scene.end(target.state.tags);
    let lost = matches!(target.place, Place::Window { lost: true, .. });
    let code = if lost && drawing && code == S_OK { RECREATE_TARGET } else { code };
    if drawing && code == S_OK {
        crate::d2d1::present::present(ctx, API, this.0)?;
    }
    Ok(Reply::after(write_tags(ctx, [first, second], tags)?, Reply::Return(code)))
}
