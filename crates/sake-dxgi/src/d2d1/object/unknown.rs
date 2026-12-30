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
use sake_d3d11_core::lives::Id;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d2d1_core::release::{Cleanup, Droppings, Effect, Going, Lowered, Releasing, released};
use sake_save::Save;
use sake_winapi::invoke::{Invoke, Returned};
use super::lookup::{given, stranger};

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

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

/// 作った側が持つ参照を一つ返す。ID2D1 の呼び出しの表の行は [`sake_d2d1_core::release::Release`]。
///
/// # 契約
/// - 拒む: Direct2D のオブジェクトでないポインタなら `End`
/// - 後: 参照を一つ減らし、0 になったオブジェクトは持っていた参照を返して消える @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d2d1) fn release(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    let cascade = released(ctx.dll_mut(), this.0).map_err(|_| stranger("ID2D1Resource::Release"))?;
    if cascade.effects.is_empty() && cascade.calls.is_empty() {
        return Ok(Reply::Return(cascade.left));
    }
    discard(ctx, cascade.effects)?;
    methods(ctx, cascade.calls.into_iter().map(Method::release).collect(), 0)
}

/// 後始末 `effects` を順にする。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Vec<Effect<Id>>) -> Result<(), End>)]
fn discard(ctx: &mut Ctx<'_, '_, D2d1>, effects: Vec<Effect<Id>>) -> Result<(), End> {
    for effect in effects {
        match effect {
            Effect::Free(face) => ctx.free_com_object(face)?,
            Effect::Return(source) => needs::return_reference(ctx, source)?,
        }
    }
    Ok(())
}

impl Carry<D2d1> for Cleanup<Id> {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<Returned, N>, End> {
        match self {
            Cleanup::Discard(effects) => {
                discard(ctx, effects)?;
                Ok(Carried::Now(Returned { value: 0, blocks: Vec::new() }, keep))
            }
            Cleanup::Call(invoke) => invoke.carry(ctx, keep),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Returned, End> {
        <Invoke as Carry<D2d1>>::received(arrived)
    }
}

impl Releasing<Id> for D2d1 {
    fn going(&self, at: u32) -> Option<Going<Id>> {
        let object = self.objects.kind_ref(at)?;
        Some(Going { holds: object.holds(), shares: object.shares(), outside: object.outside(), returns: object.returns() })
    }

    fn lower(&mut self, at: u32) -> Option<Lowered> {
        Some(match self.objects.release(at)? {
            Dropped::Left(left) => Lowered::Left(left),
            Dropped::Last(faces) => Lowered::Last(faces),
        })
    }

    fn shared(&self, device: u32) -> bool {
        self.objects.any(|other| other.shares() == Some(device))
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Droppings)]
pub fn droppings<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Droppings<'a, Id> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Droppings { objects: dll, guest: Guest::new(env, process) }
}
