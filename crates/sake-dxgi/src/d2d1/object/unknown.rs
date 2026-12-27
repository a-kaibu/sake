//! COM の参照の数え方と、インターフェイスの問い合わせ。

use crate::d2d1::D2d1;
use sake_d2d1_core::interfaces::{Wanted, wanted};
use crate::d2d1::needs;
use crate::d2d1::vtables::interface;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::series::{Method, methods};
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::portable::WordOut;
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::ole32::shared::Dropped;
use super::lookup::{given, stranger};

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// 装置の上で合わせた描画先でないものが生きている間、まとめて多く持つ装置の参照の数 (guest/d2dnewiid.golden の device.after)。
pub(super) const SHARED_DEVICE_REFS: usize = 2;

/// `this` のオブジェクトの、IID `iid` に答えるポインタ (無ければ作る)。参照の数は変えない。
///
/// # 契約
/// - 拒む: オブジェクトのポインタでなければ `NotObject`、測っていない IID は `UnmeasuredInterface`
/// - 後: 答えないインターフェイスなら `None`、答えるなら面ごとに決まった一つのポインタ @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, [u8; 16]) -> Result<Option<u32>, End>)]
pub(in crate::d2d1) fn answering(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let class = ctx.dll().objects.kind_ref(this).ok_or(stranger(api))?.class();
    let face = match wanted(class, iid).map_err(|what| unsupported(api, D2d1Case::from(what)))? {
        Wanted::Refused => return Ok(None),
        Wanted::Face(face) => face,
    };
    if let Some(known) = ctx.dll().objects.face(this, face) {
        return Ok(Some(known));
    }
    let addr = ctx.com_object(interface(class, face))?;
    ctx.dll_mut().objects.add_face(ComObject(this), face, addr).ok_or(sake::win::state("面を足す COM のオブジェクトが無い"))?;
    Ok(Some(addr))
}

/// 照会の引数の IID。出力先が NULL でないことも確かめる。
///
/// # 契約
/// - 拒む: NULL の IID か出力先なら `NullPointer`
/// - 後: IID。触れられなければ access violation の答え @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, Va) -> Result<Result<[u8; 16], Reply>, End>)]
pub(in crate::d2d1) fn wanted_iid(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, iid: Va, out: Va) -> Result<Result<[u8; 16], Reply>, End> {
    given(api, &[iid, out])?;
    ctx.read_or_raise::<[u8; 16]>(iid)
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: Direct2D のオブジェクトでないポインタ、NULL の IID か出力先、測っていない IID なら `End`
/// - 後: 答える IID なら、ポインタを書き、参照を一つ増やして S_OK。答えない IID は出力先を変えずに E_NOINTERFACE @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, WordOut)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn query_interface(ctx: &mut Ctx<'_, '_, D2d1>, (this, iid, out): (ComObject, Va, WordOut)) -> Result<Reply, End> {
    const API: &str = "ID2D1Resource::QueryInterface";
    let iid = match wanted_iid(ctx, API, iid, out.at())? {
        Ok(iid) => iid,
        Err(raised) => return Ok(raised),
    };
    match answering(ctx, API, this.0, iid)? {
        Some(addr) => {
            ctx.dll_mut().objects.add_ref(addr, stranger(API))?;
            Ok(Reply::after(ctx.write_or_raise(out.at(), &out.encoded(addr))?, Reply::Return(S_OK)))
        }
        None => Ok(Reply::Return(E_NOINTERFACE)),
    }
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: Direct2D のオブジェクトでないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn add_ref(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll_mut().objects.add_ref(this.0, stranger("ID2D1Resource::AddRef")).map(Reply::Return)
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: Direct2D のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らし、減らした後の数。0 になったオブジェクトは、持っていた参照を返して消える。最後のエラーは変えない @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn release(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID2D1Resource::Release";
    let mut calls = Vec::new();
    let left = match drop_one(ctx, API, this.0, &mut calls)? {
        Ok(left) => return Ok(Reply::Return(left)),
        Err(held) => held,
    };
    let mut returned = left;
    while let Some(held) = returned.pop() {
        if let Err(more) = drop_one(ctx, API, held, &mut calls)? {
            returned.extend(more);
        }
    }
    methods(ctx, calls, 0)
}

/// `this` の参照を一つ減らす。
///
/// # 契約
/// - 拒む: オブジェクトのポインタでなければ `NotObject`
/// - 後: 残りの数。最後だったなら、オブジェクトの区画を空け、持っていた参照の並び @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, &mut Vec<Method>) -> Result<Result<u32, Vec<u32>>, End>)]
fn drop_one(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, calls: &mut Vec<Method>) -> Result<Result<u32, Vec<u32>>, End> {
    let object = ctx.dll().objects.kind_ref(this).ok_or(stranger(api))?;
    let mut held = object.holds();
    let shares = object.shares();
    let outside = object.outside();
    let returns = object.returns();
    match ctx.dll_mut().objects.release(this).ok_or(stranger(api))? {
        Dropped::Left(left) => Ok(Ok(left)),
        Dropped::Last(faces) => {
            if let Some(device) = shares.filter(|&device| !ctx.dll().objects.any(|other| other.shares() == Some(device))) {
                held.extend([device; SHARED_DEVICE_REFS]);
            }
            calls.extend(returns);
            for face in faces {
                ctx.free_com_object(face)?;
            }
            if let Some((source, refs)) = outside {
                for _ in 0..refs {
                    needs::return_reference(ctx, source)?;
                }
            }
            Ok(Err(held))
        }
    }
}
