//! ウィンドウを活性・非活性にするときに送る段。

use super::api::OTHER_APP_WINDOW;
use super::{OTHER_APP_THREAD, SWP_ZORDER, SWP_ZORDER_CHANGED, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::end::End;
use crate::win::cases::User32Case;
use crate::win::state;
use crate::win::user32::seq::{Check, Effect, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, User};

/// 活性化の変化 (Z 順の WINDOWPOS)。
///
/// # 契約
/// - 後: Z 順の変化の WINDOWPOS の段の引数
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Hwnd, [i32; 4], u32) -> Param)]
const fn zorder_pos(hwnd: Hwnd, rect: [i32; 4], flags: u32) -> Param {
    Param::Pos(WindowPos { hwnd, after: 0, rect, flags })
}

/// 活性にするウィンドウの Z 順が変わるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raise {
    /// 先頭へ動く: WM_WINDOWPOSCHANGED を送る。
    Moved,
    /// もう先頭にある: WM_WINDOWPOSCHANGING だけを送る (Windows 実機 guest/otherwin.golden)。
    Kept,
}

/// `hwnd` を活性にする段 (他のアプリか別のスレッドから戻る。Windows 実機の SetForegroundWindow)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WM_WINDOWPOSCHANGING・活性にする・(`raise` が [`Raise::Moved`] なら) WM_WINDOWPOSCHANGED・WM_ACTIVATEAPP・WM_NCACTIVATE・WM_ACTIVATE・フォーカス・並べ直しの、Windows と同じ順の段 @test(the_gui_scenario_matches_windows)
/// - 失敗: 何も変えない @test(the_gui_scenario_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32, Raise) -> Result<Vec<Step>, End>)]
pub fn activation_steps(user: &User, hwnd: Hwnd, previous_thread: u32, raise: Raise) -> Result<Vec<Step>, End> {
    let window = user.window(hwnd.0).ok_or(state("活性にするウィンドウが無い"))?;
    let rect = window.window;
    let size = [rect.left, rect.top, rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)];
    let send = |message, wparam, lparam| Step::Send(Send { hwnd, message, wparam, lparam, check: Check::Nothing });
    let mut steps = vec![
        send(WM_WINDOWPOSCHANGING, Param::Value(0), zorder_pos(hwnd, [0; 4], SWP_ZORDER)),
        Step::Effect(Effect::Activate(hwnd)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), zorder_pos(hwnd, size, SWP_ZORDER_CHANGED)),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(previous_thread)),
        send(WM_NCACTIVATE, Param::Value(1), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
        Step::FocusIfNone(hwnd),
        Step::Effect(Effect::Arranged),
    ];
    if raise == Raise::Kept {
        steps.retain(|step| !matches!(step, Step::Send(send) if send.message == WM_WINDOWPOSCHANGED));
    }
    Ok(steps)
}

/// 活性にするウィンドウの置き場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Place {
    /// 前面のアプリのウィンドウの後ろで活性になる。
    Behind,
    /// 隠れたまま、Z 順を変えずに活性になる。
    Hidden,
    /// 前面で活性になる。
    Front,
}

/// 活性にしたウィンドウへフォーカスを移した後に残る最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Focused {
    /// 次に枠を描くので、描き終わるまで残す ([`Step::FocusBeforePaint`])。
    BeforePaint,
    /// すぐ落ち着かせる ([`Step::FocusIfNone`])。
    Settled,
}

/// 同じプロセスに活性のウィンドウが無いとき `hwnd` を活性にする段: Z 順の WM_WINDOWPOSCHANGING、WM_ACTIVATEAPP (1)、WM_NCACTIVATE (前面なら 1、
/// 他のアプリが前面なら 0)、WM_ACTIVATE (1)、フォーカス (Windows 実機 guest/sdlwindow.golden・showframed.golden・widewin.golden・
/// showpoparea.golden)。
///
/// # 契約
/// - 後: 上の順の段。後ろの窓は他のアプリのウィンドウ @test(sake::guests showframed::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Place, Focused) -> [Step; 6])]
pub(in crate::win::user32) fn activated_steps(hwnd: Hwnd, place: Place, focused: Focused) -> [Step; 6] {
    let (activate, active) = match place {
        Place::Behind => (Effect::ActivateBehind(hwnd), 0),
        Place::Hidden => (Effect::ActivateHidden(hwnd), 0),
        Place::Front => (Effect::Activate(hwnd), 1),
    };
    let send = |message, wparam, lparam| Step::Send(Send { hwnd, message, wparam: Param::Value(wparam), lparam, check: Check::Nothing });
    [
        send(WM_WINDOWPOSCHANGING, 0, Param::Pos(WindowPos { hwnd, after: OTHER_APP_WINDOW, rect: [0; 4], flags: SWP_ZORDER })),
        Step::Effect(activate),
        send(WM_ACTIVATEAPP, 1, Param::Value(OTHER_APP_THREAD)),
        send(WM_NCACTIVATE, active, Param::Value(0)),
        send(WM_ACTIVATE, 1, Param::Value(0)),
        match focused {
            Focused::BeforePaint => Step::FocusBeforePaint(hwnd),
            Focused::Settled => Step::FocusIfNone(hwnd),
        },
    ]
}

/// `hwnd` を非活性にする段 (他のアプリか別のスレッド `next_thread` へ移る)。
///
/// # 契約
/// - 後: WM_NCACTIVATE (0 は扱わない)・WM_ACTIVATE・WM_ACTIVATEAPP・フォーカスを外すの、Windows と同じ順の段 @test(the_gui_scenario_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(Hwnd, u32) -> Vec<Step>)]
pub fn deactivation_steps(hwnd: Hwnd, next_thread: u32) -> Vec<Step> {
    vec![
        Step::Send(Send { hwnd, message: WM_NCACTIVATE, wparam: Param::Value(0), lparam: Param::Value(0), check: Check::ZeroUnsupported(User32Case::NcActivateRefused) }),
        Step::Send(Send::values(hwnd, WM_ACTIVATE, 0, 0)),
        Step::Send(Send::values(hwnd, WM_ACTIVATEAPP, 0, next_thread)),
        Step::Unfocus,
    ]
}
