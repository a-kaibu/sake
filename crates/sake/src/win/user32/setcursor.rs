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

use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;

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
///
/// 篩型で絞らない: 当たりはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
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
///
/// 篩型で絞らない: 様式も引数もどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<Choice, User32Case>)]
const fn choice(style: u32, lparam: u32) -> Result<Choice, User32Case> {
    const SIZEABLE: u32 = WS_CAPTION | WS_THICKFRAME;
    let (hit, mouse) = (lparam & 0xFFFF, lparam >> 16);
    if let Some(arrow) = sizing_arrow(hit) {
        return match style & SIZEABLE {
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
/// - 拒む: `hwnd` でもその子でも NULL でもない `over`、[`choice`] の拒むもの、共有のカーソルのハンドルが無いとき、親の手続きが 0 でない答えを返す (Windows で測っていない) なら `End`
/// - 後: `over` が NULL なら何もせず 0。他は、子なら親へ同じ引数の WM_SETCURSOR を送ってから、[`choice`] のカーソルを呼んだスレッドの今のカーソルにし、大きさを変える向きの矢印なら 1、他は 0。最後のエラーは変えない (Windows 実機 guest/setcurdef.golden・classcursor.golden) @test(sake::guests setcurdef::the_default_host_matches_windows) @test(sake::guests classcursor::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
/// - 順序: 親の手続きが戻ってから今のカーソルを替える
///
/// 篩型で絞らない: ハンドルも引数もどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn default_set_cursor(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, over: u32, lparam: u32) -> Result<Reply, End> {
    if over == 0 {
        return Ok(Reply::Return(0));
    }
    let thread = ctx.thread();
    let Some((style, atom, family)) = ctx.dll().window(hwnd.0).map(|window| (window.style, window.atom, window.family)) else {
        return Ok(Reply::Return(0));
    };
    let inside = matches!(ctx.dll().window(over).map(|window| window.family), Some(Family::Child { parent, .. }) if parent == hwnd);
    if over != hwnd.0 && !inside {
        return Err(unsupported(api, User32Case::SetCursorAcrossFamily));
    }
    let (cursor, answer) = match choice(style, lparam).map_err(|case| unsupported(api, case))? {
        Choice::Class => (ctx.dll().local.classes.get(&atom).map_or(0, |class| class.cursor), 0),
        Choice::Arrow => (super::icons::system_cursor(IDC_ARROW), 0),
        Choice::Sizing(arrow) => (super::icons::system_cursor(arrow), 1),
    };
    let mut steps = Vec::new();
    if let Family::Child { parent, .. } = family {
        steps.push(Step::Send(Send { hwnd: parent, message: WM_SETCURSOR, wparam: Param::Value(over), lparam: Param::Value(lparam), check: Check::Equals(0) }));
    }
    if cursor != 0 {
        steps.push(Step::Effect(Effect::Point { thread, cursor: Hcursor(cursor) }));
    }
    seq::run(ctx, thread, steps, Done::Value(answer))
}
