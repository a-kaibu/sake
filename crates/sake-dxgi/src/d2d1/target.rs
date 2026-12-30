//! 描画先 (ID2D1HwndRenderTarget と ID2D1BitmapRenderTarget) の作り方と、文脈 ([`super::context`]) も同じ、描画先の状態と、BeginDraw から EndDraw までの方法。
//!
//! 描画先は一つの装置 (外に見せない ID2D1Device) を持ち、その描画先と、それに合わせた描画先の作る物は同じ装置に属する。装置の違う
//! ブラシやビットマップで描くと D2DERR_WRONG_RESOURCE_DOMAIN になる。参照の数 (guest/d2dtarget.golden と d2dbrush.golden の
//! factory.refs) は、描画先が工場を二つ、装置が工場を一つ持つとしたものと同じ。

use super::D2d1;
use super::object::{Object, Thing, create, stranger, thing};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::series::Method;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;

mod drawing;
mod compatible;
pub(super) use sake_d2d1_core::canvases::{Place, Target};
pub(super) use drawing::{renew, begin_draw, flush, end_draw};
pub(super) use compatible::{render_properties, create_compatible_render_target};

/// D2DERR_RECREATE_TARGET。
pub(super) const RECREATE_TARGET: u32 = 0x8899_000C;

/// D2DERR_WRONG_RESOURCE_DOMAIN。
pub(super) const WRONG_DOMAIN: u32 = 0x8899_0015;

/// 描画先が持つ描画の設定の参照を返す呼び出し。
///
/// # 契約
/// - 後: 設定の参照二つと、使い始めた設定の参照一つと、WIC のビットマップとロックの参照と、持つレイヤーの参照の Release @test(sake::guests d2dparams::the_default_host_matches_windows) @test(sake::guests d2dwictarget::the_default_host_matches_windows)
pub(super) fn returns(target: &Target) -> Vec<Method> {
    let held = (target.params != 0).then(|| [Method::release(target.params), Method::release(target.params)]);
    let cached = (target.cached != 0).then(|| Method::release(target.cached));
    let wic = match target.place {
        Place::Wic { source, held, .. } => {
            let lock = held.map(|held| [Method::release(held.lock), Method::release(held.lock)]);
            lock.into_iter().flatten().chain(Some(Method::release(source))).collect()
        }
        Place::Window { .. } | Place::Bitmap(_) | Place::Context | Place::Bound(_) | Place::Dc { .. } => Vec::new(),
    };
    let layers = target.held.iter().map(|&layer| Method::release(layer));
    held.into_iter().flatten().chain(cached).chain(wic).chain(layers).collect()
}

/// 方法 `api` を呼んだ描画先 `this`。
pub(super) fn target<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<&'c Target, End> {
    match thing(dll, api, this)?.1 {
        Thing::Target(target) => Ok(target),
        Thing::Bitmap(_) | Thing::Solid(_) | Thing::Linear(_) | Thing::Radial(_) | Thing::BitmapBrush(_) | Thing::Stops(_) | Thing::Shared(_) | Thing::Layer(_) => Err(stranger(api)),
    }
}

/// 方法 `api` を呼んだ描画先 `this` を変えるために借りる。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32) -> Result<&mut Target, End>)]
pub(super) fn change<'c>(ctx: &'c mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32) -> Result<&'c mut Target, End> {
    match ctx.dll_mut().objects.kind_mut(this) {
        Some(Object::Owned(_, Thing::Target(target))) => Ok(target),
        _ => Err(stranger(api)),
    }
}

/// 物 `maker` と同じ装置の物 `made` を作り、ポインタを出力先 `out` に書く。
///
/// # 契約
/// - 拒む: 装置の物のポインタでなければ `NotObject`
/// - 後: 書ければ S_OK、触れられなければ access violation @test(sake::guests d2dbrush::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Thing, Va) -> Result<Reply, End>)]
pub(super) fn keep(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, maker: u32, made: Thing, out: Va) -> Result<Reply, End> {
    let device = thing(ctx.dll(), api, maker)?.0;
    let addr = create(ctx, api, Object::Owned(device, made))?;
    Ok(Reply::after(ctx.write_or_raise(out, &addr.to_le_bytes())?, Reply::Return(S_OK)))
}

/// 番地 `from` の `N` 語。NULL なら `None`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば語の並び、触れられなければ access violation の答え @test(sake::guests d2dtarget::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va) -> Result<Result<Option<[u32; N]>, Reply>, End>)]
pub(super) fn optional<const N: usize>(ctx: &mut Ctx<'_, '_, D2d1>, from: Va) -> Result<Result<Option<[u32; N]>, Reply>, End>
where
    [u32; N]: sake::win::abi::Layout,
{
    if from.get() == 0 { Ok(Ok(None)) } else { Ok(ctx.read_or_raise::<[u32; N]>(from)?.map(Some)) }
}
