//! 状態を変える段 ([`Effect`]) の処理。

use super::{capture, mouse_move, show};
use crate::end::End;
use crate::win::gdi32::surface::Region;
use crate::win::user32::seq::Effect;
use crate::win::user32::{Hwnd, Role, User, child, control, exposure, family, grow, msg, moving, paint, place};
use crate::win::{Env, state};

/// 状態を変える段を処理する。
///
/// # 契約
/// - 拒む: スクロールバーのあるウィンドウを見せるか、見えるゲストのクラスの子を持つダイアログでないウィンドウを見せれば `End`。見せるか隠すウィンドウが無ければ内部の不変条件の違反。並べ直しの WM_MOUSEMOVE の失敗
/// - 後: 見せる (全体を更新の領域にして消去を求め、Z 順の先頭へ)、描き直しを求める (全体を更新の領域にして消去を求める)、隠す (更新を空にし Z 順から外す)、活性にする (見えていれば Z 順の先頭へ。前面でないままにもできる)、前面にする、非活性にする、並べ直す (カーソルの下へ WM_MOUSEMOVE)、更新を空にする、メニューの行を描いた色を覚える、拡張様式を替える、広げる ([`crate::win::user32::grow::grown`])、子の WS_VISIBLE を変える、下のウィンドウの描き直しを求める、枠を描いたことにする、フォーカスのやりとりの相手を替える、ホストへ見せる、押しボタンの既定を替える、子孫と一緒に移す (壊れたウィンドウは何もしない) @test(the_gui_scenario_matches_windows) @test(sake::guests dragaccept::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 並べ直しの WM_MOUSEMOVE を積む途中で止まる @test(the_gui_scenario_matches_windows)
pub fn apply(user: &mut User, env: &mut Env<'_>, effect: Effect) -> Result<(), End> {
    match effect {
        Effect::ShowChild(hwnd) => {
            show::set_visible(user.windows.get_mut(&hwnd).ok_or(state("見せる子が無い"))?, true);
            if family::shown(user, hwnd) {
                exposure::appeared(user, hwnd)?;
            }
        }
        Effect::HideChild(hwnd) => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                show::put_out(window);
            }
        }
        Effect::Uncover { hwnd, rect } => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.uncover(rect);
            }
        }
        Effect::Framed(hwnd) => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.border.painted();
            }
        }
        Effect::Partner(partner) => user.desktop.partner = partner,
        Effect::Point { thread, cursor } => {
            user.cursors.select(thread, Some(cursor));
        }
        Effect::Reorder { hwnd, slot } => child::arrange::place(user, hwnd, slot)?,
        Effect::Show(hwnd) => {
            show::reveal(user, hwnd)?;
            user.raise_shown(hwnd);
        }
        Effect::ShowInPlace(hwnd) => show::reveal(user, hwnd)?,
        Effect::ShowFamily(hwnd) => {
            show::reveal_family(user, hwnd)?;
            user.raise_shown(hwnd);
        }
        Effect::Reveal(hwnd) => show::reveal_unpainted(user, hwnd)?,
        Effect::Hide(hwnd) => show::conceal(user, hwnd)?,
        Effect::HideByStyle(hwnd) => show::conceal_by_style(user, hwnd)?,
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
        Effect::Capture { hwnd, hold } => capture::hold(user, hwnd, hold),
        Effect::Release(hwnd) => capture::release(user, env, hwnd)?,
        Effect::Activate(hwnd) => {
            // 前面へ来る途中で壊されたウィンドウは活性にならない。
            if !user.windows.contains_key(&hwnd) {
                return Ok(());
            }
            user.activate(hwnd, false);
            user.raise(hwnd);
        }
        Effect::ActivateBehind(hwnd) => {
            user.activate(hwnd, true);
            user.raise(hwnd);
        }
        Effect::ActivateInPlace(hwnd) => user.activate(hwnd, true),
        Effect::ActivateHidden(hwnd) => user.activate_hidden(hwnd),
        Effect::Raise(hwnd) => user.raise(hwnd),
        Effect::Foreground => user.desktop.activation.bring_front(),
        Effect::Deactivate => user.desktop.activation.deactivate(),
        Effect::Arranged if user.desktop.activation.behind() => {}
        Effect::Retire(hwnd) => retire(user, hwnd)?,
        Effect::Arranged => mouse_move(user, env, 0)?,
        Effect::Invalidate(hwnd) => user.invalidate_family(hwnd).ok_or(state("描き直すウィンドウが無い"))?,
        Effect::Redraw { hwnd, erase } => {
            let area = user.child_area(hwnd).filter(|area| !area.is_empty());
            if let (Some(area), Some(window)) = (area, user.windows.get_mut(&hwnd)) {
                window.update.replace(Region::rect(area));
                window.erase = window.erase || erase;
            }
        }
        Effect::Validate(hwnd) => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.update.take();
            }
        }
        Effect::BarDrawn { menu, inactive } => {
            if let Some(entry) = user.menus.get_mut(menu) {
                entry.bar.inactive = inactive;
            }
        }
        Effect::Unplace(hwnd) => drop(user.placing.remove(&hwnd)),
        Effect::Grown { hwnd, before } => {
            grow::grown(user.windows.get_mut(&hwnd).ok_or(state("広げたウィンドウが無い"))?, before);
        }
        Effect::Style { hwnd, value } => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                place::style::restyle(window, value);
            }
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
            window.border.shown(window.role == Role::Guest);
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
