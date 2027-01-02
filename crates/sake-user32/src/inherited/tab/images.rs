//! タブの像の一覧と、像を描く呼び出し ([`super`])。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, unsupported};
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::{API, owner, state_of};
use super::super::Holder;
use crate::User;
use crate::cases::User32Case;
use crate::needs;
use crate::then::UserThen;

pub(super) const TCM_SETIMAGELIST: u32 = 0x1303;

/// comctl32 に像の大きさを問うた続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct TabImages {
    /// タブ。
    tab: Hwnd,
    /// 大きさを受けたヒープ。
    buffer: u32,
    /// 前の像の一覧。
    old: u32,
}

/// TCM_SETIMAGELIST: 像の一覧を覚えて、像の大きさを comctl32 に問う。
///
/// # 契約
/// - 拒む: 一覧を外す 0、TCM_SETITEMSIZE で高さを決めた自分で描くタブ、版 6 の自分で描かないタブなら `End`
/// - 後: 一覧を覚えて ImageList_GetIconSize を呼ぶ @test(sake::guests tabown::the_default_host_matches_windows) @test(sake::guests tabicon::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 覚えた後で止まる
pub(super) fn set(ctx: &mut Ctx<'_, '_, User>, holder: Holder, handle: u32) -> Result<Reply, End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    let tab = state_of(ctx.dll_mut(), holder)?;
    let unmeasured = tab.owner.map(owner::Owner::sized).absent(Absent::Omitted, tab.themed);
    if unmeasured || handle == 0 {
        return Err(refuse());
    }
    let old = core::mem::replace(&mut tab.images, handle);
    let buffer = ctx.heap_alloc_zeroed(8)?.ok_or(unsupported(API, User32Case::TabItemForm))?;
    let args = vec![Arg::Value(handle), Arg::Value(buffer), Arg::Value(buffer.wrapping_add(4))];
    let target = needs::api_gate(ctx, Dll::Comctl32, "ImageList_GetIconSize")?;
    let then = TabImages { tab: holder.hwnd, buffer, old };
    Ok(Reply::Call(Callback { target, args: args.into(), then: UserThen::TabImages(then).then() }))
}

/// comctl32 から戻った: 像の大きさを覚えて寸法を決め直し、前の像の一覧を答える。
///
/// # 契約
/// - 拒む: 像の一覧でないハンドル (`result` が FALSE)、大きさを読めない、タブが無ければ `End`
/// - 後: 寸法を決め直して前の像の一覧 @test(sake::guests tabown::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ヒープを返した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, TabImages, u32) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, then: TabImages, result: u32) -> Result<Reply, End> {
    let Ok([width, height]) = ctx.read_or_raise::<[u32; 2]>(Va::new(then.buffer))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    if !ctx.heap_free(then.buffer) {
        return Err(sake::win::state("像の大きさの入れ物を返せない"));
    }
    if result == 0 {
        return Err(unsupported(API, User32Case::TabItemForm));
    }
    let holder = super::super::holder(ctx.dll(), API, then.tab.0)?;
    let tab = state_of(ctx.dll_mut(), holder)?;
    tab.icon = Some((width, height));
    tab.drawn(&[]);
    if tab.owner.is_some() {
        let state = owner::owner_of(ctx, holder)?;
        owner::recompute(ctx, holder, state)?;
    }
    Ok(Reply::Return(then.old))
}
