//! 一覧の像のリストの、comctl32 の呼び出し ([`sake_user32_core::listview::images`])。

use super::view::measure;
use sake_user32_core::listview::scroll::RowHeight;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Dll, unsupported};
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake_save::Save;
use sake_user32_core::listview::ex::ExChange;
use sake_user32_core::listview::images::{self, Given, Icon, Images, Set, Styled};

use super::{API, state_of};
use crate::cases::User32Case;
use crate::then::UserThen;
use crate::User;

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
    Ok(Reply::Call(Callback { target, args: args.into(), then: UserThen::ListImages(then).then() }))
}

/// LVM_SETIMAGELIST。
///
/// # 契約
/// - 拒む: [`images::set_list`] の拒むもの、ゲストのメモリが足りなければ `End`
/// - 後: 像のリストを覚えて前のものを答える。小さい像は大きさを comctl32 に問う @test(sake::guests listimages::the_default_host_matches_windows)
pub(super) fn set(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, kind: u32, handle: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    match images::set_list(&mut list.images, Given { kind, handle }).map_err(|case| unsupported(API, case))? {
        Set::Answer(old) => Ok(Reply::Return(old)),
        Set::Measure { old } => {
            let buffer = ctx.heap_alloc_zeroed(8)?.ok_or(unsupported(API, User32Case::ListItemForm))?;
            let args = vec![Arg::Value(handle), Arg::Value(buffer), Arg::Value(buffer.wrapping_add(4))];
            call(ctx, "ImageList_GetIconSize", args, ImageThen::Sized { list: hwnd, handle, buffer, old })
        }
    }
}

/// LVM_GETIMAGELIST。
///
/// # 契約
/// - 拒む: [`images::list_of`] の拒むもの
/// - 後: 覚えた像のリスト (無ければ 0) @test(sake::guests listimages::the_default_host_matches_windows)
pub(super) fn get(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, kind: u32) -> Result<Reply, End> {
    let held = state_of(ctx.dll_mut(), hwnd)?.images;
    Ok(Reply::Return(images::list_of(held, kind).map_err(|case| unsupported(API, case))?))
}

/// 壊す一覧の像のリストを壊し始める。壊すものが無ければ `None`。
///
/// # 契約
/// - 拒む: comctl32 に入口が無ければ `End`
/// - 後: [`images::destroyed`] の順に ImageList_Destroy を呼ぶ @test(sake::guests listimages::the_default_host_matches_windows)
pub(super) fn destroy(ctx: &mut Ctx<'_, '_, User>, held: Images) -> Result<Option<Reply>, End> {
    let Some((first, rest)) = images::destroyed(held) else {
        return Ok(None);
    };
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
            let font = state_of(ctx.dll_mut(), list)?.font;
            let text = if font == 0 { RowHeight::DEFAULT } else { RowHeight::of_text(measure(ctx, list, &[])?.1) };
            let state = state_of(ctx.dll_mut(), list)?;
            state.line = images::sized(&mut state.images, handle, Icon { width, height }, text).0;
            Ok(Reply::Return(old))
        }
        ImageThen::Destroyed { rest: 0 } => Ok(Reply::Return(0)),
        ImageThen::Destroyed { rest } => call(ctx, "ImageList_Destroy", vec![Arg::Value(rest)], ImageThen::Destroyed { rest: 0 }),
    }
}

/// LVM_SETEXTENDEDLISTVIEWSTYLE: 前の様式を答える。
///
/// # 契約
/// - 拒む: [`images::restyled`] の拒むもの
/// - 後: 新しい様式を覚え、見出し (無い一覧は空き) を置く @test(sake::guests listimages::the_default_host_matches_windows) @test(sake::guests dlglist::the_default_host_matches_windows)
pub(super) fn set_extended(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, change: ExChange) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let old = list.extended;
    let styled = Styled { old, own_font: list.font != 0, headless: list.headless };
    let (new, header) = images::restyled(styled, change).map_err(|case| unsupported(API, case))?;
    list.extended = new;
    list.header = header;
    list.spaced = true;
    Ok(Reply::Return(old.flags))
}
