//! 文脈の内容を変える命令を出す方法 (描画・計算・塗りつぶし・写し)。引数を表とゲストのメモリで確かめて命令にし、殻に出してもらう。
//!
//! 今の状態の D3D のものでない文脈に出した命令は捨てる ([`lookup::detached`])。

use sake_winapi::step::Halt;

use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects};
use crate::object::Kind;
use crate::object::child::Child;
use crate::object::lookup::{self, missing};
use crate::object::parts::{Resource, View};
use crate::object::resources::{found, root_of};
use crate::view::Role;

/// 引数の型 `args` の方法を、関数 `body` の操作にする。
macro_rules! issuing {
    ($($(#[$doc:meta])* $name:ident($args:ty) = $body:expr;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Binding<'a>;
            type Ask = Rebinding;
            type Next = Dropped;

            fn start(binding: Binding<'_>, args: Self::Args) -> Told {
                $body(binding, args)
            }

            fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Told {
                told()
            }
        }
    )*};
}

mod clears;
mod copies;
mod draws;
mod reading;
pub use clears::{ClearDepthStencilView, ClearRenderTargetView, ClearUnorderedAccessViewFloat, ClearUnorderedAccessViewUint, ClearView};
pub use copies::{CopyResource, CopySubresourceRegion, CopySubresourceRegion1, GenerateMips, ResolveSubresource, UpdateSubresource, UpdateSubresource1};
pub use draws::{CopyStructureCount, Dispatch, DispatchIndirect, Draw, DrawIndexed, DrawIndexedInstanced, DrawIndexedInstancedIndirect, DrawInstanced, DrawInstancedIndirect};
pub use reading::{Rows, gather, read_box};

/// 文脈 `this`。命令を捨てる文脈なら `None`。
fn live(objects: &Objects<Kind>, this: u32) -> Result<Option<Id>, Halt> {
    let context = lookup::context(objects, this)?;
    Ok(if lookup::detached(objects, context)? { None } else { Some(context) })
}

/// 中身を持つ資源の番号 `id` の状態。
pub(super) fn held(objects: &Objects<Kind>, id: Id) -> Result<&Resource, Halt> {
    let root = root_of(&lookup::object_of(objects, id)?.kind, id);
    let Kind::Child(Child::Resource(resource)) = &lookup::object_of(objects, root)?.kind else {
        return Err(missing("資源でないオブジェクト"));
    };
    Ok(resource)
}

/// 面 `this` の資源の番号と、中身の持ち主の状態。
pub(super) fn resource(objects: &Objects<Kind>, this: u32) -> Result<(Id, &Resource), Halt> {
    let (id, root) = found(objects, sake_winapi::args::ComObject(this))?;
    let Kind::Child(Child::Resource(resource)) = &lookup::object_of(objects, root)?.kind else {
        return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
    };
    Ok((id, resource))
}

/// 面 `this` の、どの種類でもよい見え方。
fn any_view(objects: &Objects<Kind>, this: u32) -> Result<(Id, &View), Halt> {
    let id = objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let Kind::Child(Child::View(view)) = &lookup::object_of(objects, id)?.kind else {
        return Err(Halt::Refused(D3d11CoreCase::NotView.into()));
    };
    Ok((id, view))
}

/// 面 `this` の、種類 `role` の見え方。
fn view_as(objects: &Objects<Kind>, this: u32, role: Role) -> Result<(Id, &View), Halt> {
    let (id, view) = any_view(objects, this)?;
    if view.role == role { Ok((id, view)) } else { Err(Halt::Refused(D3d11CoreCase::NotView.into())) }
}
