//! NT ハンドルの共有: IDXGIResource1::CreateSharedHandle と ID3D11Device1::OpenSharedResource1・OpenSharedResourceByName。
//!
//! 実機 (guest/d3d11nthandle.golden、CI の Windows)。ハンドルと名前はカーネルの物で、表は kernel32 のもの。頼みで借りる。

use sake_kernel32_core::handles::{Handle, Object, SharedRef};
use sake_kernel32_core::sync::named::{Name, NameAt, read_name};
use sake_kernel32_core::sync::shares::{Publication, Published};
use sake_kernel32_core::sync::{ObjectName, ShareKey};
use sake_save::Save;
use sake_winapi::args::{AccessMask, ComObject};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{E_INVALIDARG, Sharing, opened, refused, resource};
use crate::cases::D3d11CoreCase;
use crate::lives::Id;
use crate::object::lookup::{device, missing};
use crate::object::making::Making;
use crate::object::resources::found;
use crate::resource::MISC_SHARED_NT;

/// DXGI_ERROR_INVALID_CALL。
const INVALID_CALL: u32 = 0x887A_0001;
/// DXGI_ERROR_NAME_ALREADY_EXISTS。
const NAME_EXISTS: u32 = 0x887A_002C;
/// E_ACCESSDENIED。
const DENIED: u32 = 0x8007_0005;
/// D3DERR_INVALIDCALL。
const D3D_INVALID_CALL: u32 = 0x8876_086A;
/// S_FALSE。
const S_FALSE: u32 = 1;

/// DXGI_SHARED_RESOURCE_READ (GENERIC_READ)。
const READ: u32 = 0x8000_0000;
/// DXGI_SHARED_RESOURCE_WRITE。
const WRITE: u32 = 1;
/// GENERIC_WRITE。
const GENERIC_WRITE: u32 = 0x4000_0000;
/// GENERIC_ALL。
const GENERIC_ALL: u32 = 0x1000_0000;

/// 権利 `access` のハンドルから開けるか。
///
/// # 契約
/// - 拒む: 測っていない権利の組は `None`
/// - 後: GENERIC_READ・GENERIC_WRITE・GENERIC_ALL だけが開ける @test(tests::handle_rights_follow_the_measured_table)
#[must_use]
pub const fn opens_by_handle(access: u32) -> Option<bool> {
    match access {
        0 | WRITE | 0x10 => Some(false),
        READ | GENERIC_WRITE | GENERIC_ALL => Some(true),
        x if x == READ | WRITE => Some(true),
        _ => None,
    }
}

/// 名前で開くときに求める権利 `access` が通るか。
///
/// # 契約
/// - 拒む: 測っていない権利の組は `None`
/// - 後: 読みか総称の全てを含む組だけが通る @test(tests::handle_rights_follow_the_measured_table)
#[must_use]
pub const fn opens_by_name(access: u32) -> Option<bool> {
    if access == READ || access == READ | WRITE || access == GENERIC_ALL || access == READ | GENERIC_WRITE {
        Some(true)
    } else if access == 0 || access == WRITE || access == 0x10 || access == READ | 0x10 {
        Some(false)
    } else {
        None
    }
}

/// ハンドルを作る頼み。名前の表とハンドルの表に入れる。
#[derive(Debug)]
pub struct Publishing(pub Publication);

impl Ask for Publishing {
    type Reply = Published;
}

/// 作ったハンドルを書く続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Publish {
    root: Id,
    out: u32,
}

/// 名前の引数を読み、名前の無いものは `None`、答える名前の誤りは `Err`。
fn named(state: &mut Sharing<'_>, name: Va) -> Result<Result<Option<ObjectName>, u32>, Halt> {
    if name.get() == 0 {
        return Ok(Ok(None));
    }
    let code_page = state.code_page;
    Ok(match read_name(state.guest.reborrow(), NameAt::Wide(name), code_page)? {
        Name::Null | Name::Empty => Ok(None),
        Name::Text(name) => Ok(Some(name)),
        // 名前の中の印の他のバックスラッシュは、同じ名前があると答える。
        Name::Refused(WinError::PATH_NOT_FOUND) => Err(NAME_EXISTS),
        Name::Refused(_) => return Err(Halt::Refused(D3d11CoreCase::SharedName.into())),
    })
}

/// SECURITY_ATTRIBUTES の継承の印。
fn inherits(state: &mut Sharing<'_>, attributes: Va) -> Result<bool, Halt> {
    if attributes.get() == 0 {
        return Ok(false);
    }
    let [_, descriptor, inherit] = state.guest.words::<3>(attributes)?;
    if descriptor != 0 {
        return Err(Halt::Refused(D3d11CoreCase::SharedSecurity.into()));
    }
    Ok(inherit != 0)
}

/// IDXGIResource1::CreateSharedHandle。
///
/// # 契約
/// - 拒む: 資源でないか、記述子のある属性か、測っていない形の名前か、書けない出力先
/// - 後: 出力先が NULL なら DXGI_ERROR_INVALID_CALL。NT ハンドルの旗の無い資源は E_INVALIDARG で NULL。同じ名前の物があれば DXGI_ERROR_NAME_ALREADY_EXISTS で NULL。他は新しいハンドルを書いて S_OK @test(sake::guests d3d11nthandle::the_default_host_matches_windows)
pub struct CreateSharedHandle;

impl Operation for CreateSharedHandle {
    type Args = (ComObject, Va, AccessMask, Va, Va);
    type State<'a> = Sharing<'a>;
    type Ask = Publishing;
    type Next = Publish;

    fn start(mut state: Sharing<'_>, (this, attributes, AccessMask(access), name, out): Self::Args) -> Result<Step<Publishing, Publish>, Halt> {
        let (_, root) = found(state.objects, this)?;
        let misc = resource(state.objects, root)?.ok_or_else(|| Halt::Refused(D3d11CoreCase::NotResource.into()))?.misc;
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALID_CALL)));
        }
        let answer = if misc & MISC_SHARED_NT == 0 {
            E_INVALIDARG
        } else {
            match named(&mut state, name)? {
                Ok(name) => {
                    let inherited = inherits(&mut state, attributes)?;
                    return Ok(Step::Ask(Publishing(Publication { name, access, inherited }), Publish { root, out: out.get() }));
                }
                Err(answer) => answer,
            }
        };
        state.guest.write(out, &0u32.to_le_bytes())?;
        Ok(Step::Done(Answer::new(answer)))
    }

    fn resume(mut state: Sharing<'_>, next: Publish, made: Published) -> Result<Step<Publishing, Publish>, Halt> {
        let (handle, answer) = match made {
            Published::Made(handle, key) => {
                state.objects.hold(next.root).map_err(|_| missing("共有する資源の参照"))?;
                state.shares.add(key, next.root);
                (handle.0, 0)
            }
            Published::Exists => (0, NAME_EXISTS),
            Published::Exhausted => return Err(Halt::Exhausted(kome::Resource::HostMemory)),
        };
        state.guest.write(Va::new(next.out), &handle.to_le_bytes())?;
        Ok(Step::Done(Answer::new(answer)))
    }
}

/// 資源の面の番地を書く続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Written {
    out: u32,
}

/// 鍵 `key` の資源を装置 `owner` に開く。
fn open_key(state: &mut Sharing<'_>, owner: Id, key: ShareKey, at: Va, out: Va) -> Result<Result<Making, Answer>, Halt> {
    let root = state.shares.find(key).ok_or_else(|| missing("鍵の資源が無い"))?;
    opened(state, owner, root, at, out)
}

/// ID3D11Device1::OpenSharedResource1。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない権利か IID か、書けない出力先
/// - 後: NT ハンドルでない値は E_INVALIDARG で NULL、読めない権利のハンドルは E_ACCESSDENIED で NULL。出力先が NULL なら S_FALSE。他は中身を分け合う新しい資源 @test(sake::guests d3d11nthandle::the_default_host_matches_windows)
pub struct OpenSharedResource1;

impl Operation for OpenSharedResource1 {
    type Args = (ComObject, sake_winapi::args::Handle, Va, Va);
    type State<'a> = Sharing<'a>;
    type Ask = Making;
    type Next = Written;

    fn start(mut state: Sharing<'_>, (this, shared, at, out): Self::Args) -> Result<Step<Making, Written>, Halt> {
        let (owner, _) = device(state.objects, this.0)?;
        let Some(Object::Shared(SharedRef { key, access })) = state.handles.get(Handle(shared.0)) else { return refused(&mut state, out, E_INVALIDARG).map(Step::Done) };
        let allowed = opens_by_handle(access).ok_or_else(|| Halt::Refused(D3d11CoreCase::SharedAccess.into()))?;
        if !allowed {
            return refused(&mut state, out, DENIED).map(Step::Done);
        }
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(S_FALSE)));
        }
        Ok(match open_key(&mut state, owner, key, at, out)? {
            Ok(making) => Step::Ask(making, Written { out: out.get() }),
            Err(answer) => Step::Done(answer),
        })
    }

    fn resume(mut state: Sharing<'_>, next: Written, address: u32) -> Result<Step<Making, Written>, Halt> {
        state.guest.write(Va::new(next.out), &address.to_le_bytes())?;
        Ok(Step::Done(Answer::new(0)))
    }
}

/// 名前で開く頼み。
#[derive(Debug)]
pub enum Naming {
    /// 名前の共有の資源を探す。
    Find(ObjectName),
    /// 面を見せる。
    Show(Making),
}

/// [`Naming`] の答え。
#[derive(Debug)]
pub enum Named {
    /// 見つけた鍵。
    Key(Option<ShareKey>),
    /// 面の番地。
    Face(u32),
}

impl Ask for Naming {
    type Reply = Named;
}

/// 名前で開く続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Finding {
    /// 名前を探した後。
    Found {
        /// 装置。
        owner: Id,
        /// 求めた権利。
        access: u32,
        /// IID の番地。
        at: u32,
        /// 出力先。
        out: u32,
    },
    /// 面を見せた後。
    Shown {
        /// 出力先。
        out: u32,
    },
}

/// ID3D11Device1::OpenSharedResourceByName。
///
/// # 契約
/// - 拒む: 装置でないか、測っていない権利か形の名前か IID か、書けない出力先
/// - 後: 出力先か名前が NULL なら E_INVALIDARG。名前の資源が無ければ E_INVALIDARG、読みを含まない権利は D3DERR_INVALIDCALL で NULL。他は中身を分け合う新しい資源 @test(sake::guests d3d11nthandle::the_default_host_matches_windows)
pub struct OpenSharedResourceByName;

impl Operation for OpenSharedResourceByName {
    type Args = (ComObject, Va, AccessMask, Va, Va);
    type State<'a> = Sharing<'a>;
    type Ask = Naming;
    type Next = Finding;

    fn start(mut state: Sharing<'_>, (this, name, AccessMask(access), at, out): Self::Args) -> Result<Step<Naming, Finding>, Halt> {
        let (owner, _) = device(state.objects, this.0)?;
        if out.get() == 0 || name.get() == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        Ok(match named(&mut state, name)? {
            Ok(Some(name)) => Step::Ask(Naming::Find(name), Finding::Found { owner, access, at: at.get(), out: out.get() }),
            Ok(None) => Step::Done(refused(&mut state, out, E_INVALIDARG)?),
            Err(_) => return Err(Halt::Refused(D3d11CoreCase::SharedName.into())),
        })
    }

    fn resume(mut state: Sharing<'_>, next: Finding, told: Named) -> Result<Step<Naming, Finding>, Halt> {
        match (next, told) {
            (Finding::Found { owner, access, at, out }, Named::Key(key)) => {
                let out = Va::new(out);
                let allowed = opens_by_name(access);
                let Some(key) = key else {
                    // 無い名前に通らない権利を求めたときの順は測っていない。
                    if allowed != Some(true) {
                        return Err(Halt::Refused(D3d11CoreCase::SharedAccess.into()));
                    }
                    return refused(&mut state, out, E_INVALIDARG).map(Step::Done);
                };
                if !allowed.ok_or_else(|| Halt::Refused(D3d11CoreCase::SharedAccess.into()))? {
                    return refused(&mut state, out, D3D_INVALID_CALL).map(Step::Done);
                }
                Ok(match open_key(&mut state, owner, key, Va::new(at), out)? {
                    Ok(making) => Step::Ask(Naming::Show(making), Finding::Shown { out: out.get() }),
                    Err(answer) => Step::Done(answer),
                })
            }
            (Finding::Shown { out }, Named::Face(address)) => {
                state.guest.write(Va::new(out), &address.to_le_bytes())?;
                Ok(Step::Done(Answer::new(0)))
            }
            (Finding::Found { .. }, Named::Face(_)) | (Finding::Shown { .. }, Named::Key(_)) => Err(missing("名前で開く続きと答えが違う")),
        }
    }
}

#[cfg(test)]
mod tests;
