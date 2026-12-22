//! 状態を変える段 ([`Effect`]) の処理。

use super::mouse_move;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::gdi32::surface::Region;
use crate::win::user32::api::WS_VISIBLE;
use crate::win::user32::seq::Effect;
use crate::win::user32::{Hwnd, Role, User, Window, child, control, exposure, family, msg, moving, paint};
use crate::win::{Env, state};

/// 状態を変える段を処理する。
///
/// # 契約
/// - 拒む: 見えるゲストのクラスの子を持つダイアログでないウィンドウを見せれば `Unsupported`。見せるか隠すウィンドウが無ければ内部の不変条件の違反。並べ直しの WM_MOUSEMOVE の失敗
/// - 後: 見せる (全体を更新の領域にして消去を求め、Z 順の先頭へ)、描き直しを求める (全体を更新の領域にして消去を求める)、隠す (更新を空にし Z 順から外す)、活性にする (Z 順の先頭へ。前面でないままにもできる)、前面にする、非活性にする、並べ直す (カーソルの下へ WM_MOUSEMOVE)、更新を空にする、メニューの行を描いた色を覚える、拡張様式を替える、子の WS_VISIBLE を変える、下のウィンドウの描き直しを求める、枠を描いたことにする、フォーカスのやりとりの相手を替える、ホストへ見せる、押しボタンの既定を替える、子孫と一緒に移す (壊れたウィンドウは何もしない) @test(the_gui_scenario_matches_windows) @test(sake::guests dragaccept::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 並べ直しの WM_MOUSEMOVE を積む途中で止まる @test(the_gui_scenario_matches_windows)
pub fn apply(user: &mut User, env: &mut Env<'_>, effect: Effect) -> Result<(), End> {
    match effect {
        Effect::ShowChild(hwnd) => {
            let window = user.windows.get_mut(&hwnd).ok_or(state("見せる子が無い"))?;
            window.visible = true;
            window.style |= WS_VISIBLE;
            if family::shown(user, hwnd) {
                exposure::appeared(user, hwnd)?;
            }
        }
        Effect::HideChild(hwnd) => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                conceal(window);
            }
        }
        Effect::Uncover { hwnd, rect } => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.uncover(rect);
            }
        }
        Effect::Framed(hwnd) => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.unframed = false;
            }
        }
        Effect::Partner(partner) => user.desktop.partner = partner,
        Effect::Point { thread, cursor } => {
            user.cursors.select(thread, Some(cursor));
        }
        Effect::Reorder { hwnd, end } => child::place(user, hwnd, end)?,
        Effect::Show(hwnd) => {
            if family::has_shown_guest_child(user, hwnd) {
                return Err(unsupported("ShowWindow", User32Case::ShowWithShownChild));
            }
            show(user, hwnd)?;
        }
        Effect::ShowDialog(hwnd) => show(user, hwnd)?,
        Effect::Hide(hwnd) => {
            conceal(user.windows.get_mut(&hwnd).ok_or(state("隠すウィンドウが無い"))?);
            user.desktop.zorder.retain(|entry| *entry != hwnd);
        }
        Effect::Press { hwnd, pressed } => {
            if let Some(control) = user.control_mut(hwnd) {
                control.pressed = pressed;
            }
        }
        Effect::Toggle(hwnd) => {
            if let Some(control::Kind::CheckBox { checked, .. }) = user.control_mut(hwnd).map(|control| &mut control.kind) {
                *checked = !*checked;
            }
        }
        Effect::Capture(hwnd) => {
            user.desktop.capture = Some(hwnd);
            mouse_move(user, env)?;
        }
        Effect::Release(hwnd) => {
            if user.desktop.capture == Some(hwnd) {
                user.desktop.capture = None;
                mouse_move(user, env)?;
            }
        }
        Effect::Activate(hwnd) => {
            // 前面へ来る途中で壊されたウィンドウは活性にならない。
            if !user.windows.contains_key(&hwnd) {
                return Ok(());
            }
            user.desktop.activation.activate(hwnd);
            user.raise(hwnd);
        }
        Effect::ActivateBehind(hwnd) => {
            user.desktop.activation.activate_behind(hwnd);
            user.raise(hwnd);
        }
        Effect::Raise(hwnd) => user.raise(hwnd),
        Effect::Foreground => user.desktop.activation.bring_front(),
        Effect::Deactivate => user.desktop.activation.deactivate(),
        Effect::Retire(hwnd) => retire(user, hwnd)?,
        Effect::Arranged => mouse_move(user, env)?,
        Effect::Invalidate(hwnd) => {
            user.invalidate_family(hwnd).ok_or(state("描き直すウィンドウが無い"))?;
        }
        Effect::Validate(hwnd) => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.update = Region::default();
            }
        }
        Effect::BarDrawn { menu, inactive } => {
            if let Some(entry) = user.menus.get_mut(menu) {
                entry.bar.inactive = inactive;
            }
        }
        Effect::Unplace(hwnd) => {
            user.placing.remove(&hwnd);
        }
        Effect::ExStyle { hwnd, value } => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.ex_style = value;
            }
        }
        Effect::Present(hwnd) => paint::present(user, env, hwnd),
        Effect::Default { hwnd, default } => control::button::set_default(user, hwnd, default)?,
        Effect::Slide(hwnd) => moving::slide(user, hwnd)?,
        Effect::Expose(hwnd) => {
            let window = user.windows.get_mut(&hwnd).ok_or(state("描き直すウィンドウが無い"))?;
            window.renew();
            window.unframed = window.role == Role::Guest;
        }
        Effect::Resized { hwnd, old } => exposure::resized(user, hwnd, old)?,
        Effect::Disabled { hwnd, disabled } => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.style = family::disabled_style(window.style, disabled);
            }
        }
    }
    Ok(())
}

/// ウィンドウ `window` を隠す。
///
/// # 契約
/// - 後: 見える印と WS_VISIBLE を下ろし、描き直しと消去と枠の求めを忘れる @test(the_gui_scenario_matches_windows)
/// - 変える: window
fn conceal(window: &mut Window) {
    window.visible = false;
    window.update = Region::default();
    window.erase = false;
    window.unframed = false;
    window.style &= !WS_VISIBLE;
}

/// 活性のウィンドウ `hwnd` が、何も送らずに終わる。
///
/// # 契約
/// - 拒む: 中にフォーカスを持つのにウィンドウかキューが無ければ内部の不変条件の違反
/// - 後: 中のフォーカスと活性のウィンドウが無くなる @test(sake::guests dlgheld::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
fn retire(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    if family::holds_focus(user, hwnd) {
        let thread = user.window(hwnd.0).map(|window| window.thread).ok_or(state("フォーカスを外すウィンドウが無い"))?;
        msg::queue(user, thread)?.focus.take();
    }
    user.desktop.activation.deactivate();
    Ok(())
}

/// 一番上のウィンドウ `hwnd` を見せる。
///
/// # 契約
/// - 拒む: 無ければ内部の不変条件の違反
/// - 後: 見える印と WS_VISIBLE を立て、家族の全体を更新の領域にして消去を求め、Z 順の先頭へ置く @test(the_gui_scenario_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — 見える印を立てた後で家族が無いと分かって止まる
fn show(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    let window = user.windows.get_mut(&hwnd).ok_or(state("見せるウィンドウが無い"))?;
    window.visible = true;
    window.style |= WS_VISIBLE;
    user.invalidate_family(hwnd).ok_or(state("見せるウィンドウが無い"))?;
    user.raise(hwnd);
    Ok(())
}
