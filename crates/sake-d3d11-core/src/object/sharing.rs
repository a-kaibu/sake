//! 共有の資源: IDXGIResource::GetSharedHandle と ID3D11Device::OpenSharedResource。NT ハンドルの共有は [`nt`]。
//!
//! 実機 (guest/d3d11handle.golden・d3d11keyed.golden、CI の Windows)。

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::handles::{Handles as Kernel, Object};
use sake_kernel32_core::sync::ShareKey;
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
use super::unknown::counting::wanted_iid;
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects};
use crate::resource::{MISC_SHARED_NT, MISC_SHARING, MISC_STRUCTURED};
use crate::sharing::{Handles, Shares};

pub mod nt;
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
    pub objects: &'a mut Objects<Kind>,
    /// 渡した共有のハンドル。
    pub shared: &'a mut Handles<Id>,
    /// NT ハンドルを作った資源。
    pub shares: &'a mut Shares<ShareKey, Id>,
    /// 呼んだプロセスのカーネルのハンドル。
    pub handles: &'a Kernel,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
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

/// 面 `this` の資源の、中身を持つ資源の番号と旗。
fn shared_of(objects: &Objects<Kind>, this: ComObject) -> Result<(Id, u32), Halt> {
    let (_, root) = found(objects, this)?;
    let misc = resource(objects, root)?.ok_or_else(|| Halt::Refused(D3d11CoreCase::NotResource.into()))?.misc;
    Ok((root, misc))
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
    let (root, misc) = shared_of(state.objects, this)?;
    if misc & MISC_SHARED_NT != 0 {
        return Ok(Answer::new(E_INVALIDARG));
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
fn refused(state: &mut Sharing<'_>, out: Va, code: u32) -> Result<Answer, Halt> {
    if out.get() != 0 {
        state.guest.write(out, &0u32.to_le_bytes())?;
    }
    Ok(Answer::new(code))
}

/// 持ち主 `owner` の装置に、資源 `root` を IID の面で開く頼み。開けなければ答え。
///
/// # 契約
/// - 拒む: 扱わない Direct3D 10 の面と読めない IID
/// - 後: 答えない IID は出力先に NULL を書いて E_NOINTERFACE @test(sake::guests d3d11handle::the_default_host_matches_windows)
fn opened(state: &mut Sharing<'_>, owner: Id, root: Id, at: Va, out: Va) -> Result<Result<Making, Answer>, Halt> {
    let found = resource(state.objects, root)?.ok_or_else(|| missing("資源でないオブジェクト"))?;
    let opened = Opened { root, dimensions: found.shape, single: found.subs() == 1, structured: found.misc & MISC_STRUCTURED != 0 };
    let name = wanted_iid(&mut state.guest, at)?;
    let shape = opened.shape();
    let Some((name, face)) = name.and_then(|name| shape.answer(name).map(|face| (name, face))) else {
        state.guest.write(out, &0u32.to_le_bytes())?;
        return Ok(Err(Answer::new(E_NOINTERFACE)));
    };
    if shape.unported(name) {
        return Err(Halt::Refused(D3d11CoreCase::Direct3d10Interface.into()));
    }
    let which = Which::New { kind: Box::new(Kind::Child(Child::Opened(opened))), parents: vec![owner], held: vec![root] };
    Ok(Ok(Making { which, face, then: None }))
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
        // NT ハンドルは、この関数では開けず、出力先にも触れない (guest/d3d11nthandle.golden の old.open)。
        if let Some(Object::Shared(_)) = state.handles.get(shared) {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        let Some(root) = state.shared.find(shared.0) else { return refused(&mut state, out, E_INVALIDARG).map(Step::Done) };
        if state.objects.get(root).is_none() {
            return refused(&mut state, out, GONE).map(Step::Done);
        }
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(S_FALSE)));
        }
        match opened(&mut state, owner, root, at, out)? {
            Ok(making) => Ok(Step::Ask(making, Opening { out: out.get() })),
            Err(answer) => Ok(Step::Done(answer)),
        }
    }

    fn resume(mut state: Sharing<'_>, next: Opening, address: u32) -> Opens {
        state.guest.write(Va::new(next.out), &address.to_le_bytes())?;
        Ok(Step::Done(Answer::new(0)))
    }
}
