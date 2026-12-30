//! 共有の資源: IDXGIResource::GetSharedHandle と ID3D11Device::OpenSharedResource。
//!
//! 実機 (guest/d3d11handle.golden・d3d11keyed.golden、CI の Windows)。

use sake_save::Save;
use sake_winapi::args::{ComObject, Handle};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Kind;
use super::child::Child;
use super::lookup::{device, missing, object_of};
use super::making::{Making, Which};
use super::parts::{Opened, Resource};
use super::resources::found;
use crate::cases::D3d11CoreCase;
use crate::faces::{Iid, iid};
use crate::lives::{Id, Objects};
use crate::resource::{MISC_SHARED_NT, MISC_SHARING, MISC_STRUCTURED};
use crate::sharing::Handles;

#[cfg(test)]
mod tests;

/// 手放された資源のハンドルを開いた答え (guest/d3d11handle.golden の all.gone)。
const GONE: u32 = 0x8876_0873;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// S_FALSE。
const S_FALSE: u32 = 1;

/// 共有の資源の方法の、オブジェクトの表と渡したハンドルとゲストのメモリ。
pub struct Sharing<'a> {
    /// オブジェクトの表。
    pub objects: &'a Objects<Kind>,
    /// 渡した共有のハンドル。
    pub shared: &'a mut Handles<Id>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 番号 `root` の、中身を持つ資源。
fn resource(objects: &Objects<Kind>, root: Id) -> Result<Option<&Resource>, Halt> {
    Ok(match &object_of(objects, root)?.kind {
        Kind::Child(Child::Resource(resource)) => Some(resource),
        Kind::Child(_) | Kind::Factory { .. } | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain(_) | Kind::Device(_) => None,
    })
}

/// IDXGIResource::GetSharedHandle。
///
/// # 契約
/// - 拒む: 資源でないか、測っていない共有の旗か、書けない出力先
/// - 後: 共有の旗の無い資源は NULL を書いて S_OK。他は資源ごとに一つのハンドル (開いた資源は元の資源のもの) @test(sake_d3d11_core::object::sharing::tests::a_shared_resource_keeps_one_handle) @test(sake::guests d3d11handle::the_default_host_matches_windows) @test(sake::guests d3d11keyed::the_default_host_matches_windows)
///
/// # Errors
///
/// 資源でないか書けなければ `Halt`。
pub fn get_shared_handle(mut state: Sharing<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let (_, root) = found(state.objects, this)?;
    let misc = resource(state.objects, root)?.ok_or_else(|| Halt::Refused(D3d11CoreCase::NotResource.into()))?.misc;
    if misc & MISC_SHARED_NT != 0 {
        return Err(Halt::Refused(D3d11CoreCase::SharedKind.into()));
    }
    let handle = if misc & MISC_SHARING == 0 { 0 } else { state.shared.give(root).ok_or_else(|| missing("共有のハンドルが尽きた"))? };
    state.guest.write(out, &handle.to_le_bytes())?;
    Ok(Answer::new(0))
}

/// 開いた資源の面の番地を書く続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Opening {
    out: u32,
}

/// 一歩。
type Opens = Result<Step<Making, Opening>, Halt>;

/// 出力先があれば NULL を書いて `code`。
fn refused(mut state: Sharing<'_>, out: Va, code: u32) -> Opens {
    if out.get() != 0 {
        state.guest.write(out, &0u32.to_le_bytes())?;
    }
    Ok(Step::Done(Answer::new(code)))
}

/// 答える IID の名前。
fn wanted(guest: &mut Guest<'_>, at: Va) -> Result<Option<Iid>, Halt> {
    match iid(&guest.read::<16>(at)?) {
        Some(Iid::Direct3d10) => Err(Halt::Refused(D3d11CoreCase::Direct3d10Interface.into())),
        Some(Iid::Later) => Err(Halt::Refused(D3d11CoreCase::LaterInterface.into())),
        name => Ok(name),
    }
}

/// ID3D11Device::OpenSharedResource。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない IID か、書けない出力先
/// - 後: 渡したことのないハンドルは E_INVALIDARG、手放された資源のハンドルは 0x88760873 で、出力先があれば NULL を書く。出力先が NULL なら S_FALSE。答えない IID は E_NOINTERFACE で NULL。他は中身を分け合う新しい資源 @test(sake_d3d11_core::object::sharing::tests::an_unknown_handle_opens_nothing) @test(sake::guests d3d11handle::the_default_host_matches_windows)
pub struct OpenSharedResource;

impl Operation for OpenSharedResource {
    type Args = (ComObject, Handle, Va, Va);
    type State<'a> = Sharing<'a>;
    type Ask = Making;
    type Next = Opening;

    fn start(mut state: Sharing<'_>, (this, shared, at, out): Self::Args) -> Opens {
        let (owner, _) = device(state.objects, this.0)?;
        let Some(root) = state.shared.find(shared.0) else { return refused(state, out, E_INVALIDARG) };
        if state.objects.get(root).is_none() {
            return refused(state, out, GONE);
        }
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(S_FALSE)));
        }
        let found = resource(state.objects, root)?.ok_or_else(|| missing("資源でないオブジェクト"))?;
        let opened = Opened { root, dimensions: found.shape, single: found.subs() == 1, structured: found.misc & MISC_STRUCTURED != 0 };
        let name = wanted(&mut state.guest, at)?;
        let shape = opened.shape();
        let Some((name, face)) = name.and_then(|name| shape.answer(name).map(|face| (name, face))) else { return refused(state, out, E_NOINTERFACE) };
        if shape.unported(name) {
            return Err(Halt::Refused(D3d11CoreCase::Direct3d10Interface.into()));
        }
        let which = Which::New { kind: Box::new(Kind::Child(Child::Opened(opened))), parents: vec![owner], held: vec![root] };
        Ok(Step::Ask(Making { which, face, then: None }, Opening { out: out.get() }))
    }

    fn resume(mut state: Sharing<'_>, next: Opening, address: u32) -> Opens {
        state.guest.write(Va::new(next.out), &address.to_le_bytes())?;
        Ok(Step::Done(Answer::new(0)))
    }
}
