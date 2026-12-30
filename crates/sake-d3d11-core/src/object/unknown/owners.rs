//! 持ち主の取り出し: IDXGIObject::GetParent、IDXGIDeviceSubObject::GetDevice、ID3D11ClassInstance::GetClassLinkage。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::Kind;
use super::super::child::Child;
use super::super::lookup::{self, missing};
use super::super::making::{Making, Which};
use super::counting::{E_NOINTERFACE, Queried, Querying, answered, hand};
use super::device::{Handed, written};
use super::{Unknown, face_of};
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::lives::{Id, Objects};

/// GetParent が答える持ち主。工場は持ち主が無い。
fn parent_of(objects: &Objects<Kind>, id: Id) -> Result<Option<Id>, Halt> {
    let object = lookup::object_of(objects, id)?;
    if matches!(object.kind, Kind::Factory { .. }) {
        return Ok(None);
    }
    let parent = match (&object.kind, object.parents()) {
        // 鎖は装置と工場の参照を持つ。
        (Kind::SwapChain(_), [_, factory, ..]) => *factory,
        (_, [parent, ..]) => *parent,
        (_, []) => return Err(missing("持ち主の無いオブジェクト")),
    };
    if matches!(lookup::object_of(objects, parent)?.kind, Kind::SwapChain(_)) {
        return Err(Halt::Refused(D3d11CoreCase::BufferParent.into()));
    }
    Ok(Some(parent))
}

/// DXGI のオブジェクトの GetParent — 持ち主の、`iid` に答える面を書く。
///
/// # 契約
/// - 拒む: 面でない、鎖の裏の面、測っていない IID、読み書きできない番地
/// - 後: アダプタと鎖は工場、装置はアダプタ、資源は装置の面。答えない IID は E_NOINTERFACE で NULL。持ち主の無い工場は、どの IID でも E_NOINTERFACE で NULL @test(sake_d3d11_core::object::unknown::tests::owners::a_factory_has_no_parent) @test(sake::guests dxgifirst::the_default_host_matches_windows) @test(sake::guests dxgimore::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub struct GetParent;

impl Operation for GetParent {
    type Args = (ComObject, Va, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Making;
    type Next = Querying;

    fn start(mut unknown: Unknown<'_>, (this, wanted, out): Self::Args) -> Queried {
        let id = face_of(unknown.objects, this.0)?;
        let Some(parent) = parent_of(unknown.objects, id)? else {
            unknown.guest.write(out, &0u32.to_le_bytes())?;
            return Ok(Step::Done(Answer::new(E_NOINTERFACE)));
        };
        hand(unknown, parent, wanted, out)
    }

    fn resume(unknown: Unknown<'_>, next: Querying, address: u32) -> Queried {
        answered(unknown, next, address)
    }
}

/// IDXGIDeviceSubObject::GetDevice — 持ち主の装置の、`iid` に答える面を書く。
///
/// # 契約
/// - 拒む: 面でない、装置の下に無いオブジェクト、測っていない IID、読み書きできない番地
/// - 後: 装置が答える面を書いて参照を一つ増やし、答えない IID は E_NOINTERFACE で NULL @test(sake_d3d11_core::object::unknown::tests::owners::a_child_answers_with_its_device) @test(sake::guests dxgimore::the_default_host_matches_windows)
pub struct GetOwner;

impl Operation for GetOwner {
    type Args = (ComObject, Va, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Making;
    type Next = Querying;

    fn start(unknown: Unknown<'_>, (this, wanted, out): Self::Args) -> Queried {
        let id = face_of(unknown.objects, this.0)?;
        let device = unknown.objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))?;
        hand(unknown, device, wanted, out)
    }

    fn resume(unknown: Unknown<'_>, next: Querying, address: u32) -> Queried {
        answered(unknown, next, address)
    }
}

/// ID3D11ClassInstance::GetClassLinkage。
///
/// # 契約
/// - 拒む: インスタンスでないか、書けない出力先
/// - 後: 作った結び付きを書き、参照を一つ増やす @test(sake_d3d11_core::object::unknown::tests::owners::only_an_instance_has_a_linkage) @test(sake::guests d3d11linkage::the_default_host_matches_windows)
pub struct GetClassLinkage;

impl Operation for GetClassLinkage {
    type Args = (ComObject, Va);
    type State<'a> = Unknown<'a>;
    type Ask = Making;
    type Next = Handed;

    fn start(unknown: Unknown<'_>, (this, out): Self::Args) -> Result<Step<Making, Handed>, Halt> {
        let id = face_of(unknown.objects, this.0)?;
        let Kind::Child(Child::Instance(linkage, _)) = &lookup::object_of(unknown.objects, id)?.kind else {
            return Err(Halt::Refused(D3d11CoreCase::ClassLinkage.into()));
        };
        Ok(Step::Ask(Making { which: Which::Known(*linkage), face: Face::Main, then: None }, Handed { out }))
    }

    fn resume(unknown: Unknown<'_>, next: Handed, address: u32) -> Result<Step<Making, Handed>, Halt> {
        written(unknown, next, address)
    }
}
