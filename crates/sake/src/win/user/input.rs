//! 入力: 画面とカーソル、非同期のキーの状態、活性のウィンドウと Z 順、入力の機器の出来事を
//! メッセージにする規則。
//!
//! 出来事 ([`InputEvent`]) はホストからも SendInput からも同じ [`inject`] を通る。キーは活性の
//! ウィンドウのスレッドのフォーカスへ、マウスはカーソルの下のウィンドウへ、ホイールはフォーカスへ
//! 届く (カーソルの下が他のアプリなら、そのアプリへ届くのでこのプロセスには来ない)。入力の
//! メッセージはスレッドの入力の列に積み、列の最後が同じウィンドウの WM_MOUSEMOVE なら置き換え、
//! 同じキーを押したままの WM_KEYDOWN なら繰り返しの数に足す (Windows 実機)。

use kome::ThreadId;

use super::keys::{self, Keys, VK_CONTROL, VK_LBUTTON, VK_MBUTTON, VK_MENU, VK_PACKET, VK_RBUTTON, VK_SHIFT, VK_F10};
use super::seq::{Check, Effect, Send, Param, Step, WindowPos};
use super::{Hwnd, Message, Point, millis};
use crate::end::End;
use crate::host::{Button, InputEvent, Scan, Vk};
use crate::win::api::unsupported;
use crate::win::gdi::surface::{Area, Region};
use crate::win::{Env, Windows, state};

/// 画面の大きさ (Windows 実機の CI の画面と同じ 1024×768)。カーソルは中央から始まる。
pub const SCREEN: Point = Point { x: 1024, y: 768 };
/// WM_ACTIVATEAPP に渡す、他のアプリのスレッドの番号。このプロセスのどのスレッドの番号とも
/// 重ならない (スレッドの番号は 0x1004 から 4 ずつ)。
pub const OTHER_APP_THREAD: u32 = 0x0FFC;

/// WM_MOUSEMOVE。
pub const WM_MOUSEMOVE: u32 = 0x0200;
/// WM_LBUTTONDOWN。
pub const WM_LBUTTONDOWN: u32 = 0x0201;
/// WM_MOUSEWHEEL。
pub const WM_MOUSEWHEEL: u32 = 0x020A;
/// WM_KEYDOWN。
pub const WM_KEYDOWN: u32 = 0x0100;
/// WM_KEYUP。
pub const WM_KEYUP: u32 = 0x0101;
/// WM_ACTIVATE。
pub const WM_ACTIVATE: u32 = 0x0006;
/// WM_ACTIVATEAPP。
pub const WM_ACTIVATEAPP: u32 = 0x001C;
/// WM_NCACTIVATE。
pub const WM_NCACTIVATE: u32 = 0x0086;
/// WM_WINDOWPOSCHANGING。
pub const WM_WINDOWPOSCHANGING: u32 = 0x0046;
/// WM_WINDOWPOSCHANGED。
pub const WM_WINDOWPOSCHANGED: u32 = 0x0047;
/// Z 順だけを変える SWP の組 (SWP_NOSIZE・SWP_NOMOVE)。
pub const SWP_ZORDER: u32 = 0x0003;
/// Z 順だけを変えた後の WM_WINDOWPOSCHANGED の組 (Windows 実機)。
pub const SWP_ZORDER_CHANGED: u32 = 0x0000_1803;

/// MK_* の組。
const MK_LBUTTON: u32 = 0x0001;
const MK_RBUTTON: u32 = 0x0002;
const MK_SHIFT: u32 = 0x0004;
const MK_CONTROL: u32 = 0x0008;
const MK_MBUTTON: u32 = 0x0010;

/// 入力の名前 (扱わない使い方の報告に使う)。
const INPUT: &str = "入力";

/// 入力のメッセージの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// キー。
    Key {
        /// 左右の区別のある仮想キー。
        side: Option<Vk>,
        /// 押したか。
        down: bool,
        /// VK_PACKET の文字。
        packet: Option<u16>,
    },
    /// マウスの動きとボタン。
    Mouse {
        /// ボタンと押したか。
        button: Option<(Button, bool)>,
    },
    /// ホイール。`hit` はカーソルの下のウィンドウ (WM_NCHITTEST を送る先)。
    Wheel {
        /// カーソルの下のウィンドウ。
        hit: Hwnd,
    },
}

/// 入力の列の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Queued {
    /// 列の中で一意の番号。
    pub serial: u64,
    /// メッセージ。
    pub message: Message,
    /// 種類。
    pub kind: Kind,
}

/// 二度押しの判定のための、最後に押したボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    /// ボタン。
    pub button: Button,
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 時刻 (ミリ秒)。
    pub time: u32,
    /// 位置 (画面の座標)。
    pub pt: Point,
}

/// 画面とポインタとキーボードと活性化。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Desktop {
    /// カーソルの位置 (画面の座標)。
    pub cursor: Point,
    /// 非同期のキーの状態。
    pub keys: Keys,
    /// ホストのウィンドウがフォーカスを持つ (このアプリが前面になれる)。
    pub focused: bool,
    /// 活性のウィンドウ (このプロセスの)。
    pub active: Option<Hwnd>,
    /// 他のアプリへ移る前に活性だったウィンドウ。
    pub last_active: Option<Hwnd>,
    /// 見えるウィンドウの Z 順 (前から)。
    pub zorder: Vec<Hwnd>,
    serial: u64,
}

impl Default for Desktop {
    fn default() -> Desktop {
        Desktop {
            cursor: Point { x: SCREEN.x / 2, y: SCREEN.y / 2 },
            keys: Keys::default(),
            focused: true,
            active: None,
            last_active: None,
            zorder: Vec::new(),
            serial: 0,
        }
    }
}

impl Desktop {
    /// ウィンドウを忘れる。
    pub fn forget(&mut self, hwnd: Hwnd) {
        self.zorder.retain(|entry| *entry != hwnd);
        if self.active == Some(hwnd) {
            self.active = None;
        }
        if self.last_active == Some(hwnd) {
            self.last_active = None;
        }
    }

    /// Z 順の先頭へ置く。
    pub fn raise(&mut self, hwnd: Hwnd) {
        self.zorder.retain(|entry| *entry != hwnd);
        self.zorder.insert(0, hwnd);
    }

    /// 今の MK_* の組 (非同期の状態)。
    #[must_use]
    pub fn mk(&self) -> u32 {
        [(VK_LBUTTON, MK_LBUTTON), (VK_RBUTTON, MK_RBUTTON), (VK_SHIFT, MK_SHIFT), (VK_CONTROL, MK_CONTROL), (VK_MBUTTON, MK_MBUTTON)]
            .into_iter()
            .filter(|(vk, _)| self.keys.down(*vk))
            .fold(0, |mk, (_, flag)| mk | flag)
    }

    fn take_serial(&mut self) -> u64 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }
}

impl Windows {
    /// 画面の点の下の、見えるウィンドウ (Z 順の前から)。
    #[must_use]
    pub fn window_at(&self, pt: Point) -> Option<Hwnd> {
        self.user.desktop.zorder.iter().copied().find(|hwnd| {
            self.user.window(hwnd.0).is_some_and(|window| {
                let rect = window.window;
                window.visible && rect.left <= pt.x && pt.x < rect.right && rect.top <= pt.y && pt.y < rect.bottom
            })
        })
    }

    /// キーの届く先: 活性のウィンドウのスレッドと、そのフォーカス。このアプリが前面でなければ `None`。
    fn keyboard(&self) -> Result<Option<(ThreadId, Hwnd)>, End> {
        if !self.user.desktop.focused {
            return Ok(None);
        }
        let Some(active) = self.user.desktop.active else { return Ok(None) };
        let thread = self.user.window(active.0).ok_or(state("活性のウィンドウが無い"))?.thread;
        match self.user.queues.get(&thread).and_then(|queue| queue.focus) {
            Some(focus) => Ok(Some((thread, focus))),
            None => Err(unsupported(INPUT, "フォーカスの無い活性のウィンドウへのキー")),
        }
    }
}

/// クライアントの座標の lParam。
fn client_lparam(win: &Windows, hwnd: Hwnd, pt: Point) -> Result<u32, End> {
    let client = win.user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?.client;
    Ok(point_lparam(Point { x: pt.x.wrapping_sub(client.left), y: pt.y.wrapping_sub(client.top) }))
}

/// 点の lParam (下位 16 ビットが横、上位が縦)。
#[must_use]
pub fn point_lparam(pt: Point) -> u32 {
    let low = |value: i32| value.cast_unsigned() & 0xFFFF;
    low(pt.y) << 16 | low(pt.x)
}

/// `hwnd` のスレッドの入力の列へ積む。
fn queue_input(win: &mut Windows, env: &mut Env<'_>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32, kind: Kind) -> Result<(), End> {
    let thread = win.user.window(hwnd.0).ok_or(state("入力の宛先のウィンドウが無い"))?.thread;
    let pt = win.user.desktop.cursor;
    let time = millis(env.kernel.now());
    let serial = win.user.desktop.take_serial();
    let entry = Queued { serial, message: Message { hwnd: hwnd.0, message, wparam, lparam, time, pt }, kind };
    super::msg::ensure_queue(win, env, thread)?;
    let queue = super::msg::queue(win, thread)?;
    match queue.input.back_mut() {
        Some(last) if message == WM_MOUSEMOVE && last.message.message == WM_MOUSEMOVE && last.message.hwnd == hwnd.0 => *last = entry,
        Some(last)
            if message == WM_KEYDOWN
                && last.message.message == WM_KEYDOWN
                && last.message.hwnd == hwnd.0
                && last.message.wparam == wparam
                && lparam & (1 << 30) != 0
                && last.kind == entry.kind =>
        {
            last.message.lparam = keys::repeat(last.message.lparam);
        }
        Some(_) | None => queue.input.push_back(entry),
    }
    let wake = queue.wake;
    env.kernel.signal(wake, kome::SignalOp::Set(1))?;
    Ok(())
}

/// カーソルの下のウィンドウへ WM_MOUSEMOVE を積む (下に無ければ何もしない)。
fn mouse_move(win: &mut Windows, env: &mut Env<'_>) -> Result<(), End> {
    let pt = win.user.desktop.cursor;
    let Some(hwnd) = win.window_at(pt) else { return Ok(()) };
    let lparam = client_lparam(win, hwnd, pt)?;
    let mk = win.user.desktop.mk();
    queue_input(win, env, hwnd, WM_MOUSEMOVE, mk, lparam, Kind::Mouse { button: None })
}

/// ボタンのメッセージの番号 (押したか離したか)。
const fn button_message(button: Button, down: bool) -> u32 {
    let base = match button {
        Button::Left => WM_LBUTTONDOWN,
        Button::Right => 0x0204,
        Button::Middle => 0x0207,
    };
    if down { base } else { base.wrapping_add(1) }
}

/// ボタンの仮想キー。
const fn button_vk(button: Button) -> Vk {
    match button {
        Button::Left => VK_LBUTTON,
        Button::Right => VK_RBUTTON,
        Button::Middle => VK_MBUTTON,
    }
}

/// カーソルを動かす。動いたら、下のウィンドウへ WM_MOUSEMOVE を積む。
pub fn move_cursor(win: &mut Windows, env: &mut Env<'_>, x: i32, y: i32) -> Result<(), End> {
    let pt = Point { x: x.clamp(0, SCREEN.x.saturating_sub(1)), y: y.clamp(0, SCREEN.y.saturating_sub(1)) };
    if pt == win.user.desktop.cursor {
        return Ok(());
    }
    win.user.desktop.cursor = pt;
    mouse_move(win, env)
}

/// 入力の機器の出来事一つを処理する。
pub fn inject(win: &mut Windows, env: &mut Env<'_>, event: InputEvent) -> Result<(), End> {
    match event {
        InputEvent::Move { x, y } => move_cursor(win, env, x, y),
        InputEvent::Button { button, down } => {
            win.user.desktop.keys.press_async(button_vk(button), None, down);
            let pt = win.user.desktop.cursor;
            let Some(hwnd) = win.window_at(pt) else { return Ok(()) };
            if down && (!win.user.desktop.focused || win.user.desktop.active != Some(hwnd)) {
                return Err(unsupported(INPUT, "活性でないウィンドウでのボタン"));
            }
            let lparam = client_lparam(win, hwnd, pt)?;
            let mk = win.user.desktop.mk();
            queue_input(win, env, hwnd, button_message(button, down), mk, lparam, Kind::Mouse { button: Some((button, down)) })
        }
        InputEvent::Wheel { delta } => {
            let pt = win.user.desktop.cursor;
            let Some(hit) = win.window_at(pt) else { return Ok(()) };
            let Some((_, focus)) = win.keyboard()? else { return Ok(()) };
            let wparam = u32::from(delta.cast_unsigned()) << 16 | win.user.desktop.mk();
            queue_input(win, env, focus, WM_MOUSEWHEEL, wparam, point_lparam(pt), Kind::Wheel { hit })
        }
        InputEvent::Key { vk, scan, down } => key(win, env, vk, scan, down, None),
        InputEvent::Text { unit, down } => key(win, env, VK_PACKET, Scan { code: 0, extended: false }, down, Some(unit)),
        InputEvent::Focus { focused } => host_focus(win, env, focused),
        InputEvent::Ime(_) => Err(unsupported(INPUT, "IME の入力")),
    }
}

fn key(win: &mut Windows, env: &mut Env<'_>, vk: Vk, scan: Scan, down: bool, packet: Option<u16>) -> Result<(), End> {
    let (generic, side) = keys::sides(vk, scan);
    let was_down = win.user.desktop.keys.down(side.unwrap_or(generic));
    win.user.desktop.keys.press_async(generic, side, down);
    if win.user.desktop.keys.down(VK_MENU) || generic == VK_F10 || generic == VK_MENU {
        return Err(unsupported(INPUT, "Alt か F10 のキー (WM_SYSKEYDOWN)"));
    }
    let Some((_, focus)) = win.keyboard()? else { return Ok(()) };
    let message = if down { WM_KEYDOWN } else { WM_KEYUP };
    let lparam = keys::key_lparam(scan, false, was_down && down, down);
    queue_input(win, env, focus, message, u32::from(generic.0), lparam, Kind::Key { side, down, packet })
}

/// 活性化の変化 (Z 順の WINDOWPOS)。
fn zorder_pos(hwnd: Hwnd, rect: [i32; 4], flags: u32) -> Param {
    Param::Pos(WindowPos { hwnd, after: 0, rect, flags })
}

/// `hwnd` を活性にする段 (他のアプリか別のスレッドから戻る。Windows 実機の SetForegroundWindow)。
pub fn activation_steps(win: &Windows, hwnd: Hwnd, previous_thread: u32) -> Result<Vec<Step>, End> {
    let window = win.user.window(hwnd.0).ok_or(state("活性にするウィンドウが無い"))?;
    let rect = window.window;
    let size = [rect.left, rect.top, rect.right.wrapping_sub(rect.left), rect.bottom.wrapping_sub(rect.top)];
    let send = |message, wparam, lparam| Step::Send(Send { hwnd, message, wparam, lparam, check: Check::Nothing });
    Ok(vec![
        send(WM_WINDOWPOSCHANGING, Param::Value(0), zorder_pos(hwnd, [0; 4], SWP_ZORDER)),
        Step::Effect(Effect::Activate(hwnd)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), zorder_pos(hwnd, size, SWP_ZORDER_CHANGED)),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(previous_thread)),
        send(WM_NCACTIVATE, Param::Value(1), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
        Step::FocusIfNone(hwnd),
        Step::Effect(Effect::Arranged),
    ])
}

/// `hwnd` を非活性にする段 (他のアプリか別のスレッド `next_thread` へ移る)。
#[must_use]
pub fn deactivation_steps(hwnd: Hwnd, next_thread: u32) -> Vec<Step> {
    vec![
        Step::Send(Send { hwnd, message: WM_NCACTIVATE, wparam: Param::Value(0), lparam: Param::Value(0), check: Check::ZeroUnsupported("非活性化を拒む WM_NCACTIVATE") }),
        Step::Send(Send::values(hwnd, WM_ACTIVATE, 0, 0)),
        Step::Send(Send::values(hwnd, WM_ACTIVATEAPP, 0, next_thread)),
        Step::Unfocus,
    ]
}

/// ホストのウィンドウのフォーカスが変わった: 他のアプリへ移る・戻る。
fn host_focus(win: &mut Windows, env: &mut Env<'_>, focused: bool) -> Result<(), End> {
    if win.user.desktop.focused == focused {
        return Ok(());
    }
    win.user.desktop.focused = focused;
    if focused {
        let Some(hwnd) = win.user.desktop.last_active.take().filter(|hwnd| win.user.window(hwnd.0).is_some_and(|window| window.visible)) else {
            return Ok(());
        };
        win.user.desktop.active = Some(hwnd);
        let steps = activation_steps(win, hwnd, OTHER_APP_THREAD)?;
        deliver(win, env, hwnd, steps)
    } else {
        let Some(hwnd) = win.user.desktop.active.take() else { return Ok(()) };
        win.user.desktop.last_active = Some(hwnd);
        deliver(win, env, hwnd, deactivation_steps(hwnd, OTHER_APP_THREAD))
    }
}

/// `hwnd` のスレッドへ、取り出すときに処理する段を積む。
pub fn deliver(win: &mut Windows, env: &mut Env<'_>, hwnd: Hwnd, steps: Vec<Step>) -> Result<(), End> {
    let thread = win.user.window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?.thread;
    super::msg::ensure_queue(win, env, thread)?;
    let queue = super::msg::queue(win, thread)?;
    queue.incoming.extend(steps);
    let wake = queue.wake;
    env.kernel.signal(wake, kome::SignalOp::Set(1))?;
    Ok(())
}

/// 状態を変える段を処理する。
pub fn apply(win: &mut Windows, env: &mut Env<'_>, effect: Effect) -> Result<(), End> {
    match effect {
        Effect::Show(hwnd) => {
            let window = win.user.windows.get_mut(&hwnd).ok_or(state("見せるウィンドウが無い"))?;
            window.visible = true;
            let (width, height) = window.client.size();
            window.update = Region::rect(Area::at(0, 0, i64::from(width), i64::from(height)));
            window.erase = true;
            window.style |= super::api::WS_VISIBLE;
            win.user.desktop.raise(hwnd);
        }
        Effect::Hide(hwnd) => {
            let window = win.user.windows.get_mut(&hwnd).ok_or(state("隠すウィンドウが無い"))?;
            window.visible = false;
            window.update = Region::default();
            window.erase = false;
            window.style &= !super::api::WS_VISIBLE;
            win.user.desktop.zorder.retain(|entry| *entry != hwnd);
        }
        Effect::Activate(hwnd) => {
            win.user.desktop.active = Some(hwnd);
            win.user.desktop.raise(hwnd);
        }
        Effect::Deactivate => win.user.desktop.active = None,
        Effect::Arranged => mouse_move(win, env)?,
        Effect::Validate(hwnd) => {
            if let Some(window) = win.user.windows.get_mut(&hwnd) {
                window.update = Region::default();
            }
        }
    }
    Ok(())
}
