//! 入力: 画面とカーソル、非同期のキーの状態、活性のウィンドウと Z 順、入力の機器の出来事を
//! メッセージにする規則。
//!
//! 出来事 ([`InputEvent`]) はホストからも SendInput からも同じ [`inject`] を通る。キーは活性の
//! ウィンドウのスレッドのフォーカスへ、マウスはカーソルの下のウィンドウへ、ホイールはフォーカスへ
//! 届く (カーソルの下が他のアプリなら、そのアプリへ届くのでこのプロセスには来ない)。入力の
//! メッセージはスレッドの入力の列に積み、列の最後が同じウィンドウの WM_MOUSEMOVE なら置き換え、
//! 同じキーを押したままの WM_KEYDOWN なら繰り返しの数に足す (Windows 実機)。

pub mod activation;
pub(crate) mod api;
mod apply;
pub(crate) mod front;
pub(crate) mod quiet;
pub(crate) mod cases;
pub(crate) mod keyboard;
mod maximize;
pub(crate) mod focus;
pub(crate) mod keynames;
pub(super) mod late;
/// カーソルの位置と囲い。
pub(crate) mod cursor;
#[cfg(kani)]
mod proofs;
pub mod feeds;
pub mod pointer;
pub mod scans;
pub(crate) mod send;
pub(crate) mod buttons;
pub(crate) mod capture;
pub mod raw;
pub(crate) mod foreground;
pub(crate) mod show;
mod steps;
mod target;
pub mod track;
mod under;

pub use self::late::place;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::run::Screen;
use sake_user32_core::cascade::Cascade;
use sake_user32_core::keys::{self, Press};
use crate::input::cases::InputCase;
use crate::cases::User32Case;
use kome::{SignalOp, ThreadId};

use self::activation::Activation;
use self::raw::{Origin, Raw};
pub(crate) use self::target::mouse_target;
pub use self::apply::apply;
pub use self::steps::{Raise, activation_steps, deactivation_steps};
pub(crate) use self::steps::{handed_over, size_and_move};
pub(super) use self::steps::{Focused, Place, activated_steps};
use sake_user32_core::hotkey::{Chord, Modifying, release_lparam};
use sake_user32_core::keys::{Keys, VK_CONTROL, VK_LBUTTON, VK_LWIN, VK_MBUTTON, VK_MENU, VK_PACKET, VK_RBUTTON, VK_RWIN, VK_SHIFT, VK_F10};
use super::seq::Step;
use super::{Family, Hwnd, Message, Point, Role, TickCount, Window};
use sake::end::End;
use sake::host::{Button, InputEvent, Scan, Vk};
use sake::win::api::unsupported;
use sake_gdi32::windowed::WindowSurfaces;
use sake::win::{Env, state};
use super::User;

/// WM_ACTIVATEAPP に渡す、他のアプリのスレッドの番号。このプロセスのどのスレッドの番号とも
/// 重ならない (スレッドの番号は 0x1004 から 4 ずつ)。
pub const OTHER_APP_THREAD: u32 = 0x0FFC;

/// WM_MOUSEMOVE。
pub const WM_MOUSEMOVE: u32 = 0x0200;
/// WM_LBUTTONDOWN。
pub const WM_LBUTTONDOWN: u32 = 0x0201;
/// WM_LBUTTONUP。
pub const WM_LBUTTONUP: u32 = 0x0202;
/// WM_MOUSEWHEEL。
pub const WM_MOUSEWHEEL: u32 = 0x020A;
/// WM_KEYDOWN。
pub const WM_KEYDOWN: u32 = 0x0100;
/// WM_KEYUP。
pub const WM_KEYUP: u32 = 0x0101;
/// WM_SYSKEYDOWN。
const WM_SYSKEYDOWN: u32 = 0x0104;
/// WM_SYSKEYUP。
const WM_SYSKEYUP: u32 = 0x0105;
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

/// WS_EX_NOPARENTNOTIFY。
pub(super) const WS_EX_NOPARENTNOTIFY: u32 = 0x0000_0004;
/// MK_* の組。
const MK_LBUTTON: u32 = 0x0001;
const MK_RBUTTON: u32 = 0x0002;
const MK_SHIFT: u32 = 0x0004;
const MK_CONTROL: u32 = 0x0008;
const MK_MBUTTON: u32 = 0x0010;

/// 入力の名前 (扱わない使い方の報告に使う)。
const INPUT: &str = "入力";

/// 入力のメッセージの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// キー。
    #[save(1)]
    Key {
        /// 左右の区別のある仮想キー。
        #[save(1)]
        side: Option<Vk>,
        /// 押したか。
        #[save(2)]
        down: bool,
        /// VK_PACKET の文字。
        #[save(3)]
        packet: Option<u16>,
    },
    /// マウスの動きとボタン。
    #[save(2)]
    Mouse {
        /// ボタンと押したか。
        #[save(1)]
        button: Option<(Button, bool)>,
        /// SetCapture のウィンドウへ送るか (当たりを確かめず、カーソルも決めない)。
        #[save(2)]
        captured: bool,
    },
    /// ホイール。`hit` はカーソルの下のウィンドウ (WM_NCHITTEST を送る先)。
    #[save(3)]
    Wheel {
        /// カーソルの下のウィンドウ。
        #[save(1)]
        hit: Hwnd,
    },
    /// TrackMouseEvent の WM_MOUSELEAVE (当たりを確かめず、カーソルも決めない)。
    #[save(4)]
    Leave,
    /// 登録した機器の生の入力 (WM_INPUT。当たりを確かめない)。
    #[save(5)]
    Raw(#[save(1)] Raw),
}

/// 入力の列の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Queued {
    /// 列の中で一意の番号。
    #[save(1)]
    pub serial: u64,
    /// メッセージ。
    #[save(2)]
    pub message: Message,
    /// 種類。
    #[save(3)]
    pub kind: Kind,
    /// SendInput の dwExtraInfo (装置からの入力は 0。GetMessageExtraInfo が答える)。
    #[save(4)]
    pub extra: u32,
}

/// 二度押しの判定のための、最後に押したボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Click {
    /// ボタン。
    #[save(1)]
    pub button: Button,
    /// ウィンドウ。
    #[save(2)]
    pub hwnd: Hwnd,
    /// 時刻 (GetTickCount の値)。
    #[save(3)]
    pub time: TickCount,
    /// 位置 (画面の座標)。
    #[save(4)]
    pub pt: Point,
}

/// 画面とポインタとキーボードと活性化。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Desktop {
    /// 今の画面の大きさ (ChangeDisplaySettingsA が替える)。
    #[save(1)]
    screen: Screen,
    /// 始めの画面の大きさ (ChangeDisplaySettingsA(NULL, 0) が戻す)。
    #[save(2)]
    pub home: Screen,
    /// カーソルの位置 (画面の座標)。
    #[save(3)]
    pub cursor: Point,
    /// 非同期のキーの状態。
    #[save(4)]
    pub keys: Keys,
    /// 走査コードごとのキーの最後の出来事 (DirectInput が読む)。
    #[save(5)]
    pub scans: scans::Scans,
    /// マウスの動きの合計とボタンの最後の出来事 (DirectInput が読む)。
    #[save(6)]
    pub pointer: pointer::Pointer,
    /// 前面と活性のウィンドウ。
    #[save(7)]
    pub activation: Activation,
    /// 持ち主ごとの、最後に活性だった持たれるウィンドウ (GetLastActivePopup が読む)。
    #[save(8)]
    pub popups: crate::threadinfo::Popups,
    /// 他のアプリへ移る前に活性だったウィンドウ。
    #[save(9)]
    pub last_active: Option<Hwnd>,
    /// 最上位のウィンドウの全ての重なりの順。
    #[save(10)]
    pub(crate) stack: super::stacking::Stack,
    /// 最前面でないウィンドウの重なりの先頭のウィンドウ (隠れたものも含む。先頭が既定の IME のウィンドウか、分からなければ無い。
    /// [`super::stacking`])。
    #[save(11)]
    pub front: Option<Hwnd>,
    /// TrackMouseEvent (TME_LEAVE) で、ポインタが出たら WM_MOUSELEAVE を積むウィンドウ。
    #[save(12)]
    pub tracking: Option<Hwnd>,
    /// SetCapture でマウスを受けるウィンドウ。
    #[save(13)]
    pub capture: Option<Hwnd>,
    /// ポインタがこのアプリのどのウィンドウの上でもない所へ出て追跡を終えたが、まだ WM_MOUSELEAVE を
    /// 積んでいないウィンドウ。Windows 実機では、ポインタの下の他のアプリがその動きを受け、離れの知らせは
    /// このアプリのウィンドウが次にマウスのメッセージを受ける前に届く (guest/track.golden)。
    #[save(14)]
    pub leaving: Option<Hwnd>,
    /// CW_USEDEFAULT のウィンドウを次に重ねる段。
    #[save(24, absent = Cascade::default())]
    pub cascade: Cascade,
    /// 活性化とフォーカスのやりとりをしている相手の、別のスレッドのウィンドウ。やりとりの間の WM_SETFOCUS と
    /// WM_KILLFOCUS の wParam になる (Windows 実機 guest/mcivideo.golden: 動画の装置を閉じるとき)。
    #[save(15)]
    pub partner: Option<Hwnd>,
    /// 前面でない組の中で見せて、隠れた持ち主の下に置いたままの、持たれるフォーム。次に前へ出すときに並びが変わる
    /// (Windows 実機 guest/wizshow.golden: show の後ろの窓が main で、top が描き直し、top.again は描き直さない)。
    #[save(16)]
    pub under_owner: Option<Hwnd>,
    /// 最後の入力がキーボードか (UIS_INITIALIZE の答えが変わる。Windows 実機 guest/wizcues.ja-golden)。
    #[save(17)]
    pub keyboard_last: bool,
    /// SendInput で最後の入力を受けたプロセス。隠れたウィンドウを活性にすると前面へ来られる。
    #[save(18)]
    pub sender: Option<kome::ProcessId>,
    /// まだ積んでいないマウスの動き ([`late`])。
    #[save(19)]
    pub(super) moved: Option<late::Moved>,
    #[save(20)]
    serial: u64,
    /// 他のアプリのウィンドウより下へ沈めた最上位のウィンドウ ([`super::stacking`])。
    #[save(21, absent = Vec::new())]
    pub(crate) sunk: Vec<Hwnd>,
    /// 既定の IME のウィンドウがすぐ上にいるウィンドウ。
    #[save(22, absent = None)]
    pub(crate) ime_host: Option<Hwnd>,
    /// 取得した DirectInput の装置の出来事の行き先。
    #[save(23, absent = feeds::Feeds::default())]
    pub feeds: feeds::Feeds,
    /// 登録したホットキー。
    #[save(25, absent = sake_user32_core::hotkey::HotKeys::default())]
    pub hot_keys: sake_user32_core::hotkey::HotKeys<crate::hotkey::Target>,
    /// Alt を押した WM_SYSKEYDOWN を DefWindowProc に渡したウィンドウ。離した WM_SYSKEYUP を同じ所が受けると SC_KEYMENU を送る
    /// (Windows 実機 guest/menubar.golden)。
    #[save(26, absent = None)]
    pub(crate) alt_tap: Option<Hwnd>,
}

/// 画面 `screen` の中央の点。
///
/// # 契約
/// - 後: 幅と高さの半分 @test(sake::guests screenhd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 画面の種類ごとに決まった値を返すだけ
const fn centre(screen: Screen) -> Point {
    let (width, height) = screen.size();
    Point { x: width / 2, y: height / 2 }
}

impl Desktop {
    /// 重なりの上から並べた、親の無いウィンドウ。
    #[must_use]
    pub fn front_first(&self) -> &[Hwnd] {
        self.stack.front_first()
    }

    /// 今の画面の大きさ。
    #[must_use]
    pub const fn screen(&self) -> Screen {
        self.screen
    }

    /// 画面を `screen` に替える。Windows はカーソルを新しい画面の中央へ置く (Windows 実機 guest/screenhd.golden の
    /// wide.cursor・back.cursor)。
    ///
    /// # 契約
    /// - 後: 画面は gdi32 でも `screen`、カーソルはその中央。始めの画面は変えない @test(sake::guests screenhd::the_default_host_matches_windows)
    /// - 変える: self, surfaces
    pub(crate) const fn switch(&mut self, surfaces: &mut WindowSurfaces, screen: Screen) {
        surfaces.switch(screen);
        self.screen = screen;
        self.cursor = centre(screen);
    }

    /// 画面 `screen` の、ウィンドウの無いデスクトップ。
    ///
    /// # 契約
    /// - 後: カーソルは画面の中央にあり、押したキーも活性のウィンドウも無い @test(the_input_scenario_matches_windows)
    #[must_use]
    pub fn new(screen: Screen) -> Desktop {
        Desktop {
            screen,
            home: screen,
            cursor: centre(screen),
            keys: Keys::default(),
            scans: scans::Scans::default(),
            pointer: pointer::Pointer::new(centre(screen)),
            activation: Activation::default(),
            popups: crate::threadinfo::Popups::default(),
            last_active: None,
            stack: super::stacking::Stack::default(),
            front: None,
            tracking: None,
            capture: None,
            leaving: None,
            cascade: Cascade::default(),
            partner: None,
            under_owner: None,
            keyboard_last: false,
            sender: None,
            moved: None,
            serial: 0,
            sunk: Vec::new(),
            ime_host: None,
            feeds: feeds::Feeds::default(),
            hot_keys: sake_user32_core::hotkey::HotKeys::default(),
            alt_tap: None,
        }
    }
}

impl Desktop {
    /// 活性のウィンドウが `hwnd` なら、活性のウィンドウが無い状態にする (知らせは送らない)。
    ///
    /// # 契約
    /// - 後: `hwnd` が活性なら活性を無しにし、前面でない印も下ろす。違えば何も変えない @test(the_gui_scenario_matches_windows) @test(sake::guests dxclick::the_default_host_matches_windows)
    /// - 変える: self.activation
    pub fn lose_active(&mut self, hwnd: Hwnd) {
        if self.activation.active() == Some(hwnd) {
            self.activation.deactivate();
        }
    }

    /// 前面から降りた (隠れたか、壊れた) ウィンドウの隠れた持ち主の下に置いた印を下ろす。重なりの順は変えない。
    ///
    /// # 契約
    /// - 後: 隠れた持ち主の下に置いた印が無い @test(sake::guests wizshow::the_default_host_matches_windows)
    /// - 変える: self.under_owner
    pub fn lower(&mut self, hwnd: Hwnd) {
        if self.under_owner == Some(hwnd) {
            self.under_owner = None;
        }
    }

    /// ウィンドウを忘れる。
    ///
    /// # 契約
    /// - 後: Z 順と重なりの先頭から外し、隠れた持ち主の下に置いた印か前面へ来る途中か活性か最後に活性だった印か離れの追跡か届けていない離れかマウスの捕まえがそのウィンドウなら消す @test(the_gui_scenario_matches_windows)
    /// - 変える: self.activation, self.last_active, self.stack, self.under_owner, self.front, self.tracking, self.leaving, self.capture
    pub fn forget(&mut self, hwnd: Hwnd) {
        self.stack.remove(hwnd);
        self.sunk.retain(|sunk| *sunk != hwnd);
        self.ime_host = self.ime_host.filter(|host| *host != hwnd);
        self.lower(hwnd);
        if self.front == Some(hwnd) {
            self.front = None;
        }
        if self.tracking == Some(hwnd) {
            self.tracking = None;
        }
        if self.leaving == Some(hwnd) {
            self.leaving = None;
        }
        if self.capture == Some(hwnd) {
            self.capture = None;
        }
        self.lose_active(hwnd);
        self.activation.withdraw(hwnd);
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

    /// 前より一つ大きい通し番号 (入力の順を決める)。
    #[flux_rs::spec(fn(&mut Self) -> u64)]
    const fn take_serial(&mut self) -> u64 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }
}

impl super::User {
    /// キーの届く先: 活性のウィンドウのスレッドと、そのフォーカス。このアプリが前面でなければ `None`。
    fn keyboard(&self) -> Result<Option<(ThreadId, Hwnd)>, End> {
        if !self.desktop.activation.focused() {
            return Ok(None);
        }
        let Some(active) = self.desktop.activation.active() else { return Ok(None) };
        let thread = self.window(active.0).ok_or(state("活性のウィンドウが無い"))?.thread;
        match self.queues.get(&thread).and_then(|queue| queue.focus.hwnd()) {
            Some(focus) => Ok(Some((thread, focus))),
            None => Err(unsupported(INPUT, User32Case::KeyToActiveWithoutFocus)),
        }
    }
}


/// クライアントの座標の lParam。
fn client_lparam(user: &User, hwnd: Hwnd, pt: Point) -> Result<u32, End> {
    let client = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?.client();
    Ok(point_lparam(client.to_client(pt)))
}

/// スレッド `thread` のウィンドウがマウスを捕まえていれば、まだ取り出していないボタンの入力をそこへ向ける ([`super::Queue::aim_buttons`])。
///
/// # 契約
/// - 拒む: 待ち行列が無ければ内部の不変条件の違反
/// - 後: 捕まえたウィンドウがそのスレッドのものなら、列のボタンの入力の宛先がそのウィンドウ。他は何もしない @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
pub(super) fn aim_buttons(user: &mut User, thread: ThreadId) -> Result<(), End> {
    let Some(capture) = user.desktop.capture else { return Ok(()) };
    let Some(client) = user.window(capture.0).filter(|window| window.thread == thread).map(super::Window::client) else { return Ok(()) };
    super::msg::queue(user, thread)?.aim_buttons(capture, client);
    Ok(())
}

/// 点の lParam (下位 16 ビットが横、上位が縦)。
///
/// # 契約
/// - 後: 下位 16 ビットが横、上位 16 ビットが縦の lParam (各々の下位 16 ビット) @test(the_input_scenario_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub fn point_lparam(pt: Point) -> u32 {
    let low = |value: i32| value.cast_unsigned() & 0xFFFF;
    low(pt.y) << 16 | low(pt.x)
}

/// `hwnd` のスレッドの入力の列へ積む。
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

/// 画面の内へ収めた点。
///
/// # 契約
/// - 後: 画面 `screen` の内の、最も近い点 @test(the_input_scenario_matches_windows) @kani(user_cursor_on_screen)
///
/// 篩型で絞らない: 座標はどの値でも (収めるだけ)
fn on_screen(screen: Screen, x: i32, y: i32) -> Point {
    let (width, height) = screen.size();
    Point { x: x.clamp(0, width.saturating_sub(1)), y: y.clamp(0, height.saturating_sub(1)) }
}

/// ホストからの入力の機器の出来事一つを処理する ([`inject_event`])。
///
/// # 契約
/// - 拒む: [`inject_event`] の拒むもの
/// - 後: [`inject_event`] と同じ @test(the_input_scenario_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — [`inject_event`] の失敗 @test(the_input_scenario_matches_windows)
pub(super) fn inject(user: &mut User, env: &mut Env<'_>, event: InputEvent) -> Result<(), End> {
    inject_event(user, env, event, Origin::Device)
}

/// 出来事 `event` が、最後の入力をキーボードにするか。マウスの動きがキーボードでなくすのは Windows 実機 guest/wizcues.ja-golden。
///
/// # 契約
/// - 拒む: 入力の機器の出来事でなければ `None`
/// - 後: キーと文字は真、マウスは偽 @test(sake::wizard wizcues_matches_japanese_windows)
const fn from_keyboard(event: &InputEvent) -> Option<bool> {
    match event {
        InputEvent::Key { .. } | InputEvent::Text { .. } => Some(true),
        InputEvent::Move { .. } | InputEvent::Button { .. } | InputEvent::Wheel { .. } => Some(false),
        InputEvent::Focus { .. } | InputEvent::Ime(_) | InputEvent::Restore => None,
    }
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
            if !raw::sent(user, env, raw::USAGE_MOUSE, Raw::Mouse { origin, buttons: raw::button_flags(button, down), dx: 0, dy: 0 })? {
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
                if !notifies_measured(user, hwnd, root, button) {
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
            if !raw::sent(user, env, raw::USAGE_MOUSE, Raw::Mouse { origin, buttons: raw::wheel_flags(delta), dx: 0, dy: 0 })? {
                return Ok(());
            }
            user.desktop.pointer.moved(pointer::Travel { x: 0, y: 0, wheel: i32::from(delta) });
            report(user, env, feeds::Report::Wheel(i32::from(delta)))?;
            let pt = user.desktop.cursor;
            let Some(hit) = user.window_at(pt) else { return Ok(()) };
            let Some((_, focus)) = user.keyboard()? else { return Ok(()) };
            let wparam = u32::from(delta.cast_unsigned()) << 16 | user.desktop.mk();
            queue_input(user, env, focus, (WM_MOUSEWHEEL, wparam, point_lparam(pt)), Kind::Wheel { hit }, origin.extra())
        }
        InputEvent::Key { vk, scan, down } => {
            user.desktop.scans.press(scan, down);
            if let Some(number) = scans::dik(scan) {
                report(user, env, feeds::Report::Key(number, down))?;
            }
            let legacy = raw::sent(user, env, raw::USAGE_KEYBOARD, Raw::Key { origin, vk, scan, down })?;
            key(user, env, KeyEvent { vk, scan, down, packet: None, legacy }, origin.extra())
        }
        InputEvent::Text { unit, down } => {
            key(user, env, KeyEvent { vk: VK_PACKET, scan: Scan { code: 0, extended: false }, down, packet: Some(unit), legacy: true }, origin.extra())
        }
        InputEvent::Focus { focused } => host_focus(user, env, focused),
        InputEvent::Ime(_) => Err(unsupported(INPUT, InputCase::ImeInput)),
        InputEvent::Restore => host_restore(user, env),
    }
}

/// 子 `hwnd` を押したときの親への知らせ (WM_PARENTNOTIFY) を測った形か: WS_EX_NOPARENTNOTIFY の子と一番上のウィンドウは知らせず、他は
/// 一番上の親 `root` の直の子のコントロールを左のボタンで押したときを測った (Windows 実機 guest/ctlinput.golden の check.down)。
///
/// # 契約
/// - 後: 知らせないか、測った形なら真 @test(sake::guests ctlinput::the_default_host_matches_windows) @test(sake::guests dxclick::the_default_host_matches_windows)
fn notifies_measured(user: &User, hwnd: Hwnd, root: Hwnd, button: Button) -> bool {
    match user.window(hwnd.0) {
        Some(Window { family: Family::Child { parent, .. }, role, ex_style, .. }) => {
            ex_style & WS_EX_NOPARENTNOTIFY != 0 || (*parent == root && matches!(role, Role::Control(_)) && button == Button::Left)
        }
        Some(_) | None => true,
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

/// 出来事 `report` を DirectInput の装置の行き先に渡し、状態が変わった装置のイベントを立てる。
fn report(user: &mut User, env: &mut Env<'_>, report: feeds::Report) -> Result<(), End> {
    let time = TickCount::at(env.kernel.now()).get();
    let User { desktop, windows, .. } = user;
    let alarms = desktop.feeds.report(report, time, |hwnd| windows.get(&hwnd).map(|window| window.deactivations));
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
pub(super) enum Motion {
    /// MOUSEEVENTF_ABSOLUTE の動き: 画素の点と、呼んだ側の 0 から 65535 の位置。
    Absolute {
        /// 画素の点。
        to: Point,
        /// 位置。
        at: [i32; 2],
    },
    /// 相対の動き (画素と同じ量だけ機器が動いた)。
    Relative(Point),
}

/// マウスを SendInput の `motion` で動かす。動きは今のカーソルの位置からの差。
///
/// # 契約
/// - 拒む: [`move_cursor`] の拒むもの
/// - 後: 動きの合計に足し、装置の行き先に渡して、カーソルを動かした @test(sake::guests dinput5::the_default_host_matches_windows) @test(sake::guests dinputdata::the_default_host_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 動きを足した後で積む途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (差を足して画面の内へ収めるだけ)
#[flux_rs::spec(fn(&mut User, &mut Env, Motion, Origin) -> Result<(), End>)]
pub(super) fn move_sent(user: &mut User, env: &mut Env<'_>, motion: Motion, origin: Origin) -> Result<(), End> {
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
        Motion::Relative(_) => feeds::Report::Move(by),
    })?;
    move_cursor(user, env, to.x, to.y, origin)
}

/// 押している修飾キー。
fn held_modifiers(keys: &Keys) -> Modifying {
    Modifying { shift: keys.down(VK_SHIFT), control: keys.down(VK_CONTROL), alt: keys.down(VK_MENU), win: keys.down(VK_LWIN) || keys.down(VK_RWIN) }
}

/// 非同期のキーの状態を変え、`legacy` でこのアプリが前面ならフォーカスのウィンドウへ WM_KEYDOWN・WM_KEYUP を積む。
#[flux_rs::spec(fn(&mut User, &mut Env, KeyEvent, u32) -> Result<(), End>)]
fn key(user: &mut User, env: &mut Env<'_>, KeyEvent { vk, scan, down, packet, legacy }: KeyEvent, extra: u32) -> Result<(), End> {
    let (generic, side) = keys::sides(vk, scan);
    let was_down = user.desktop.keys.down(side.absent(Absent::Omitted, generic));
    user.desktop.keys.press_async(generic, side, down);
    // ホットキーの押下はウィンドウへ送らない。離しは送るが、前は押していた印を付けない。
    let vk = u32::from(generic.0);
    if down && crate::hotkey::pressed(user, env, Chord { modifiers: held_modifiers(&user.desktop.keys).flags(), vk }, was_down)? {
        return Ok(());
    }
    let swallowed = !down && user.desktop.hot_keys.release(vk);
    // Alt だけを押して離すキー (他の修飾キーが無い) は WM_SYSKEYDOWN・WM_SYSKEYUP で届ける。他のキーとの組と F10 は測っていない。
    let held = held_modifiers(&user.desktop.keys);
    let lone_alt = generic == VK_MENU && !held.shift && !held.control && !held.win;
    if !lone_alt && (held.alt || generic == VK_F10 || generic == VK_MENU) {
        return Err(unsupported(INPUT, User32Case::AltOrF10Key));
    }
    if lone_alt && down {
        user.desktop.alt_tap = None;
    }
    if !legacy {
        return Ok(());
    }
    let Some((_, focus)) = user.keyboard()? else { return Ok(()) };
    let message = match (lone_alt, down) {
        (false, true) => WM_KEYDOWN,
        (false, false) => WM_KEYUP,
        (true, true) => WM_SYSKEYDOWN,
        (true, false) => WM_SYSKEYUP,
    };
    let lparam = release_lparam(keys::key_lparam(scan, Press { alt: lone_alt && down, was_down: was_down && down, down }), swallowed);
    queue_input(user, env, focus, (message, u32::from(generic.0), lparam), Kind::Key { side, down, packet }, extra)
}

/// 利用者が最小化したウィンドウを戻す (Windows のタスクバーのボタン): そのウィンドウへ WM_SYSCOMMAND の SC_RESTORE を投函する。
/// 最小化したウィンドウが無ければ何もしない。
fn host_restore(user: &mut User, env: &mut Env<'_>) -> Result<(), End> {
    let Some(hwnd) = user.iconics.first_minimized() else { return Ok(()) };
    let thread = user.window(hwnd.0).ok_or(state("最小化したウィンドウが無い"))?.thread;
    let time = TickCount::at(env.kernel.now());
    let pt = user.desktop.cursor;
    super::msg::post(user, env, thread, Message { hwnd: hwnd.0, message: super::syscommand::WM_SYSCOMMAND, wparam: super::syscommand::SC_RESTORE, lparam: 0, time, pt })
}

/// ホストのウィンドウのフォーカスが変わった: 他のアプリへ移る・戻る。
fn host_focus(user: &mut User, env: &mut Env<'_>, focused: bool) -> Result<(), End> {
    if user.desktop.activation.focused() == focused {
        return Ok(());
    }
    if user.desktop.activation.coming().is_some() {
        return Err(unsupported(INPUT, User32Case::ForegroundComing));
    }
    user.desktop.activation.set_focused(focused);
    if focused {
        let Some(hwnd) = user.desktop.last_active.take().filter(|hwnd| user.window(hwnd.0).is_some_and(super::Window::visible)) else {
            return Ok(());
        };
        user.activate(hwnd, false);
        let steps = activation_steps(user, hwnd, OTHER_APP_THREAD, Raise::Moved)?;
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
    queue.receive(steps);
    let wake = queue.wake;
    super::msg::signal_from(env, thread, wake)
}

/// スレッド `thread` の Windows のスレッドの番号が `id` か。
///
/// # 契約
/// - 後: スレッドの状態があり、その番号が `id` なら真 @test(sake::guests keyboard::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) fn own_thread_is(core: &sake::win::Core, thread: ThreadId, id: u32) -> bool {
    core.thread_id(thread) == Some(id)
}
