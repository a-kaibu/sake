//! ホストと SendInput の入力を、非同期の状態とメッセージにする。

use super::host::{KeyEvent, host_focus, host_restore, key};
use super::{INPUT, WS_EX_NOPARENTNOTIFY, client_lparam, deliver, feeds, foreground, grab, late, point_lparam, pointer, raw, scans, track};
use sake_user32_core::mapping::relative;
use sake_user32_core::rawwords::wheel_word;
use sake_num::{Absent, OrAbsent};
use crate::input::cases::InputCase;
use crate::cases::User32Case;
use kome::SignalOp;
use super::messages::{button_message, button_vk};
use sake_user32_core::rawdata::{Origin, Raw};
use super::target::mouse_target;
use sake_user32_core::input::{Kind, Queued, WM_MOUSEMOVE};
use sake_user32_core::keys::{VK_MENU, VK_PACKET};
use crate::seq::Step;
use crate::{Family, Hwnd, Message, Point, Role, TickCount, Window};
use sake::end::End;
use sake::host::{Button, InputEvent, Scan};
use sake::win::api::unsupported;
use sake::win::{Env, state};
use crate::User;
use sake_user32_core::wm::WM_MOUSEWHEEL;

/// `hwnd` のスレッドの入力の列へ積む。
#[flux_rs::spec(fn(&mut User, &mut Env, Hwnd, (u32, u32, u32), Kind, u32) -> Result<(), End>)]
pub(super) fn queue_input(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd, (message, wparam, lparam): (u32, u32, u32), kind: Kind, extra: u32) -> Result<(), End> {
    let thread = user.window(hwnd.0).ok_or(state("入力の宛先のウィンドウが無い"))?.thread;
    let pt = user.desktop.cursor;
    let time = TickCount::at(env.kernel.now());
    let serial = user.desktop.take_serial();
    let lparam = if let Kind::Raw(_) = kind { raw::handle(serial) } else { lparam };
    let entry = Queued { serial, message: Message { hwnd: hwnd.0, message, wparam: u64::from(wparam), lparam: sake_user32_core::message::signed(lparam), time, pt }, kind, extra };
    crate::msg::ensure_queue(user, env, thread)?;
    let queue = crate::msg::queue(user, thread)?;
    queue.push_input(entry);
    let wake = queue.wake;
    crate::msg::signal_from(env, thread, wake)
}

/// カーソルの下のウィンドウ (捕まえていればそのウィンドウ) へ WM_MOUSEMOVE を積む (宛先が無ければ何もしない)。
/// 離れを追跡しているウィンドウから出ていれば、先に離れを扱う ([`track::moved_out`])。
///
/// # 契約
/// - 拒む: `queue_input` の拒むもの
/// - 後: 離れを扱い、宛先 ([`mouse_target`]) があれば届けていない離れの WM_MOUSELEAVE と WM_MOUSEMOVE をこの順に積む。無ければ離れを扱うだけ @test(sake::translated guest::track::the_translated_run_matches_windows)
/// - 失敗: 変えうる env, user — `queue_input` の失敗
#[flux_rs::spec(fn(&mut User, &mut Env, u32) -> Result<(), End>)]
pub(crate) fn mouse_move(user: &mut User, env: &mut Env<'_>, extra: u32) -> Result<(), End> {
    if user.grabbed(false) {
        return Ok(());
    }
    track::moved_out(user, env)?;
    let pt = user.desktop.cursor;
    let Some((hwnd, captured)) = mouse_target(user, pt, false)? else { return Ok(()) };
    track::deliver_leaving(user, env)?;
    let lparam = client_lparam(user, hwnd, pt)?;
    let mk = user.desktop.mk();
    queue_input(user, env, hwnd, (WM_MOUSEMOVE, mk, lparam), Kind::Mouse { button: None, captured }, extra)
}

/// 機器の動きでカーソルを動かす。動いたら、下のウィンドウへ WM_MOUSEMOVE を積む。登録したプロセスへは生の入力を先に積む。
///
/// # 契約
/// - 拒む: `queue_input` の拒むもの
/// - 後: 画面の内へ収めた位置へカーソルを動かし、動いたなら下のウィンドウへ WM_MOUSEMOVE を積む (生の入力の登録が普通のメッセージを断れば積まない)。生の入力は収める前の動き。同じ位置への動きなら何もしない @test(the_input_scenario_matches_windows)
/// - 失敗: 変えうる env, user — カーソルを動かした後で積む途中で止まる @test(the_input_scenario_matches_windows)
/// - 順序: カーソルを動かしてから積む @test(the_input_scenario_matches_windows)
#[flux_rs::spec(fn(&mut User, &mut Env, i32, i32, Origin) -> Result<(), End>)]
fn move_cursor(user: &mut User, env: &mut Env<'_>, x: i32, y: i32, origin: Origin) -> Result<(), End> {
    let from = user.desktop.cursor;
    let by = relative(Point { x, y }, from);
    let moved = Raw::Mouse { origin, buttons: 0, dx: by.x, dy: by.y };
    if moved == (Raw::Mouse { origin, buttons: 0, dx: 0, dy: 0 }) {
        return Ok(());
    }
    let legacy = raw::sent(user, env, raw::USAGE_MOUSE, moved)?;
    if !late::put(user, x, y) || !legacy {
        return Ok(());
    }
    user.desktop.moved = None;
    mouse_move(user, env, origin.extra())
}

/// ホストからの入力の機器の出来事一つを処理する ([`inject_event`])。
///
/// # 契約
/// - 拒む: [`inject_event`] の拒むもの
/// - 後: [`inject_event`] と同じ @test(the_input_scenario_matches_windows)
/// - 失敗: 変えうる env, user — [`inject_event`] の失敗 @test(the_input_scenario_matches_windows)
pub(crate) fn inject(user: &mut User, env: &mut Env<'_>, event: InputEvent) -> Result<(), End> {
    inject_event(user, env, event, Origin::Device)
}

/// 出来事 `event` が、最後の入力をキーボードにするか。マウスの動きがキーボードでなくすのは Windows 実機 guest/wizcues.ja-golden。
///
/// # 契約
/// - 拒む: 入力の機器の出来事でなければ `None`
/// - 後: キーと文字は真、マウスは偽 @test(sake::guests japan::wizcues::the_japanese_host_matches_windows)
const fn from_keyboard(event: &InputEvent) -> Option<bool> {
    match event {
        InputEvent::Key { .. } | InputEvent::Text { .. } => Some(true),
        InputEvent::Move { .. } | InputEvent::Button { .. } | InputEvent::Wheel { .. } => Some(false),
        InputEvent::Focus { .. } | InputEvent::Ime(_) | InputEvent::Restore => None}
}

/// 入力の機器の出来事一つを処理する。
///
/// # 契約
/// - 拒む: 活性でないウィンドウでのボタンを押す、Alt か F10 のキー、フォーカスの無い活性のウィンドウへのキー、IME の入力なら `End` @test(the_input_scenario_matches_windows)
/// - 後: 移動・ボタン・ホイール・キー・文字・ホストのフォーカスを Windows と同じ非同期の状態とメッセージにして積む。登録したプロセスへの生の入力は同じ出来事の普通のメッセージの前 @test(the_input_scenario_matches_windows)
/// - 失敗: 変えうる env, user — 非同期のキーの状態を変えた後で拒むか、積む途中で止まる @test(the_input_scenario_matches_windows)
/// - 順序: 非同期の状態を変えてからメッセージを積む @test(asynchronous_key_state_reports_presses_once)
pub(crate) fn inject_event(user: &mut User, env: &mut Env<'_>, event: InputEvent, origin: Origin) -> Result<(), End> {
    user.desktop.keyboard_last = from_keyboard(&event).absent(Absent::Declined, user.desktop.keyboard_last);
    if !matches!(event, InputEvent::Move { .. }) {
        late::overdue(user, env)?;
    }
    match event {
        InputEvent::Move { x, y } => {
            let before = user.desktop.pointer.travel();
            user.desktop.pointer.host_moved(Point { x, y });
            let moved = user.desktop.pointer.travel().since(before);
            report(user, env, feeds::Report::Move([moved.x, moved.y]))?;
            move_cursor(user, env, x, y, origin)
        }
        InputEvent::Button { button, down } => {
            let slot = pointer::slot(button);
            let was = user.desktop.pointer.buttons().get(slot).copied();
            user.desktop.pointer.press(button, down);
            if let (Some(was), Ok(number)) = (was, u8::try_from(slot))
                && (was != 0) != down
            {
                report(user, env, feeds::Report::Button(number, down))?;
            }
            user.desktop.keys.press_async(button_vk(button), None, down);
            if down && user.desktop.keys.down(VK_MENU) {
                return Err(unsupported(INPUT, User32Case::AltOrF10Key));
            }
            let legacy = raw::sent(user, env, raw::USAGE_MOUSE, Raw::Mouse { origin, buttons: raw::button_flags(button, down), dx: 0, dy: 0 })?;
            if !legacy || user.grabbed(false) {
                return Ok(());
            }
            let pt = user.desktop.cursor;
            let Some((hwnd, captured)) = mouse_target(user, pt, true)? else { return Ok(()) };
            track::deliver_leaving(user, env)?;
            if down {
                let root = user.root(hwnd).ok_or(state("押したウィンドウの一番上の親が無い"))?;
                if !user.desktop.activation.focused() || user.desktop.activation.active() != Some(root) {
                    return Err(unsupported(INPUT, User32Case::ButtonOnInactiveWindow));
                }
                if !notifies_measured(user, hwnd, button) {
                    return Err(unsupported(INPUT, User32Case::MouseOverChild));
                }
                // 他のアプリが前面なら、押した時に前面になる (Windows 実機 guest/dxclick.golden)。
                if user.desktop.activation.behind() {
                    let mut steps = vec![Step::Succeed];
                    steps.extend(foreground::foreground_steps(user, root));
                    deliver(user, env, root, steps)?;
                }
            }
            let lparam = client_lparam(user, hwnd, pt)?;
            let mk = user.desktop.mk();
            queue_input(user, env, hwnd, (button_message(button, down), mk, lparam), Kind::Mouse { button: Some((button, down)), captured }, origin.extra())
        }
        InputEvent::Wheel { delta } => {
            let legacy = raw::sent(user, env, raw::USAGE_MOUSE, Raw::Mouse { origin, buttons: raw::wheel_flags(delta), dx: 0, dy: 0 })?;
            user.desktop.pointer.moved(pointer::Travel { x: 0, y: 0, wheel: i32::from(delta) });
            report(user, env, feeds::Report::Wheel(i32::from(delta)))?;
            if !legacy || user.grabbed(false) {
                return Ok(());
            }
            let pt = user.desktop.cursor;
            let Some(hit) = user.window_at(pt) else { return Ok(()) };
            let Some((_, focus)) = user.keyboard()? else { return Ok(()) };
            let wparam = wheel_word(delta, user.desktop.mk());
            queue_input(user, env, focus, (WM_MOUSEWHEEL, wparam, point_lparam(pt)), Kind::Wheel { hit }, origin.extra())
        }
        InputEvent::Key { vk, scan, down } => {
            user.desktop.scans.press(scan, down);
            if let Some(number) = scans::dik(scan) {
                report(user, env, feeds::Report::Key(number, down))?;
            }
            let legacy = raw::sent(user, env, raw::USAGE_KEYBOARD, Raw::Key { origin, vk, scan, down })?;
            let legacy = legacy && !user.grabbed(true);
            key(user, env, KeyEvent { vk, scan, down, packet: None, legacy }, origin.extra())
        }
        InputEvent::Text { unit, down } => {
            key(user, env, KeyEvent { vk: VK_PACKET, scan: Scan { code: 0, extended: false }, down, packet: Some(unit), legacy: true }, origin.extra())
        }
        InputEvent::Focus { focused } => host_focus(user, env, focused),
        InputEvent::Ime(_) => Err(unsupported(INPUT, InputCase::ImeInput)),
        InputEvent::Restore => host_restore(user, env)}
}

/// 子 `hwnd` を押したときの親への知らせ (WM_PARENTNOTIFY) を測った形か: WS_EX_NOPARENTNOTIFY の子と一番上のウィンドウは知らせず、他は
/// コントロールかタブ (子の子でもよい) を左のボタンで押したときを測った (Windows 実機 guest/ctlinput・tabinput・nestpush.golden)。
///
/// # 契約
/// - 後: 知らせないか、測った形なら真 @test(sake::guests ctlinput::the_default_host_matches_windows) @test(sake::guests dxclick::the_default_host_matches_windows) @test(sake::guests tabinput::the_default_host_matches_windows) @test(sake::guests nestpush::the_default_host_matches_windows)
fn notifies_measured(user: &User, hwnd: Hwnd, button: Button) -> bool {
    match user.window(hwnd.0) {
        Some(Window { family: Family::Child { .. }, ex_style, .. }) => {
            ex_style & WS_EX_NOPARENTNOTIFY != 0 || ((matches!(user.roles.of(hwnd), Role::Control(_)) || matches!(user.inherited.get(&hwnd), Some(crate::inherited::Inherited::Tab(_)))) && button == Button::Left)
        }
        Some(_) | None => true}
}

/// 出来事 `report` を DirectInput の装置の行き先に渡し、状態が変わった装置のイベントを立てる。
fn report(user: &mut User, env: &mut Env<'_>, report: feeds::Report) -> Result<(), End> {
    let time = TickCount::at(env.kernel.now()).get();
    let User { desktop, windows, marks, raw_inputs, .. } = user;
    let replaced = |keyboard, process| grab::replaced(raw_inputs, keyboard, process);
    let alarms = desktop.feeds.report(report, time, |hwnd| windows.get(&hwnd).map(|_| marks.deactivations(hwnd)), replaced);
    ring(env, alarms)
}

/// DirectInput の装置のイベントを立てる。
pub(crate) fn ring(env: &mut Env<'_>, alarms: Vec<feeds::Alarm>) -> Result<(), End> {
    for alarm in alarms {
        env.kernel.signal(alarm.process, alarm.event, SignalOp::Set(1))?;
    }
    Ok(())
}

/// SendInput のマウスの動き。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Motion {
    /// MOUSEEVENTF_ABSOLUTE の動き: 画素の点と、呼んだ側の 0 から 65535 の位置。
    Absolute {
        /// 画素の点。
        to: Point,
        /// 位置。
        at: [i32; 2]},
    /// 相対の動き (画素と同じ量だけ機器が動いた)。
    Relative(Point)}

/// マウスを SendInput の `motion` で動かす。動きは今のカーソルの位置からの差。
///
/// # 契約
/// - 拒む: [`move_cursor`] の拒むもの
/// - 後: 動きの合計に足し、装置の行き先に渡して、カーソルを動かした @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinputdata::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut User, &mut Env, Motion, Origin) -> Result<(), End>)]
pub(crate) fn move_sent(user: &mut User, env: &mut Env<'_>, motion: Motion, origin: Origin) -> Result<(), End> {
    let from = user.desktop.cursor;
    user.desktop.keyboard_last = false;
    let before = user.desktop.pointer.travel();
    let to = match motion {
        Motion::Absolute { to, .. } => {
            user.desktop.pointer.placed(from, to);
            to
        }
        Motion::Relative(to) => {
            user.desktop.pointer.carried(from, to);
            to
        }
    };
    let moved = user.desktop.pointer.travel().since(before);
    let by = [moved.x, moved.y];
    report(user, env, match motion {
        Motion::Absolute { at, .. } => feeds::Report::Place { at, by },
        Motion::Relative(_) => feeds::Report::Move(by)})?;
    move_cursor(user, env, to.x, to.y, origin)
}
