//! WM_SETCURSOR の既定の処理 (DefWindowProcA・DefWindowProcW)。
//!
//! 子のウィンドウは、先に親へ同じメッセージを送る (Windows 実機 guest/classcursor.golden)。
//!
//! Windows 実機 (guest/setcurdef.golden) の決まり。どれも最後のエラーを変えない:
//! - 尋ねるウィンドウ (wParam) が NULL なら何もせず 0。
//! - 大きさを変える当たり (HTLEFT から HTBOTTOMRIGHT) は、枠の無いウィンドウと大きさを変える枠のあるウィンドウなら、向きの矢印にして 1。
//! - マウスのメッセージ (lParam の上位) のある HTCLIENT は、クラスのカーソルがあればそれにして 0、無ければ替えずに 0。無い (メニューに入ったとき) なら IDC_ARROW (guest/classcur.golden)。
//! - 他は全て IDC_ARROW にして 0。

#[cfg(kani)]
mod proofs;

use sake_user32_core::ancestry::{Lineage, descends};
use sake_user32_core::control::calc::{high_word, low_word};
use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;

use super::cursor::Hcursor;
use super::family::Family;
use super::frame::{WS_CAPTION, WS_THICKFRAME};
use super::retrieve::{HTCLIENT, WM_SETCURSOR};
use super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::{Hwnd, User};

/// IDC_ARROW と、向きの矢印 (IDC_SIZENWSE・IDC_SIZENESW・IDC_SIZEWE・IDC_SIZENS)。
const IDC_ARROW: u32 = 32512;
const IDC_SIZENWSE: u32 = 32642;
const IDC_SIZENESW: u32 = 32643;
const IDC_SIZEWE: u32 = 32644;
const IDC_SIZENS: u32 = 32645;

/// 既定の処理が選ぶカーソル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    /// クラスのカーソル (無ければ替えない)。答えは 0。
    Class,
    /// IDC_ARROW。答えは 0。
    Arrow,
    /// 大きさを変える向きの、この番号の矢印。答えは 1。
    Sizing(u32),
}

/// 大きさを変える当たりの向きの矢印の番号。
///
/// # 契約
/// - 拒む: HTLEFT (10) から HTBOTTOMRIGHT (17) の他なら `None` @kani(user_pointed_cursor)
/// - 後: 左右は IDC_SIZEWE、上下は IDC_SIZENS、左上と右下は IDC_SIZENWSE、右上と左下は IDC_SIZENESW @test(sake::guests setcurdef::the_default_host_matches_windows)
const fn sizing_arrow(hit: u32) -> Option<u32> {
    match hit {
        10 | 11 => Some(IDC_SIZEWE),
        12 | 15 => Some(IDC_SIZENS),
        13 | 17 => Some(IDC_SIZENWSE),
        14 | 16 => Some(IDC_SIZENESW),
        _ => None,
    }
}

/// 様式 `style` のウィンドウの、WM_SETCURSOR の `lparam` (下位は当たり、上位はマウスのメッセージ) で選ぶカーソル。
///
/// # 契約
/// - 拒む: 大きさを変える当たりで、題名の欄の半端な枠だけ (WS_BORDER か WS_DLGFRAME の片方) か、題名の欄の無い大きさを変える枠のウィンドウなら `Err` (測っていない) @kani(user_pointed_cursor)
/// - 後: 大きさを変える当たりは、枠の無いウィンドウと題名の欄と大きさを変える枠のあるウィンドウなら向きの矢印、題名の欄だけのウィンドウなら IDC_ARROW。マウスのメッセージのある HTCLIENT はクラスのカーソル。他は IDC_ARROW @kani(user_pointed_cursor) @test(sake::guests setcurdef::the_default_host_matches_windows) @test(sake::guests classcur::the_default_host_matches_windows)
const fn choice(style: u32, lparam: u32) -> Result<Choice, User32Case> {
    const SIZEABLE: u32 = WS_CAPTION | WS_THICKFRAME;
    let (hit, mouse) = (low_word(lparam), high_word(lparam));
    if let Some(arrow) = sizing_arrow(hit) {
        return match sake_user32_core::masks::Mask(SIZEABLE).kept(style) {
            0 | SIZEABLE => Ok(Choice::Sizing(arrow)),
            WS_CAPTION => Ok(Choice::Arrow),
            _ => Err(User32Case::SizingCursorOtherFrame),
        };
    }
    if hit == HTCLIENT && mouse != 0 { Ok(Choice::Class) } else { Ok(Choice::Arrow) }
}

/// WM_SETCURSOR の既定の処理: `hwnd` の手続きから、ウィンドウ `over` の上のマウスについて。子なら先に親へ同じメッセージを送る。
///
/// # 契約
/// - 拒む: `hwnd` でもその子孫でも NULL でもない `over`、[`choice`] の拒むもの、共有のカーソルのハンドルが無いときなら `End`
/// - 後: `over` が NULL なら何もせず 0。他は、子なら親へ同じ引数の WM_SETCURSOR を送ってから、[`choice`] のカーソルを呼んだスレッドの今のカーソルにし、大きさを変える向きの矢印なら 1、他は 0。親が 0 でなく答えれば、カーソルを替えずに 1 (guest/rebarshow.golden)。最後のエラーは変えない (Windows 実機 guest/setcurdef.golden・classcursor.golden) @test(sake::guests setcurdef::the_default_host_matches_windows) @test(sake::guests classcursor::the_default_host_matches_windows)
/// - 順序: 親の手続きが戻ってから今のカーソルを替える
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn default_set_cursor(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, over: u32, lparam: u32) -> Result<Reply, End> {
    if over == 0 {
        return Ok(Reply::Return(0));
    }
    let thread = ctx.thread();
    let Some((style, atom, family)) = ctx.dll().window(hwnd.0).map(|window| (window.style, window.atom, window.family)) else {
        return Ok(Reply::Return(0));
    };
    // 子の子の上の WM_SETCURSOR も親を辿って一番上の窓まで届く (guest/nestpush.golden)。
    let inside = descends(&ctx.dll().windows, Lineage { child: Hwnd(over), ancestor: hwnd });
    if over != hwnd.0 && !inside {
        return Err(unsupported(api, User32Case::SetCursorAcrossFamily));
    }
    let (cursor, answer) = match choice(style, lparam).map_err(|case| unsupported(api, case))? {
        Choice::Class => (ctx.dll().local.classes.get(&atom).map(|class| class.cursor).absent(Absent::NotFound, 0), 0),
        Choice::Arrow => (super::icons::system_cursor(IDC_ARROW), 0),
        Choice::Sizing(arrow) => (super::icons::system_cursor(arrow), 1),
    };
    let mut steps = Vec::new();
    if let Family::Child { parent, .. } = family {
        steps.push(Step::Send(Send { hwnd: parent, message: WM_SETCURSOR, wparam: Param::Value(over), lparam: Param::Value(lparam), check: Check::ParentHandles }));
    }
    if cursor != 0 {
        steps.push(Step::Effect(Effect::Point { thread, cursor: Hcursor(cursor) }));
    }
    seq::run(ctx, thread, steps, Done::Value(answer))
}
