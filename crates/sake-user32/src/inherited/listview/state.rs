//! 一覧の状態 ([`sake_user32_core::listview::state`]) を取り出す。

use sake_geom::Size;
use sake::win::ctx::Ctx;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake_user32_core::listview::state::ListView;

use super::API;
use crate::User;
use crate::cases::User32Case;
use crate::inherited::Inherited;

/// 一覧 `hwnd` の状態。
pub(super) fn state_of(user: &mut User, hwnd: Hwnd) -> Result<&mut ListView, End> {
    match user.inherited.get_mut(&hwnd) {
        Some(Inherited::List(list)) => Ok(list),
        Some(Inherited::Tab(_) | Inherited::Combo(_) | Inherited::Wide) | None => Err(unsupported(API, User32Case::DerivedControlState)),
    }
}

/// 一覧のクライアントの大きさと状態。
pub(super) fn sized_list<'a>(ctx: &'a mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(Size<u32>, &'a mut ListView), End> {
    let (width, height) = ctx.dll().window(hwnd.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client().size();
    Ok((Size { width, height }, state_of(ctx.dll_mut(), hwnd)?))
}

/// 一覧の項目の数。
pub(super) fn count(list: &ListView) -> Result<u32, End> {
    list.count().ok_or(sake::win::state("一覧の項目の数が 32 ビットを超えた"))
}
