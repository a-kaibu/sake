//! 入力: 画面とカーソル、非同期のキーの状態、活性のウィンドウと Z 順、入力の機器の出来事を
//! メッセージにする規則。
//!
//! 出来事 ([`InputEvent`]) はホストからも SendInput からも同じ [`inject`] を通る。キーは活性の
//! ウィンドウのスレッドのフォーカスへ、マウスはカーソルの下のウィンドウへ、ホイールはフォーカスへ
//! 届く (カーソルの下が他のアプリなら、そのアプリへ届くのでこのプロセスには来ない)。入力の
//! メッセージはスレッドの入力の列に積み、列の最後が同じウィンドウの WM_MOUSEMOVE なら置き換え、
//! 同じキーを押したままの WM_KEYDOWN なら繰り返しの数に足す (Windows 実機)。

pub mod activation;
pub(in crate::win::user32) mod api;
pub(crate) mod keyboard;
pub mod keys;
#[cfg(kani)]
mod proofs;
pub mod scans;
pub(in crate::win::user32) mod send;
pub(crate) mod buttons;
pub(crate) mod capture;
pub mod raw;
pub(in crate::win::user32) mod focus;
pub(crate) mod track;
mod under;

use crate::win::cases::User32Case;
use kome::ThreadId;

use self::activation::Activation;
use self::raw::{Origin, Raw};
use self::keys::{Keys, VK_CONTROL, VK_LBUTTON, VK_MBUTTON, VK_MENU, VK_PACKET, VK_RBUTTON, VK_SHIFT, VK_F10};
use super::seq::{Check, Effect, Send, Param, Step, WindowPos};
use super::{Hwnd, Message, Point, TickCount};
use crate::end::End;
use crate::host::{Button, InputEvent, Scan, Vk};
use crate::win::api::unsupported;
use crate::win::gdi32::surface::Region;
use crate::win::{Env, state};
use super::User;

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
/// WM_ACTIVATE の wParam の WA_INACTIVE (活性でなくなる)。
pub const WA_INACTIVE: u32 = 0;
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
        /// SetCapture のウィンドウへ送るか (当たりを確かめず、カーソルも決めない)。
        captured: bool,
    },
    /// ホイール。`hit` はカーソルの下のウィンドウ (WM_NCHITTEST を送る先)。
    Wheel {
        /// カーソルの下のウィンドウ。
        hit: Hwnd,
    },
    /// TrackMouseEvent の WM_MOUSELEAVE (当たりを確かめず、カーソルも決めない)。
    Leave,
    /// 登録した機器の生の入力 (WM_INPUT。当たりを確かめない)。
    Raw(Raw),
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
    /// 付け足しの値 (取り出した後の GetMessageExtraInfo)。
    pub extra: u32,
}

/// 二度押しの判定のための、最後に押したボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Click {
    /// ボタン。
    pub button: Button,
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 時刻 (GetTickCount の値)。
    pub time: TickCount,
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
    /// 走査コードごとのキーの最後の出来事 (DirectInput が読む)。
    pub scans: scans::Scans,
    /// 前面と活性のウィンドウ。
    pub activation: Activation,
    /// 他のアプリへ移る前に活性だったウィンドウ。
    pub last_active: Option<Hwnd>,
    /// 見えるウィンドウの Z 順 (前から)。
    pub zorder: Vec<Hwnd>,
    /// TrackMouseEvent (TME_LEAVE) で、ポインタが出たら WM_MOUSELEAVE を積むウィンドウ。
    pub tracking: Option<Hwnd>,
    /// SetCapture でマウスを受けるウィンドウ。
    pub capture: Option<Hwnd>,
    /// ポインタがこのアプリのどのウィンドウの上でもない所へ出て追跡を終えたが、まだ WM_MOUSELEAVE を
    /// 積んでいないウィンドウ。Windows 実機では、ポインタの下の他のアプリがその動きを受け、離れの知らせは
    /// このアプリのウィンドウが次にマウスのメッセージを受ける前に届く (guest/track.golden)。
    pub leaving: Option<Hwnd>,
    /// 活性化とフォーカスのやりとりをしている相手の、別のスレッドのウィンドウ。やりとりの間の WM_SETFOCUS と
    /// WM_KILLFOCUS の wParam になる (Windows 実機 guest/mcivideo.golden: 動画の装置を閉じるとき)。
    pub partner: Option<Hwnd>,
    serial: u64,
}

impl Default for Desktop {
    fn default() -> Desktop {
        Desktop {
            cursor: Point { x: SCREEN.x / 2, y: SCREEN.y / 2 },
            keys: Keys::default(),
            scans: scans::Scans::default(),
            activation: Activation::default(),
            last_active: None,
            zorder: Vec::new(),
            tracking: None,
            capture: None,
            leaving: None,
            partner: None,
            serial: 0,
        }
    }
}

impl Desktop {
    /// ウィンドウを忘れる。
    ///
    /// # 契約
    /// - 後: Z 順から外し、活性か最後に活性だった印か離れの追跡か届けていない離れかマウスの捕まえがそのウィンドウなら消す @test(the_gui_scenario_matches_windows)
    /// - 変える: self.activation, self.last_active, self.zorder, self.tracking, self.leaving, self.capture
    pub fn forget(&mut self, hwnd: Hwnd) {
        self.zorder.retain(|entry| *entry != hwnd);
        if self.tracking == Some(hwnd) {
            self.tracking = None;
        }
        if self.leaving == Some(hwnd) {
            self.leaving = None;
        }
        if self.capture == Some(hwnd) {
            self.capture = None;
        }
        if self.activation.active() == Some(hwnd) {
            self.activation.deactivate();
        }
        if self.last_active == Some(hwnd) {
            self.last_active = None;
        }
    }

    /// フォーカスのやりとりの相手 ([`Desktop::partner`]) の番号。
    ///
    /// # 契約
    /// - 後: 相手がいればその番号、いなければ 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn partner_word(&self) -> u32 {
        match self.partner {
            Some(partner) => partner.0,
            None => 0,
        }
    }

    /// 今の MK_* の組 (非同期の状態)。
    ///
    /// # 契約
    /// - 後: 押している左・右・中のボタンと Shift・Ctrl の MK_* の組 (非同期の状態) @test(the_input_scenario_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub fn mk(&self) -> u32 {
        // 閉包で選ぶ繰り返し (`filter`) は Flux が扱えないので、`for` で集める。
        let mut mk = 0;
        for (vk, flag) in [(VK_LBUTTON, MK_LBUTTON), (VK_RBUTTON, MK_RBUTTON), (VK_SHIFT, MK_SHIFT), (VK_CONTROL, MK_CONTROL), (VK_MBUTTON, MK_MBUTTON)] {
            if self.keys.down(vk) {
                mk |= flag;
            }
        }
        mk
    }

    /// # 契約
    /// - 後: 前より一つ大きい通し番号 (入力の順を決める)
    /// - 変える: self.serial
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> u64)]
    const fn take_serial(&mut self) -> u64 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }
}

impl super::User {
    /// キーの届く先: 活性のウィンドウのスレッドと、そのフォーカス。このアプリが前面でなければ `None`。
    ///
    /// # 契約
    /// - 拒む: フォーカスの無い活性のウィンドウなら `End`。活性のウィンドウが無ければ内部の不変条件の違反
    /// - 後: このアプリが前面で活性のウィンドウがあれば、そのスレッドとフォーカス。他は `None`
    /// - 失敗: 何も変えない
    fn keyboard(&self) -> Result<Option<(ThreadId, Hwnd)>, End> {
        if !self.desktop.activation.focused() {
            return Ok(None);
        }
        let Some(active) = self.desktop.activation.active() else { return Ok(None) };
        let thread = self.window(active.0).ok_or(state("活性のウィンドウが無い"))?.thread;
        match self.queues.get(&thread).and_then(|queue| queue.focus) {
            Some(focus) => Ok(Some((thread, focus))),
            None => Err(unsupported(INPUT, User32Case::KeyToActiveWithoutFocus)),
        }
    }
}


/// クライアントの座標の lParam。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 画面の点をクライアントの左上からの座標にした lParam
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, Point) -> Result<u32, End>)]
fn client_lparam(user: &User, hwnd: Hwnd, pt: Point) -> Result<u32, End> {
    let client = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?.client;
    Ok(point_lparam(client.to_client(pt)))
}

/// 点の lParam (下位 16 ビットが横、上位が縦)。
///
/// # 契約
/// - 後: 下位 16 ビットが横、上位 16 ビットが縦の lParam (各々の下位 16 ビット) @test(the_input_scenario_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Point) -> u32)]
pub fn point_lparam(pt: Point) -> u32 {
    let low = |value: i32| value.cast_unsigned() & 0xFFFF;
    low(pt.y) << 16 | low(pt.x)
}

/// `hwnd` のスレッドの入力の列へ積む。
///
/// # 契約
/// - 拒む: 宛先のウィンドウが無ければ内部の不変条件の違反。kome の失敗なら `End`
/// - 後: 宛先のスレッドの入力の列へ通し番号を付けて (WM_INPUT の lParam は番号から作る生の入力のハンドル) 積み、そのスレッドを起こす。同じウィンドウへの続く WM_MOUSEMOVE は置き換え、同じキーの続く自動の繰り返しは繰り返しの数を足す
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 通し番号を取り、待ち行列を作った後で止まる
/// - 順序: 列へ積んでからスレッドを起こす
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut User, &mut Env, Hwnd, (u32, u32, u32), Kind, u32) -> Result<(), End>)]
fn queue_input(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd, (message, wparam, lparam): (u32, u32, u32), kind: Kind, extra: u32) -> Result<(), End> {
    let thread = user.window(hwnd.0).ok_or(state("入力の宛先のウィンドウが無い"))?.thread;
    let pt = user.desktop.cursor;
    let time = TickCount::at(env.kernel.now());
    let serial = user.desktop.take_serial();
    let lparam = if let Kind::Raw(_) = kind { raw::handle(serial) } else { lparam };
    let entry = Queued { serial, message: Message { hwnd: hwnd.0, message, wparam, lparam, time, pt }, kind, extra };
    super::msg::ensure_queue(user, env, thread)?;
    let queue = super::msg::queue(user, thread)?;
    queue.push_input(entry);
    let wake = queue.wake;
    super::msg::signal_from(env, thread, wake)
}

/// カーソルの下のウィンドウ (捕まえていればそのウィンドウ) へ WM_MOUSEMOVE を積む (宛先が無ければ何もしない)。
/// 離れを追跡しているウィンドウから出ていれば、先に離れを扱う ([`track::moved_out`])。
///
/// # 契約
/// - 拒む: `queue_input` の拒むもの
/// - 後: 離れを扱い、宛先 ([`mouse_target`]) があれば届けていない離れの WM_MOUSELEAVE と WM_MOUSEMOVE をこの順に積む。無ければ離れを扱うだけ @test(the_track_scenario_translated_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — `queue_input` の失敗
///
/// 篩型で絞らない: 付け足しの値はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut User, &mut Env, u32) -> Result<(), End>)]
pub(super) fn mouse_move(user: &mut User, env: &mut Env<'_>, extra: u32) -> Result<(), End> {
    track::moved_out(user, env)?;
    let pt = user.desktop.cursor;
    let Some((hwnd, captured)) = mouse_target(user, pt, false)? else { return Ok(()) };
    track::deliver_leaving(user, env)?;
    let lparam = client_lparam(user, hwnd, pt)?;
    let mk = user.desktop.mk();
    queue_input(user, env, hwnd, (WM_MOUSEMOVE, mk, lparam), Kind::Mouse { button: None, captured }, extra)
}

/// マウスのボタン。
const BUTTONS: u32 = MK_LBUTTON | MK_RBUTTON | MK_MBUTTON;

/// マウスのメッセージの宛先: 点の下にこのアプリのウィンドウがあるか、ボタンの出来事 (`button`) かボタンを押している
/// 間は SetCapture のウィンドウ (捕まえた印つき)。捕まえていなければ点の下の見えるウィンドウ。Windows 実機: ボタンを
/// 押していなければ、他のアプリの上の動きは捕まえたウィンドウへ届かない (guest/capture.golden)。
///
/// # 契約
/// - 拒む: 捕まえておらず、点が見える子の上なら `End`。宛先が無ければ `None`
/// - 後: 捕まえたウィンドウと `true`、または点の下の最も前の見えるウィンドウと `false` @test(the_capture_scenario_translated_matches_windows) @test(a_point_over_a_shown_child_has_no_parent_target)
/// - 失敗: 何も変えない
pub(super) fn mouse_target(user: &User, pt: Point, button: bool) -> Result<Option<(Hwnd, bool)>, End> {
    let (capture, under) = (user.desktop.capture, user.window_at(pt));
    let child = capture.is_none() && under.is_some_and(|hwnd| over_child(user, hwnd, pt));
    aim(capture, under, button || user.desktop.mk() & BUTTONS != 0, child).map_err(|case| unsupported(INPUT, case))
}

/// マウスのメッセージの宛先を、捕まえたウィンドウ `capture`、点の下のウィンドウ `under`、ボタンの出来事か押している間か (`held`)、
/// 点が `under` の見える子の上か (`child`) から決める。
///
/// # 契約
/// - 拒む: 捕まえておらず `child` なら MouseOverChild
/// - 後: 捕まえていて、`under` があるか `held` なら捕まえたウィンドウと `true`。捕まえていなければ `under` と `false`。他は `None` @kani(user_mouse_aim)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Option<Hwnd>, Option<Hwnd>, bool, bool) -> Result<Option<(Hwnd, bool)>, User32Case>)]
pub(in crate::win::user32) const fn aim(capture: Option<Hwnd>, under: Option<Hwnd>, held: bool, child: bool) -> Result<Option<(Hwnd, bool)>, User32Case> {
    match (capture, under) {
        (Some(hwnd), Some(_)) => Ok(Some((hwnd, true))),
        (Some(hwnd), None) if held => Ok(Some((hwnd, true))),
        (Some(_) | None, None) => Ok(None),
        (None, Some(_)) if child => Err(User32Case::MouseOverChild),
        (None, Some(hwnd)) => Ok(Some((hwnd, false))),
    }
}

/// 点 `pt` がウィンドウ `hwnd` の見える子の上か (ゲストのクラスの子は [`super::User::window_at`] が先に降りるので、残るのはコントロール)。
///
/// # 契約
/// - 拒む: 見える子のどれの上でもなければ偽
/// - 後: 点を含む長方形の見える子があれば真 @test(a_point_over_a_shown_child_has_no_parent_target)
fn over_child(user: &User, hwnd: Hwnd, pt: Point) -> bool {
    user.window(hwnd.0).is_some_and(|parent| parent.children.iter().any(|child| user.window(child.0).is_some_and(|window| window.visible && window.window.contains(pt.x, pt.y))))
}

/// ボタンのメッセージの番号 (押したか離したか)。
///
/// # 契約
/// - 後: ボタンの押したか離したかの WM_*BUTTONDOWN・WM_*BUTTONUP
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(Button, bool) -> u32)]
const fn button_message(button: Button, down: bool) -> u32 {
    let base = match button {
        Button::Left => WM_LBUTTONDOWN,
        Button::Right => 0x0204,
        Button::Middle => 0x0207,
    };
    if down { base } else { base.wrapping_add(1) }
}

/// ボタンの仮想キー。
///
/// # 契約
/// - 後: ボタンの仮想キー
const fn button_vk(button: Button) -> Vk {
    match button {
        Button::Left => VK_LBUTTON,
        Button::Right => VK_RBUTTON,
        Button::Middle => VK_MBUTTON,
    }
}

/// 機器の動きでカーソルを動かす。動いたら、下のウィンドウへ WM_MOUSEMOVE を積む。登録したプロセスへは生の入力を先に積む。
///
/// # 契約
/// - 拒む: `queue_input` の拒むもの
/// - 後: 画面の内へ収めた位置へカーソルを動かし、動いたなら下のウィンドウへ WM_MOUSEMOVE を積む (生の入力の登録が普通のメッセージを断れば積まない)。生の入力は収める前の動き。同じ位置への動きなら何もしない @test(the_input_scenario_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — カーソルを動かした後で積む途中で止まる @test(the_input_scenario_matches_windows)
/// - 順序: カーソルを動かしてから積む @test(the_input_scenario_matches_windows)
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut User, &mut Env, i32, i32, Origin) -> Result<(), End>)]
fn move_cursor(user: &mut User, env: &mut Env<'_>, x: i32, y: i32, origin: Origin) -> Result<(), End> {
    let from = user.desktop.cursor;
    let moved = Raw::Mouse { origin, buttons: 0, dx: x.wrapping_sub(from.x), dy: y.wrapping_sub(from.y) };
    let pt = on_screen(x, y);
    if moved == (Raw::Mouse { origin, buttons: 0, dx: 0, dy: 0 }) {
        return Ok(());
    }
    let legacy = raw::sent(user, env, raw::USAGE_MOUSE, moved)?;
    if pt == from {
        return Ok(());
    }
    user.desktop.cursor = pt;
    if legacy { mouse_move(user, env, origin.extra()) } else { Ok(()) }
}

/// 画面の内へ収めた点。
///
/// # 契約
/// - 後: 画面 ([`SCREEN`]) の内の、最も近い点 @test(the_input_scenario_matches_windows) @kani(user_cursor_on_screen)
///
/// 篩型で絞らない: 座標はどの値でも (収めるだけ)
#[flux_rs::spec(fn(i32, i32) -> Point)]
fn on_screen(x: i32, y: i32) -> Point {
    Point { x: x.clamp(0, SCREEN.x.saturating_sub(1)), y: y.clamp(0, SCREEN.y.saturating_sub(1)) }
}

/// SetCursorPos の動き: カーソルを置いて、位置が変わらなくても下のウィンドウへ WM_MOUSEMOVE を積む (guest/rawmsg.golden の
/// cursor.set.same)。生の入力にはならない (cursor.set)。
///
/// # 契約
/// - 拒む: `queue_input` の拒むもの
/// - 後: 画面の内へ収めた位置にカーソルがあり、下にウィンドウがあれば WM_MOUSEMOVE が列にある @test(sake::guests rawmsg::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — カーソルを動かした後で積む途中で止まる
///
/// 篩型で絞らない: 座標はどの値でも (収めて写すだけ)
#[flux_rs::spec(fn(&mut User, &mut Env, i32, i32) -> Result<(), End>)]
pub(super) fn place_cursor(user: &mut User, env: &mut Env<'_>, x: i32, y: i32) -> Result<(), End> {
    user.desktop.cursor = on_screen(x, y);
    mouse_move(user, env, 0)
}

/// ホストからの入力の機器の出来事一つを処理する ([`inject_event`])。
///
/// # 契約
/// - 拒む: [`inject_event`] の拒むもの
/// - 後: [`inject_event`] と同じ @test(the_input_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — [`inject_event`] の失敗 @test(the_input_scenario_matches_windows)
pub fn inject(win: &mut crate::win::Windows, env: &mut Env<'_>, event: InputEvent) -> Result<(), End> {
    win.quiet_ended(env)?;
    inject_event(&mut win.user32, env, event, Origin::Device)
}

/// 入力の機器の出来事一つを処理する。
///
/// # 契約
/// - 拒む: 活性でないウィンドウでのボタンを押す、Alt か F10 のキー、フォーカスの無い活性のウィンドウへのキー、IME の入力なら `End` @test(the_input_scenario_matches_windows)
/// - 後: 移動・ボタン・ホイール・キー・文字・ホストのフォーカスを Windows と同じ非同期の状態とメッセージにして積む。登録したプロセスへの生の入力は同じ出来事の普通のメッセージの前 @test(the_input_scenario_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 非同期のキーの状態を変えた後で拒むか、積む途中で止まる @test(the_input_scenario_matches_windows)
/// - 順序: 非同期の状態を変えてからメッセージを積む @test(asynchronous_key_state_reports_presses_once)
pub(crate) fn inject_event(user: &mut User, env: &mut Env<'_>, event: InputEvent, origin: Origin) -> Result<(), End> {
    match event {
        InputEvent::Move { x, y } => move_cursor(user, env, x, y, origin),
        InputEvent::Button { button, down } => {
            user.desktop.keys.press_async(button_vk(button), None, down);
            if !raw::sent(user, env, raw::USAGE_MOUSE, Raw::Mouse { origin, buttons: raw::button_flags(button, down), dx: 0, dy: 0 })? {
                return Ok(());
            }
            let pt = user.desktop.cursor;
            let Some((hwnd, captured)) = mouse_target(user, pt, true)? else { return Ok(()) };
            track::deliver_leaving(user, env)?;
            if down && (!user.desktop.activation.focused() || user.desktop.activation.active() != Some(hwnd)) {
                return Err(unsupported(INPUT, User32Case::ButtonOnInactiveWindow));
            }
            let lparam = client_lparam(user, hwnd, pt)?;
            let mk = user.desktop.mk();
            queue_input(user, env, hwnd, (button_message(button, down), mk, lparam), Kind::Mouse { button: Some((button, down)), captured }, origin.extra())
        }
        InputEvent::Wheel { delta } => {
            if !raw::sent(user, env, raw::USAGE_MOUSE, Raw::Mouse { origin, buttons: raw::wheel_flags(delta), dx: 0, dy: 0 })? {
                return Ok(());
            }
            let pt = user.desktop.cursor;
            let Some(hit) = user.window_at(pt) else { return Ok(()) };
            let Some((_, focus)) = user.keyboard()? else { return Ok(()) };
            let wparam = u32::from(delta.cast_unsigned()) << 16 | user.desktop.mk();
            queue_input(user, env, focus, (WM_MOUSEWHEEL, wparam, point_lparam(pt)), Kind::Wheel { hit }, origin.extra())
        }
        InputEvent::Key { vk, scan, down } => {
            user.desktop.scans.press(scan, down);
            let legacy = raw::sent(user, env, raw::USAGE_KEYBOARD, Raw::Key { origin, vk, scan, down })?;
            key(user, env, KeyEvent { vk, scan, down, packet: None, legacy }, origin.extra())
        }
        InputEvent::Text { unit, down } => {
            key(user, env, KeyEvent { vk: VK_PACKET, scan: Scan { code: 0, extended: false }, down, packet: Some(unit), legacy: true }, origin.extra())
        }
        InputEvent::Focus { focused } => host_focus(user, env, focused),
        InputEvent::Ime(_) => Err(unsupported(INPUT, User32Case::ImeInput)),
    }
}

/// キーの出来事一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KeyEvent {
    /// 仮想キー。
    vk: Vk,
    /// 走査コード。
    scan: Scan,
    /// 押したか。
    down: bool,
    /// VK_PACKET の文字。
    packet: Option<u16>,
    /// 普通のメッセージを積むか (生の入力の登録が断らなければ真)。
    legacy: bool,
}

/// # 契約
/// - 拒む: Alt か F10 のキー、フォーカスの無い活性のウィンドウへのキーなら `End`
/// - 後: 非同期のキーの状態を変え、`legacy` でこのアプリが前面ならフォーカスのウィンドウへ WM_KEYDOWN・WM_KEYUP を積む
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 非同期のキーの状態を変えた後で拒む
/// - 順序: 前の状態を読んでから非同期の状態を変え、その後でメッセージを積む
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut User, &mut Env, KeyEvent, u32) -> Result<(), End>)]
fn key(user: &mut User, env: &mut Env<'_>, KeyEvent { vk, scan, down, packet, legacy }: KeyEvent, extra: u32) -> Result<(), End> {
    let (generic, side) = keys::sides(vk, scan);
    let was_down = user.desktop.keys.down(side.unwrap_or(generic));
    user.desktop.keys.press_async(generic, side, down);
    if user.desktop.keys.down(VK_MENU) || generic == VK_F10 || generic == VK_MENU {
        return Err(unsupported(INPUT, User32Case::AltOrF10Key));
    }
    if !legacy {
        return Ok(());
    }
    let Some((_, focus)) = user.keyboard()? else { return Ok(()) };
    let message = if down { WM_KEYDOWN } else { WM_KEYUP };
    let lparam = keys::key_lparam(scan, false, was_down && down, down);
    queue_input(user, env, focus, (message, u32::from(generic.0), lparam), Kind::Key { side, down, packet }, extra)
}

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

/// `hwnd` を活性にする段 (他のアプリか別のスレッドから戻る。Windows 実機の SetForegroundWindow)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: WM_WINDOWPOSCHANGING・活性にする・WM_WINDOWPOSCHANGED・WM_ACTIVATEAPP・WM_NCACTIVATE・WM_ACTIVATE・フォーカス・並べ直しの、Windows と同じ順の段 @test(the_gui_scenario_matches_windows)
/// - 失敗: 何も変えない @test(the_gui_scenario_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32) -> Result<Vec<Step>, End>)]
pub fn activation_steps(user: &User, hwnd: Hwnd, previous_thread: u32) -> Result<Vec<Step>, End> {
    let window = user.window(hwnd.0).ok_or(state("活性にするウィンドウが無い"))?;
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

/// ホストのウィンドウのフォーカスが変わった: 他のアプリへ移る・戻る。
///
/// # 契約
/// - 拒む: 列を積む途中の失敗
/// - 後: 変わらなければ何もしない。前面に戻れば最後に活性だった見えるウィンドウを活性にする段を、離れれば活性のウィンドウを非活性にする段を積む
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 前面の印と活性の印を変えた後で積む途中で止まる
/// - 順序: 活性の印を変えてから段を積む
fn host_focus(user: &mut User, env: &mut Env<'_>, focused: bool) -> Result<(), End> {
    if user.desktop.activation.focused() == focused {
        return Ok(());
    }
    user.desktop.activation.set_focused(focused);
    if focused {
        let Some(hwnd) = user.desktop.last_active.take().filter(|hwnd| user.window(hwnd.0).is_some_and(|window| window.visible)) else {
            return Ok(());
        };
        user.desktop.activation.activate(hwnd);
        let steps = activation_steps(user, hwnd, OTHER_APP_THREAD)?;
        deliver(user, env, hwnd, steps)
    } else {
        let Some(hwnd) = user.desktop.activation.active() else { return Ok(()) };
        user.desktop.activation.deactivate();
        user.desktop.last_active = Some(hwnd);
        deliver(user, env, hwnd, deactivation_steps(hwnd, OTHER_APP_THREAD))
    }
}

/// `hwnd` のスレッドへ、取り出すときに処理する段を積む。
///
/// # 契約
/// - 拒む: 送り先のウィンドウが無ければ内部の不変条件の違反。kome の失敗なら `End`
/// - 後: 送り先のスレッドの、取り出すときに処理する段の列の終わりへ足し、そのスレッドを起こす @test(the_gui_scenario_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 待ち行列を作るか段を積んだ後で起こす途中で止まる @test(the_gui_scenario_matches_windows)
/// - 順序: 段を積んでからスレッドを起こす @test(the_gui_scenario_matches_windows)
pub fn deliver(user: &mut User, env: &mut Env<'_>, hwnd: Hwnd, steps: Vec<Step>) -> Result<(), End> {
    let thread = user.window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?.thread;
    super::msg::ensure_queue(user, env, thread)?;
    let queue = super::msg::queue(user, thread)?;
    queue.incoming.extend(steps);
    let wake = queue.wake;
    super::msg::signal_from(env, thread, wake)
}

/// 状態を変える段を処理する。
///
/// # 契約
/// - 拒む: 見せるか隠すウィンドウが無ければ内部の不変条件の違反。並べ直しの WM_MOUSEMOVE の失敗
/// - 後: 見せる (全体を更新の領域にして消去を求め、Z 順の先頭へ)、描き直しを求める (全体を更新の領域にして消去を求める)、隠す (更新を空にし Z 順から外す)、活性にする (Z 順の先頭へ。前面でないままにもできる)、前面にする、非活性にする、並べ直す (カーソルの下へ WM_MOUSEMOVE)、更新を空にする、メニューの行を描いた色を覚える、拡張様式を替える、子の WS_VISIBLE を変える、下のウィンドウの描き直しを求める、枠を描いたことにする、フォーカスのやりとりの相手を替える (壊れたウィンドウは何もしない) @test(the_gui_scenario_matches_windows) @test(sake::guests dragaccept::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 並べ直しの WM_MOUSEMOVE を積む途中で止まる @test(the_gui_scenario_matches_windows)
pub fn apply(user: &mut User, env: &mut Env<'_>, effect: Effect) -> Result<(), End> {
    match effect {
        Effect::ShowChild(hwnd) => {
            let window = user.windows.get_mut(&hwnd).ok_or(state("見せる子が無い"))?;
            window.visible = true;
            window.style |= super::api::WS_VISIBLE;
            if super::family::shown(user, hwnd) {
                user.invalidate_family(hwnd).ok_or(state("見せる子が無い"))?;
                user.windows.get_mut(&hwnd).ok_or(state("見せる子が無い"))?.unframed = true;
            }
        }
        Effect::HideChild(hwnd) => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.visible = false;
                window.update = Region::default();
                window.erase = false;
                window.unframed = false;
                window.style &= !super::api::WS_VISIBLE;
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
        Effect::Reorder { hwnd, end } => super::child::place(user, hwnd, end)?,
        Effect::Show(hwnd) => {
            if super::family::has_shown_guest_child(user, hwnd) {
                return Err(crate::win::api::unsupported("ShowWindow", User32Case::ShowWithShownChild));
            }
            let window = user.windows.get_mut(&hwnd).ok_or(state("見せるウィンドウが無い"))?;
            window.visible = true;
            window.style |= super::api::WS_VISIBLE;
            user.invalidate_family(hwnd).ok_or(state("見せるウィンドウが無い"))?;
            user.raise(hwnd);
            user.local.ever_shown = true;
        }
        Effect::Hide(hwnd) => {
            let window = user.windows.get_mut(&hwnd).ok_or(state("隠すウィンドウが無い"))?;
            window.visible = false;
            window.update = Region::default();
            window.erase = false;
            window.style &= !super::api::WS_VISIBLE;
            user.desktop.zorder.retain(|entry| *entry != hwnd);
        }
        Effect::Press { hwnd, pressed } => {
            if let Some(control) = user.control_mut(hwnd) {
                control.pressed = pressed;
            }
        }
        Effect::Toggle(hwnd) => {
            if let Some(super::control::Kind::CheckBox { checked, .. }) = user.control_mut(hwnd).map(|control| &mut control.kind) {
                *checked = !*checked;
            }
        }
        Effect::Capture(hwnd) => user.desktop.capture = Some(hwnd),
        Effect::Release(hwnd) => {
            if user.desktop.capture == Some(hwnd) {
                user.desktop.capture = None;
            }
        }
        Effect::Activate(hwnd) => {
            user.desktop.activation.activate(hwnd);
            user.raise(hwnd);
        }
        Effect::ActivateBehind(hwnd) => {
            user.desktop.activation.activate_behind(hwnd);
            user.raise(hwnd);
        }
        Effect::Foreground => user.desktop.activation.bring_front(),
        Effect::Deactivate => user.desktop.activation.deactivate(),
        Effect::Arranged => mouse_move(user, env, 0)?,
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
        Effect::Disabled { hwnd, disabled } => {
            if let Some(window) = user.windows.get_mut(&hwnd) {
                window.style = super::family::disabled_style(window.style, disabled);
            }
        }
    }
    Ok(())
}

/// スレッド `thread` の Windows のスレッドの番号が `id` か。
///
/// # 契約
/// - 後: スレッドの状態があり、その番号が `id` なら真 @test(sake::guests keyboard::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&crate::win::Core, ThreadId, u32) -> bool)]
pub(super) fn own_thread_is(core: &crate::win::Core, thread: ThreadId, id: u32) -> bool {
    core.threads.get(&thread).is_some_and(|entry| entry.id == id)
}
