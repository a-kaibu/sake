//! 見え方の見る資源を渡す方法。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::super::Kind;
use super::super::child::Child;
use super::super::creating::{Created, Creating, Placed, placed, placing};
use super::super::lookup::{missing, object_of};
use super::super::making::{Making, Which};
use crate::cases::D3d11CoreCase;
use crate::faces::{Face, Iid};
use crate::lives::{Id, Objects};

/// 見え方 `this` の見る資源。
fn seen(objects: &Objects<Kind>, this: ComObject) -> Result<Id, Halt> {
    let id = objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let Kind::Child(Child::View(view)) = &object_of(objects, id)?.kind else {
        return Err(Halt::Refused(D3d11CoreCase::NotView.into()));
    };
    Ok(view.resource)
}

/// ID3D11View::GetResource。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先
/// - 後: 見る資源の主な面を書き、参照を一つ増やす @test(sake_d3d11_core::object::viewing::tests::a_view_hands_out_what_it_sees) @test(sake::guests d3d11make::the_default_host_matches_windows)
pub struct GetResource;

impl Operation for GetResource {
    type Args = (ComObject, Va);
    type State<'a> = Creating<'a>;
    type Ask = Making;
    type Next = Placed;

    fn start(creating: Creating<'_>, (this, out): Self::Args) -> Created {
        let resource = seen(creating.objects, this)?;
        Ok(Step::Ask(Making { which: Which::Known(resource), face: Face::Main, then: None }, placing(out)))
    }

    fn resume(creating: Creating<'_>, next: Placed, address: u32) -> Created {
        placed(creating, next, address)
    }
}

/// ID3D10View::GetResource。
///
/// # 契約
/// - 拒む: 見え方でないか、書けない出力先
/// - 後: 見る資源の D3D10 の面を書き、参照を一つ増やす @test(sake_d3d11_core::object::viewing::tests::a_view_hands_out_what_it_sees) @test(sake::guests d3d10view::the_default_host_matches_windows)
pub struct GetResource10;

impl Operation for GetResource10 {
    type Args = (ComObject, Va);
    type State<'a> = Creating<'a>;
    type Ask = Making;
    type Next = Placed;

    fn start(creating: Creating<'_>, (this, out): Self::Args) -> Created {
        let resource = seen(creating.objects, this)?;
        let shape = object_of(creating.objects, resource)?.kind.shape(false);
        let face = shape.answer(Iid::Resource10).ok_or_else(|| missing("D3D10 の面の無い資源の見え方"))?;
        Ok(Step::Ask(Making { which: Which::Known(resource), face, then: None }, placing(out)))
    }

    fn resume(creating: Creating<'_>, next: Placed, address: u32) -> Created {
        placed(creating, next, address)
    }
}
