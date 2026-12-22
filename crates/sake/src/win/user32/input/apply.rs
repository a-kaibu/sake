//! 状態を変える段 ([`Effect`]) の処理。

use super::{capture, mouse_move, show};
use crate::end::End;
use crate::win::gdi32::surface::Region;
use crate::win::user32::api::WS_VISIBLE;
use crate::win::user32::seq::Effect;
use crate::win::user32::{User, child, control, family, grow, paint};
use crate::win::{Env, state};

/// 状態を変える段を処理する。
///
/// # 契約
/// - 拒む: 見せるか隠すウィンドウが無ければ内部の不変条件の違反。並べ直しの WM_MOUSEMOVE の失敗
/// - 後: 見せる (全体を更新の領域にして消去を求め、Z 順の先頭へ)、描き直しを求める (全体を更新の領域にして消去を求める)、隠す (更新を空にし Z 順から外す)、活性にする (見えていれば Z 順の先頭へ。前面でないままにもできる)、前面にする、非活性にする、並べ直す (カーソルの下へ WM_MOUSEMOVE)、更新を空にする、メニューの行を描いた色を覚える、様式を替える、拡張様式を替える、広げる ([`crate::win::user32::grow::grown`])、子の WS_VISIBLE を変える、下のウィンドウの描き直しを求める、枠を描いたことにする、フォーカスのやりとりの相手を替える、ホストへ見せる、押しボタンの既定を替える、子孫と一緒に移す (壊れたウィンドウは何もしない) @test(the_gui_scenario_matches_windows) @test(sake::guests dragaccept::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 並べ直しの WM_MOUSEMOVE を積む途中で止まる @test(the_gui_scenario_matches_windows)
pub fn apply(user: &mut User, env: &mut Env<'_>, effect: Effect) -> Result<(), End> {
    match effect {
        Effect::ShowChild(hwnd) => {
            let window = user.windows.get_mut(&hwnd).ok_or(state("見せる子が無い"))?;
            window.visible = true;
            window.style |= WS_VISIBLE;
            if family::shown(user, hwnd) {
                user.invalidate_family(hwnd).ok_or(state("見せる子が無い"))?;
                user.windows.get_mut(&hwnd).ok_or(state("見せる子が無い"))?.border = super::super::Border::Unpainted;
            }
        }
        Effect::HideChild(hwnd) => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.visible = false;
                window.update = Region::default();
                window.erase = false;
                window.border.painted();
                window.style &= !WS_VISIBLE;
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
        Effect::Reorder { hwnd, end } => child::place(user, hwnd, end)?,
        Effect::Show(hwnd) => show::reveal(user, hwnd)?,
        Effect::ShowFamily(hwnd) => show::reveal_family(user, hwnd)?,
        Effect::Reveal(hwnd) => {
            let window = user.windows.get_mut(&hwnd).ok_or(state("見せるウィンドウが無い"))?;
            window.visible = true;
            window.style |= WS_VISIBLE;
            user.raise(hwnd);
        }
        Effect::Hide(hwnd) => show::conceal(user, hwnd)?,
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
            user.desktop.activation.activate(hwnd);
            user.raise(hwnd);
        }
        Effect::ActivateBehind(hwnd) => {
            user.desktop.activation.activate_behind(hwnd);
            user.raise(hwnd);
        }
        Effect::ActivateHidden(hwnd) => user.activate_hidden(hwnd),
        Effect::Raise(hwnd) => user.raise(hwnd),
        Effect::Foreground => user.desktop.activation.bring_front(),
        Effect::Deactivate => user.desktop.activation.deactivate(),
        Effect::Arranged => mouse_move(user, env, 0)?,
        Effect::Invalidate(hwnd) => {
            user.invalidate_family(hwnd).ok_or(state("描き直すウィンドウが無い"))?;
        }
        Effect::Redraw { hwnd, erase } => {
            let area = user.child_area(hwnd).filter(|area| !area.is_empty());
            if let (Some(area), Some(window)) = (area, user.windows.get_mut(&hwnd)) {
                window.update = Region::rect(area);
                window.erase = window.erase || erase;
            }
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
        Effect::Unplace(hwnd) => drop(user.placing.remove(&hwnd)),
        Effect::Grown { hwnd, before } => {
            grow::grown(user.windows.get_mut(&hwnd).ok_or(state("広げたウィンドウが無い"))?, before);
        }
        Effect::Style { hwnd, value } => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.style = value;
            }
        }
        Effect::ExStyle { hwnd, value } => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.ex_style = value;
            }
        }
        Effect::Present(hwnd) => paint::present(user, env, hwnd),
        Effect::Default { hwnd, default } => control::button::set_default(user, hwnd, default)?,
        Effect::Move(hwnd) => user.place_tree(hwnd)?,
        Effect::Disabled { hwnd, disabled } => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.style = family::disabled_style(window.style, disabled);
            }
        }
    }
    Ok(())
}
