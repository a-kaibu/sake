//! 一覧の像のリスト ([`super`])。
//!
//! Windows 実機 (guest/listimages.golden) で測った決まり:
//! - LVM_SETIMAGELIST は前の像のリストを答える。小さい像のリストを与えると像の大きさを覚えて行の高さを決め直し、外しても変えない。
//! - LVS_SHAREIMAGELISTS の無い一覧は、壊すときに持っている像のリスト (小さい方と大きい方) を壊す。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, unsupported};
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_user32_core::listview::ex::{ExChange, HEADER, HEADLESS, row_for_icon};

use super::{API, state_of};
use crate::cases::User32Case;
use crate::then::UserThen;
use crate::User;

/// LVSIL_NORMAL と LVSIL_SMALL。
const NORMAL: u32 = 0;
const SMALL: u32 = 1;

/// 小さい像の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Icon {
    /// 幅。
    pub(super) width: u32,
    /// 高さ。
    pub(super) height: u32,
}

/// 一覧の像のリスト。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Images {
    /// 小さい像のリスト (0 は無い)。
    pub(super) small: u32,
    /// 大きい像のリスト (0 は無い)。
    pub(super) large: u32,
    /// 最後に与えた小さい像の大きさ。
    pub(super) icon: Option<Icon>,
    /// 壊すときに像のリストを残すか (LVS_SHAREIMAGELISTS)。
    pub(super) shared: bool,
}

/// comctl32 を呼んだ続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum ImageThen {
    /// ImageList_GetIconSize が `buffer` に大きさを書いた。前の像のリスト `old` を答える。
    Sized {
        /// 一覧。
        list: Hwnd,
        /// 与えた像のリスト。
        handle: u32,
        /// 大きさを受けたヒープ。
        buffer: u32,
        /// 前の像のリスト。
        old: u32,
    },
    /// ImageList_Destroy の後に `rest` を壊す (0 は無い)。
    Destroyed {
        /// 次に壊す像のリスト。
        rest: u32,
    },
}

/// comctl32 の `name` を `args` で呼び、`then` に続ける。
fn call(ctx: &mut Ctx<'_, '_, User>, name: &str, args: Vec<Arg>, then: ImageThen) -> Result<Reply, End> {
    let target = crate::needs::api_gate(ctx, Dll::Comctl32, name)?;
    Ok(Reply::Call(Callback { target, args, then: UserThen::ListImages(then).then() }))
}

/// LVM_SETIMAGELIST。
///
/// # 契約
/// - 拒む: 状態の像のリストと他の種類、WM_SETFONT の後の小さい像 (行の高さを測っていない)、ゲストのメモリが足りなければ `End`
/// - 後: 像のリストを覚えて前のものを答える。小さい像は大きさを comctl32 に問う @test(sake::guests listimages::the_default_host_matches_windows)
pub(super) fn set(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, kind: u32, handle: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    match kind {
        NORMAL => Ok(Reply::Return(core::mem::replace(&mut list.images.large, handle))),
        SMALL if handle == 0 => Ok(Reply::Return(core::mem::replace(&mut list.images.small, 0))),
        SMALL if list.font == 0 => {
            let old = list.images.small;
            let buffer = ctx.heap_alloc_zeroed(8)?.ok_or(unsupported(API, User32Case::ListItemForm))?;
            let args = vec![Arg::Value(handle), Arg::Value(buffer), Arg::Value(buffer.wrapping_add(4))];
            call(ctx, "ImageList_GetIconSize", args, ImageThen::Sized { list: hwnd, handle, buffer, old })
        }
        _ => Err(unsupported(API, User32Case::ListItemForm)),
    }
}

/// LVM_GETIMAGELIST。
///
/// # 契約
/// - 拒む: 状態の像のリストと他の種類なら `End`
/// - 後: 覚えた像のリスト (無ければ 0) @test(sake::guests listimages::the_default_host_matches_windows)
pub(super) fn get(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, kind: u32) -> Result<Reply, End> {
    let images = state_of(ctx.dll_mut(), hwnd)?.images;
    match kind {
        NORMAL => Ok(Reply::Return(images.large)),
        SMALL => Ok(Reply::Return(images.small)),
        _ => Err(unsupported(API, User32Case::ListItemForm)),
    }
}

/// 壊す一覧の像のリストを壊し始める。壊すものが無ければ `None`。
///
/// # 契約
/// - 拒む: comctl32 に入口が無ければ `End`
/// - 後: 残す様式でなければ小さい方、大きい方の順に ImageList_Destroy を呼ぶ @test(sake::guests listimages::the_default_host_matches_windows)
pub(super) fn destroy(ctx: &mut Ctx<'_, '_, User>, images: Images) -> Result<Option<Reply>, End> {
    if images.shared {
        return Ok(None);
    }
    let (first, rest) = if images.small == 0 { (images.large, 0) } else { (images.small, images.large) };
    if first == 0 {
        return Ok(None);
    }
    call(ctx, "ImageList_Destroy", vec![Arg::Value(first)], ImageThen::Destroyed { rest }).map(Some)
}

/// comctl32 から戻った。
///
/// # 契約
/// - 拒む: 像のリストでないハンドル (`result` が FALSE)、大きさを読めない、一覧が無ければ `End`
/// - 後: 大きさと行の高さを覚えて前の像のリストを答えるか、残りの像のリストを壊して 0 @test(sake::guests listimages::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ヒープを返した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, ImageThen, u32) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, then: ImageThen, result: u32) -> Result<Reply, End> {
    match then {
        ImageThen::Sized { list, handle, buffer, old } => {
            let Ok([width, height]) = ctx.read_or_raise::<[u32; 2]>(Va::new(buffer))? else {
                return Err(unsupported(API, User32Case::UnreadableWritableMemory));
            };
            if !ctx.heap_free(buffer) {
                return Err(sake::win::state("像の大きさの入れ物を返せない"));
            }
            if result == 0 {
                return Err(unsupported(API, User32Case::ListItemForm));
            }
            let state = state_of(ctx.dll_mut(), list)?;
            state.images.small = handle;
            state.images.icon = Some(Icon { width, height });
            state.line = row_for_icon(height).0;
            Ok(Reply::Return(old))
        }
        ImageThen::Destroyed { rest: 0 } => Ok(Reply::Return(0)),
        ImageThen::Destroyed { rest } => call(ctx, "ImageList_Destroy", vec![Arg::Value(rest)], ImageThen::Destroyed { rest: 0 }),
    }
}

/// LVM_SETEXTENDEDLISTVIEWSTYLE: 前の様式を答える。
///
/// # 契約
/// - 拒む: 動きを測っていない旗が立つか、見出しのある一覧の WM_SETFONT の後か、見出しの無い一覧の既定のフォントなら `End`
/// - 後: [`ExChange::applied`] の様式を覚え、見出し (無い一覧は空き) を置く @test(sake::guests listimages::the_default_host_matches_windows) @test(sake::guests dlglist::the_default_host_matches_windows)
pub(super) fn set_extended(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, change: ExChange) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let old = list.extended;
    let new = change.applied(old);
    // 見出しの高さは既定のフォントで、見出しの無い一覧の空きはダイアログのフォントで測った (guest/listimages.golden・dlglist.golden)。
    if !new.measured() || (list.font != 0) != list.headless {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    list.extended = new;
    list.header = if list.headless { HEADLESS.0 } else { HEADER.0 };
    Ok(Reply::Return(old.flags))
}

/// 一覧の像の幅 (像が無ければ 0)。
pub(super) fn width(images: Images) -> u32 {
    images.icon.map(|icon| icon.width).absent(Absent::Unset, 0)
}
