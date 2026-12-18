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
pub mod api;
mod class;
mod defproc;
mod needs;
pub mod frame;
pub mod input;
mod layout;
pub mod msg;
pub mod rects;
pub mod paint;
pub(crate) mod place;
pub(crate) mod display;
pub(crate) mod cursor;
pub(crate) mod icons;
pub(crate) mod rescursor;
pub(crate) mod accel;
pub(crate) mod menu;
pub(crate) mod spi;
pub(crate) mod monitors;
pub(crate) mod atoms;
pub(crate) mod enumerate;
pub(crate) mod wintext;
pub(crate) mod syscolor;
pub mod retrieve;
pub mod seq;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod geometry_tests;
pub(super) mod resource;
pub(super) mod bytemap;

use std::collections::{BTreeMap, VecDeque};
use std::num::NonZeroU64;

use kome::{Instant, ObjectId, ThreadId};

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

/// 時刻をミリ秒 (32 ビットで回る) にする。MSG の time と TIMERPROC の引数。
///
/// # 契約
/// - 前: なし
/// - 後: 時刻のミリ秒 (切り捨て) の下位 32 ビット @test(milliseconds_wrap_at_32_bits)
#[must_use]
pub fn millis(now: Instant) -> u32 {
    let [b0, b1, b2, b3, ..] = (now.nanos() / 1_000_000).to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// 画面の座標の点。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    /// 横。
    pub x: i32,
    /// 縦。
    pub y: i32,
}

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
    /// 投函した時刻 (ミリ秒)。
    pub time: u32,
    /// 投函したときのカーソルの位置 (画面の座標)。
    pub pt: Point,
}

impl Message {
    /// ゲストの MSG の大きさ (7 語)。
    pub const LEN: usize = 28;

    /// ゲストの MSG の形 (hwnd・message・wParam・lParam・time・pt.x・pt.y の 7 語)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: hwnd・message・wParam・lParam・time・pt.x・pt.y の 7 語を小さい端で並べた 28 バイト @test(messages_round_trip_their_bytes)
    #[must_use]
    pub fn to_bytes(self) -> [u8; Message::LEN] {
        let mut out = [0u8; Message::LEN];
        let words = [self.hwnd, self.message, self.wparam, self.lparam, self.time, self.pt.x.cast_unsigned(), self.pt.y.cast_unsigned()];
        for (slot, value) in out.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
        out
    }

    /// ゲストの MSG を読む ([`Message::to_bytes`] の逆)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: [`Message::to_bytes`] の逆 @test(messages_round_trip_their_bytes)
    #[must_use]
    pub fn from_bytes(bytes: &[u8; Message::LEN]) -> Message {
        let mut words = [0u32; 7];
        for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*chunk);
        }
        let [hwnd, message, wparam, lparam, time, x, y] = words;
        Message { hwnd, message, wparam, lparam, time, pt: Point { x: x.cast_signed(), y: y.cast_signed() } }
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
    /// - 前: なし
    /// - 後: `first` と `last` が両方 0 なら全ての番号、他は指定した両端の順を保つ @test(exhaustive_message_ranges)
    #[must_use]
    pub const fn new(target: Target, first: u32, last: u32) -> Filter {
        Filter { target, range: if first == 0 && last == 0 { None } else { Some((first, last)) } }
    }

    /// `hwnd` 宛ての `message` を選ぶか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 宛先と番号の範囲の両方に合うか。上限 0 は下限以上。逆順は閉区間の外側、順方向は閉区間の内側 @test(exhaustive_message_ranges)
    #[must_use]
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
    /// SetClassLongA (GCL_HICON) でアイコンを替えたか (実機の GetClassInfoA はその後に別のハンドルを書く)。
    pub icon_replaced: bool,
    /// 背景のブラシ。
    pub background: u32,
    /// クラスのカーソル (hCursor)。
    pub cursor: u32,
    /// このクラスの生きているウィンドウの数。
    pub windows: u32,
}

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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    /// 左。
    pub left: i32,
    /// 上。
    pub top: i32,
    /// 右。
    pub right: i32,
    /// 下。
    pub bottom: i32,
}

impl Rect {
    /// # 契約
    /// - 前: なし
    /// - 後: 点が長方形の中か。左と上の辺を含み、右と下は含まない @test(exhaustive_rect_geometry)
    const fn contains(self, pt: Point) -> bool {
        self.left <= pt.x && pt.x < self.right && self.top <= pt.y && pt.y < self.bottom
    }

    /// # 契約
    /// - 前: なし
    /// - 後: クライアントの左上を足して画面の座標を返す。32 ビットで回る @test(exhaustive_client_coordinates)
    const fn to_screen(self, pt: Point) -> Point {
        Point { x: pt.x.wrapping_add(self.left), y: pt.y.wrapping_add(self.top) }
    }

    /// # 契約
    /// - 前: なし
    /// - 後: クライアントの左上を引いてクライアントの座標を返す。32 ビットで回る @test(exhaustive_client_coordinates)
    const fn to_client(self, pt: Point) -> Point {
        Point { x: pt.x.wrapping_sub(self.left), y: pt.y.wrapping_sub(self.top) }
    }

    /// RECT の 16 バイト。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: left・top・right・bottom を小さい端で並べた 16 バイト @test(rectangles_round_trip_and_never_have_a_negative_size)
    #[must_use]
    pub fn bytes(self) -> [u8; 16] {
        let mut out = [0u8; 16];
        for (slot, value) in out.as_chunks_mut::<4>().0.iter_mut().zip([self.left, self.top, self.right, self.bottom]) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
        out
    }

    /// RECT の 16 バイトから。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: [`Rect::bytes`] の逆 @test(rectangles_round_trip_and_never_have_a_negative_size)
    #[must_use]
    pub fn from_bytes(bytes: [u8; 16]) -> Rect {
        let word = |at: usize| -> i32 {
            let mut four = [0u8; 4];
            if let Some(part) = bytes.get(at..at.saturating_add(4)) {
                four.copy_from_slice(part);
            }
            i32::from_le_bytes(four)
        };
        Rect { left: word(0), top: word(4), right: word(8), bottom: word(12) }
    }

    /// 幅と高さ (負なら 0)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 幅と高さ (負なら 0、u32 に収まらなければ 0) @test(rectangles_round_trip_and_never_have_a_negative_size)
    #[must_use]
    pub fn size(self) -> (u32, u32) {
        let span = |from: i32, to: i32| u32::try_from(i64::from(to).saturating_sub(i64::from(from))).unwrap_or(0);
        (span(self.left, self.right), span(self.top, self.bottom))
    }
}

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
    /// プロパティ (SetPropA)。
    pub props: Vec<atoms::Prop>,
    /// 作成に渡したメニューと、並べた最上段の項目。
    pub menu: Option<menu::WindowMenu>,
    /// WM_SETICON の ICON_BIG のアイコン (無ければ 0)。
    pub big_icon: u32,
    /// GetSystemMenu で作ったシステムメニュー。
    pub system_menu: Option<u32>,
    /// 枠を変えた (SetMenu・DrawMenuBar) ことがあるか (Windows 実機 guest/menuicon.golden: ウィンドウで最初に枠を変えると
    /// 最後に WM_GETICON を ICON_SMALL2・ICON_SMALL・ICON_BIG の順に送る)。
    pub frame_changed: bool,
}

impl Window {
    /// クライアントの面の並び (32 ビット、上から下への行)。大きさが 0 なら `None`。
    ///
    /// # 契約
    /// - 前: なし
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
    /// 作った順 (期限が同じなら先に作ったものから)。
    pub order: u64,
}

impl Timer {
    /// 期限を、`now` より後になるまで周期の倍数だけ進める。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
    /// - 後: 投函も入力も段もフォーカスも無い、`wake` で起こす列 @test(taking_follows_the_windows_order)
    #[must_use]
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
    /// 画面とポインタとキーボードと活性化。
    pub desktop: input::Desktop,
    /// スレッドごとの、送っている途中のメッセージの列 (入れ子の順)。
    pub sequences: BTreeMap<ThreadId, Vec<seq::Sequence>>,
    /// 渡したウィンドウの DC (GetDC・BeginPaint)。
    pub dcs: paint::Dcs,
    /// GetSystemMetrics と SystemParametersInfoA のプロセスで一度だけ最後のエラーを 0 にする呼び出しの状態。
    pub metrics: frame::MetricsOnce,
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
    next_atom: u16,
    next_hwnd: u32,
    next_thread_timer: u32,
    next_order: u64,
}

/// クラスの名前を比べるための形 (ASCII の大文字)。
///
/// # 契約
/// - 前: なし
/// - 後: ASCII の大文字にした名前 (冪等) @test(class_names_compare_in_ascii_upper_case)
#[must_use]
pub fn class_key(name: &[u8]) -> Vec<u8> {
    name.to_ascii_uppercase()
}

impl User {
    /// 名前とモジュールでクラスを探す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: その名前とモジュールのクラスが無ければ `None`
    /// - 後: そのクラスのアトム @test(the_gui_scenario_matches_windows)
    #[must_use]
    pub fn find_class(&self, key: &[u8], instance: u32) -> Option<u16> {
        self.classes.values().find(|class| class.key == key && class.instance == instance).map(|class| class.atom)
    }

    /// 次のアトム。尽きたら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 0xFFFE の次は尽きて `None` (0xFFFF は返さない) @test(atoms_and_handles_are_fresh_until_they_run_out)
    /// - 後: 0xC000 から順の、前に返していないアトム @test(atoms_and_handles_are_fresh_until_they_run_out)
    /// - 変える: self.next_atom
    /// - 失敗: 何も変えない @test(atoms_and_handles_are_fresh_until_they_run_out)
    pub fn take_atom(&mut self) -> Option<u16> {
        let atom = if self.next_atom == 0 { FIRST_ATOM } else { self.next_atom };
        self.next_atom = atom.checked_add(1)?;
        Some(atom)
    }

    /// 次のウィンドウのハンドル。尽きたら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 32 ビットを超えれば尽きて `None`
    /// - 後: 0x0001_0002 から 2 ずつの、前に返していないハンドル @test(atoms_and_handles_are_fresh_until_they_run_out)
    /// - 変える: self.next_hwnd
    /// - 失敗: 何も変えない @test(atoms_and_handles_are_fresh_until_they_run_out)
    pub fn take_hwnd(&mut self) -> Option<Hwnd> {
        let hwnd = if self.next_hwnd == 0 { FIRST_HWND } else { self.next_hwnd };
        self.next_hwnd = hwnd.checked_add(2)?;
        Some(Hwnd(hwnd))
    }

    /// 生きている (作成と破棄の途中も含む) ウィンドウ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 無いウィンドウなら `None`
    /// - 後: 生きている (作成と破棄の途中も含む) ウィンドウ @test(the_gui_scenario_matches_windows)
    #[must_use]
    pub fn window(&self, hwnd: u32) -> Option<&Window> {
        self.windows.get(&Hwnd(hwnd))
    }

    /// タイマを置く。同じ持ち主・ウィンドウ・番号のタイマがあれば置き換える。スレッドのタイマで
    /// 番号が既存のどれでもなければ、新しい番号を作る。置いた番号を返す。尽きたら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: スレッドのタイマの番号が尽きれば `None`
    /// - 後: 周期を 10 ms から 2^31 - 1 ms に収め、同じ持ち主・ウィンドウ・番号のタイマは置き換え、他は新しく置いて (スレッドのタイマは新しい番号で) その番号を返す。期限は `now` から一周期後 @test(taking_follows_the_windows_order)
    /// - 変える: self.next_order, self.next_thread_timer, self.timers
    /// - 失敗: 変えうる self.next_order — 作った順の番号を取った後で尽きる @test(taking_follows_the_windows_order)
    pub fn set_timer(&mut self, thread: ThreadId, hwnd: u32, id: u32, millis: u32, proc_addr: u32, now: Instant) -> Option<u32> {
        let millis = millis.clamp(TIMER_MINIMUM, TIMER_MAXIMUM);
        let period = NonZeroU64::new(u64::from(millis).saturating_mul(1_000_000))?;
        let due = Instant::from_nanos(now.nanos().saturating_add(period.get()));
        let order = self.next_order;
        self.next_order = order.saturating_add(1);
        let existing = self.timers.iter_mut().find(|timer| timer.thread == thread && timer.hwnd == hwnd && timer.id == id && (hwnd != 0 || id != 0));
        if let Some(timer) = existing {
            *timer = Timer { thread, hwnd, id, period, due, proc_addr, order };
            return Some(id);
        }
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
    /// - 前: なし
    /// - 後: その持ち主・ウィンドウ・番号のタイマを外し、あったかを返す @test(taking_follows_the_windows_order)
    /// - 変える: self.timers
    pub fn kill_timer(&mut self, thread: ThreadId, hwnd: u32, id: u32) -> bool {
        let before = self.timers.len();
        self.timers.retain(|timer| !(timer.thread == thread && timer.hwnd == hwnd && timer.id == id));
        self.timers.len() != before
    }

    /// `thread` のタイマのうち `filter` が選ぶもので最も近い期限。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
    /// - 拒む: 列が無いか、合う投函も WM_QUIT も無ければ `None` で何も変えない
    /// - 後: 選び方に合う最も古い投函、無ければ WM_QUIT (選び方に関わらない)。`remove` なら取り出す @test(taking_follows_the_windows_order)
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
        let code = queue.quit?;
        if remove {
            queue.quit = None;
        }
        Some(Message { hwnd: 0, message: WM_QUIT, wparam: code, lparam: 0, time: millis(now), pt })
    }

    /// `thread` の期限を過ぎたタイマのうち、最も早く (同じなら先に作った) `filter` に合うものの
    /// WM_TIMER。`remove` なら次の期限へ進める。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 期限を過ぎた合うタイマが無ければ `None` で何も変えない
    /// - 後: 期限を過ぎた合うタイマのうち最も早い (同じなら先に作った) ものの WM_TIMER。`remove` なら期限を進める @test(taking_follows_the_windows_order)
    /// - 変える: self.timers
    pub fn take_timer(&mut self, thread: ThreadId, filter: Filter, remove: bool, now: Instant) -> Option<Message> {
        let pt = self.desktop.cursor;
        // 閉包で選ぶ繰り返し (`filter`・`min_by_key`) は Flux が扱えないので、`for` で最も早いものの位置を探す。
        let mut earliest: Option<(usize, (Instant, u64))> = None;
        for (at, timer) in self.timers.iter().enumerate() {
            let key = (timer.due, timer.order);
            if timer.thread == thread && timer.due <= now && filter.accepts(timer.hwnd, WM_TIMER) && earliest.is_none_or(|(_, best)| key < best) {
                earliest = Some((at, key));
            }
        }
        let due = self.timers.get_mut(earliest?.0)?;
        let message = Message { hwnd: due.hwnd, message: WM_TIMER, wparam: due.id, lparam: due.proc_addr, time: millis(now), pt };
        if remove {
            due.restart(now);
        }
        Some(message)
    }

    /// 入力と描き直しの無い列の取り出し: 投函したメッセージ、WM_QUIT、タイマの順。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
    /// - 拒む: 無いウィンドウなら `None` で何も変えない
    /// - 後: ウィンドウを外し、そのタイマ、列に残ったそのウィンドウ宛ての投函と入力、フォーカスとクリックの印、DC、デスクトップの印、メニュー (とサブメニュー) とシステムメニューを消し、クラスのウィンドウの数を減らして、外したウィンドウを返す @test(the_gui_scenario_matches_windows)
    /// - 変える: self.classes, self.dcs, self.desktop, self.menus, self.queues, self.timers, self.windows
    pub fn forget(&mut self, hwnd: Hwnd) -> Option<Window> {
        let window = self.windows.remove(&hwnd)?;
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
    /// - 前: なし
    /// - 拒む: そのスレッドの列が無ければ `None` (ウィンドウとタイマは消す)
    /// - 後: そのスレッドのウィンドウを (メッセージを送らずに) 忘れ、タイマを消し、列と忘れたウィンドウのプロパティを外して返す @test(the_gui_scenario_matches_windows)
    /// - 変える: self.classes, self.creating, self.dcs, self.desktop, self.menus, self.queues, self.timers, self.windows
    /// - 失敗: 変えうる self.classes, self.creating, self.dcs, self.desktop, self.menus, self.timers, self.windows — 列が無くてもウィンドウとタイマは消す @test(the_gui_scenario_matches_windows)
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
            if let Some(window) = self.forget(hwnd) {
                props.extend(window.props);
            }
        }
        self.timers.retain(|timer| timer.thread != thread);
        (self.queues.remove(&thread), props)
    }
}

impl crate::win::ctx::Dll for User {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.user32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.user32
    }
}
