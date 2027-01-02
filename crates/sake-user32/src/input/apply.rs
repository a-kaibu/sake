//! 状態を変える段 ([`Effect`]) の処理。

use super::{capture, mouse_move, show};
use sake::end::End;
use sake_gdi32::surface::Region;
use sake_gdi32::windowed::{Reach, WindowSurfaces};
use crate::seq::Effect;
use crate::{Hwnd, User, child, control, exposure, family, grow, iconic, msg, moving, place};
use sake::win::{Env, state};
use sake::win::api::unsupported;
use sake_user32_core::restack::{Place, Unmeasured};
use crate::cases::User32Case;

/// 状態を変える段を処理する。
///
/// # 契約
/// - 拒む: スクロールバーのあるウィンドウを見せるか、見えるゲストのクラスの子を持つダイアログでないウィンドウを見せれば `End`。見せるか隠すウィンドウが無ければ内部の不変条件の違反。並べ直しの WM_MOUSEMOVE の失敗
/// - 後: 見せる (全体を更新の領域にして消去を求め、Z 順の先頭へ)、描き直しを求める (全体を更新の領域にして消去を求める)、隠す (更新を空にし Z 順から外す)、活性にする (見えていれば Z 順の先頭へ。前面でないままにもできる)、前面にする、非活性にする、並べ直す (カーソルの下へ WM_MOUSEMOVE)、更新を空にする、メニューの行を描いた色を覚える、拡張様式を替える、広げる ([`crate::grow::grown`])、子の WS_VISIBLE を変える、下のウィンドウの描き直しを求める、枠を描いたことにする、フォーカスのやりとりの相手を替える、ホストへ見せる、押しボタンの既定を替える、子孫と一緒に移す (壊れたウィンドウは何もしない) @test(the_gui_scenario_matches_windows) @test(sake::guests dragaccept::the_default_host_matches_windows)
/// - 失敗: 変えうる env, user, surfaces — 並べ直しの WM_MOUSEMOVE を積む途中で止まる @test(the_gui_scenario_matches_windows)
pub fn apply(user: &mut User, surfaces: &mut WindowSurfaces, env: &mut Env<'_>, effect: Effect) -> Result<(), End> {
    match effect {
        Effect::ShowChild(hwnd) => {
            user.windows.set_visible(surfaces, hwnd, Reach::Shown).ok_or(state("見せる子が無い"))?;
            if user.windows.shown(hwnd) {
                exposure::appeared(user, hwnd)?;
            }
        }
        Effect::HideChild(hwnd) => {
            show::put_out(user, surfaces, hwnd, Reach::Hidden);
        }
        Effect::Uncover { hwnd, rect } => exposure::uncovered(user, hwnd, rect)?,
        Effect::Rebarred { hwnd, old } => exposure::rebarred(user, hwnd, old)?,
        Effect::ReleaseUnder(hwnd) => release_under(user, hwnd)?,
        Effect::Postponed(hwnd) => exposure::postponed(user, hwnd)?,
        Effect::ListBars { hwnd, whole } => exposure::rebarred_list(user, hwnd, whole)?,
        Effect::Framed(hwnd) => {
            if let Some(paint) = user.paints.get_mut(hwnd) {
                paint.border.painted();
            }
        }
        Effect::Partner(partner) => user.desktop.partner = partner,
        Effect::Point { thread, cursor } => {
            user.cursors.select(thread, Some(cursor));
        }
        Effect::Reorder { hwnd, slot } => child::arrange::place(user, hwnd, slot)?,
        Effect::Show(hwnd) => {
            show::reveal(user, surfaces, hwnd)?;
            user.raise_shown(hwnd);
        }
        Effect::ShowInPlace(hwnd) => show::reveal(user, surfaces, hwnd)?,
        Effect::Zoom(hwnd) => {
            if let Some(window) = user.windows.get_mut(hwnd) {
                window.style |= crate::frame::WS_MAXIMIZE;
            }
        }
        Effect::ShowFamily(hwnd) => {
            show::reveal_family(user, surfaces, hwnd)?;
            user.raise_shown(hwnd);
        }
        Effect::Reveal(hwnd) => show::reveal_unpainted(user, surfaces, hwnd)?,
        Effect::Hide(hwnd) => show::conceal(user, surfaces, hwnd, Reach::Hidden)?,
        Effect::HideByStyle(hwnd) => show::conceal(user, surfaces, hwnd, Reach::StyleHidden)?,
        Effect::Park { hwnd, order } => iconic::park(user, hwnd, order)?,
        Effect::Unpark(hwnd) => iconic::unpark(user, hwnd)?,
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
        Effect::Caret { hwnd, at } => control::typed::set_caret(user, hwnd, at)?,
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
        Effect::Restack { hwnd, after } => {
            let place = match after {
                0 => Place::Top,
                1 => Place::Bottom,
                other => Place::Under(Hwnd(other)),
            };
            // 呼び出しの前に測った組み合わせと確かめてある。WM_WINDOWPOSCHANGING の中で壊されたら並びは変えない。
            match user.restack(hwnd, place) {
                Ok(()) | Err(Unmeasured::Unlisted) => {}
                Err(Unmeasured::GroupBehindWindow | Unmeasured::DeepGroup) => return Err(unsupported("SetWindowPos", User32Case::OtherZOrder)),
            }
        }
        Effect::ActivateHidden(hwnd) => user.activate_hidden(hwnd),
        Effect::Raise(hwnd) => user.raise(hwnd),
        // WM_IME_SETCONTEXT の手続きの中で壊されたら何もしない。
        Effect::StatusOpen(hwnd) => {
            if user.windows.get(&hwnd).is_some() {
                user.marks.set_ime_status_open(hwnd, true);
            }
        }
        Effect::StatusClose(hwnd) => {
            user.marks.set_ime_status_open(hwnd, false);
        }
        Effect::Reparent { hwnd, parent } => crate::reparent::moved(user, surfaces, hwnd, parent)?,
        Effect::Foreground => user.desktop.activation.bring_front(),
        Effect::Deactivate => user.desktop.activation.deactivate(),
        Effect::Arranged if user.desktop.activation.behind() => {}
        Effect::Retire(hwnd) => retire(user, hwnd)?,
        Effect::Arranged => mouse_move(user, env, 0)?,
        Effect::Invalidate(hwnd) => user.invalidate_family(hwnd).ok_or(state("描き直すウィンドウが無い"))?,
        Effect::Redraw { hwnd, erase } => {
            let area = user.windows.child_area(hwnd).filter(|area| !area.is_empty());
            if let (Some(area), Some(paint)) = (area, user.paints.get_mut(hwnd)) {
                paint.update.replace(Region::rect(area));
                paint.erase = paint.erase || erase;
            }
        }
        Effect::Validate(hwnd) => {
            if let Some(paint) = user.paints.get_mut(hwnd) {
                paint.update.take();
            }
        }
        Effect::BarDrawn { menu, inactive } => {
            if let Some(entry) = user.menus.get_mut(menu) {
                entry.bar.inactive = inactive;
            }
        }
        Effect::Unplace(hwnd) => drop(user.placing.remove(&hwnd)),
        Effect::Placing { hwnd, rect } => drop(user.placing.insert(hwnd, rect)),
        Effect::Unmoved(hwnd) => {
            if let Some(window) = user.window(hwnd.0).map(|window| window.window) {
                user.placing.insert(hwnd, window);
            }
        }
        Effect::Grown { hwnd, before } => {
            let client = user.window(hwnd.0).ok_or(state("広げたウィンドウが無い"))?.client();
            grow::grown(user.paints.get_mut(hwnd).ok_or(state("広げたウィンドウが無い"))?, client, before);
        }
        Effect::Style { hwnd, value } => {
            if let Some(window) = user.windows.get_mut(hwnd) {
                place::style::restyle(window, value);
            }
        }
        Effect::ExStyle { hwnd, value } => {
            if let Some(window) = user.windows.get_mut(hwnd) {
                window.ex_style = value;
            }
            let layered = value & sake_user32_core::winframe::WS_EX_LAYERED != 0;
            if sake_user32_core::layered::relayer(&mut user.windows, surfaces, hwnd, layered) {
                surfaces.present(&mut env.viewer(), hwnd);
            }
        }
        Effect::Present(hwnd) => surfaces.present(&mut env.viewer(), hwnd),
        Effect::Default { hwnd, default } => control::button::set_default(user, hwnd, default)?,
        Effect::Slide(hwnd) => moving::slide(user, surfaces, hwnd)?,
        Effect::Expose(hwnd) => {
            let client = user.window(hwnd.0).ok_or(state("描き直すウィンドウが無い"))?.client();
            let paint = user.paints.get_mut(hwnd).ok_or(state("描き直すウィンドウが無い"))?;
            paint.renew(client);
            paint.border.shown(true);
        }
        Effect::Resized { hwnd, old, client, waited } => exposure::resized(user, hwnd, exposure::Before { window: old, client, waited })?,
        Effect::Disabled { hwnd, disabled } => {
            if let Some(window) = user.windows.get_mut(hwnd) {
                window.style = sake_user32_core::styles::disabled(window.style, disabled);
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
fn retire(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    if family::holds_focus(user, hwnd) {
        let thread = user.window(hwnd.0).map(|window| window.thread).ok_or(state("フォーカスを外すウィンドウが無い"))?;
        msg::queue(user, thread)?.focus.take();
    }
    user.desktop.activation.deactivate();
    Ok(())
}

/// 子 `hwnd` の下を、親の更新の領域から除く。
///
/// # 契約
/// - 拒む: 親の更新の領域が子の下の他にもあれば (Windows で測っていない) `UpdateChildOverParent`。子か親が無ければ内部の不変条件の違反
/// - 後: 親の更新の領域から子の長方形を除く @test(sake::guests dlgpage::the_default_host_matches_windows)
fn release_under(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    let Some((rect, crate::Family::Child { parent, .. })) = user.windows.get(&hwnd).map(|window| (window.window, window.family)) else {
        return Err(state("見せた子が無い"));
    };
    let client = user.window(parent.0).ok_or(state("子の親が無い"))?.client();
    let under = user.paints.get_mut(parent).ok_or(state("子の親が無い"))?;
    if under.release(client, rect) { Ok(()) } else { Err(unsupported("CreateDialogParamA", User32Case::UpdateChildOverParent)) }
}
