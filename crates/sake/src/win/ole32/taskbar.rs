//! タスクバーの一覧 (CLSID_TaskbarList) のオブジェクト。
//!
//! 全て Windows 実機 (guest/taskbar.golden) で測った。
//! - IUnknown・ITaskbarList・ITaskbarList2・ITaskbarList3・ITaskbarList4 は一つのポインタで、参照の数も一つ。
//! - QueryInterface・AddRef・Release・HrInit・SetProgressValue・SetProgressState は最後のエラーを変えない。
//! - HrInit は何度呼んでも S_OK。進み具合の二つの方法は、HrInit の前でも、NULL や無いウィンドウでも、済んだ量が全体の量を越えていても
//!   S_OK。進み具合を見せるのはタスクバーだけで、アプリが読み返す方法は無い。
//!
//! 他の方法は、呼ばれたら実装していない import として止まる。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::args::{ComObject, Flags, Offset};
use crate::win::cases::Ole32Case;
use crate::win::ctx::Ctx;
use crate::win::ole32::Ole32;
use crate::win::ole32::com::{Counted, IID_IUNKNOWN, Interface, S_OK, Slot, guid};
use crate::win::user32::Hwnd;

/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_ITaskbarList。
const IID_ITASKBARLIST: [u8; 16] = guid(0x56FD_F342, 0xFD6D, 0x11D0, [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90]);
/// IID_ITaskbarList2。
const IID_ITASKBARLIST2: [u8; 16] = guid(0x602D_4995, 0xB13A, 0x429B, [0xA6, 0x6E, 0x19, 0x35, 0xE4, 0x4F, 0x43, 0x17]);
/// IID_ITaskbarList3。
const IID_ITASKBARLIST3: [u8; 16] = guid(0xEA1A_FB91, 0x9E28, 0x4B86, [0x90, 0xE9, 0x9E, 0x9F, 0x8A, 0x5E, 0xEF, 0xAF]);
/// IID_ITaskbarList4。
const IID_ITASKBARLIST4: [u8; 16] = guid(0xC43D_C798, 0x95D1, 0x4BEA, [0x90, 0x30, 0xBB, 0x99, 0xE2, 0x98, 0x3A, 0x1A]);
/// IID_IGraphBuilder (タスクバーの一覧が答えないと測った IID)。
const IID_IGRAPHBUILDER: [u8; 16] = guid(0x56A8_68A9, 0x0AD4, 0x11CE, [0xB0, 0x3A, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70]);

/// 作ったタスクバーの一覧 (COM の区画の番地から、参照の数へ)。
pub type Lists = Counted<()>;

/// タスクバーの一覧が IID `iid` に答えるか。
///
/// # 契約
/// - 拒む: 測っていない IID は `UnmeasuredTaskbarInterface`
/// - 後: IUnknown と ITaskbarList から ITaskbarList4 までは真、IGraphBuilder は偽 @test(sake::guests taskbar::the_default_host_matches_windows) @kani(ole32_taskbar_wanted)
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
#[flux_rs::spec(fn([u8; 16]) -> Result<bool, Ole32Case>)]
const fn wanted(iid: [u8; 16]) -> Result<bool, Ole32Case> {
    match iid {
        IID_IUNKNOWN | IID_ITASKBARLIST | IID_ITASKBARLIST2 | IID_ITASKBARLIST3 | IID_ITASKBARLIST4 => Ok(true),
        IID_IGRAPHBUILDER => Ok(false),
        _ => Err(Ole32Case::UnmeasuredTaskbarInterface),
    }
}

/// CoCreateInstance の作り手: 新しいタスクバーの一覧の `iid` のポインタ。
///
/// # 契約
/// - 拒む: 答えない IID なら `None` で、何も作らない。測っていない IID と、作れない COM の区画なら `End`
/// - 後: 参照 1 の新しい一覧のポインタ @test(sake::guests taskbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, [u8; 16]) -> Result<Option<u32>, End>)]
pub(super) fn activate(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, iid: [u8; 16]) -> Result<Option<u32>, End> {
    if !wanted(iid).map_err(|case| unsupported(api, case))? {
        return Ok(None);
    }
    let addr = ctx.com_object(&ITASKBARLIST4)?;
    ctx.dll_mut().taskbars.get_or_insert_default().counted_insert(addr, ());
    Ok(Some(addr))
}

/// ポインタ `this` がタスクバーの一覧であることを確かめる。
///
/// # 契約
/// - 拒む: 作っていないか、参照が無くなったポインタなら `End`
/// - 後: 何も変えない @test(sake::guests taskbar::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Ole32>, &str, u32) -> Result<(), End>)]
fn check(ctx: &Ctx<'_, '_, Ole32>, api: &'static str, this: u32) -> Result<(), End> {
    ctx.dll().taskbars.as_ref().and_then(|lists| lists.counted_value(this)).ok_or(unsupported(api, Ole32Case::NotTaskbarList))
}

/// IUnknown::QueryInterface。
///
/// # 契約
/// - 拒む: タスクバーの一覧でないポインタ、測っていない IID なら `End`。読めないか書けなければ access violation
/// - 後: 答える IID なら自分のポインタを書き、参照を一つ増やして S_OK。答えない IID は NULL を書いて E_NOINTERFACE。最後のエラーは変えない @test(sake::guests taskbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn query_interface(ctx: &mut Ctx<'_, '_, Ole32>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    let this = this.0;
    const API: &str = "ITaskbarList::QueryInterface";
    check(ctx, API, this)?;
    let iid = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(iid) => iid,
        Err(reply) => return Ok(reply),
    };
    let (addr, answer) = if wanted(iid).map_err(|case| unsupported(API, case))? {
        ctx.dll_mut().taskbars.get_or_insert_default().counted_add(this)?;
        (this, S_OK)
    } else {
        (0, E_NOINTERFACE)
    };
    Ok(match ctx.write_or_raise(out, &addr.to_le_bytes())? {
        Ok(()) => Reply::Return(answer),
        Err(reply) => reply,
    })
}

/// IUnknown::AddRef。
///
/// # 契約
/// - 拒む: タスクバーの一覧でないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests taskbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数があふれて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
fn add_ref(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    let this = this.0;
    check(ctx, "ITaskbarList::AddRef", this)?;
    Ok(Reply::Return(ctx.dll_mut().taskbars.get_or_insert_default().counted_add(this)?))
}

/// IUnknown::Release。
///
/// # 契約
/// - 拒む: タスクバーの一覧でないポインタなら `End`
/// - 後: 参照を一つ減らし、減らした後の数。0 なら区画を空ける。最後のエラーは変えない @test(sake::guests taskbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一覧を忘れた後で区画を空ける途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
fn release(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    let this = this.0;
    check(ctx, "ITaskbarList::Release", this)?;
    let (refs, removed) = ctx.dll_mut().taskbars.get_or_insert_default().counted_release(this)?;
    if removed.is_some() {
        ctx.free_com_object(this)?;
    }
    Ok(Reply::Return(refs))
}

/// ITaskbarList::HrInit。
///
/// # 契約
/// - 拒む: タスクバーの一覧でないポインタなら `End`
/// - 後: S_OK。最後のエラーは変えない @test(sake::guests taskbar::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject,)) -> Result<Reply, End>)]
fn init(ctx: &mut Ctx<'_, '_, Ole32>, (this,): (ComObject,)) -> Result<Reply, End> {
    let this = this.0;
    check(ctx, "ITaskbarList::HrInit", this)?;
    Ok(Reply::Return(S_OK))
}

/// ITaskbarList3::SetProgressValue(ウィンドウ, 済んだ量, 全体の量)。量は 64 ビットで、下の語が先。
///
/// # 契約
/// - 拒む: タスクバーの一覧でないポインタなら `End`
/// - 後: どのウィンドウと量でも S_OK。最後のエラーは変えない @test(sake::guests taskbar::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Hwnd, Offset, Offset, Offset, Offset)) -> Result<Reply, End>)]
fn set_progress_value(ctx: &mut Ctx<'_, '_, Ole32>, (this, _, _, _, _, _): (ComObject, Hwnd, Offset, Offset, Offset, Offset)) -> Result<Reply, End> {
    let this = this.0;
    check(ctx, "ITaskbarList3::SetProgressValue", this)?;
    Ok(Reply::Return(S_OK))
}

/// 進み具合の状態 `flags` (TBPF_*) を測ったか。
///
/// # 契約
/// - 後: 0 (TBPF_NOPROGRESS) から 4 (TBPF_ERROR) までは真 @kani(ole32_taskbar_states)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
const fn measured_state(flags: u32) -> bool {
    matches!(flags, 0..=4)
}

/// ITaskbarList3::SetProgressState(ウィンドウ, 状態)。
///
/// # 契約
/// - 拒む: タスクバーの一覧でないポインタと、[`measured_state`] でない状態なら `End`
/// - 後: どのウィンドウでも S_OK。最後のエラーは変えない @test(sake::guests taskbar::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (ComObject, Hwnd, Flags)) -> Result<Reply, End>)]
fn set_progress_state(ctx: &mut Ctx<'_, '_, Ole32>, (this, _, flags): (ComObject, Hwnd, Flags)) -> Result<Reply, End> {
    let (this, flags) = (this.0, flags.0);
    const API: &str = "ITaskbarList3::SetProgressState";
    check(ctx, API, this)?;
    if measured_state(flags) { Ok(Reply::Return(S_OK)) } else { Err(unsupported(API, Ole32Case::UnmeasuredTaskbarState)) }
}

/// ITaskbarList4 (頭は順に IUnknown・ITaskbarList・ITaskbarList2・ITaskbarList3)。並びは shobjidl_core.h の宣言の順。
pub static ITASKBARLIST4: Interface = Interface {
    module: crate::win::api::Dll::Ole32,
    name: "ITaskbarList4",
    slots: &[
        Slot::Api(api!(Ole32, "ITaskbarList::QueryInterface", query_interface)),
        Slot::Api(api!(Ole32, "ITaskbarList::AddRef", add_ref)),
        Slot::Api(api!(Ole32, "ITaskbarList::Release", release)),
        Slot::Api(api!(Ole32, "ITaskbarList::HrInit", init)),
        Slot::Missing("ITaskbarList::AddTab"),
        Slot::Missing("ITaskbarList::DeleteTab"),
        Slot::Missing("ITaskbarList::ActivateTab"),
        Slot::Missing("ITaskbarList::SetActiveAlt"),
        Slot::Missing("ITaskbarList2::MarkFullscreenWindow"),
        Slot::Api(api!(Ole32, "ITaskbarList3::SetProgressValue", set_progress_value)),
        Slot::Api(api!(Ole32, "ITaskbarList3::SetProgressState", set_progress_state)),
        Slot::Missing("ITaskbarList3::RegisterTab"),
        Slot::Missing("ITaskbarList3::UnregisterTab"),
        Slot::Missing("ITaskbarList3::SetTabOrder"),
        Slot::Missing("ITaskbarList3::SetTabActive"),
        Slot::Missing("ITaskbarList3::ThumbBarAddButtons"),
        Slot::Missing("ITaskbarList3::ThumbBarUpdateButtons"),
        Slot::Missing("ITaskbarList3::ThumbBarSetImageList"),
        Slot::Missing("ITaskbarList3::SetOverlayIcon"),
        Slot::Missing("ITaskbarList3::SetThumbnailTooltip"),
        Slot::Missing("ITaskbarList3::SetThumbnailClip"),
        Slot::Missing("ITaskbarList4::SetTabProperties"),
    ],
};
