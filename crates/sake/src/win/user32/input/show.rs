//! 活性のまま隠れているウィンドウを見せる列。

#[cfg(kani)]
mod proofs;

use super::api::{OTHER_APP_WINDOW, SWP_SHOW, SWP_SHOWN, WM_ERASEBKGND, WM_NCPAINT, WM_SHOWWINDOW};
use super::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, point_lparam};
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::surface::Region;
use crate::win::user32::api::{WM_MOVE, WM_SIZE};
use crate::win::user32::defproc::SIZE_RESTORED;
use crate::win::user32::menu::init::init_step;
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, Point, User};
use crate::win::{Reply, state};

/// Z 順がもう変わらないウィンドウなら [`SWP_SHOWN`] に足す旗 SWP_NOZORDER (Windows 実機 guest/swpmenu.golden・bootdlg.golden)。
const SWP_NOZORDER: u32 = 0x0004;
/// 前面のウィンドウなら更に足す旗 (日本語版 Windows の 808 で、前面を取れたときの guest/swpmenu.c の出力)。
const SWP_SHOWN_FOREGROUND: u32 = 0x4000_0000;

/// もう活性のウィンドウを見せ終えたときの WM_WINDOWPOSCHANGED の旗。IME のウィンドウをもう並べてあれば (`sorted`) Z 順は変わらず、
/// SetWindowPos で活性にしてから初めて Z 順を渡すなら ([`crate::win::user32::Local::unsorted`]) 並べ直すので変わる。
///
/// # 契約
/// - 拒む: 並べ直すのに前面 (`behind` が偽) なら測っていないので、その場合 @kani(user_shown_flags)
/// - 後: 上の旗 @kani(user_shown_flags) @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests drawbar::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 真偽の組だけ
#[flux_rs::spec(fn(bool, bool) -> Result<u32, User32Case>)]
const fn shown_flags(sorted: bool, behind: bool) -> Result<u32, User32Case> {
    match (sorted, behind) {
        (true, true) => Ok(SWP_SHOWN | SWP_NOZORDER),
        (true, false) => Ok(SWP_SHOWN | SWP_NOZORDER | SWP_SHOWN_FOREGROUND),
        (false, true) => Ok(SWP_SHOWN),
        (false, false) => Err(User32Case::ShowActiveOtherForm),
    }
}

/// もう活性の、隠れたウィンドウを SW_SHOW で見せる (体験版 4025 は隠れたままの SetWindowPos が、2037 は子への SetFocus が
/// 活性にした)。Windows 実機 (guest/swpmenu.golden・bootdlg.golden・widewin.golden・showsized.golden) の順: WM_SHOWWINDOW、(最後のエラーを 0 に)、
/// WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、WM_NCPAINT (1)、WM_ERASEBKGND、WM_WINDOWPOSCHANGED、メニューの行があれば
/// WM_UAHINITMENU、無ければまだ送っていない WM_SIZE と WM_MOVE (送ってあれば無い。体験版 4025 の全画面のポップアップ。guest/fullpop.golden)。活性化は済んでいるので送らず、前面も変えない。
///
/// # 契約
/// - 前: `handle` は呼んだスレッドの、隠れた活性のウィンドウ @caller
/// - 拒む: メニューの行があって WM_SIZE と WM_MOVE をまだ送っていないウィンドウと、[`shown_flags`] の拒む組なら `End`
/// - 後: 上の順の列を始めて 0 (前は隠れていた) を返す。IME のウィンドウを並べ直す前 ([`crate::win::user32::Local::unsorted`]) なら、並べ直したことにする @test(sake::guests drawbar::the_default_host_matches_windows) @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows) @test(sake::guests showsized::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WM_SIZE と WM_MOVE を送ったことにした後で列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Reply, End>)]
pub(super) fn show_active(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let window = ctx.dll_mut().windows.get_mut(&handle).ok_or(state("見せるウィンドウが無い"))?;
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let last = match (window.menu.is_some(), window.size_pending) {
        (true, false) => vec![init_step(handle), Step::Effect(Effect::Arranged)],
        (false, true) => {
            let client = window.client;
            let (width, height) = client.size();
            window.size_pending = false;
            vec![
                Step::Send(Send::values(handle, WM_SIZE, SIZE_RESTORED, (height & 0xFFFF) << 16 | (width & 0xFFFF))),
                Step::Send(Send::values(handle, WM_MOVE, 0, point_lparam(Point { x: client.left, y: client.top }))),
            ]
        }
        // 隠れたまま動かして WM_SIZE と WM_MOVE を送ってあれば、何も続けない (guest/fullpop.golden の show)。
        (false, false) => vec![Step::Effect(Effect::Arranged)],
        (true, true) => return Err(unsupported("ShowWindow", User32Case::ShowActiveOtherForm)),
    };
    let sorts = ctx.dll_mut().local.unsorted.take_if(|unsorted| *unsorted == handle).is_some();
    let shown = shown_flags(!sorts, ctx.dll().desktop.activation.behind()).map_err(|case| unsupported("ShowWindow", case))?;
    let mut steps = vec![
        send(WM_SHOWWINDOW, Param::Value(1), Param::Value(0), Check::Nothing),
        Step::Succeed,
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect: [0; 4], flags: SWP_SHOW }), Check::Nothing),
        Step::Effect(Effect::Show(handle)),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: shown }, Check::Nothing),
    ];
    steps.extend(last);
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// 最上位のウィンドウ `hwnd` を見えるものにする (メッセージは送らない)。
///
/// # 契約
/// - 拒む: WS_VISIBLE のゲストのクラスの子があるか、WS_CLIPCHILDREN で WS_VISIBLE の子があれば `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: WS_VISIBLE を立て、見える子孫と共に全体を更新の領域にして消去を求め、Z 順の先頭へ置く @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests editchild::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — WS_VISIBLE を立てた後で、更新の領域を作る先祖が無いと分かって止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<(), End>)]
pub(super) fn reveal(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    if super::super::family::has_shown_guest_child(user, hwnd) {
        return Err(unsupported("ShowWindow", User32Case::ShowWithShownChild));
    }
    let window = user.windows.get(&hwnd).ok_or(state("見せるウィンドウが無い"))?;
    let clipped = window.style & super::super::frame::WS_CLIPCHILDREN != 0;
    if clipped && window.children.iter().any(|child| user.window(child.0).is_some_and(|child| child.visible)) {
        return Err(unsupported("ShowWindow", User32Case::ClippedChildren));
    }
    let window = user.windows.get_mut(&hwnd).ok_or(state("見せるウィンドウが無い"))?;
    window.visible = true;
    window.style |= super::super::api::WS_VISIBLE;
    user.invalidate_family(hwnd).ok_or(state("見せるウィンドウが無い"))?;
    user.raise(hwnd);
    Ok(())
}

/// 最上位のウィンドウ `hwnd` を見えないものにする (メッセージは送らない)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WS_VISIBLE を下ろし、更新の領域と消去の求めを空にし、Z 順から外す @test(sake::guests swphide::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<(), End>)]
pub(super) fn conceal(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    let window = user.windows.get_mut(&hwnd).ok_or(state("隠すウィンドウが無い"))?;
    window.visible = false;
    window.update = Region::default();
    window.erase = false;
    window.style &= !super::super::api::WS_VISIBLE;
    user.desktop.zorder.retain(|entry| *entry != hwnd);
    Ok(())
}
