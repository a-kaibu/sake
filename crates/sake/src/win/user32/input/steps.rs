//! ウィンドウを活性・非活性にするときに送る段。

use super::{SWP_ZORDER, SWP_ZORDER_CHANGED, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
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
