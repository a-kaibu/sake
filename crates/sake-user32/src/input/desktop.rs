//! 画面とポインタとキーボードと活性化の状態。

use super::{INPUT, feeds, late, pointer, scans};
use sake_user32_core::input::{cursor_within, mouse_keys};
use sake_user32_core::screen::centred;
use sake_save::Save;
use sake::run::Screen;
use sake_user32_core::cascade::Cascade;
use crate::cases::User32Case;
use kome::ThreadId;
use super::activation::Activation;
use sake_user32_core::keys::Keys;
use crate::{Hwnd, Point};
use sake::end::End;
use sake::win::api::unsupported;
use sake_gdi32::windowed::WindowSurfaces;
use sake::win::state;

/// 画面とポインタとキーボードと活性化。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Desktop {
    /// 今の画面の大きさ (ChangeDisplaySettingsA が替える)。
    screen: Screen,
    /// 始めの画面の大きさ (ChangeDisplaySettingsA(NULL, 0) が戻す)。
    pub home: Screen,
    /// カーソルの位置 (画面の座標)。
    pub cursor: Point,
    /// 非同期のキーの状態。
    pub keys: Keys,
    /// 走査コードごとのキーの最後の出来事 (DirectInput が読む)。
    pub scans: scans::Scans,
    /// マウスの動きの合計とボタンの最後の出来事 (DirectInput が読む)。
    pub pointer: pointer::Pointer,
    /// 前面と活性のウィンドウ。
    pub activation: Activation,
    /// 持ち主ごとの、最後に活性だった持たれるウィンドウ (GetLastActivePopup が読む)。
    pub popups: sake_user32_core::lastpopup::Popups,
    /// 他のアプリへ移る前に活性だったウィンドウ。
    pub last_active: Option<Hwnd>,
    /// 最上位のウィンドウの全ての重なりの順。
    pub(crate) stack: crate::stacking::Stack,
    /// 最前面でないウィンドウの重なりの先頭のウィンドウ (隠れたものも含む。先頭が既定の IME のウィンドウか、分からなければ無い。
    /// [`crate::stacking`])。
    pub front: Option<Hwnd>,
    /// TrackMouseEvent (TME_LEAVE) で、ポインタが出たら WM_MOUSELEAVE を積むウィンドウ。
    pub tracking: Option<Hwnd>,
    /// SetCapture でマウスを受けるウィンドウ。
    pub capture: Option<Hwnd>,
    /// ポインタがこのアプリのどのウィンドウの上でもない所へ出て追跡を終えたが、まだ WM_MOUSELEAVE を
    /// 積んでいないウィンドウ。Windows 実機では、ポインタの下の他のアプリがその動きを受け、離れの知らせは
    /// このアプリのウィンドウが次にマウスのメッセージを受ける前に届く (guest/track.golden)。
    pub leaving: Option<Hwnd>,
    /// CW_USEDEFAULT のウィンドウを次に重ねる段。
    pub cascade: Cascade,
    /// 活性化とフォーカスのやりとりをしている相手の、別のスレッドのウィンドウ。やりとりの間の WM_SETFOCUS と
    /// WM_KILLFOCUS の wParam になる (Windows 実機 guest/mcivideo.golden: 動画の装置を閉じるとき)。
    pub partner: Option<Hwnd>,
    /// 前面でない組の中で見せて、隠れた持ち主の下に置いたままの、持たれるフォーム。次に前へ出すときに並びが変わる
    /// (Windows 実機 guest/wizshow.golden: show の後ろの窓が main で、top が描き直し、top.again は描き直さない)。
    pub under_owner: Option<Hwnd>,
    /// 最後の入力がキーボードか (UIS_INITIALIZE の答えが変わる。Windows 実機 guest/wizcues.ja-golden)。
    pub keyboard_last: bool,
    /// SendInput で最後の入力を受けたプロセス。隠れたウィンドウを活性にすると前面へ来られる。
    pub sender: Option<kome::ProcessId>,
    /// まだ積んでいないマウスの動き ([`late`])。
    pub(crate) moved: Option<late::Moved>,
    serial: u64,
    /// 他のアプリのウィンドウより下へ沈めた最上位のウィンドウ ([`crate::stacking`])。
    pub(crate) sunk: Vec<Hwnd>,
    /// 既定の IME のウィンドウがすぐ上にいるウィンドウ。
    pub(crate) ime_host: Option<Hwnd>,
    /// 取得した DirectInput の装置の出来事の行き先。
    pub feeds: feeds::Feeds,
    /// 登録したホットキー。
    pub hot_keys: sake_user32_core::hotkey::HotKeys<crate::hotkey::Target>,
    /// Alt を押した WM_SYSKEYDOWN を DefWindowProc に渡したウィンドウ。離した WM_SYSKEYUP を同じ所が受けると SC_KEYMENU を送る
    /// (Windows 実機 guest/menubar.golden)。
    pub(crate) alt_tap: Option<Hwnd>}

/// 画面 `screen` の中央の点。
///
/// # 契約
/// - 後: 幅と高さの半分 @test(sake::guests screenhd::the_default_host_matches_windows)
const fn centre(screen: Screen) -> Point {
    let (width, height) = screen.size();
    centred(sake_geom::Size { width, height })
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
            popups: sake_user32_core::lastpopup::Popups::default(),
            last_active: None,
            stack: crate::stacking::Stack::default(),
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
            alt_tap: None}
    }
}

impl Desktop {
    /// 活性のウィンドウが `hwnd` なら、活性のウィンドウが無い状態にする (知らせは送らない)。
    ///
    /// # 契約
    /// - 後: `hwnd` が活性なら活性を無しにし、前面でない印も下ろす。違えば何も変えない @test(the_gui_scenario_matches_windows) @test(sake::guests dxclick::the_default_host_matches_windows)
    pub fn lose_active(&mut self, hwnd: Hwnd) {
        if self.activation.active() == Some(hwnd) {
            self.activation.deactivate();
        }
    }

    /// 前面から降りた (隠れたか、壊れた) ウィンドウの隠れた持ち主の下に置いた印を下ろす。重なりの順は変えない。
    ///
    /// # 契約
    /// - 後: 隠れた持ち主の下に置いた印が無い @test(sake::guests wizshow::the_default_host_matches_windows)
    pub fn lower(&mut self, hwnd: Hwnd) {
        if self.under_owner == Some(hwnd) {
            self.under_owner = None;
        }
    }

    /// ウィンドウを忘れる。
    ///
    /// # 契約
    /// - 後: Z 順と重なりの先頭から外し、隠れた持ち主の下に置いた印か前面へ来る途中か活性か最後に活性だった印か離れの追跡か届けていない離れかマウスの捕まえがそのウィンドウなら消す @test(the_gui_scenario_matches_windows)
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
    pub(crate) const fn partner_word(&self) -> u32 {
        match self.partner {
            Some(partner) => partner.0,
            None => 0}
    }

    /// 今の MK_* の組 (非同期の状態)。
    ///
    /// # 契約
    /// - 後: 押している左・右・中のボタンと Shift・Ctrl の MK_* の組 (非同期の状態) @test(the_input_scenario_matches_windows)
    #[must_use]
    pub fn mk(&self) -> u32 {
        mouse_keys(&self.keys)
    }

    /// 前より一つ大きい通し番号 (入力の順を決める)。
    #[flux_rs::spec(fn(&mut Self) -> u64)]
    pub(super) const fn take_serial(&mut self) -> u64 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }
}

impl crate::User {
    /// キーの届く先: 活性のウィンドウのスレッドと、そのフォーカス。このアプリが前面でなければ `None`。
    pub(super) fn keyboard(&self) -> Result<Option<(ThreadId, Hwnd)>, End> {
        if !self.desktop.activation.focused() {
            return Ok(None);
        }
        let Some(active) = self.desktop.activation.active() else { return Ok(None) };
        let thread = self.window(active.0).ok_or(state("活性のウィンドウが無い"))?.thread;
        match self.queues.get(&thread).and_then(|queue| queue.focus.hwnd()) {
            Some(focus) => Ok(Some((thread, focus))),
            None => Err(unsupported(INPUT, User32Case::KeyToActiveWithoutFocus))}
    }
}

/// 画面の内へ収めた点。
///
/// # 契約
/// - 後: 画面 `screen` の内の、最も近い点 @test(the_input_scenario_matches_windows) @kani(user_cursor_on_screen)
pub(super) fn on_screen(screen: Screen, x: i32, y: i32) -> Point {
    let (width, height) = screen.size();
    cursor_within(sake_geom::Size { width, height }, Point { x, y })
}
