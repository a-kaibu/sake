//! ゲストの番地から描画の物を引くことと、新しい物の登録。

use crate::d2d1::D2d1;
use crate::d2d1::device::Device;
use sake_d2d1_core::interfaces::Face;
use crate::d2d1::vtables::interface;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use super::{Body, Object, Thing};
use super::unknown::SHARED_DEVICE_REFS;

/// 方法 `api` を、その方法を持つオブジェクトでないポインタで呼んだ終わり。
pub(in crate::d2d1) fn stranger(api: &'static str) -> End {
    unsupported(api, D2d1Case::NotObject)
}

/// 方法 `api` のポインタの引数 `pointers` に NULL が無いことを確かめる。
pub(in crate::d2d1) fn given(api: &'static str, pointers: &[Va]) -> Result<(), End> {
    if pointers.iter().any(|pointer| pointer.get() == 0) { Err(unsupported(api, D2d1Case::NullPointer)) } else { Ok(()) }
}

/// 方法 `api` を呼んだ `this` の、工場の作った物の状態。
pub(in crate::d2d1) fn made<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<(u32, &'c Body), End> {
    match dll.objects.kind_ref(this) {
        Some(Object::Made(factory, body)) => Ok((*factory, body)),
        Some(Object::Factory | Object::Sink(_) | Object::Device(_) | Object::Owned(..) | Object::Renderer(_)) | None => Err(stranger(api)),
    }
}

/// 方法 `api` を呼んだ `this` の、属する装置と、装置の物の状態。
pub(in crate::d2d1) fn thing<'c>(dll: &'c D2d1, api: &'static str, this: u32) -> Result<(u32, &'c Thing), End> {
    match dll.objects.kind_ref(this) {
        Some(Object::Owned(device, thing)) => Ok((*device, thing)),
        Some(Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Renderer(_)) | None => Err(stranger(api)),
    }
}

/// 方法 `api` を呼んだ `this` を作った工場。
///
/// # 契約
/// - 拒む: 工場の作った物か装置の物のポインタでなければ `NotObject`
/// - 後: 工場のポインタ。装置の物は装置の工場 @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub(in crate::d2d1) fn maker(dll: &D2d1, api: &'static str, this: u32) -> Result<u32, End> {
    let owner = match dll.objects.kind_ref(this) {
        Some(Object::Owned(device, _)) => dll.objects.kind_ref(*device),
        held => held,
    };
    match owner {
        Some(Object::Made(factory, _) | Object::Device(Device { factory, .. })) => Ok(*factory),
        Some(Object::Factory | Object::Sink(_) | Object::Owned(..) | Object::Renderer(_)) | None => Err(stranger(api)),
    }
}

/// 参照 1 の新しいオブジェクト `object` を作り、それが持つ参照を増やす。
///
/// # 契約
/// - 拒む: 区画を作れないか、参照の数があふれれば `End`
/// - 後: 新しいオブジェクトのポインタ @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Object) -> Result<u32, End>)]
pub(in crate::d2d1) fn create(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, object: Object) -> Result<u32, End> {
    let shared = object.shares().filter(|&device| !ctx.dll().objects.any(|other| other.shares() == Some(device)));
    for held in object.holds().into_iter().chain(shared.into_iter().flat_map(|device| [device; SHARED_DEVICE_REFS])) {
        ctx.dll_mut().objects.add_ref(held, stranger(api))?;
    }
    let addr = ctx.com_object(interface(object.class(), Face::Main))?;
    ctx.dll_mut().objects.insert(Face::Main, addr, object);
    Ok(addr)
}

/// `this` の参照を一つ増やして、出力先 `out` に書く。
///
/// # 契約
/// - 拒む: オブジェクトのポインタでなければ `NotObject`
/// - 後: 書ければ `reply`、触れられなければ access violation @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Va, Reply) -> Result<Reply, End>)]
pub(in crate::d2d1) fn hand_over(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, out: Va, reply: Reply) -> Result<Reply, End> {
    ctx.dll_mut().objects.add_ref(this, stranger(api))?;
    Ok(Reply::after(ctx.write_or_raise(out, &this.to_le_bytes())?, reply))
}
