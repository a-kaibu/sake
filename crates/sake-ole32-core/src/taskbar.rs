//! タスクバーの一覧 (CLSID_TaskbarList) のオブジェクト。区画を作るのは `sake-ole32`。
//!
//! 全て Windows 実機 (guest/taskbar.golden) で測った。
//! - IUnknown・ITaskbarList・ITaskbarList2・ITaskbarList3・ITaskbarList4 は一つのポインタで、参照の数も一つ。
//! - QueryInterface・AddRef・Release・HrInit・SetProgressValue・SetProgressState は最後のエラーを変えない。
//! - HrInit は何度呼んでも S_OK。進み具合の二つの方法は、HrInit の前でも、NULL や無いウィンドウでも、済んだ量が全体の量を越えていても
//!   S_OK。進み具合を見せるのはタスクバーだけで、アプリが読み返す方法は無い。

use core::num::NonZeroU32;

use sake_num::guid;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::portable::{LargeInteger, WordOut};
use sake_winapi::args::{ComObject, Flags, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::Ole32Case;
use crate::guid::Clsid;
use crate::guid::calls::S_OK;
use crate::refs::{Released, added, released};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_IUnknown。
const IID_UNKNOWN: Clsid = guid(0x00000000_0000_0000_C000_000000000046);
/// IID_ITaskbarList。
const IID_ITASKBARLIST: Clsid = guid(0x56FDF342_FD6D_11D0_958A_006097C9A090);
/// IID_ITaskbarList2。
const IID_ITASKBARLIST2: Clsid = guid(0x602D4995_B13A_429B_A66E_1935E44F4317);
/// IID_ITaskbarList3。
const IID_ITASKBARLIST3: Clsid = guid(0xEA1AFB91_9E28_4B86_90E9_9E9F8A5EEFAF);
/// IID_ITaskbarList4。
const IID_ITASKBARLIST4: Clsid = guid(0xC43DC798_95D1_4BEA_9030_BB99E2983A1A);
/// IID_IGraphBuilder (タスクバーの一覧が答えないと測った IID)。
const IID_IGRAPHBUILDER: Clsid = guid(0x56A868A9_0AD4_11CE_B03A_0020AF0BA770);

/// タスクバーの一覧が IID `iid` に答えるか。
///
/// # 契約
/// - 拒む: 測っていない IID は `UnmeasuredTaskbarInterface`
/// - 後: IUnknown と ITaskbarList から ITaskbarList4 までは真、IGraphBuilder は偽 @test(sake::guests taskbar::the_default_host_matches_windows) @kani(ole32_taskbar_wanted)
///
/// # Errors
///
/// 上の拒むもの。
#[flux_rs::spec(fn(Clsid) -> Result<bool, Ole32Case>)]
pub const fn wanted(iid: Clsid) -> Result<bool, Ole32Case> {
    match iid {
        IID_UNKNOWN | IID_ITASKBARLIST | IID_ITASKBARLIST2 | IID_ITASKBARLIST3 | IID_ITASKBARLIST4 => Ok(true),
        IID_IGRAPHBUILDER => Ok(false),
        _ => Err(Ole32Case::UnmeasuredTaskbarInterface),
    }
}

/// 進み具合の状態 `flags` (TBPF_*) を測ったか。
///
/// # 契約
/// - 後: 0 (TBPF_NOPROGRESS) から 4 (TBPF_ERROR) までは真 @kani(ole32_taskbar_states)
#[flux_rs::spec(fn(u32) -> bool)]
const fn measured_state(flags: u32) -> bool {
    matches!(flags, 0..=4)
}

/// 生きている一覧の参照の数 (COM の区画の番地から)。
#[derive(Debug, Default, Save)]
pub struct Lists {
    held: BTreeMap<u32, NonZeroU32>,
}

impl Lists {
    /// 区画 `this` に作った一覧を、参照 1 で覚える。
    ///
    /// # 契約
    /// - 後: `this` は一覧 @test(a_list_lives_until_its_last_release)
    pub fn insert(&mut self, this: u32) {
        self.held.insert(this, NonZeroU32::MIN);
    }

    /// `this` の参照の数。
    fn refs(&self, this: u32) -> Result<NonZeroU32, Halt> {
        self.held.get(&this).copied().ok_or(Halt::Refused(Ole32Case::NotTaskbarList.into()))
    }

    /// 参照を一つ増やし、増やした後の数。
    ///
    /// # 契約
    /// - 拒む: 一覧でないポインタは `Unsupported`、数があふれれば資源の上限
    /// - 後: 一つ増えた数 @test(a_list_lives_until_its_last_release)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn retain(&mut self, this: u32) -> Result<u32, Halt> {
        let refs = added(self.refs(this)?.get()).and_then(NonZeroU32::new).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        self.held.insert(this, refs);
        Ok(refs.get())
    }

    /// 参照を一つ減らす。最後の一つなら一覧を忘れる。
    ///
    /// # 契約
    /// - 拒む: 一覧でないポインタは `Unsupported`
    /// - 後: 残りがあればその数、最後なら `None` @test(a_list_lives_until_its_last_release)
    ///
    /// # Errors
    ///
    /// 上の拒むもの。
    pub fn drop_one(&mut self, this: u32) -> Result<Option<NonZeroU32>, Halt> {
        Ok(match released(self.refs(this)?.get()) {
            Some(Released::Left(left)) => {
                self.held.insert(this, left);
                Some(left)
            }
            Some(Released::Last) | None => {
                self.held.remove(&this);
                None
            }
        })
    }
}

/// 一覧の方法が借りるもの。
pub struct Taskbar<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 生きている一覧。
    pub lists: &'a mut Lists,
}

/// `IUnknown::QueryInterface(自分, IID, 出力先)`。
///
/// # 契約
/// - 拒む: 一覧でないポインタ、測っていない IID は `Unsupported`。読めないか書けない番地は access violation
/// - 後: 答える IID なら自分を書き、参照を一つ増やして S_OK。答えない IID は NULL を書いて E_NOINTERFACE @test(sake::guests taskbar::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn query_interface(mut state: Taskbar<'_>, (this, iid, out): (ComObject, Va, WordOut)) -> Result<Answer, Halt> {
    state.lists.refs(this.0)?;
    let iid = state.guest.read::<16>(iid)?;
    let (given, answer) = if wanted(iid).map_err(|case| Halt::Refused(case.into()))? {
        state.lists.retain(this.0)?;
        (this.0, S_OK)
    } else {
        (0, E_NOINTERFACE)
    };
    state.guest.write(out.at(), &out.encoded(given))?;
    Ok(Answer::new(answer))
}

/// `IUnknown::AddRef(自分)`。
///
/// # 契約
/// - 後: [`Lists::retain`] @test(sake::guests taskbar::the_default_host_matches_windows)
///
/// # Errors
///
/// [`Lists::retain`] の拒むもの。
pub fn add_ref(state: Taskbar<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(state.lists.retain(this.0)?))
}

/// `ITaskbarList::HrInit(自分)`。
///
/// # 契約
/// - 拒む: 一覧でないポインタは `Unsupported`
/// - 後: S_OK @test(sake::guests taskbar::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn init(state: Taskbar<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.lists.refs(this.0)?;
    Ok(Answer::new(S_OK))
}

/// `ITaskbarList3::SetProgressValue(自分, ウィンドウ, 済んだ量, 全体の量)`。量は 64 ビットで、下の語が先。
///
/// # 契約
/// - 拒む: 一覧でないポインタは `Unsupported`
/// - 後: どのウィンドウと量でも S_OK @test(sake::guests taskbar::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_progress_value(state: Taskbar<'_>, (this, _, _, _): (ComObject, Hwnd, LargeInteger, LargeInteger)) -> Result<Answer, Halt> {
    state.lists.refs(this.0)?;
    Ok(Answer::new(S_OK))
}

/// `ITaskbarList3::SetProgressState(自分, ウィンドウ, 状態)`。
///
/// # 契約
/// - 拒む: 一覧でないポインタと、測っていない状態は `Unsupported`
/// - 後: どのウィンドウでも S_OK @test(sake::guests taskbar::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_progress_state(state: Taskbar<'_>, (this, _, flags): (ComObject, Hwnd, Flags)) -> Result<Answer, Halt> {
    state.lists.refs(this.0)?;
    if measured_state(flags.0) { Ok(Answer::new(S_OK)) } else { Err(Halt::Refused(Ole32Case::UnmeasuredTaskbarState.into())) }
}

/// 空いた COM の区画を返す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Free(pub u32);

impl Ask for Free {
    type Reply = ();
}

/// 区画を返した後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Freed;

/// `IUnknown::Release(自分)`。
///
/// # 契約
/// - 拒む: 一覧でないポインタは `Unsupported`
/// - 後: 参照を一つ減らした後の数。0 なら区画を返す @test(sake::guests taskbar::the_default_host_matches_windows)
pub struct Release;

impl Operation for Release {
    type Args = (ComObject,);
    type State<'a> = Taskbar<'a>;
    type Ask = Free;
    type Next = Freed;

    fn start(state: Self::State<'_>, (this,): Self::Args) -> Result<Step<Free, Freed>, Halt> {
        Ok(match state.lists.drop_one(this.0)? {
            Some(left) => Step::Done(Answer::new(left.get())),
            None => Step::Ask(Free(this.0), Freed),
        })
    }

    fn resume(_: Self::State<'_>, Freed: Freed, (): ()) -> Result<Step<Free, Freed>, Halt> {
        Ok(Step::Done(Answer::new(0)))
    }
}
