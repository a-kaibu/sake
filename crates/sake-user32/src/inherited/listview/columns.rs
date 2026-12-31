//! LVM_GETCOLUMNORDERARRAY と LVM_SETCOLUMNORDERARRAY。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{TRUE, unsupported};
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;

use super::{API, state::state_of};
use crate::User;
use crate::cases::User32Case;

/// 列の数が `count` なら、表示の順の列の番号を `into` に書いて TRUE。数が違えば何も書かず FALSE (guest/listorder.golden)。
pub(super) fn order_array(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, count: u32, into: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let order = list.order.columns();
    if u32::try_from(order.len()) != Ok(count) || order.is_empty() {
        return Ok(Reply::Return(0));
    }
    let bytes: Vec<u8> = order.iter().flat_map(|column| column.to_le_bytes()).collect();
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(into), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    Ok(Reply::Return(TRUE))
}

/// 列の数が `count` なら、`from` の列の番号を左からの順にして TRUE。数が違えば何も変えず FALSE (guest/listorder.golden)。
pub(super) fn set_order_array(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, count: u32, from: u32) -> Result<Reply, End> {
    let len = state_of(ctx.dll_mut(), hwnd)?.order.columns().len();
    if u32::try_from(len) != Ok(count) || len == 0 {
        return Ok(Reply::Return(0));
    }
    let mut wanted = Vec::with_capacity(len);
    let mut at = from;
    for _ in 0..len {
        match ctx.read_or_raise::<u32>(Va::new(at))? {
            Ok(column) => wanted.push(column),
            Err(reply) => return Ok(reply),
        }
        at = at.wrapping_add(4);
    }
    // 並べ替えでない並びを置いた答えは一通りに決まるまで測っていない。
    let set = state_of(ctx.dll_mut(), hwnd)?.order.set(&wanted).ok_or(unsupported(API, User32Case::ListItemForm))?;
    Ok(Reply::Return(u32::from(set)))
}
