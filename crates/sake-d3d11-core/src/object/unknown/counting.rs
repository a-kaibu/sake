//! IUnknown の三つの方法。

use core::convert::Infallible;

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::super::lookup::missing;
use super::super::making::{Making, Which};
use super::super::shaping::{keyed, shape};
use crate::faces::Shape;
use super::{Unknown, face_of};
use crate::cases::D3d11CoreCase;
use crate::faces::{Face, Iid, iid};
use crate::lives::{Id, Refused};

/// E_NOINTERFACE。
pub(super) const E_NOINTERFACE: u32 = 0x8000_4002;

/// 面を書く先。
#[derive(Clone, Debug, Save)]
pub struct Querying {
    /// 出力先。
    out: Va,
}

/// 見せる参照を一つ手放して、要らなくなったものを消し、残る数を受け取る頼み。
#[derive(Debug)]
pub struct Releasing(pub Id);

impl Ask for Releasing {
    type Reply = u32;
}

/// 手放した後。
#[derive(Clone, Debug, Save)]
pub struct Released;

pub(super) type Queried = Result<Step<Making, Querying>, Halt>;

/// どの面でも同じ QueryInterface。
///
/// # 契約
/// - 拒む: 面でない、測っていない IID、読み書きできない番地
/// - 後: 答える面があれば S_OK で番地を書いて参照を一つ増やし、無ければ E_NOINTERFACE で NULL を書く。最後のエラーは変えない @test(sake_d3d11_core::object::unknown::tests::a_query_answers_with_a_face_or_null) @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests dxgifirst::the_default_host_matches_windows)
pub struct QueryInterface;

impl Operation for QueryInterface {
    type Args = (ComObject, Va, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Making;
    type Next = Querying;

    fn start(unknown: Unknown<'_>, (this, wanted, out): Self::Args) -> Queried {
        let id = face_of(unknown.objects, this.0)?;
        hand(unknown, id, wanted, out)
    }

    fn resume(unknown: Unknown<'_>, next: Querying, address: u32) -> Queried {
        answered(unknown, next, address)
    }
}

/// オブジェクト `id` の、`wanted` の IID に答える面を `out` へ書いて参照を一つ増やす。
pub(super) fn hand(mut unknown: Unknown<'_>, id: Id, wanted: Va, out: Va) -> Queried {
    let name = wanted_iid(&mut unknown.guest, wanted)?;
    let shape = shape(unknown.objects, id)?;
    let ported = ported_face(shape, name)?;
    let answer = if name == Some(Iid::DxgiKeyedMutex) { keyed(unknown.objects, id).then_some(Face::KeyedMutex) } else { ported };
    let Some(face) = answer else {
        unknown.guest.write(out, &0u32.to_le_bytes())?;
        return Ok(Step::Done(Answer::new(E_NOINTERFACE)));
    };
    Ok(Step::Ask(Making { which: Which::Known(id), face, then: None }, Querying { out }))
}

/// `wanted` の番地の IID。測っていない面の群は拒む。
pub(in crate::object) fn wanted_iid(guest: &mut Guest<'_>, wanted: Va) -> Result<Option<Iid>, Halt> {
    match iid(&guest.read::<16>(wanted)?) {
        Some(Iid::Direct3d10) => Err(Halt::Refused(D3d11CoreCase::Direct3d10Interface.into())),
        Some(Iid::Later) => Err(Halt::Refused(D3d11CoreCase::LaterInterface.into())),
        name => Ok(name),
    }
}

/// `shape` が `name` に答える面。移していない面は拒む。
pub(in crate::object) fn ported_face(shape: Shape, name: Option<Iid>) -> Result<Option<Face>, Halt> {
    if name.is_some_and(|name| shape.unported(name)) {
        return Err(Halt::Refused(D3d11CoreCase::Direct3d10Interface.into()));
    }
    Ok(name.and_then(|name| shape.answer(name)))
}

/// 面の番地を書いて S_OK。
pub(super) fn answered(mut unknown: Unknown<'_>, next: Querying, address: u32) -> Queried {
    unknown.guest.write(next.out, &address.to_le_bytes())?;
    Ok(Step::Done(Answer::new(0)))
}

/// どの面でも同じ AddRef — 増やした後の参照の数を返す。
///
/// # 契約
/// - 拒む: 面でないか、参照の数があふれる
/// - 後: 増やした後の数 @test(sake_d3d11_core::object::unknown::tests::references_are_counted) @test(sake::guests d3d11device::the_default_host_matches_windows)
pub struct AddRef;

impl Operation for AddRef {
    type Args = (ComObject,);
    type State<'a> = Unknown<'a>;
    type Ask = Infallible;
    type Next = Released;

    fn start(unknown: Unknown<'_>, (this,): Self::Args) -> Result<Step<Infallible, Released>, Halt> {
        let id = face_of(unknown.objects, this.0)?;
        let count = unknown.objects.retain(id).map_err(|why| match why {
            Refused::Full => Halt::Exhausted(kome::Resource::Objects),
            Refused::Missing | Refused::NotHeld => missing("DXGI のオブジェクトが無い"),
        })?;
        Ok(Step::Done(Answer::new(count)))
    }

    fn resume(_: Unknown<'_>, _: Released, never: Infallible) -> Result<Step<Infallible, Released>, Halt> {
        match never {}
    }
}

/// どの面でも同じ Release — 手放した後の参照の数を返す。
///
/// # 契約
/// - 拒む: 面でない
/// - 後: 減らした後の数。0 なら、内の参照が無ければオブジェクトは無い @test(sake_d3d11_core::object::unknown::tests::references_are_counted) @test(sake::guests d3d11device::the_default_host_matches_windows)
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Unknown<'a>;
    type Ask = Releasing;
    type Next = Released;

    fn start(unknown: Unknown<'_>, (this,): Self::Args) -> Result<Step<Releasing, Released>, Halt> {
        Ok(Step::Ask(Releasing(face_of(unknown.objects, this.0)?), Released))
    }

    fn resume(_: Unknown<'_>, _: Released, left: u32) -> Result<Step<Releasing, Released>, Halt> {
        Ok(Step::Done(Answer::new(left)))
    }
}
