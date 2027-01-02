//! COM の参照の数え方と、インターフェイスの問い合わせ。

use crate::d2d1::D2d1;
use sake_d2d1_core::interfaces::{Class, Face};
use sake_d2d1_core::unknown::{Faces, Found, Querying, Showing, asked};
use crate::d2d1::needs;
use crate::d2d1::vtables::interface;
use sake::end::End;
use sake::win::Reply;
use sake::win::series::{Method, methods};
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake::win::ole32::shared::Dropped;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use crate::d2d1::object::Thing;
use sake_d2d1_core::shelf::Stored;
use sake_d2d1_core::release::{Cleanup, Droppings, Effect, Going, Lowered, Releasing, released};
use sake_save::Save;
use sake_winapi::invoke::{Invoke, Returned};
use super::Object;
use super::lookup::stranger;

/// `this` のオブジェクトの、IID `iid` に答えるポインタ (無ければ作る)。参照の数は変えない。
///
/// # 契約
/// - 拒む: オブジェクトのポインタでなければ `NotObject`、測っていない IID は `UnmeasuredInterface`
/// - 後: 答えないインターフェイスなら `None`、答えるなら面ごとに決まった一つのポインタ @test(sake::guests d2dfact::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, [u8; 16]) -> Result<Option<u32>, End>)]
pub(in crate::d2d1) fn answering(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, iid: [u8; 16]) -> Result<Option<u32>, End> {
    Ok(match asked(ctx.dll(), this, iid).map_err(|_| unsupported(api, D2d1Case::UnmeasuredInterface))? {
        Found::Refused => None,
        Found::Known(address) => Some(address),
        Found::Missing(showing) => Some(shown(ctx, showing)?),
    })
}

/// 頼まれた面のポインタを作って物に足す。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Showing) -> Result<u32, End>)]
fn shown(ctx: &mut Ctx<'_, '_, D2d1>, Showing { this, class, face }: Showing) -> Result<u32, End> {
    let address = ctx.com_object(interface(class, face))?;
    ctx.dll_mut().objects.add_face(ComObject(this), face, address).ok_or(sake::win::state("面を足す COM のオブジェクトが無い"))?;
    Ok(address)
}

impl Carry<D2d1> for Showing {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(shown(ctx, self)?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(sake::win::state("面を足す頼みは後から届かない"))
    }
}

impl Faces for D2d1 {
    fn class(&self, at: u32) -> Option<Class> {
        self.objects.kind_ref(at).map(Object::class)
    }

    fn face(&self, at: u32, face: Face) -> Option<u32> {
        self.objects.face(at, face)
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Querying)]
pub fn querying<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Querying<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Querying { objects: dll, guest: Guest::new(env, process) }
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
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Vec<Effect>) -> Result<(), End>)]
fn discard(ctx: &mut Ctx<'_, '_, D2d1>, effects: Vec<Effect>) -> Result<(), End> {
    for effect in effects {
        match effect {
            Effect::Free(face) => ctx.free_com_object(face)?,
            Effect::Return(source) => needs::return_reference(ctx, source)?,
            Effect::Vacate(block) => {
                ctx.heap_return(block, "Map の区画")?;
            }
        }
    }
    Ok(())
}

impl Carry<D2d1> for Cleanup {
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

impl Releasing for D2d1 {
    fn going(&self, at: u32) -> Option<Going> {
        let object = self.objects.kind_ref(at)?;
        Some(Going { holds: object.holds(), shares: object.shares(), outside: object.outside(), returns: object.returns(), block: object.block() })
    }

    fn lower(&mut self, at: u32) -> Option<Lowered> {
        let shelved = match self.objects.kind_ref(at) {
            Some(Object::Owned(_, Thing::Bitmap(bitmap))) => Some(bitmap.image.clone()).filter(|image| matches!(image, Stored::Shelved(_))),
            _ => None,
        };
        Some(match self.objects.release(at)? {
            Dropped::Left(left) => Lowered::Left(left),
            Dropped::Last(faces) => {
                if let Some(stored) = shelved {
                    self.shelf.leave(&stored);
                }
                Lowered::Last(faces)
            }
        })
    }

    fn shared(&self, device: u32) -> bool {
        self.objects.any(|other| other.shares() == Some(device))
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Droppings)]
pub fn droppings<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Droppings<'a> {
    let process = ctx.process();
    let (dll, _, _, env) = ctx.layers();
    Droppings { objects: dll, guest: Guest::new(env, process) }
}
