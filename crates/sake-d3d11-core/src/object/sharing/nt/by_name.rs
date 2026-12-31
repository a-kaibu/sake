//! ID3D11Device1::OpenSharedResourceByName。

use sake_kernel32_core::sync::{ObjectName, ShareKey};
use sake_save::Save;
use sake_winapi::args::{AccessMask, ComObject};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{D3D_INVALID_CALL, named, open_key, opens_by_name};
use crate::cases::D3d11CoreCase;
use crate::lives::Id;
use crate::object::lookup::{device, missing};
use crate::object::making::Making;
use crate::object::sharing::{E_INVALIDARG, Sharing, refused};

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

