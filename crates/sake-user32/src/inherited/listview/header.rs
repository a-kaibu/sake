//! 一覧の見出しのウィンドウ (SysHeader32) と列の幅 (LVM_SETCOLUMNWIDTH)。
//!
//! Windows 実機 (guest/dlglist.golden): 見出しは一覧の子で、LVS_NOCOLUMNHEADER の一覧にもある。列の幅を替えると、一覧は
//! 親へ見出しからの HDN_ITEMCHANGINGW と HDN_ITEMCHANGEDW を WM_NOTIFY で送る。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_user32_core::listview::column::{self, Content, Fitting, WidthAsk};

use super::act::Act;
use super::view::measure_wide;
use super::{API, notify_from_header, state::state_of, then};
use crate::User;
use crate::cases::User32Case;
use crate::control::SystemClass;
use crate::dialog::{Shape, insert};
use crate::seq;
use crate::{Family, Role};

/// HDN_ITEMCHANGINGW。
pub(super) const HDN_ITEMCHANGING: u32 = 0xFFFF_FEC0;
/// HDN_ITEMCHANGEDW。
pub(super) const HDN_ITEMCHANGED: u32 = 0xFFFF_FEBF;
/// 見出しの様式 (WS_CHILD | WS_VISIBLE | HDS_FULLDRAG | HDS_DRAGDROP | HDS_HIDDEN)。
const HEADER_STYLE: u32 = 0x5000_00C8;

/// 一覧 `list` の見出しのウィンドウを作る。
///
/// # 契約
/// - 拒む: 一覧が無いか、ウィンドウを作れなければ `End`
/// - 後: 一覧の子の SysHeader32 を作り、状態に覚える @test(sake::guests dlglist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ウィンドウを作った後で止まる
pub(super) fn create(ctx: &mut Ctx<'_, '_, User>, list: Hwnd) -> Result<(), End> {
    let window = ctx.dll().window(list.0).ok_or(state("作るウィンドウが無い"))?;
    let (instance, client) = (window.instance, window.client());
    // 見出しはクライアントの左上で、幅はクライアントと同じ、高さは 0 (隠れた見出し)。
    let origin = sake_geom::Rect { left: client.left, top: client.top, right: client.right, bottom: client.top };
    let shape = Shape {
        class: SystemClass::Header,
        style: HEADER_STYLE,
        ex_style: 0,
        window: origin,
        client: origin,
        text: sake::text::Wide::new(Vec::new()),
        family: Family::Child { parent: list, id: 0 },
        role: Role::Guest,
    };
    let header = insert(ctx, instance, shape)?;
    state_of(ctx.dll_mut(), list)?.head = header.0;
    Ok(())
}

/// SysHeader32 の手続き (sakeuser32.dll の HeaderProc)。
///
/// # 契約
/// - 拒む: 壊すときのほかのメッセージは `UnmeasuredControlMessage`
/// - 後: DefWindowProcA と同じ @test(sake::guests dlglist::the_default_host_matches_windows)
pub(crate) fn header_proc(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    match args.1.0 {
        crate::api::WM_DESTROY | crate::api::WM_NCDESTROY | crate::input::WM_WINDOWPOSCHANGING | crate::input::WM_WINDOWPOSCHANGED => super::fallback(ctx, args),
        _ => Err(unsupported("HeaderProc", User32Case::UnmeasuredControlMessage)),
    }
}

/// LVM_SETCOLUMNWIDTH。無い列は FALSE。
///
/// # 契約
/// - 拒む: 測っていない指定、ANSI の知らせを受ける親、像のある一覧の自動の幅、文字を親に問う項目、一列だけの一覧の
///   LVSCW_AUTOSIZE_USEHEADER は `End`
/// - 後: 親が HDN_ITEMCHANGINGW に 0 を返せば幅を替えて HDN_ITEMCHANGEDW を送り、TRUE @test(sake::guests dlglist::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 知らせを送り始めた後で止まる
pub(super) fn set_width(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, column: u32, lparam: u32) -> Result<Reply, End> {
    let refused = || unsupported(API, User32Case::ListItemForm);
    let at = sake::guest::host_len(column);
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.columns.get(at).is_none() {
        return Ok(Reply::Return(0));
    }
    if !list.unicode {
        return Err(refused());
    }
    let width = match column::width_asked(lparam).ok_or_else(refused)? {
        WidthAsk::Fixed(width) => width,
        WidthAsk::Auto => content_width(ctx, hwnd, column)?,
        WidthAsk::Header => header_width(ctx, hwnd, column)?,
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let steps = vec![notify_from_header(list, hwnd, HDN_ITEMCHANGING, column, width, seq::Check::Answer), then(hwnd, Act::Resize { column, width })];
    seq::answering(ctx, steps, TRUE)
}

/// LVSCW_AUTOSIZE の幅。
fn content_width(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, column: u32) -> Result<u32, End> {
    let refused = || unsupported(API, User32Case::ListItemForm);
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.images.icon.is_some() {
        return Err(refused());
    }
    let texts: Option<Vec<Vec<u16>>> = list.rows.iter().map(|row| row.cell(column).cloned()).collect();
    let mut widest = None;
    for text in texts.ok_or_else(refused)? {
        let (width, _) = measure_wide(ctx, hwnd, &text)?;
        widest = widest.max(Some(width.unsigned_abs()));
    }
    column::auto_width(Content { first: column == 0, widest }).ok_or_else(refused)
}

/// LVSCW_AUTOSIZE_USEHEADER の幅。
fn header_width(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, column: u32) -> Result<u32, End> {
    let refused = || unsupported(API, User32Case::ListItemForm);
    let at = sake::guest::host_len(column);
    let content = content_width(ctx, hwnd, column)?;
    let client = ctx.dll().window(hwnd.0).ok_or(state("一覧のウィンドウが無い"))?.client().size().0;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let heading = list.columns.get(at).map(|one| one.text.clone()).ok_or_else(refused)?;
    let last = list.columns.len().checked_sub(1) == Some(at);
    if last && at == 0 {
        return Err(refused());
    }
    let others: Vec<u32> = list.columns.iter().take(at).map(|one| one.width).collect();
    let rest = if last { Some(column::rest_width(client, &others).ok_or_else(refused)?) } else { None };
    let (width, _) = measure_wide(ctx, hwnd, &heading)?;
    column::header_width(Fitting { heading: width.unsigned_abs(), content, rest }).ok_or_else(refused)
}

/// LVM_GETHEADER。
pub(super) fn window_of(user: &mut User, hwnd: Hwnd) -> Result<Reply, End> {
    Ok(Reply::Return(state_of(user, hwnd)?.head))
}

/// LVM_GETSTRINGWIDTHW。
pub(super) fn string_width(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, text: u32) -> Result<Reply, End> {
    let read = match super::text::read(ctx, text, crate::Encoding::Wide)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let (width, _) = measure_wide(ctx, hwnd, &read)?;
    Ok(Reply::Return(width.cast_unsigned()))
}
