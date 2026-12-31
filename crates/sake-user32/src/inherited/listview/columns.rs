//! LVM_GETCOLUMNORDERARRAY。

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
