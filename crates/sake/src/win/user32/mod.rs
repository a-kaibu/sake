//! ウィンドウとメッセージ (user32): ウィンドウクラス、ウィンドウ、スレッドごとのメッセージの列、
//! タイマ、入力 ([`input`]、[`keys`])、活性化とフォーカス ([`seq`])。
//!
//! ここはゲストのメモリにも実行器にも触れない状態と規則だけを持つ。関数の処理は [`api`] と
//! [`msg`]、ゲストの手続きの呼び出し (再入) は [`super::callback`] が持つ。
//!
//! メッセージを取り出すときは、先に他から送られた処理 (活性化の変化) を手続きへ渡し、それから
//! 投函したメッセージ、WM_QUIT、入力のメッセージ、描き直しの WM_PAINT、期限を過ぎたタイマの順に
//! 選ぶ (同じ順のうちでは古いものから)。タイマの WM_TIMER は列に積まず、取り出す
//! ときに作る。期限を何周期過ぎても一つだけ作り、取り出したら次の期限を周期の倍数だけ先へ
//! 進める。

pub mod cases;
mod accesskeys;
pub mod api;
mod class;
mod defproc;
mod needs;
pub mod frame;
pub mod input;
mod layout;
pub mod msg;
pub(crate) mod peek;
pub mod rects;
pub mod paint;
pub(crate) mod place;
pub(crate) mod display;
pub(super) mod desktop;
pub(crate) mod cursor;
pub(crate) mod icons;
pub(crate) mod rescursor;
pub(super) mod bitmap;
pub(crate) mod accel;
pub(crate) mod hit;
pub(crate) mod menu;
pub(crate) mod spi;
pub(crate) mod monitors;
pub(crate) mod atoms;
pub(crate) mod enumerate;
pub(crate) mod wintext;
pub(crate) mod syscolor;
mod printf;
pub mod retrieve;
pub mod seq;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod geometry_tests;
pub(super) mod resource;
pub(super) mod bytemap;
pub(super) mod charprev;
pub(in crate::win) mod caption;
pub(crate) mod dialog;
pub(crate) mod control;
pub(crate) mod family;
mod destroy;
mod richedit;
pub use class::class_key;

use std::cmp::Reverse;
use std::collections::{BTreeMap, VecDeque};
use std::num::NonZeroU64;

use kome::{Instant, ObjectId, ThreadId};

use crate::win::winmm::timer::interrupt_at_or_after;

/// WM_QUIT。
pub const WM_QUIT: u32 = 0x0012;
/// WM_TIMER。
pub const WM_TIMER: u32 = 0x0113;
/// タイマの最も短い周期 (USER_TIMER_MINIMUM、ミリ秒)。
pub const TIMER_MINIMUM: u32 = 0x0A;
/// タイマの最も長い周期 (USER_TIMER_MAXIMUM、ミリ秒)。
pub const TIMER_MAXIMUM: u32 = 0x7FFF_FFFF;
/// 最初のクラスのアトム。
const FIRST_ATOM: u16 = 0xC000;
/// 最初のウィンドウのハンドル。
const FIRST_HWND: u32 = 0x0001_0002;
/// ウィンドウの無いタイマに作る最初の番号。
const FIRST_THREAD_TIMER: u32 = 0x7FFF;

/// ウィンドウのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hwnd(pub u32);

/// MSG の time と TIMERPROC の dwTime (GetTickCount の時計のミリ秒の下位 32 ビット)。
///
/// 時計の割り込みの格子で 15 か 16 ずつ進む。Windows のメッセージの時刻は GetTickCount の値で、取り出した直後の
/// GetTickCount より先にならない (guest/msgtime.golden)。timeGetTime の 1 ミリ秒の時計とは型で分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TickCount(u32);

impl TickCount {
    /// 時刻 `now` の GetTickCount の値。
    ///
    /// # 契約
    /// - 後: 時刻 `now` の GetTickCount の値 (32 ビットで回る) @test(sake::guests msgtime::the_default_host_matches_windows) @test(tick_counts_never_run_ahead_and_step_with_the_clock)
    ///
    /// 篩型で絞らない: 時刻はどの値でも (時計の格子へ切り捨てるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Instant) -> TickCount)]
    pub const fn at(now: Instant) -> TickCount {
        let [b0, b1, b2, b3, ..] = crate::win::winmm::timer::tick_count_millis(now).to_le_bytes();
        TickCount(u32::from_le_bytes([b0, b1, b2, b3]))
    }

    /// ゲストが渡した MSG の time の語 (DispatchMessage などに渡された構造の値)。
    ///
    /// # 契約
    /// - 後: 語 `word` をそのまま持つ時刻 @test(messages_round_trip_their_bytes)
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストが書く)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> TickCount)]
    pub const fn from_guest(word: u32) -> TickCount {
        TickCount(word)
    }

    /// ミリ秒の語。
    ///
    /// # 契約
    /// - 後: 持つミリ秒の語 @test(messages_round_trip_their_bytes)
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[must_use]
    #[flux_rs::spec(fn(TickCount) -> u32)]
    pub const fn get(self) -> u32 {
        self.0
    }
}


/// 画面の座標の点。
pub type Point = crate::win::geom::Point<i32>;

/// 一つのメッセージ (MSG の全て)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Message {
    /// 宛先のウィンドウ。0 ならスレッドへのメッセージ。
    pub hwnd: u32,
    /// 番号。
    pub message: u32,
    /// 引数。
    pub wparam: u32,
    /// 引数。
    pub lparam: u32,
    /// 投函した時刻 (GetTickCount の値)。
    pub time: TickCount,
    /// 投函したときのカーソルの位置 (画面の座標)。
    pub pt: Point,
}

impl Message {
    /// ゲストの MSG の大きさ (7 語)。
    pub const LEN: usize = 28;

    /// ゲストの MSG の形 (hwnd・message・wParam・lParam・time・pt.x・pt.y の 7 語)。
    ///
    /// # 契約
    /// - 後: hwnd・message・wParam・lParam・time・pt.x・pt.y の 7 語を小さい端で並べた 28 バイト @test(messages_round_trip_their_bytes)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(Self) -> [u8; _])]
    pub fn to_bytes(self) -> [u8; Message::LEN] {
        let mut out = [0u8; Message::LEN];
        let words = [self.hwnd, self.message, self.wparam, self.lparam, self.time.get(), self.pt.x.cast_unsigned(), self.pt.y.cast_unsigned()];
        for (slot, value) in out.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
        out
    }

    /// ゲストの MSG を読む ([`Message::to_bytes`] の逆)。
    ///
    /// # 契約
    /// - 後: [`Message::to_bytes`] の逆 @test(messages_round_trip_their_bytes)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&[u8; _]) -> Message)]
    pub fn from_bytes(bytes: &[u8; Message::LEN]) -> Message {
        let mut words = [0u32; 7];
        for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*chunk);
        }
        let [hwnd, message, wparam, lparam, time, x, y] = words;
        Message { hwnd, message, wparam, lparam, time: TickCount::from_guest(time), pt: Point { x: x.cast_signed(), y: y.cast_signed() } }
    }
}

/// 取り出すメッセージの選び方 (GetMessageA・PeekMessageA の hwnd・first・last)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    /// 宛先。
    pub target: Target,
    /// 番号の範囲。上限 0 は上限なし、逆順は両端を含む区間の外側。`None` なら全て。
    pub range: Option<(u32, u32)>,
}

/// 取り出すメッセージの宛先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 全て (hwnd が NULL)。
    Any,
    /// スレッドへのメッセージだけ (hwnd が -1)。
    Thread,
    /// このウィンドウへのメッセージだけ。
    Window(Hwnd),
}

impl Filter {
    /// `first`・`last` から作る。両方 0 なら全ての番号。
    ///
    /// # 契約
    /// - 後: `first` と `last` が両方 0 なら全ての番号、他は指定した両端の順を保つ @test(exhaustive_message_ranges)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(Target, u32, u32) -> Filter)]
    pub const fn new(target: Target, first: u32, last: u32) -> Filter {
        Filter { target, range: if first == 0 && last == 0 { None } else { Some((first, last)) } }
    }

    /// `hwnd` 宛ての `message` を選ぶか。
    ///
    /// # 契約
    /// - 後: 宛先と番号の範囲の両方に合うか。上限 0 は下限以上。逆順は閉区間の外側、順方向は閉区間の内側 @test(exhaustive_message_ranges)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32, u32) -> bool)]
    pub const fn accepts(&self, hwnd: u32, message: u32) -> bool {
        let target = match self.target {
            Target::Any => true,
            Target::Thread => hwnd == 0,
            Target::Window(window) => window.0 == hwnd,
        };
        let range = match self.range {
            None => true,
            Some((first, 0)) => first <= message,
            Some((first, last)) if first > last => message < last || first < message,
            Some((first, last)) => first <= message && message <= last,
        };
        target && range
    }
}

/// クラスを登録した手続きの文字種。呼び出す側の API の文字種とは限らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassEncoding {
    /// WNDCLASSA。
    Ansi,
    /// WNDCLASSEXW。
    Wide,
}

/// ウィンドウクラス。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Class {
    /// 手続きへ渡す文字種。
    pub encoding: ClassEncoding,
    /// 名前 (大文字にした ASCII で比べる)。
    pub key: Vec<u8>,
    /// 登録した綴りの名前 (GetClassNameA が返す)。
    pub name: Vec<u8>,
    /// アトム。
    pub atom: u16,
    /// 登録したモジュール。
    pub instance: u32,
    /// ウィンドウの手続き。
    pub proc_addr: u32,
    /// CS_* の様式。
    pub style: u32,
    /// ウィンドウごとの追加のバイト数。
    pub window_extra: u32,
    /// クラスのアイコン (hIcon)。
    pub icon: u32,
    /// RegisterClassExA で渡した小さいアイコン (hIconSm)。WNDCLASSA の登録と W の登録では 0。
    pub icon_small: u32,
    /// SetClassLongA (GCL_HICON) でアイコンを替えたか (実機の GetClassInfoA はその後に別のハンドルを書く)。
    pub icon_replaced: bool,
    /// 背景のブラシ。
    pub background: u32,
    /// クラスのカーソル (hCursor)。
    pub cursor: u32,
    /// クラスのメニューの資源の名前 (lpszMenuName。番号か大文字にした名前)。メニューを渡さずに作るウィンドウは、
    /// クラスのモジュールのこの資源のメニューを持つ (guest/classmenu.golden)。
    pub menu_name: Option<rescursor::MenuName>,
    /// このクラスの生きているウィンドウの数。
    pub windows: u32,
}

pub use family::{Family, Role};

/// ウィンドウの寿命の段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Life {
    /// CreateWindowExA の途中。
    Creating,
    /// 作り終えた。
    Alive,
    /// DestroyWindow の途中。
    Destroying,
}


/// 長方形 (left, top, right, bottom)。
pub type Rect = crate::win::geom::Rect<i32>;

/// 一つのウィンドウ。面の画素を持つので複製しない (Clone を実装しない。読むときは借りる)。
#[derive(Debug, PartialEq, Eq)]
pub struct Window {
    /// クラスのアトム。
    pub atom: u16,
    /// 作ったスレッド (メッセージの列の持ち主)。
    pub thread: ThreadId,
    /// ウィンドウの手続き。
    pub proc_addr: u32,
    /// WS_* の様式。
    pub style: u32,
    /// WS_EX_* の様式。
    pub ex_style: u32,
    /// 作成に渡したモジュール。
    pub instance: u32,
    /// 画面の座標のウィンドウの長方形。
    pub window: Rect,
    /// 画面の座標のクライアントの長方形。
    pub client: Rect,
    /// 題名 (ANSI のバイト列)。
    pub text: Vec<u8>,
    /// GWL_USERDATA。
    pub user_data: u32,
    /// クラスが決めた追加のバイト。
    pub extra: Vec<u8>,
    /// 寿命の段階。
    pub life: Life,
    /// 見えるか (WS_VISIBLE)。
    pub visible: bool,
    /// 更新の領域 (クライアントの座標)。空でなければ WM_PAINT を作る。
    pub update: crate::win::gdi32::surface::Region,
    /// 次の BeginPaint が WM_ERASEBKGND を送るか (InvalidateRect の bErase、見せたとき)。
    pub erase: bool,
    /// 最後の WM_ERASEBKGND が 0 を返したか (BeginPaint の fErase。消せば外れる)。
    pub unerased: bool,
    /// クライアントの面の画素 (32 ビット、上から下への行)。最初に描くまでは空。
    pub surface: Vec<u8>,
    /// 前にホストへ見せてから面へ描いたか。
    pub drawn: bool,
    /// WM_SIZE と WM_MOVE をまだ送っていないか (Windows 実機: 重なるウィンドウは作成で送らず、
    /// 見せるときに送る)。
    pub size_pending: bool,
    /// 題名の欄のアイコンを WM_GETICON (ICON_SMALL2・ICON_SMALL・ICON_BIG) で尋ねたか。Windows 実機 guest/dragaccept.golden:
    /// ウィンドウごとに一度だけ尋ね、枠の変化 (SetMenu・DrawMenuBar・SWP_FRAMECHANGED)・WM_NCACTIVATE の既定の処理・
    /// WM_STYLECHANGED の既定の処理のうち最初のものが尋ねる (guest/ncactcap.golden・menuicon.golden も)。
    pub caption_icons_asked: bool,
    /// 最後に入力の焦点を得たとき見えていて、入力文脈の状態の窓を開いたか (開いていなければ、WM_IME_SETCONTEXT の既定の処理は
    /// 得たときも失ったときも知らせない。ウィンドウが自分で処理して既定の処理に渡さなくても開く、guest/input.golden)。
    pub ime_status_open: bool,
    /// プロパティ (SetPropA)。
    pub props: Vec<atoms::Prop>,
    /// 作成に渡したメニューと、並べた最上段の項目。
    pub menu: Option<menu::WindowMenu>,
    /// WM_SETICON の ICON_BIG のアイコン (無ければ 0)。
    pub big_icon: u32,
    /// GetSystemMenu で作ったシステムメニュー。
    pub system_menu: Option<u32>,
    /// 家族の中の位置 (親と子の番号)。
    pub family: Family,
    /// 子 (Z 順の上から。GetWindow の GW_CHILD・GW_HWNDNEXT の順)。
    pub children: Vec<Hwnd>,
    /// 手続きの持ち主。
    pub role: Role,
}

impl Window {
    /// クライアントの面の並び (32 ビット、上から下への行)。大きさが 0 なら `None`。
    ///
    /// # 契約
    /// - 拒む: クライアントの大きさが 0 か大きすぎれば `None`
    /// - 後: クライアントの大きさの、上から下への行の 32 ビットの面の並び @test(the_gui_scenario_matches_windows)
    #[must_use]
    pub fn layout(&self) -> Option<crate::win::gdi32::surface::Layout> {
        let (width, height) = self.client.size();
        let width = i32::try_from(width).ok()?;
        let height = i32::try_from(height).ok()?;
        crate::win::gdi32::surface::Layout::new(width, height.checked_neg()?, crate::win::gdi32::surface::Depth::Rgb32)
    }
}

/// タイマ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    /// 持ち主のスレッド。
    pub thread: ThreadId,
    /// ウィンドウ (0 ならスレッドのタイマ)。
    pub hwnd: u32,
    /// 番号。
    pub id: u32,
    /// 周期 (ナノ秒)。
    pub period: NonZeroU64,
    /// 次の期限。
    pub due: Instant,
    /// TIMERPROC (0 なら無し)。
    pub proc_addr: u32,
    /// 作った順。同じ時計の割り込みで出せる状態になったタイマは後に作ったものから出る (置き直しても変わらない。
    /// Windows 実機の guest/timerorder.golden)。
    pub order: u64,
}

impl Timer {
    /// 期限を、`now` より後になるまで周期の倍数だけ進める。
    ///
    /// # 契約
    /// - 後: 期限を周期の倍数だけ進め、`now` より後の最も近い期限にする (何周期過ぎても一つだけ) @test(taking_follows_the_windows_order)
    /// - 変える: self.due
    pub fn restart(&mut self, now: Instant) {
        let late = now.nanos().saturating_sub(self.due.nanos());
        let periods = (late / self.period).saturating_add(1);
        self.due = Instant::from_nanos(self.due.nanos().saturating_add(periods.saturating_mul(self.period.get())));
    }
}

/// スレッドのメッセージの列。
#[derive(Debug)]
pub struct Queue {
    /// 投函したメッセージ。
    pub posted: VecDeque<Message>,
    /// PostQuitMessage の終了コード。
    pub quit: Option<u32>,
    /// 列に何か入ったことを、待っている GetMessageA へ知らせる資源。
    pub wake: ObjectId,
    /// 入力のメッセージ (届いた順)。
    pub input: VecDeque<input::Queued>,
    /// 他から送られた、まだ手続きへ渡していない処理 (活性化の変化)。取り出すときに先に処理する。
    pub incoming: VecDeque<seq::Step>,
    /// 同期のキーの状態。
    pub keys: input::keys::Keys,
    /// キーボードのフォーカス。
    pub focus: Option<Hwnd>,
    /// 最後に取り出した VK_PACKET の文字 (TranslateMessageA が WM_CHAR にする)。
    pub packet: u16,
    /// 二度押しの判定に使う、最後に取り出したボタンを押したメッセージ。
    pub click: Option<input::Click>,
}

impl Queue {
    /// 空の列。
    ///
    /// # 契約
    /// - 後: 投函も入力も段もフォーカスも無い、`wake` で起こす列 @test(taking_follows_the_windows_order)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(ObjectId) -> Queue)]
    pub fn new(wake: ObjectId) -> Queue {
        Queue {
            posted: VecDeque::new(),
            quit: None,
            wake,
            input: VecDeque::new(),
            incoming: VecDeque::new(),
            keys: input::keys::Keys::default(),
            focus: None,
            packet: 0,
            click: None,
        }
    }
}

/// user32 の状態。
#[derive(Debug, Default)]
pub struct User {
    /// プロセスで題名の欄のアイコンを一度でも尋ねたか、枠を変えたか (最初の一度だけが最後のエラーを 0 にする。Windows 実機
    /// guest/ncactcap.golden・setmenuerr.golden・dragaccept.golden)。
    pub caption_icons_loaded: bool,
    /// 登録したクラス。アトムから。
    pub classes: BTreeMap<u16, Class>,
    /// RegisterWindowMessageA の名前 ([`class_key`] の形) から番号へ。
    pub messages: BTreeMap<Vec<u8>, u16>,
    /// ウィンドウ。
    pub windows: BTreeMap<Hwnd, Window>,
    /// スレッドごとのメッセージの列 (最初に使ったときに作る)。
    pub queues: BTreeMap<ThreadId, Queue>,
    /// タイマ。
    pub timers: Vec<Timer>,
    /// 作成の途中のウィンドウの CreateWindowExA の引数 (WM_CREATE にも同じ CREATESTRUCTA を渡す)。
    pub creating: BTreeMap<Hwnd, [u32; 12]>,
    /// 子を作る前のダイアログのテンプレート (DialogBoxParamA の WM_SETFONT の後で子を作る)。
    pub dialogs: BTreeMap<Hwnd, dialog::template::Template>,
    /// スレッドごとの、持ち主を止めるメッセージを送っている途中のダイアログ (入れ子の順)。
    pub openings: BTreeMap<ThreadId, Vec<dialog::owner::Opening>>,
    /// 画面とポインタとキーボードと活性化。
    pub desktop: input::Desktop,
    /// スレッドごとの、送っている途中のメッセージの列 (入れ子の順)。
    pub sequences: BTreeMap<ThreadId, Vec<seq::Sequence>>,
    /// 渡したウィンドウの DC (GetDC・BeginPaint)。
    pub dcs: paint::Dcs,
    /// GetSystemMetrics と SystemParametersInfoA のプロセスで一度だけ最後のエラーを 0 にする呼び出しの状態。
    pub metrics: frame::MetricsOnce,
    /// キー操作の補助の設定。
    pub access: accesskeys::AccessKeys,
    /// SetWindowPos で移している途中のウィンドウの、移す先の長方形 (WM_GETMINMAXINFO で収め、
    /// WM_NCCALCSIZE の答えで移す)。
    pub placing: BTreeMap<Hwnd, Rect>,
    /// CreateCursor のカーソルと、スレッドごとの今のカーソル。
    pub cursors: cursor::Cursors,
    /// 資源から読んだアクセラレータの表。
    pub accels: accel::Accels,
    /// メニュー。
    pub menus: menu::Menus,
    /// スレッドごとの、途中の EnumWindows (入れ子の順)。
    pub enumerations: BTreeMap<ThreadId, Vec<enumerate::Enumeration>>,
    /// PeekMessageA の「列が空」の印を立てたスレッド ([`peek`])。
    quiet: peek::Quiet,
    next_atom: u16,
    next_hwnd: u32,
    next_thread_timer: u32,
    next_order: u64,
}

/// 次に作るウィンドウのハンドルの覚え `next` (0 は始め) から、渡すハンドルと次の覚え。
///
/// # 契約
/// - 拒む: 32 ビットを超えれば `None`
/// - 後: 0x0001_0002 から 2 ずつで、デスクトップ ([`desktop::DESKTOP`]) は飛ばす。次の覚えは渡すハンドルより大きい @kani(user_desktop_longs)
///
/// 篩型で絞らない: 覚えはどの値でも (足すだけ)
#[flux_rs::sig(fn(u32) -> Option<(u32, u32)>)]
pub(in crate::win) const fn next_window_handle(next: u32) -> Option<(u32, u32)> {
    let hwnd = if next == 0 { FIRST_HWND } else { next };
    let hwnd = if hwnd == desktop::DESKTOP {
        match hwnd.checked_add(2) {
            Some(skipped) => skipped,
            None => return None,
        }
    } else {
        hwnd
    };
    match hwnd.checked_add(2) {
        Some(after) => Some((hwnd, after)),
        None => None,
    }
}

impl User {
    /// 子のウィンドウ `hwnd` の親。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、子でなければ `None`
    /// - 後: 親 @test(sake::guests dxmenu::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn parent_of(&self, hwnd: Hwnd) -> Option<Hwnd> {
        match self.windows.get(&hwnd)?.family {
            Family::Child { parent, .. } => Some(parent),
            Family::Top | Family::Owned { .. } => None,
        }
    }

    /// ウィンドウ `hwnd` の一番上の親 (子でなければ自分)。
    ///
    /// # 契約
    /// - 後: 親を辿った、親の無いウィンドウ @test(sake::guests dxmenu::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn root_of(&self, hwnd: Hwnd) -> Hwnd {
        let mut root = hwnd;
        while let Some(parent) = self.parent_of(root) {
            root = parent;
        }
        root
    }

    /// ウィンドウ `hwnd` を、覚えた移す先の長方形 ([`User::placing`]) の左上へ、子孫と一緒に動かす (大きさは変えない)。
    ///
    /// # 契約
    /// - 拒む: 移す先かウィンドウが無ければ内部の不変条件の違反
    /// - 後: 移す先を忘れ、ウィンドウと子孫の二つの長方形を同じだけ動かした @test(sake::guests dxmenu::the_default_host_matches_windows)
    /// - 変える: self.windows, self.placing
    /// - 失敗: 変えうる self.placing — 移す先を忘れた後でウィンドウが無い
    pub(in crate::win) fn place_tree(&mut self, hwnd: Hwnd) -> Result<(), crate::end::End> {
        let target = self.placing.remove(&hwnd).ok_or(crate::win::state("移す先の長方形が無い"))?;
        let current = self.windows.get(&hwnd).ok_or(crate::win::state("動かすウィンドウが無い"))?.window;
        let (dx, dy) = (target.left.wrapping_sub(current.left), target.top.wrapping_sub(current.top));
        let moved = |rect: Rect| Rect { left: rect.left.wrapping_add(dx), top: rect.top.wrapping_add(dy), right: rect.right.wrapping_add(dx), bottom: rect.bottom.wrapping_add(dy) };
        let mut family = family::descendants(self, hwnd);
        family.push(hwnd);
        for member in family {
            if let Some(window) = self.windows.get_mut(&member) {
                window.window = moved(window.window);
                window.client = moved(window.client);
            }
        }
        Ok(())
    }

    /// 名前とモジュールでクラスを探す。
    ///
    /// # 契約
    /// - 拒む: その名前とモジュールのクラスが無ければ `None`
    /// - 後: そのクラスのアトム @test(the_gui_scenario_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self, &[u8], u32) -> Option<u16>)]
    pub fn find_class(&self, key: &[u8], instance: u32) -> Option<u16> {
        self.classes.values().find(|class| class.key == key && class.instance == instance).map(|class| class.atom)
    }

    /// 次のアトム。尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: 0xFFFE の次は尽きて `None` (0xFFFF は返さない) @test(atoms_and_handles_are_fresh_until_they_run_out)
    /// - 後: 0xC000 から順の、前に返していないアトム @test(atoms_and_handles_are_fresh_until_they_run_out)
    /// - 変える: self.next_atom
    /// - 失敗: 何も変えない @test(atoms_and_handles_are_fresh_until_they_run_out)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<u16>)]
    pub fn take_atom(&mut self) -> Option<u16> {
        let atom = if self.next_atom == 0 { FIRST_ATOM } else { self.next_atom };
        self.next_atom = atom.checked_add(1)?;
        Some(atom)
    }

    /// 次のウィンドウのハンドル。尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: 32 ビットを超えれば尽きて `None`
    /// - 後: 0x0001_0002 から 2 ずつの、前に返していない、デスクトップ ([`desktop::DESKTOP`]) でないハンドル @test(atoms_and_handles_are_fresh_until_they_run_out) @kani(user_desktop_longs)
    /// - 変える: self.next_hwnd
    /// - 失敗: 何も変えない @test(atoms_and_handles_are_fresh_until_they_run_out)
    pub fn take_hwnd(&mut self) -> Option<Hwnd> {
        let (hwnd, next) = next_window_handle(self.next_hwnd)?;
        self.next_hwnd = next;
        Some(Hwnd(hwnd))
    }

    /// 生きている (作成と破棄の途中も含む) ウィンドウ。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウなら `None`
    /// - 後: 生きている (作成と破棄の途中も含む) ウィンドウ @test(the_gui_scenario_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&Window>)]
    pub fn window(&self, hwnd: u32) -> Option<&Window> {
        self.windows.get(&Hwnd(hwnd))
    }

    /// タイマを置く。同じ持ち主・ウィンドウ・番号のタイマがあれば置き換える。スレッドのタイマで
    /// 番号が既存のどれでもなければ、新しい番号を作る。置いた番号を返す。尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: スレッドのタイマの番号が尽きれば `None`
    /// - 後: 周期を 10 ms から 2^31 - 1 ms に収め、同じ持ち主・ウィンドウ・番号のタイマは作った順を保って周期・期限・TIMERPROC を置き換え、他は新しい作った順の番号で新しく置いて (スレッドのタイマは新しい番号で) その番号を返す。期限は `now` から一周期後 @test(taking_follows_the_windows_order)
    /// - 変える: self.next_order, self.next_thread_timer, self.timers
    /// - 失敗: 変えうる self.next_order — 作った順の番号を取った後で尽きる @test(taking_follows_the_windows_order)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId, u32, u32, u32, u32, Instant) -> Option<u32>)]
    pub fn set_timer(&mut self, thread: ThreadId, hwnd: u32, id: u32, millis: u32, proc_addr: u32, now: Instant) -> Option<u32> {
        let millis = millis.clamp(TIMER_MINIMUM, TIMER_MAXIMUM);
        let period = NonZeroU64::new(u64::from(millis).saturating_mul(1_000_000))?;
        let due = Instant::from_nanos(now.nanos().saturating_add(period.get()));
        let existing = self.timers.iter_mut().find(|timer| timer.thread == thread && timer.hwnd == hwnd && timer.id == id && (hwnd != 0 || id != 0));
        if let Some(timer) = existing {
            // 置き直したタイマは列の位置 (作った順) を保つ (Windows 実機の msgq2 の t3)。
            *timer = Timer { period, due, proc_addr, ..*timer };
            return Some(id);
        }
        let order = self.next_order;
        self.next_order = order.saturating_add(1);
        let id = if hwnd == 0 {
            let fresh = if self.next_thread_timer == 0 { FIRST_THREAD_TIMER } else { self.next_thread_timer };
            self.next_thread_timer = fresh.checked_sub(1).filter(|next| *next > 0)?;
            fresh
        } else {
            id
        };
        self.timers.push(Timer { thread, hwnd, id, period, due, proc_addr, order });
        Some(id)
    }

    /// タイマを外す。あったか。
    ///
    /// # 契約
    /// - 後: その持ち主・ウィンドウ・番号のタイマを外し、あったかを返す @test(taking_follows_the_windows_order)
    /// - 変える: self.timers
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId, u32, u32) -> bool)]
    pub fn kill_timer(&mut self, thread: ThreadId, hwnd: u32, id: u32) -> bool {
        let before = self.timers.len();
        self.timers.retain(|timer| !(timer.thread == thread && timer.hwnd == hwnd && timer.id == id));
        self.timers.len() != before
    }

    /// `thread` のタイマのうち `filter` が選ぶもので最も近い期限。
    ///
    /// # 契約
    /// - 拒む: 選び方に合うタイマが無ければ `None`
    /// - 後: そのスレッドの選び方に合うタイマの最も近い期限 @test(taking_follows_the_windows_order)
    #[must_use]
    pub fn next_due(&self, thread: ThreadId, filter: Filter) -> Option<Instant> {
        // 閉包で選ぶ繰り返し (`filter`) は Flux が扱えないので、`for` で比べる。
        let mut next: Option<Instant> = None;
        for timer in &self.timers {
            if timer.thread == thread && filter.accepts(timer.hwnd, WM_TIMER) && next.is_none_or(|next| timer.due < next) {
                next = Some(timer.due);
            }
        }
        next
    }

    /// `thread` の列から、投函したメッセージか WM_QUIT を一つ選ぶ (`remove` なら取り出す)。
    ///
    /// # 契約
    /// - 拒む: 列が無いか、合う投函が無く、投函が残るか WM_QUIT が無ければ `None` で何も変えない
    /// - 後: 選び方に合う最も古い投函、無ければ列に投函が一つも無いときだけ WM_QUIT (選び方に関わらない)。`remove` なら取り出す @test(taking_follows_the_windows_order) @test(sake::guests quitqueue::the_default_host_matches_windows)
    /// - 変える: self.queues
    pub fn take_posted(&mut self, thread: ThreadId, filter: Filter, remove: bool, now: Instant) -> Option<Message> {
        let pt = self.desktop.cursor;
        let queue = self.queues.get_mut(&thread)?;
        if let Some(at) = queue.posted.iter().position(|message| filter.accepts(message.hwnd, message.message)) {
            if remove {
                return queue.posted.remove(at);
            }
            return queue.posted.get(at).copied();
        }
        // WM_QUIT は列に投函が一つも残っていないときだけ出る (選び方に合わない投函が残っても出ない。
        // Windows 実機の guest/quitqueue.golden)。
        if !queue.posted.is_empty() {
            return None;
        }
        let code = queue.quit?;
        if remove {
            queue.quit = None;
        }
        Some(Message { hwnd: 0, message: WM_QUIT, wparam: code, lparam: 0, time: TickCount::at(now), pt })
    }

    /// `thread` の期限を過ぎた `filter` に合うタイマのうち、期限の後の時計の割り込みが最も早く、同じなら最も後に
    /// 作ったものの WM_TIMER (Windows 実機の guest/timerorder.golden)。`remove` なら次の期限へ進める。
    ///
    /// # 契約
    /// - 拒む: 期限を過ぎた合うタイマが無ければ `None` で何も変えない
    /// - 後: 期限を過ぎた合うタイマのうち、期限の後の割り込みが最も早く、同じなら最も後に作ったものの WM_TIMER。`remove` なら期限を進める @test(taking_follows_the_windows_order) @test(sake::guests timerorder::the_default_host_matches_windows)
    /// - 変える: self.timers
    pub fn take_timer(&mut self, thread: ThreadId, filter: Filter, remove: bool, now: Instant) -> Option<Message> {
        let pt = self.desktop.cursor;
        // 閉包で選ぶ繰り返し (`filter`・`min_by_key`) は Flux が扱えないので、`for` で最初のものの位置を探す。
        // 作った順は一つずつ違うので鍵も一つずつ違い、最も小さい鍵のタイマは一つに決まる。
        let mut first: Option<((u64, Reverse<u64>), usize)> = None;
        for (at, timer) in self.timers.iter().enumerate() {
            if timer.thread == thread && timer.due <= now && filter.accepts(timer.hwnd, WM_TIMER) {
                let candidate = ((interrupt_at_or_after(timer.due), Reverse(timer.order)), at);
                first = Some(match first {
                    Some(best) => best.min(candidate),
                    None => candidate,
                });
            }
        }
        let due = self.timers.get_mut(first?.1)?;
        let message = Message { hwnd: due.hwnd, message: WM_TIMER, wparam: due.id, lparam: due.proc_addr, time: TickCount::at(now), pt };
        if remove {
            due.restart(now);
        }
        Some(message)
    }

    /// 入力と描き直しの無い列の取り出し: 投函したメッセージ、WM_QUIT、タイマの順。
    ///
    /// # 契約
    /// - 拒む: 何も無ければ `None` で何も変えない
    /// - 後: 投函、WM_QUIT、タイマの順に一つ選ぶ。`remove` なら取り出すか期限を進める @test(taking_follows_the_windows_order)
    /// - 変える: self.queues, self.timers
    /// - 順序: 投函と WM_QUIT を見てからタイマを見る @test(taking_follows_the_windows_order)
    pub fn take(&mut self, thread: ThreadId, filter: Filter, remove: bool, now: Instant) -> Option<Message> {
        self.take_posted(thread, filter, remove, now).or_else(|| self.take_timer(thread, filter, remove, now))
    }

    /// ウィンドウを忘れる。そのタイマと、列に残ったそのウィンドウ宛てのメッセージも消す。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウなら `None` で何も変えない
    /// - 後: ウィンドウを外して親の子の並びからも外し、そのタイマ、列に残ったそのウィンドウ宛ての投函と入力、フォーカスとクリックの印、DC、デスクトップの印、メニュー (とサブメニュー) とシステムメニューを消し、クラスのウィンドウの数を減らして、外したウィンドウを返す @test(the_gui_scenario_matches_windows)
    /// - 変える: self.classes, self.dcs, self.desktop, self.menus, self.queues, self.timers, self.windows
    pub fn forget(&mut self, hwnd: Hwnd) -> Option<Window> {
        let window = self.windows.remove(&hwnd)?;
        if let Family::Child { parent, .. } = window.family
            && let Some(entry) = self.windows.get_mut(&parent)
        {
            entry.children.retain(|child| *child != hwnd);
        }
        self.timers.retain(|timer| timer.hwnd != hwnd.0);
        for queue in self.queues.values_mut() {
            queue.posted.retain(|message| message.hwnd != hwnd.0);
            queue.input.retain(|queued| queued.message.hwnd != hwnd.0);
            if queue.focus == Some(hwnd) {
                queue.focus = None;
            }
            if queue.click.is_some_and(|click| click.hwnd == hwnd) {
                queue.click = None;
            }
        }
        self.desktop.forget(hwnd);
        self.dcs.retain(|_, dc| dc.hwnd != hwnd);
        if let Some(menu) = &window.menu {
            self.menus.destroy(menu.handle);
        }
        if let Some(menu) = window.system_menu {
            self.menus.destroy(menu);
        }
        if let Some(class) = self.classes.get_mut(&window.atom) {
            class.windows = class.windows.saturating_sub(1);
        }
        Some(window)
    }

    /// スレッドが終わった。そのウィンドウ (メッセージは送らない) とタイマを消し、列を返す
    /// (資源は呼び出し側が手放す)。
    ///
    /// # 契約
    /// - 拒む: そのスレッドの列が無ければ `None` (ウィンドウとタイマは消す)
    /// - 後: そのスレッドのウィンドウを (メッセージを送らずに) 忘れ、タイマを消し、列と忘れたウィンドウのプロパティを外して返す @test(the_gui_scenario_matches_windows)
    /// - 変える: self.classes, self.creating, self.dialogs, self.dcs, self.desktop, self.menus, self.openings, self.queues, self.timers, self.windows
    /// - 失敗: 変えうる self.classes, self.creating, self.dialogs, self.dcs, self.desktop, self.menus, self.openings, self.timers, self.windows — 列が無くてもウィンドウとタイマは消す @test(the_gui_scenario_matches_windows)
    pub fn thread_exited(&mut self, thread: ThreadId) -> (Option<Queue>, Vec<atoms::Prop>) {
        // 閉包で選ぶ繰り返し (`filter`) は Flux が扱えないので、`for` で集める。
        let mut owned: Vec<Hwnd> = Vec::new();
        for (hwnd, window) in &self.windows {
            if window.thread == thread {
                owned.push(*hwnd);
            }
        }
        let mut props = Vec::new();
        for hwnd in owned {
            self.creating.remove(&hwnd);
            self.dialogs.remove(&hwnd);
            if let Some(window) = self.forget(hwnd) {
                props.extend(window.props);
            }
        }
        self.openings.remove(&thread);
        self.timers.retain(|timer| timer.thread != thread);
        (self.queues.remove(&thread), props)
    }
}

impl crate::win::ctx::DllState for User {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.user32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.user32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::User32`] の [`crate::win::api::Dll::tables`])。win/user32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 33] = [
    &accel::APIS,
    &api::APIS,
    &atoms::APIS,
    &bytemap::APIS,
    &charprev::APIS,
    &dialog::APIS,
    &dialog::items::APIS,
    &family::APIS,
    &cursor::APIS,
    &desktop::APIS,
    &display::APIS,
    &enumerate::APIS,
    &frame::APIS,
    &icons::APIS,
    &input::buttons::APIS,
    &input::capture::APIS,
    &input::keyboard::APIS,
    &input::track::APIS,
    &menu::APIS,
    &menu::insert::APIS,
    &menu::rect::APIS,
    &menu::set::APIS,
    &menu::state::APIS,
    &menu::system::APIS,
    &monitors::APIS,
    &place::APIS,
    &printf::APIS,
    &rects::APIS,
    &resource::APIS,
    &bitmap::APIS,
    &spi::APIS,
    &syscolor::APIS,
    &wintext::APIS,
];

impl crate::win::ctx::SetsLastError for User {}
