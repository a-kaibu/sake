//! LVM_SORTITEMS。比べる関数をゲストで呼んで並べ替える。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::listview::sort::{Pending, Sorting, reorder};
use sake::win::callback::{Arg, Callback};

use super::{API, state::state_of};
use crate::cases::User32Case;
use crate::then::UserThen;
use crate::User;

/// 番地 `compare` の関数に `value` を渡して項目を比べる並べ替えを始める。
pub(super) fn start(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, value: u32, compare: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    // 比べる関数の中から同じ一覧を並べる答えは測っていない。
    if list.sorting.is_some() {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let count = u32::try_from(list.rows.len()).map_err(|_| sake::win::state("項目の数が 32 ビットを超えた"))?;
    advance(ctx, hwnd, Box::new(Pending { compare, value, sorting: Sorting::new(count) }))
}

/// 比べる関数の戻り `result`。
pub(crate) fn compared(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, result: u32) -> Result<Reply, End> {
    let mut pending = state_of(ctx.dll_mut(), hwnd)?.sorting.take().ok_or(sake::win::state("並べ替えの途中でない"))?;
    pending.sorting.answer(result.cast_signed());
    advance(ctx, hwnd, pending)
}

/// 次の組を比べさせるか、並べ終えて TRUE。
fn advance(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, mut pending: Box<Pending>) -> Result<Reply, End> {
    // 比べる関数が項目を足すか消した並べ替えは測っていない。
    let changed = || unsupported(API, User32Case::ListItemForm);
    let pair = pending.sorting.pair();
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.rows.len() != pending.sorting.order().len() {
        return Err(changed());
    }
    let Some((front, back)) = pair else {
        reorder(&mut list.rows, &mut list.mark, pending.sorting.order()).ok_or_else(changed)?;
        return Ok(Reply::Return(TRUE));
    };
    let first = list.row(front).ok_or_else(changed)?.param;
    let second = list.row(back).ok_or_else(changed)?.param;
    let args = [first, second, pending.value].map(Arg::Value).to_vec();
    let target = pending.compare;
    list.sorting = Some(pending);
    Ok(Reply::Call(Callback { target, args: args.into(), then: UserThen::ListSort(hwnd).then() }))
}
