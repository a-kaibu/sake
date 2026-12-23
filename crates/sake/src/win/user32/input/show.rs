//! 活性のまま隠れているウィンドウを見せる列。

#[cfg(kani)]
mod proofs;

use super::api::{OTHER_APP_WINDOW, SWP_SHOW, SWP_SHOWN, WM_ERASEBKGND, WM_NCPAINT, WM_SHOWWINDOW};
use super::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, point_lparam};
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::api::{WM_MOVE, WM_SIZE, WS_VISIBLE};
use crate::win::user32::defproc::SIZE_RESTORED;
use crate::win::user32::menu::init::init_step;
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, Point, User, Window};
use crate::win::{Reply, state};

/// Z 順がもう変わらないウィンドウなら [`SWP_SHOWN`] に足す旗 SWP_NOZORDER (Windows 実機 guest/swpmenu.golden・bootdlg.golden)。
const SWP_NOZORDER: u32 = 0x0004;
/// 前面のウィンドウ (日本語版 Windows の 808 で、前面を取れたときの guest/swpmenu.c の出力) か、一度見せて活性のまま様式で隠した
/// ウィンドウ (前面でなくても。guest/restyle.golden の reshow) なら更に足す旗。
const SWP_SHOWN_FOREGROUND: u32 = 0x4000_0000;

/// もう活性のウィンドウを見せ終えたときの WM_WINDOWPOSCHANGED の旗。IME のウィンドウをもう並べてあれば (`sorted`) Z 順は変わらず、
/// SetWindowPos で活性にしてから初めて Z 順を渡すなら ([`crate::win::user32::Local::unsorted`]) 並べ直すので変わる。
/// `restyled` は一度見せてから様式の書き換えで隠したか。
///
/// # 契約
/// - 拒む: 並べ直すのに前面 (`behind` が偽) なら測っていないので、その場合 @kani(user_shown_flags)
/// - 後: 上の旗 @kani(user_shown_flags) @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests drawbar::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows) @test(sake::guests restyle::the_default_host_matches_windows)
///
/// 篩型で絞らない: 真偽の組だけ
#[flux_rs::spec(fn(bool, bool, bool) -> Result<u32, User32Case>)]
const fn shown_flags(sorted: bool, behind: bool, restyled: bool) -> Result<u32, User32Case> {
    let shown = if restyled || !behind { SWP_SHOWN | SWP_SHOWN_FOREGROUND } else { SWP_SHOWN };
    match (sorted, behind) {
        (true, _) => Ok(shown | SWP_NOZORDER),
        (false, true) => Ok(shown),
        (false, false) => Err(User32Case::ShowActiveOtherForm),
    }
}

/// もう活性の、隠れたウィンドウを SW_SHOW で見せる (体験版 4025 は隠れたままの SetWindowPos が、2037 は子への SetFocus が
/// 活性にした)。Windows 実機 (guest/swpmenu.golden・bootdlg.golden・widewin.golden・showsized.golden) の順: WM_SHOWWINDOW、(最後のエラーを 0 に)、
/// WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、WM_NCPAINT (1)、WM_ERASEBKGND、WM_WINDOWPOSCHANGED、メニューの行があれば
/// WM_UAHINITMENU、無ければまだ送っていない WM_SIZE と WM_MOVE (送ってあれば無い。体験版 4025 の全画面のポップアップ。guest/fullpop.golden・restyle.golden)。活性化は済んでいるので送らず、前面も変えない。
///
/// # 契約
/// - 前: `handle` は呼んだスレッドの、隠れた活性のウィンドウ @caller
/// - 拒む: メニューの行があって WM_SIZE と WM_MOVE をまだ送っていないウィンドウと、[`shown_flags`] の拒む組なら `End`
/// - 後: 上の順の列を始めて 0 (前は隠れていた) を返す。IME のウィンドウを並べ直す前 ([`crate::win::user32::Local::unsorted`]) なら、並べ直したことにする @test(sake::guests drawbar::the_default_host_matches_windows) @test(sake::guests swpmenu::the_default_host_matches_windows) @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows) @test(sake::guests showsized::the_default_host_matches_windows) @test(sake::guests restyle::the_default_host_matches_windows)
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
    let restyled = ctx.dll().style_hidden.hidden(handle);
    let sorts = ctx.dll_mut().local.unsorted.take_if(|unsorted| *unsorted == handle).is_some();
    let shown = shown_flags(!sorts, ctx.dll().desktop.activation.behind(), restyled).map_err(|case| unsupported("ShowWindow", case))?;
    let mut steps = vec![
        send(WM_SHOWWINDOW, Param::Value(1), Param::Value(0), Check::Succeed),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: OTHER_APP_WINDOW, rect: [0; 4], flags: SWP_SHOW }), Check::Nothing),
        Step::Effect(Effect::Show(handle)),
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(handle)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: OTHER_APP_WINDOW, flags: shown }, Check::Nothing),
    ];
    steps.extend(last);
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// ウィンドウ `window` の、見えるかと様式の WS_VISIBLE を一緒に替える。二つがずれないように、見えるかを書くのはここだけ
/// (規則 owners)。
///
/// # 契約
/// - 後: 見えるかと WS_VISIBLE が `visible` で、他の様式は変わらない @test(sake::guests restyle::the_default_host_matches_windows)
/// - 変える: window
pub(super) const fn set_visible(window: &mut Window, visible: bool) {
    window.visible = visible;
    if visible {
        window.style |= WS_VISIBLE;
    } else {
        window.style &= !WS_VISIBLE;
    }
}

/// 最上位のウィンドウ `hwnd` を、描き直しを求めずに見えるものにする (様式の書き換えと SWP_NOREDRAW)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WS_VISIBLE を立て、Z 順の先頭へ置く。更新の領域は変えない @test(sake::guests bgiwin::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<(), End>)]
pub(super) fn reveal_unpainted(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    set_visible(user.windows.get_mut(&hwnd).ok_or(state("見せるウィンドウが無い"))?, true);
    user.style_hidden.forget(hwnd);
    user.raise(hwnd);
    Ok(())
}

/// 最上位のウィンドウ `hwnd` を見えるものにする (メッセージは送らない)。
///
/// # 契約
/// - 拒む: WS_VISIBLE のゲストのクラスの子があるか、WS_CLIPCHILDREN で WS_VISIBLE の子があれば `End`。[`reveal_family`] の拒むもの
/// - 後: [`reveal_family`] @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests editchild::the_default_host_matches_windows)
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
    reveal_family(user, hwnd)
}

/// 最上位のウィンドウ `hwnd` を、子孫のクラスを問わず、WS_VISIBLE の子も一緒に見えるものにする (メッセージは送らない)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WS_VISIBLE を立て、見える子孫と共に全体を更新の領域にして消去を求める (重なりの順は呼ぶ側が決める) @test(sake::guests formshow::the_default_host_matches_windows) @test(the_gui_scenario_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — WS_VISIBLE を立てた後で、更新の領域を作る先祖が無いと分かって止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<(), End>)]
pub(super) fn reveal_family(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    let window = user.windows.get_mut(&hwnd).ok_or(state("見せるウィンドウが無い"))?;
    set_visible(window, true);
    user.invalidate_family(hwnd).ok_or(state("見せるウィンドウが無い"))?;
    user.style_hidden.forget(hwnd);
    user.local.ever_shown = true;
    Ok(())
}

/// ウィンドウ `window` を見えないものにし、描き直しを待つものを忘れる。
///
/// # 契約
/// - 後: WS_VISIBLE を下ろし、更新の領域・消去の求め・枠の描き直しの求めを空にする @test(sake::guests swphide::the_default_host_matches_windows) @test(sake::guests childmove::the_default_host_matches_windows)
/// - 変える: window
pub(super) fn put_out(window: &mut Window) {
    set_visible(window, false);
    window.update.take();
    window.erase = false;
    window.border.painted();
}

/// 最上位のウィンドウ `hwnd` を見えないものにする (メッセージは送らない)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WS_VISIBLE を下ろし、更新の領域と消去の求めを空にする (重なりの順は変わらない) @test(sake::guests swphide::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<(), End>)]
pub(super) fn conceal(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    put_out(user.windows.get_mut(&hwnd).ok_or(state("隠すウィンドウが無い"))?);
    user.style_hidden.forget(hwnd);
    Ok(())
}

/// 最上位のウィンドウ `hwnd` を、様式の書き換えで見えないものにする (メッセージは送らない)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: [`conceal`] と同じく隠し、前に得た DC の描ける範囲は残す @test(sake::guests restyle::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<(), End>)]
pub(super) fn conceal_by_style(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    conceal(user, hwnd)?;
    user.style_hidden.hide(hwnd);
    Ok(())
}
