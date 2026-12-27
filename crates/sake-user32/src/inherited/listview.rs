//! SysListView32 (comctl32 5.82) の、隠れたレポート表示の一覧の手続き。
//!
//! Windows 実機 (guest/listview.golden) で測った決まり:
//! - WM_CREATE は、親に WM_NOTIFYFORMAT (NF_QUERY) と WM_QUERYUISTATE を送る。知らせは ANSI の番号で、wParam は一覧の id。
//! - 項目の状態の変え方と順は [`sake_user32_core::listview`]。
//! - 列を範囲の外の位置に足すと終わりに足し、範囲の外の列の幅は終わりの列の幅。
//! - 文字を渡していない副項目と LPSTR_TEXTCALLBACK の項目は、読むたびに親に LVN_GETDISPINFO で問う。
//! - LVN_INSERTITEM の欄は番号だけ。状態を持たせて足すと、CHANGING と CHANGED を INSERTITEM の前に送る。
//! - LVM_DELETEALLITEMS と破棄は LVN_DELETEALLITEMS を送り、親が 0 を返せば終わりの項目から順に LVN_DELETEITEM を送る。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::ctx::Ctx;
use sake_user32_core::listview::{self as model, Change, Plan};
use sake_user32_core::listview::scroll::RowHeight;
use sake_gdi32::Hgdi;
use sake_user32_core::listview::keys::Phase;
use crate::User;
use crate::cases::User32Case;
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::child::WM_PARENTNOTIFY;
use super::Notice;
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
use super::super::input::{WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP};
use super::super::input::api::WM_CHAR;
use super::super::derived::WM_QUERYUISTATE;
use super::super::defproc::{NF_QUERY, NFR_ANSI, WM_NOTIFY, WM_NOTIFYFORMAT, WM_STYLECHANGED, WM_STYLECHANGING, def_window_proc_a, WM_SHOWWINDOW};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::seq::{self, Check, Param, Send, Step};
use super::{Inherited, Holder, application, holder};

mod note;
mod act;
mod items;
mod keyboard;
mod state;
mod view;
mod press;
mod tracking;

pub use act::Act;
pub(crate) use act::act;
pub use note::{Ask, Note};
pub use state::ListView;
pub(crate) use note::{answered, ask_bytes, note_bytes};
pub(crate) use tracking::{awaiting, deliver};
use press::button_down;

use items::{delete, get_item, get_text, insert, insert_column, set_item, set_state, set_text};
use keyboard::{key_down, typed};
use state::state_of;
use view::{ensure_visible, font_of, height_of, hit_test, item_rect, set_font, string_width, viewed};

const API: &str = "ListViewProc";

/// SysListView32 の名前を比べるための形。
pub(crate) const CLASS_KEY: &[u8] = b"SYSLISTVIEW32";

/// LVM_*。
const LVM_GETITEMCOUNT: u32 = 0x1004;
const LVM_GETITEMA: u32 = 0x1005;
const LVM_SETITEMA: u32 = 0x1006;
const LVM_INSERTITEMA: u32 = 0x1007;
const LVM_DELETEITEM: u32 = 0x1008;
const LVM_DELETEALLITEMS: u32 = 0x1009;
const LVM_GETNEXTITEM: u32 = 0x100C;
const LVM_INSERTCOLUMNA: u32 = 0x101B;
const LVM_GETCOLUMNWIDTH: u32 = 0x101D;
const LVM_SETITEMSTATE: u32 = 0x102B;
const LVM_GETITEMSTATE: u32 = 0x102C;
const LVM_GETITEMTEXTA: u32 = 0x102D;
const LVM_SETITEMTEXTA: u32 = 0x102E;
const LVM_GETSELECTEDCOUNT: u32 = 0x1032;
const LVM_GETITEMRECT: u32 = 0x100E;
const LVM_ENSUREVISIBLE: u32 = 0x1013;
const LVM_GETTOPINDEX: u32 = 0x1027;
const LVM_GETCOUNTPERPAGE: u32 = 0x1028;

const LVM_HITTEST: u32 = 0x1012;
const LVM_GETSTRINGWIDTHA: u32 = 0x1011;

const LVM_GETSELECTIONMARK: u32 = 0x1042;
const LVM_SETSELECTIONMARK: u32 = 0x1043;

const LVN_ITEMACTIVATE: u32 = 0xFFFF_FF8E;
const NM_SETFOCUS: u32 = 0xFFFF_FFF9;
const NM_KILLFOCUS: u32 = 0xFFFF_FFF8;
const WM_SETFOCUS: u32 = 0x0007;
const WM_KILLFOCUS: u32 = 0x0008;
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_RBUTTONDBLCLK: u32 = 0x0206;
const WM_CAPTURECHANGED: u32 = 0x0215;
const WM_IME_SETCONTEXT: u32 = 0x0281;
const WM_IME_NOTIFY: u32 = 0x0282;

/// DLGC_WANTARROWS と DLGC_WANTCHARS。
const DLGC_WANTS: u32 = 0x0081;


/// LVIF_*。
const LVIF_TEXT: u32 = 0x0001;
const LVIF_PARAM: u32 = 0x0004;
const LVIF_STATE: u32 = 0x0008;


/// LVS_REPORT。
const LVS_REPORT: u32 = 0x0001;


/// 全ての項目と、無い項目 (-1)。
const NONE: u32 = u32::MAX;



/// CreateWindowExA で作る SysListView32。
///
/// # 契約
/// - 拒む: [`super::super::child::create_of`] の拒むものなら `End`
/// - 後: クラスを (無ければ) 登録して、そのクラスの子を作り始める。以後は手続き [`listview_proc`] がメッセージに答える @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスを登録した後で作れない
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 12]) -> Result<Reply, End>)]
pub(crate) fn create_window(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12]) -> Result<Reply, End> {
    let (atom, _) = super::super::control::ensure_class(ctx, super::super::control::SystemClass::ListView)?;
    super::super::child::create_of(ctx, super::super::Encoding::Ansi, args, Some(atom))
}

/// 親へ WM_NOTIFY を送る段。
const fn notify(list: &ListView, hwnd: Hwnd, note: Note, check: Check) -> Step {
    Step::Send(Send { hwnd: Hwnd(list.parent), message: WM_NOTIFY, wparam: Param::Value(list.id), lparam: Param::Notice(Notice::List { list: hwnd, note }), check })
}

/// 答えを待つ段。
const fn then(list: Hwnd, act: Act) -> Step {
    Step::List { list, act, answer: 0 }
}

/// 状態を変える段。
const fn commit(list: Hwnd, apply: Change, told: Change) -> Step {
    then(list, Act::Commit { apply, told })
}

/// 親に尋ねながら組を順に行う段。
fn starts(hwnd: Hwnd, plans: Vec<Plan>) -> Vec<Step> {
    plans.into_iter().map(|plan| then(hwnd, Act::Start { plan, counts: false })).collect()
}

/// キーの手順の段。
const fn step_of(hwnd: Hwnd, phase: Phase) -> Step {
    match phase {
        Phase::Change(target) => then(hwnd, Act::Start { plan: Plan { target, release: None }, counts: false }),
        Phase::Clear => then(hwnd, Act::Clear),
        Phase::Release { item, then: follow } => then(hwnd, Act::Release { item, then: follow }),
        Phase::Follow(follow) => then(hwnd, Act::Follow(follow)),
    }
}

/// SysListView32 の手続き (sakeuser32.dll の ListViewProc)。
///
/// # 契約
/// - 拒む: [`holder`] の拒むウィンドウ、測っていないメッセージ、測った形でない欄か位置なら `End`
/// - 後: 作成・枠・位置のメッセージは DefWindowProcA と同じ (WM_CREATE は [`create`])、LVM_* は上の決まりの答えと親への知らせ @test(sake::guests listview::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn listview_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let holder = holder(ctx.dll(), API, hwnd.0)?;
    if holder.visible {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    match message.0 {
        WM_NCCREATE | WM_NCCALCSIZE | WM_STYLECHANGING | WM_STYLECHANGED | WM_MOVE | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_SHOWWINDOW | WM_PARENTNOTIFY | WM_UAHDESTROYWINDOW => {
            def_window_proc_a(ctx, (hwnd, message, wparam, lparam))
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
            ctx.dll_mut().inherited.remove(&holder.hwnd);
            Ok(Reply::Return(0))
        }
        WM_SIZE | WM_KEYUP | WM_MOUSEMOVE | WM_LBUTTONUP | WM_RBUTTONUP | WM_CAPTURECHANGED => Ok(Reply::Return(0)),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => button_down(ctx, hwnd, message.0, (wparam.0, lparam.0)),
        WM_SETFOCUS | WM_KILLFOCUS => {
            let code = if message.0 == WM_SETFOCUS { NM_SETFOCUS } else { NM_KILLFOCUS };
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let steps = vec![notify(list, hwnd, Note::Plain(code), Check::Nothing)];
            seq::answering(ctx, steps, 0)
        }
        WM_CONTEXTMENU | WM_IME_SETCONTEXT | WM_IME_NOTIFY => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        WM_SETFONT => set_font(ctx, hwnd, wparam.0),
        WM_GETFONT => Ok(Reply::Return(font_of(ctx, hwnd)?.0)),
        LVM_GETITEMCOUNT => Ok(Reply::Return(state_of(ctx.dll_mut(), hwnd)?.count()?)),
        LVM_GETSELECTEDCOUNT => {
            let states = state_of(ctx.dll_mut(), hwnd)?.states();
            Ok(Reply::Return(model::count(&states, model::SELECTED).ok_or(sake::win::state("一覧の項目の数が 32 ビットを超えた"))?))
        }
        LVM_GETNEXTITEM => {
            let flags = lparam.0;
            if !model::held(flags) {
                return Err(unsupported(API, User32Case::ListItemForm));
            }
            let states = state_of(ctx.dll_mut(), hwnd)?.states();
            let after = (wparam.0 != NONE).then_some(wparam.0);
            Ok(Reply::Return(model::next(&states, after, flags).absent(Absent::NotFound, NONE)))
        }
        LVM_GETITEMSTATE => {
            let list = state_of(ctx.dll_mut(), hwnd)?;
            Ok(Reply::Return(list.row(wparam.0).map(|row| model::Mask(lparam.0).of(row.state)).absent(Absent::NotFound, 0)))
        }
        LVM_SETITEMSTATE => set_state(ctx, hwnd, wparam.0, lparam.0),
        LVM_GETTOPINDEX | LVM_GETCOUNTPERPAGE => {
            let height = height_of(ctx.dll(), hwnd)?;
            let view = viewed(state_of(ctx.dll_mut(), hwnd)?, height);
            Ok(Reply::Return(if message.0 == LVM_GETTOPINDEX { view.top } else { view.page }))
        }
        LVM_ENSUREVISIBLE => ensure_visible(ctx, hwnd, wparam.0),
        LVM_GETITEMRECT => item_rect(ctx, hwnd, wparam.0, lparam.0),
        LVM_HITTEST => hit_test(ctx, hwnd, lparam.0),
        LVM_GETSTRINGWIDTHA => string_width(ctx, hwnd, lparam.0),
        LVM_GETSELECTIONMARK => Ok(Reply::Return(state_of(ctx.dll_mut(), hwnd)?.mark.absent(Absent::NotFound, NONE))),
        LVM_SETSELECTIONMARK => {
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let old = list.mark.absent(Absent::NotFound, NONE);
            // 範囲の外の番号では起点を替えない。
            if lparam.0 == NONE {
                list.mark = None;
            } else if list.row(lparam.0).is_some() {
                list.mark = Some(lparam.0);
            }
            Ok(Reply::Return(old))
        }
        WM_GETDLGCODE => Ok(Reply::Return(DLGC_WANTS)),
        WM_KEYDOWN => key_down(ctx, hwnd, wparam.0),
        WM_CHAR => typed(ctx, hwnd, wparam.0),
        LVM_GETCOLUMNWIDTH => {
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let column = list.columns.get(sake::guest::host_len(wparam.0)).or_else(|| list.columns.last()).ok_or(unsupported(API, User32Case::ListItemForm))?;
            Ok(Reply::Return(column.width))
        }
        LVM_INSERTCOLUMNA => insert_column(ctx, hwnd, wparam.0, lparam.0),
        LVM_INSERTITEMA => insert(ctx, hwnd, lparam.0),
        LVM_SETITEMA => set_item(ctx, hwnd, lparam.0),
        LVM_SETITEMTEXTA => set_text(ctx, hwnd, wparam.0, lparam.0),
        LVM_GETITEMTEXTA => get_text(ctx, hwnd, wparam.0, lparam.0),
        LVM_GETITEMA => get_item(ctx, hwnd, lparam.0),
        LVM_DELETEITEM => delete(ctx, hwnd, wparam.0),
        LVM_DELETEALLITEMS => seq::answering(ctx, vec![then(hwnd, Act::DeleteAll)], TRUE),
        _ if application(message.0) => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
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
    if !super::measured_style(split.rest, LVS_REPORT) {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("作るウィンドウが無い"))?;
    let id = super::super::family::menu_field(window.family, None);
    let list = ListView { single: split.single, id, parent: parent.0, top: Some(0), line: RowHeight::DEFAULT.0, ..ListView::default() };
    ctx.dll_mut().inherited.insert(hwnd, Inherited::List(list));
    let ask = Step::Send(Send { hwnd: parent, message: WM_NOTIFYFORMAT, wparam: Param::Value(hwnd.0), lparam: Param::Value(NF_QUERY), check: Check::Equals(NFR_ANSI) });
    let state = Step::Send(Send { hwnd: parent, message: WM_QUERYUISTATE, wparam: Param::Value(0), lparam: Param::Value(0), check: Check::Equals(0) });
    seq::answering(ctx, vec![ask, state, Step::Succeed], 0)
}
