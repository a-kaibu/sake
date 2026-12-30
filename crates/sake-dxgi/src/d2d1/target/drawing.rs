//! 描画先が持つ画素。

use crate::d2d1::D2d1;
use crate::d2d1::bitmap::Bitmap;
use crate::d2d1::object::{Object, Thing, create, release, stranger, thing};
use sake::end::End;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use super::{Place, change};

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
    let old = attach(ctx, api, this, made)?;
    let held = if old == 0 { 0 } else { 2 };
    for _ in 0..held {
        release(ctx, (ComObject(old),))?;
    }
    Ok(())
}
