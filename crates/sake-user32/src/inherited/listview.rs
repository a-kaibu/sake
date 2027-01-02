//! SysListView32 (comctl32 5.82) の、隠れたレポート表示の一覧の手続き。CreateWindowExA と CreateWindowExW で作れる。
//!
//! Windows 実機 (guest/listview.golden・guest/listwide.golden) で測った決まり:
//! - 文字は UTF-16 で持つ。親への知らせの形式は WM_NOTIFYFORMAT の答えで決まり、CCM_SETUNICODEFORMAT で替わる。
//! - WM_CREATE は、親に WM_NOTIFYFORMAT (NF_QUERY) と WM_QUERYUISTATE を送る。知らせは ANSI の番号で、wParam は一覧の id。
//! - 項目の状態の変え方と順は [`sake_user32_core::listview`]。
//! - 列を範囲の外の位置に足すと終わりに足し、範囲の外の列の幅は終わりの列の幅。
//! - 文字を渡していない副項目と LPSTR_TEXTCALLBACK の項目は、読むたびに親に LVN_GETDISPINFO で問う。
//! - LVN_INSERTITEM の欄は番号だけ。状態を持たせて足すと、CHANGING と CHANGED を INSERTITEM の前に送る。
//! - LVM_DELETEALLITEMS と破棄は LVN_DELETEALLITEMS を送り、親が 0 を返せば終わりの項目から順に LVN_DELETEITEM を送る。

use sake_user32_core::listview::column::{LVS_EDITLABELS, LVS_NOCOLUMNHEADER, LVS_SHAREIMAGELISTS, without_options};
use crate::api::WS_VISIBLE;
use crate::defproc::{WM_ERASEBKGND, WM_NCPAINT};
use crate::retrieve::{WM_NCHITTEST, WM_PAINT, WM_SETCURSOR};
use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::ctx::Ctx;
use sake_user32_core::listview::{self as model, query, scroll::RowHeight, taking::{Taking, taking}};
use sake_gdi32::Hgdi;
use sake_user32_core::listview::ex::ExChange;
use sake_user32_core::listview::images::Images;
use crate::{Encoding, User};
use crate::cases::User32Case;
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::child::WM_PARENTNOTIFY;
use super::Notice;
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
use super::super::input::{WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::input::api::WM_CHAR;
use super::super::derived::WM_QUERYUISTATE;
use super::super::defproc::{NF_QUERY, NFR_ANSI, WM_NOTIFY, WM_NOTIFYFORMAT, WM_STYLECHANGED, WM_STYLECHANGING, def_window_proc_a, def_window_proc_w, WM_SHOWWINDOW};
use super::super::seq::{self, Check, Effect, Param, Send, Step, Expect};
use super::{Inherited, Holder, application, holder};

mod bars;
mod header;
mod note;
mod act;
mod cells;
mod fetch;
mod columns;
mod images;
mod sort;
mod items;
mod keyboard;
mod messages;
mod text;
mod state;
mod view;
mod press;
mod redraw;
mod tracking;
mod typing;
mod paint;

pub use sake_user32_core::listview::act::Act;
pub use images::ImageThen;
pub(crate) use images::returned as images_returned;
pub(crate) use act::act;
pub(crate) use header::header_proc;
pub use sake_user32_core::listview::notice::{Ask, Note};
pub use sake_user32_core::listview::state::ListView;
pub(crate) use note::{ask_bytes, note_bytes};
pub(crate) use sake_user32_core::listview::notice::{HEADING_ITEM, HEADING_POINTER};
pub(crate) use sake_user32_core::listview::face::{EMPTY_POINTER, EMPTY_TEXT};
pub(crate) use paint::prepaint_bytes;
pub(crate) use fetch::received;
pub(crate) use sort::compared;
pub(crate) use tracking::{awaiting, deliver};
use press::button_down;
use messages::*;
use items::{delete, get_item, get_text, insert, insert_column, set_item, set_state, set_text};
use keyboard::key_down;
use typing::typed;
use state::state_of;
use view::{ensure_visible, font_of, height_of, hit_test, item_rect, set_font, string_width, };

const API: &str = "ListViewProc";

/// SysListView32 の名前を比べるための形。
pub(crate) const CLASS_KEY: &[u8] = b"SYSLISTVIEW32";

/// 文字種 `encoding` のウィンドウが WM_NOTIFYFORMAT (NF_QUERY) に答える知らせの形式。
///
/// # 契約
/// - 後: W のウィンドウは NFR_UNICODE、他は NFR_ANSI @test(sake::guests listwide::the_default_host_matches_windows)
pub(crate) const fn notify_format(encoding: Option<Encoding>) -> u32 {
    match encoding {
        Some(Encoding::Wide) => NFR_UNICODE,
        Some(Encoding::Ansi) | None => NFR_ANSI,
    }
}

/// ウィンドウの文字種の DefWindowProc。
fn fallback(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    match ctx.dll().encoding(args.0) {
        Some(Encoding::Wide) => def_window_proc_w(ctx, args),
        Some(Encoding::Ansi) | None => def_window_proc_a(ctx, args),
    }
}

/// CreateWindowExA と CreateWindowExW で作る SysListView32。
///
/// # 契約
/// - 拒む: [`super::super::child::create_of`] の拒むものなら `End`
/// - 後: クラスを (無ければ) 登録して、そのクラスの子を作り始める。以後は手続き [`listview_proc`] がメッセージに答える @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスを登録した後で作れない
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, [u32; 12]) -> Result<Reply, End>)]
pub(crate) fn create_window(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, args: [u32; 12]) -> Result<Reply, End> {
    let (atom, _) = super::super::control::ensure_class(ctx, super::super::control::SystemClass::ListView)?;
    let parent = args[8];
    let children = |ctx: &Ctx<'_, '_, User>| ctx.dll().window(parent).map(|window| window.children.clone());
    let before = children(ctx);
    let reply = super::super::child::create_of(ctx, encoding, args, Some(atom))?;
    // 作り始めた子は親の子の並びの終わりにある。WM_NCCREATE を受ける前に、W で作ったことを覚える。
    if let (Encoding::Wide, Some(after)) = (encoding, children(ctx))
        && before.is_some_and(|before| before.len() < after.len())
        && let Some(&hwnd) = after.last()
    {
        ctx.dll_mut().inherited.entry(hwnd).or_insert(Inherited::Wide);
    }
    Ok(reply)
}

/// 親へ WM_NOTIFY を送る段。
const fn notify(list: &ListView, hwnd: Hwnd, note: Note, check: Check) -> Step {
    Step::Send(Send { hwnd: Hwnd(list.parent), message: WM_NOTIFY, wparam: Param::Value(list.id), lparam: Param::Notice(Notice::List { list: hwnd, note }), check })
}

/// 親へ、見出しからの列の幅の知らせ (NMHEADERW、wParam は見出しの id の 0) を送る段。
const fn notify_from_header(list: &ListView, hwnd: Hwnd, code: u32, item: u32, width: u32, check: Check) -> Step {
    let note = Note::Heading { header: list.head, code, item, width };
    Step::Send(Send { hwnd: Hwnd(list.parent), message: WM_NOTIFY, wparam: Param::Value(0), lparam: Param::Notice(Notice::List { list: hwnd, note }), check })
}

/// 答えを待つ段。
const fn then(list: Hwnd, act: Act) -> Step {
    Step::List { list, act, answer: 0 }
}

/// SysListView32 の手続き (sakeuser32.dll の ListViewProc)。
///
/// # 契約
/// - 拒む: [`holder`] の拒むウィンドウ、測っていないメッセージ、測った形でない欄か位置なら `End`
/// - 後: 作成・枠・位置のメッセージは DefWindowProcA と同じ (WM_CREATE は [`create`])、LVM_* は上の決まりの答えと親への知らせ @test(sake::guests listview::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn listview_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let holder = holder(ctx.dll(), API, hwnd.0)?;
    let taken = match taking(message.0) {
        Taking::Keeps | Taking::Repaints => true,
        Taking::Deferred => redraw::deferring(ctx, hwnd)?,
        Taking::Unmeasured => false,
    };
    if holder.visible && !taken {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    match message.0 {
        WM_ERASEBKGND if holder.visible => paint::erase(ctx, hwnd, wparam.0),
        WM_PAINT if holder.visible && wparam.0 == 0 => paint::paint(ctx, hwnd),
        WM_SIZE if !holder.visible => header::resized(ctx, hwnd),
        WM_SHOWWINDOW if wparam.0 != 0 => {
            header::lay_out(ctx, hwnd)?;
            fallback(ctx, (hwnd, message, wparam, lparam))
        }
        WM_WINDOWPOSCHANGED if holder.visible => header::placing::placed(ctx, (hwnd, message, wparam, lparam)),
        WM_NCCREATE | WM_NCCALCSIZE | WM_STYLECHANGING | WM_STYLECHANGED | WM_MOVE | WM_SIZE | WM_NOTIFY | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_SHOWWINDOW | WM_PARENTNOTIFY | WM_UAHDESTROYWINDOW => {
            fallback(ctx, (hwnd, message, wparam, lparam))
        }
        WM_CREATE => create(ctx, holder),
        WM_DESTROY => {
            let steps = vec![then(hwnd, Act::DeleteAll)];
            seq::answering(ctx, steps, 0)
        }
        WM_NCDESTROY => {
            let own = state_of(ctx.dll_mut(), hwnd)?.own_font;
            if own != 0 {
                crate::needs::delete_font(ctx, Hgdi(own));
            }
            let images = state_of(ctx.dll_mut(), hwnd)?.images;
            let destroying = images::destroy(ctx, images)?;
            ctx.dll_mut().inherited.remove(&holder.hwnd);
            Ok(destroying.absent(Absent::Unset, Reply::Return(0)))
        }
        // 隠れた一覧の打った字の問い (LVM_GETISEARCHSTRINGA) は、打った直後でも 0 (Windows 実機 guest/listtype.golden)。
        // 隠れた一覧の WM_SETREDRAW は様式を変えず 0 (guest/listview.golden の redraw)。
        WM_SETREDRAW if holder.visible => redraw::set(ctx, hwnd, wparam.0 != 0),
        WM_SETREDRAW | WM_KEYUP | WM_MOUSEMOVE | WM_LBUTTONUP | WM_RBUTTONUP | WM_CAPTURECHANGED | LVM_GETISEARCHSTRINGA => Ok(Reply::Return(0)),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => button_down(ctx, hwnd, message.0, (wparam.0, lparam.0)),
        WM_SETFOCUS | WM_KILLFOCUS => {
            let code = if message.0 == WM_SETFOCUS { NM_SETFOCUS } else { NM_KILLFOCUS };
            let list = state_of(ctx.dll_mut(), hwnd)?;
            if message.0 == WM_KILLFOCUS {
                list.search.reset();
            }
            let mut steps = Vec::new();
            // 画面に出した一覧の選びはフォーカスで描き方が変わる。フォーカスを得た一覧は、知らせの前に描く (guest/listshow.golden の focused)。
            if holder.visible && list.rows.iter().any(|row| row.state != 0) {
                steps.push(Step::Effect(Effect::Invalidate(hwnd)));
            }
            if holder.visible && message.0 == WM_SETFOCUS {
                steps.push(Step::Paint(hwnd));
            }
            steps.push(notify(list, hwnd, Note::Plain(code), Check::Nothing));
            seq::answering(ctx, steps, 0)
        }
        WM_CONTEXTMENU | WM_IME_SETCONTEXT | WM_IME_NOTIFY | WM_NCPAINT | WM_NCHITTEST | WM_SETCURSOR => fallback(ctx, (hwnd, message, wparam, lparam)),
        WM_SETFONT => set_font(ctx, hwnd, wparam.0),
        WM_GETFONT => Ok(Reply::Return(font_of(ctx, hwnd)?.0)),
        LVM_SETITEMSTATE => set_state(ctx, hwnd, wparam.0, lparam.0),
        LVM_GETTOPINDEX | LVM_GETCOUNTPERPAGE => {
            let height = height_of(ctx.dll(), hwnd)?;
            let view = state_of(ctx.dll_mut(), hwnd)?.view(height);
            Ok(Reply::Return(if message.0 == LVM_GETTOPINDEX { view.top } else { view.page }))
        }
        LVM_ENSUREVISIBLE => ensure_visible(ctx, hwnd, (wparam.0, holder.visible)),
        LVM_GETITEMRECT => item_rect(ctx, hwnd, wparam.0, lparam.0),
        LVM_HITTEST => hit_test(ctx, hwnd, lparam.0),
        LVM_GETSTRINGWIDTHA => string_width(ctx, hwnd, lparam.0),
        LVM_GETSTRINGWIDTHW => header::string_width(ctx, hwnd, lparam.0),
        LVM_GETHEADER => header::window_of(ctx.dll_mut(), hwnd),
        // 項目を親に問わない一覧では場所を用意するだけで、項目は替わらない (guest/listorder.golden)。
        LVM_SETITEMCOUNT => Ok(Reply::Return(TRUE)),
        LVM_SORTITEMS => sort::start(ctx, hwnd, wparam.0, lparam.0),
        LVM_SETCOLUMNORDERARRAY => columns::set_order_array(ctx, hwnd, wparam.0, lparam.0),
        LVM_GETCOLUMNORDERARRAY => columns::order_array(ctx, hwnd, wparam.0, lparam.0),
        LVM_SETCOLUMNWIDTH => header::set_width(ctx, hwnd, wparam.0, lparam.0),
        WM_GETDLGCODE => Ok(Reply::Return(DLGC_WANTS)),
        WM_KEYDOWN => key_down(ctx, hwnd, wparam.0),
        WM_CHAR => typed(ctx, hwnd, wparam.0),
        LVM_INSERTCOLUMNA => insert_column(ctx, hwnd, wparam.0, (lparam.0, Encoding::Ansi)),
        LVM_INSERTCOLUMNW => insert_column(ctx, hwnd, wparam.0, (lparam.0, Encoding::Wide)),
        LVM_GETCOLUMNA => columns::get(ctx, hwnd, wparam.0, (lparam.0, Encoding::Ansi)),
        LVM_GETCOLUMNW => columns::get(ctx, hwnd, wparam.0, (lparam.0, Encoding::Wide)),
        LVM_DELETECOLUMN => columns::delete(ctx, hwnd, wparam.0),
        LVM_INSERTITEMA => insert(ctx, hwnd, (lparam.0, Encoding::Ansi)),
        LVM_INSERTITEMW => insert(ctx, hwnd, (lparam.0, Encoding::Wide)),
        LVM_SETITEMA => set_item(ctx, hwnd, (lparam.0, Encoding::Ansi)),
        LVM_SETITEMW => set_item(ctx, hwnd, (lparam.0, Encoding::Wide)),
        LVM_SETITEMTEXTA => set_text(ctx, hwnd, wparam.0, (lparam.0, Encoding::Ansi)),
        LVM_SETITEMTEXTW => set_text(ctx, hwnd, wparam.0, (lparam.0, Encoding::Wide)),
        LVM_GETITEMTEXTA => get_text(ctx, hwnd, wparam.0, (lparam.0, Encoding::Ansi)),
        LVM_GETITEMTEXTW => get_text(ctx, hwnd, wparam.0, (lparam.0, Encoding::Wide)),
        LVM_GETITEMA => get_item(ctx, hwnd, (lparam.0, Encoding::Ansi)),
        LVM_GETITEMW => get_item(ctx, hwnd, (lparam.0, Encoding::Wide)),
        LVM_SETIMAGELIST => images::set(ctx, hwnd, wparam.0, lparam.0),
        LVM_GETIMAGELIST => images::get(ctx, hwnd, wparam.0),
        LVM_SETEXTENDEDLISTVIEWSTYLE => images::set_extended(ctx, hwnd, ExChange { mask: wparam.0, value: lparam.0 }),
        LVM_GETEXTENDEDLISTVIEWSTYLE => Ok(Reply::Return(state_of(ctx.dll_mut(), hwnd)?.extended.flags)),
        LVM_DELETEITEM => delete(ctx, hwnd, wparam.0),
        LVM_DELETEALLITEMS => seq::answering(ctx, bars::clearing_steps(hwnd), TRUE),
        _ if application(message.0) => fallback(ctx, (hwnd, message, wparam, lparam)),
        number => queried(ctx, hwnd, query::Query { message: number, wparam: wparam.0, lparam: lparam.0 }),
    }
}

/// WM_CREATE: 状態を作り、親に知らせの形式を問う。
///
/// # 契約
/// - 拒む: レポート表示の他の測っていない様式なら `End`
/// - 後: 列も項目も無い状態を覚え、WM_NOTIFYFORMAT を問うて 0 @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 状態を覚えた後で止まる
fn create(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<Reply, End> {
    let Holder { hwnd, parent, style, visible: _ } = holder;
    let split = model::style(style);
    if !super::measured_style(without_options(split.rest), LVS_REPORT) {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("作るウィンドウが無い"))?;
    let id = super::super::family::menu_field(window.family, None);
    let made = match ctx.dll().inherited.get(&hwnd) {
        Some(control) => control.made(),
        None => Encoding::Ansi,
    };
    let images = Images { shared: split.rest & LVS_SHAREIMAGELISTS != 0, ..Images::default() };
    let headless = split.rest & LVS_NOCOLUMNHEADER != 0;
    let list = ListView { headless, images, made, single: split.single, id, parent: parent.0, edit_labels: split.rest & LVS_EDITLABELS != 0, top: Some(0), line: RowHeight::DEFAULT.0, ..ListView::default() };
    ctx.dll_mut().inherited.insert(hwnd, Inherited::List(Box::new(list)));
    header::create(ctx, hwnd)?;
    if style & WS_VISIBLE != 0 {
        header::lay_out(ctx, hwnd)?;
    }
    let ask = Step::Send(Send { hwnd: parent, message: WM_NOTIFYFORMAT, wparam: Param::Value(hwnd.0), lparam: Param::Value(NF_QUERY), check: Check::Answer });
    let state = Step::Send(Send { hwnd: parent, message: WM_QUERYUISTATE, wparam: Param::Value(0), lparam: Param::Value(0), check: Check::Expect(Expect::Equals(0)) });
    seq::answering(ctx, vec![ask, then(hwnd, Act::Format), state, Step::Succeed], 0)
}

/// 一覧の状態だけで答える問いを答える。他のメッセージは測っていない。
///
/// # 契約
/// - 拒む: [`query::answer`] の拒むもの、その他のメッセージなら `End`
/// - 後: [`query::answer`] の答え @test(sake::guests listview::the_default_host_matches_windows)
fn queried(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, asked: query::Query) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let table = query::Table { columns: &list.columns, rows: &list.rows, mark: &mut list.mark, encoding: &mut list.encoding };
    match query::answer(table, asked) {
        Some(answer) => Ok(Reply::Return(answer.map_err(|case| unsupported(API, case))?)),
        None => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}
