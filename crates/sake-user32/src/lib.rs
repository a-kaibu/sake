//! ウィンドウとメッセージ (user32): ウィンドウクラス、ウィンドウ、スレッドごとのメッセージの列、
//! タイマ、入力 ([`input`]、[`keys`])、活性化とフォーカス ([`seq`])。
//!
//! ここはゲストのメモリにも実行器にも触れない状態と規則だけを持つ。関数の処理は [`api`] と
//! [`msg`]、ゲストの手続きの呼び出し (再入) は [`sake::win::callback`] が持つ。
//!
//! メッセージを取り出すときは、先に他から送られた処理 (活性化の変化) を手続きへ渡し、それから
//! 投函したメッセージ、WM_QUIT、入力のメッセージ、描き直しの WM_PAINT、期限を過ぎたタイマの順に
//! 選ぶ (同じ順のうちでは古いものから)。タイマの WM_TIMER は列に積まず、取り出す
//! ときに作る。期限を何周期過ぎても一つだけ作り、取り出したら次の期限を周期の倍数だけ先へ
//! 進める。

/// user32 の関数の表の一行 ([`sake::win::api::api`])。処理の前に、プロセスで一度だけの準備の観測を、その行の [`frame::FirstUse`] で進める。
/// 四つ目に書かなければ、測っていない関数 ([`frame::FirstUse::UNMEASURED`])。
macro_rules! row {
    ($dll:ident, $name:literal, portable $handler:expr $(, loads $deed:ident)?) => {
        row!($dll, $name, portable $handler, $crate::frame::FirstUse::UNMEASURED $(, loads $deed)?)
    };
    ($dll:ident, $name:literal, portable $handler:expr, $first:expr $(, loads $deed:ident)?) => {
        ::sake::win::api::Api {
            module: ::sake::win::api::Dll::$dll,
            name: $name,
            args: ::sake::win::portable::args_of(&$handler),
            call: ::sake::win::api::Handler(|loans, win, env, call| {
                $crate::saw(loans, win, $first)?;
                ::sake::win::portable::dispatch($handler, loans, (win, env), call)
            }),
            deeds: ::sake::win::companions::deeds!($($deed)?),
            widths: ::sake::win::api::Widths::Both,
            classes: ::sake::win::portable::classes_of(&$handler),
        }
    };
    ($dll:ident, $name:literal, wide $handler:expr) => {
        ::sake::win::api::Api { widths: ::sake::win::api::Widths::Wide, ..row!($dll, $name, portable $handler) }
    };
    ($dll:ident, $name:literal, $handler:expr $(, loads $deed:ident)?) => {
        row!($dll, $name, $handler, $crate::frame::FirstUse::UNMEASURED $(, loads $deed)?)
    };
    ($dll:ident, $name:literal, $handler:expr, $first:expr $(, loads $deed:ident)?) => {
        ::sake::win::api::Api {
            module: ::sake::win::api::Dll::$dll,
            name: $name,
            args: ::sake::win::ctx::args_of(&$handler),
            call: ::sake::win::api::Handler(|loans, win, env, call| {
                $crate::saw(loans, win, $first)?;
                ::sake::win::ctx::dispatch($handler, loans, (win, env), call)
            }),
            deeds: ::sake::win::companions::deeds!($($deed)?),
            widths: ::sake::win::api::Widths::Narrow,
            classes: ::std::vec::Vec::new,
        }
    };
}

#[cfg(flux)]
extern crate flux_core;

pub mod cases;
mod accesskeys;
mod iconic;
mod across;
pub mod api;
mod class;
mod dpi;
mod classlong;
mod defproc;
pub(crate) mod defer;
pub mod desk;
mod needs;
pub mod frame;
pub mod input;
mod longs;
pub mod msg;
mod msgw;
pub(crate) mod peek;
pub mod rects;
mod scene;
pub mod paint;
pub mod place;
mod reshape;
mod frompoint;
mod grow;
pub mod display;
pub mod picture;
pub mod desktop;
pub mod cursor;
pub(crate) mod curfile;
mod setcursor;
pub mod iconinfo;
mod iconmake;
pub mod icons;
pub mod host;
pub mod ime;
pub mod imewnd;
pub(crate) mod rescursor;
pub(crate) mod bitmap;
pub(crate) mod accel;
pub(crate) mod hit;
pub(crate) mod menu;
pub mod scroll;
mod shift;
mod edge;
pub(crate) mod spi;
pub mod monitors;
pub(crate) mod station;
pub(crate) mod atoms;
pub(crate) mod enumerate;
mod ancestry;
mod childpoint;
mod hook;
mod hung;
pub mod hotkey;
mod reparent;
pub mod threadinfo;
mod wininfo;
mod words;
pub(crate) mod wintext;
pub mod syscolor;
mod syscommand;
pub(crate) mod text;
mod then;
pub use then::{LEAF, next_shape};
pub(crate) mod printf;
pub(crate) mod props;
pub mod retrieve;
pub mod seq;
mod timers;
pub use sake_user32_core::timers::{Setting, TIMER_MAXIMUM, TIMER_MINIMUM, Timer};
mod queue;
mod msgstate;
pub(crate) mod msgbox;
pub(crate) mod msgwait;
pub mod waited;
pub(crate) mod filter;
pub(crate) mod ghosting;
mod shown;
pub(crate) mod shutdown;
pub use self::queue::{Queue, Queues};
pub(crate) mod sent;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod geometry_tests;
pub(crate) mod resource;
pub(crate) mod bytemap;
mod notices;
mod rawinput;
mod touch;
pub(crate) mod charstep;
pub(crate) mod chartype;
pub(crate) mod inherited;
pub(crate) mod drawtext;
pub(crate) mod sysclass;
pub mod caption;
pub(crate) mod dialog;
pub(crate) mod control;
pub(crate) mod family;
mod create;
mod destroy;
mod exposure;
mod moving;
pub(crate) mod clipboard;
pub mod screen;
pub mod child;
mod form;
mod group;
pub(crate) mod border;
pub(crate) mod caret;
mod seat;
mod usage;
mod message;
mod postable;
mod richedit;
pub mod derived;
pub(crate) mod page;
mod stacking;
mod uncover;
mod validate;
pub mod update;
pub use self::class::class_key;
pub use self::message::{Filter, Message, Target, TickCount};
pub use sake_user32_core::changes::MessageRange;
pub use sake::win::encoding::Encoding;

use sake_gdi32::windowed::WindowSurfaces;
use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::{Instant, ThreadId};

use sake::text::Wide;
use sake::win::args::Hwnd;
use self::desk::Desk;

/// WM_QUIT。
pub const WM_QUIT: u32 = 0x0012;
/// WM_TIMER。
pub const WM_TIMER: u32 = 0x0113;
/// 最初のクラスのアトム。
const FIRST_ATOM: u16 = 0xC000;

/// 画面の座標の点。
pub type Point = sake::win::geom::Point<i32>;

/// ウィンドウクラス。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Class {
    /// 手続きへ渡す文字種。
    #[save(1)]
    pub encoding: Encoding,
    /// 名前 (大文字にした ASCII で比べる)。
    #[save(2)]
    pub key: Box<[u8]>,
    /// 登録した綴りの名前 (GetClassNameA が返す)。
    #[save(3)]
    pub name: Vec<u8>,
    /// アトム。
    #[save(4)]
    pub atom: u16,
    /// 登録したモジュール。
    #[save(5)]
    pub instance: u32,
    /// ウィンドウの手続き。
    #[save(6)]
    pub proc_addr: u32,
    /// CS_* の様式。
    #[save(7)]
    pub style: u32,
    /// ウィンドウごとの追加のバイト数。
    #[save(8)]
    pub window_extra: u32,
    /// クラスのアイコン (hIcon・hIconSm)。
    #[save(9)]
    pub icons: class::icon::ClassIcons,
    /// 背景のブラシ。
    #[save(10)]
    pub background: u32,
    /// クラスのカーソル (hCursor)。
    #[save(11)]
    pub cursor: u32,
    /// クラスのメニューの資源の名前 (lpszMenuName。番号か大文字にした名前)。メニューを渡さずに作るウィンドウは、
    /// クラスのモジュールのこの資源のメニューを持つ (guest/classmenu.golden)。
    #[save(12)]
    pub menu_name: Option<rescursor::MenuName>,
    /// このクラスのウィンドウの数と、一度でも作ったか。
    #[save(13)]
    pub windows: usage::Usage,
}

pub use self::family::{Family, Role};
pub use self::destroy::{Destruction, Life};
pub use self::input::pointer::{Moves, Travel};

pub use self::border::Border;
/// 長方形 (left, top, right, bottom)。
pub type Rect = sake::win::geom::Rect<i32>;

/// 一つのウィンドウ。表 ([`User::windows`]) に一つだけある (Clone を実装しない。読むときは借りる)。
#[derive(Debug, PartialEq, Eq, Save)]
#[save(retired(13, 17, 18))]
pub struct Window {
    /// クラスのアトム。
    #[save(1)]
    pub atom: u16,
    /// 作ったスレッド (メッセージの列の持ち主)。
    #[save(2)]
    pub thread: ThreadId,
    /// ウィンドウの手続き。
    #[save(3)]
    pub proc_addr: u32,
    /// WS_* の様式。
    #[save(4)]
    pub style: u32,
    /// WS_EX_* の様式。
    #[save(5)]
    pub ex_style: u32,
    /// 作成に渡したモジュール。
    #[save(6)]
    pub instance: u32,
    /// 画面の座標のウィンドウの長方形。
    #[save(7)]
    pub window: Rect,
    /// クライアントの場所と、見えるか。
    #[save(8)]
    seat: seat::Seat,
    /// 題名。Windows と同じに UTF-16 で持ち、A 版の関数と手続きは既定の ANSI コードページで変える。
    #[save(9)]
    pub text: Wide,
    /// GWL_USERDATA。
    #[save(10)]
    pub user_data: u32,
    /// クラスが決めた追加のバイト (長さは作ってから変わらない)。
    #[save(11)]
    pub extra: Box<[u8]>,
    /// 寿命の段階。
    #[save(12)]
    pub life: Life,
    /// 更新の領域 (クライアントの座標)。空でなければ WM_PAINT を作る。
    #[save(14)]
    pub update: update::Update,
    /// 次の BeginPaint が WM_ERASEBKGND を送るか (InvalidateRect の bErase、見せたとき)。
    #[save(15)]
    pub erase: bool,
    /// 最後の WM_ERASEBKGND が 0 を返したか (BeginPaint の fErase。消せば外れる)。
    #[save(16)]
    pub unerased: bool,
    /// WM_SIZE と WM_MOVE をまだ送っていないか (Windows 実機: 重なるウィンドウは作成で送らず、
    /// 見せるときに送る)。
    #[save(19)]
    pub size_pending: bool,
    /// 枠の用意の段階。
    #[save(20)]
    pub border: Border,
    /// 最後に入力の焦点を得たとき見えていて、入力文脈の状態の窓を開いたか (開いていなければ、WM_IME_SETCONTEXT の既定の処理は
    /// 得たときも失ったときも知らせない。ウィンドウが自分で処理して既定の処理に渡さなくても開く、guest/input.golden)。
    #[save(21)]
    pub ime_status_open: bool,
    /// WM_ACTIVATE (WA_INACTIVE) が届いた回数。前面に結び付いた資源 (DirectInput の DISCL_FOREGROUND の取得) は、覚えた数と
    /// 比べて前面を失ったことを知る。Windows 実機 guest/dinputfg.golden: 前面が別のスレッドのウィンドウへ移っても、この
    /// メッセージが届くまでは失わない。
    #[save(22)]
    pub deactivations: u32,
    /// 最後に WM_ACTIVATE (WA_INACTIVE) が届いたときのマウスの動きの合計。失った DirectInput の取得の絶対の軸は、
    /// ここまでの動きを数える。
    #[save(33, absent = Moves::default())]
    pub left: Moves,
    /// フォーカスの点線と下線を隠すか (WM_QUERYUISTATE の UISF_HIDEFOCUS | UISF_HIDEACCEL)。
    #[save(23)]
    pub cues_hidden: bool,
    /// 終了を止める理由を持つか (ShutdownBlockReasonCreate)。
    #[save(24)]
    pub shutdown_reason: bool,
    /// プロパティ (SetPropA)。
    #[save(25)]
    pub props: Vec<props::Prop>,
    /// 作成に渡したメニューと、並べた最上段の項目。
    #[save(26)]
    pub menu: Option<menu::WindowMenu>,
    /// WM_SETICON で替えたアイコンと、題名の欄のために尋ねたか。
    #[save(27)]
    pub icons: caption::Icons,
    /// GetSystemMenu で作ったシステムメニュー。
    #[save(28)]
    pub system_menu: Option<core::num::NonZeroU32>,
    /// スクロールバーの範囲の覚え。
    /// 範囲をまだ置いていなければ `None` (ほとんどのウィンドウは持たないので、ウィンドウの大きさを増やさないよう別に置く)。
    #[save(29)]
    pub scroll: Option<Box<scroll::Scroll>>,
    /// 家族の中の位置 (親と子の番号)。
    #[save(30)]
    pub family: Family,
    /// 子 (Z 順の上から。GetWindow の GW_CHILD・GW_HWNDNEXT の順)。
    #[save(31)]
    pub children: Vec<Hwnd>,
    /// 手続きの持ち主。
    #[save(32)]
    pub role: Role,
}

// どのウィンドウもこの大きさを持ち、ウィンドウの表の節は十一個分をまとめて取るので、欄を足して大きくすると、ウィンドウを作る全ての実行の
// 確保が増える (bench の alloc_bytes)。足す欄は詰め物に収めるか、持つウィンドウが少なければ [`User`] の表に置く。
#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<Window>() <= 344, "Window が大きくなった (ウィンドウを作る実行の確保が増える)");

impl Window {
    /// 題名の欄があり、親もメニューの行も無い、重なるウィンドウか。
    ///
    /// # 契約
    /// - 後: 様式に WS_CAPTION の両方のビットがあって WS_POPUP と WS_CHILD が無く、メニューも無ければ真 @test(sake::guests unitywin::the_default_host_matches_windows)
    pub(crate) const fn plainly_captioned(&self) -> bool {
        frame::captioned(self.style) && self.style & (frame::WS_POPUP | family::WS_CHILD) == 0 && self.menu.is_none()
    }
}


/// user32 の状態のうち、Windows でプロセスごとのもの。プロセスを切り替えるときに [`Desk`] がまとめて入れ替える。
#[derive(Debug, Default, Save)]
#[save(retired(10))]
pub struct Local {
    /// プロセスで題名の欄のアイコンを一度でも尋ねたか、枠を変えたか (最初の一度だけが最後のエラーを 0 にする。Windows 実機
    /// guest/ncactcap.golden・setmenuerr.golden・dragaccept.golden)。
    #[save(1)]
    pub caption_icons_loaded: bool,
    /// プロセスでメニューの行の項目を一度でも計ったか (最初の一度だけが最後のエラーを 0 にする。Windows 実機 guest/formmenu.golden の
    /// setmenu.one)。
    #[save(2)]
    pub menu_item_measured: bool,
    /// プロセスで、作成の中で子を持ったウィンドウを一度でも作り終えたか (最初の一度だけが最後のエラーを 0 にする。Windows 実機
    /// guest/createend.golden)。
    #[save(3)]
    pub parent_created: bool,
    /// SetWindowPos で活性にして IME のウィンドウを持ち、まだそれを自分のすぐ前へ並べていないウィンドウ。次に Z 順を渡す
    /// SetWindowPos か ShowWindow が並べ、その一度だけ Z 順が変わる (Windows 実機 guest/drawbar.golden の show・swpfirst.golden)。
    #[save(4)]
    pub unsorted: Option<Hwnd>,
    /// 登録したクラス (システムのクラスも、手続きの入口がプロセスの境界にあるのでプロセスごと)。アトムから
    /// (guest/childclass.golden)。
    #[save(5)]
    pub classes: BTreeMap<u16, Class>,
    /// クラスの追加のバイト (cbClsExtra)。アトムから。0 バイトのクラスは無い。
    #[save(6)]
    pub class_bytes: BTreeMap<u16, class::ClassExtra>,
    /// GetSystemMetrics と SystemParametersInfoA のプロセスで一度だけ最後のエラーを 0 にする呼び出しの状態。
    #[save(7)]
    pub metrics: frame::MetricsOnce,
    /// Common-Controls 6 のクラスを GetClassInfoA で問うた覚え (guest/clsinit.golden)。
    #[save(8)]
    pub class_queries: derived::Queries,
    /// RICHEDIT が SF_RTF の文書を一度でも読もうとしたか (最初の一度だけが最後のエラーを 0 にする。guest/richview.golden)。
    #[save(9)]
    pub rich_read: bool,
    /// 装置の知らせの登録。
    #[save(11)]
    notices: notices::Notices,
    /// comctl32 の InitCommonControlsEx で登録したコモンコントロールの種類 (ICC_* のビット)。
    #[save(12)]
    pub common_controls: u32,
    /// 整合性の低いプロセスから受け取ってよいメッセージの表 (ChangeWindowMessageFilter)。
    #[save(13)]
    message_filter: filter::MessageFilter,
    /// このプロセスのスレッドに掛けたウィンドウのフック ([`hook`])。
    #[save(14, absent = hook::Hooks::default())]
    pub(crate) hooks: hook::Hooks,
    /// SetProcessDPIAware を呼んだか (IsProcessDPIAware の答え)。
    #[save(15, absent = false)]
    pub(crate) dpi_aware: bool,
}

/// user32 の状態。
#[derive(Debug, Save)]
#[save(retired(6, 19, 35))]
pub struct User {
    /// プロセスごとの状態 (動いているプロセスの分。他のプロセスの分は [`Desk`] がしまう)。
    #[save(1)]
    pub local: Local,
    /// RegisterWindowMessageA・RegisterClipboardFormatA の名前 ([`class_key`] の形) から番号と名前へ。
    #[save(2)]
    pub messages: BTreeMap<Vec<u8>, atoms::Registered>,
    /// クリップボード。
    #[save(3)]
    pub(crate) clipboard: clipboard::Board,
    /// ウィンドウ。
    #[save(4)]
    pub windows: seat::WindowTable,
    /// スレッドごとのメッセージの列 (最初に使ったときに作る)。
    #[save(5)]
    pub queues: Queues,
    /// 関数の中で待っているスレッドの続き ([`then::Wait`])。
    #[save(40)]
    waits: BTreeMap<ThreadId, then::Wait>,
    /// EM_STREAMIN の呼び返しから読んでいる途中の文書 (始めた順の番号ごとに、読むスレッドと中身)。
    #[save(41)]
    documents: BTreeMap<u32, (ThreadId, Vec<u8>)>,
    /// スレッドごとの、開いているメニューの追跡 ([`menu::tracking`])。
    #[save(46, absent = BTreeMap::new())]
    tracking: BTreeMap<ThreadId, menu::tracking::Tracking>,
    /// ポップアップメニューを開くか。
    #[save(47, absent = sake::run::PopupMenus::Unsupported)]
    popup_menus: sake::run::PopupMenus,
    /// 機械の既定の ANSI コードページ (画面の木がコントロールの持つ文字を読む)。
    #[save(48, absent = sake::run::CodePage::Japanese)]
    code_page: sake::run::CodePage,
    /// 別のスレッドのウィンドウへ送って答えを待っているスレッド ([`sent`])。
    #[save(7)]
    pub sending: BTreeMap<ThreadId, sent::Sending>,
    /// スレッドごとの既定の IME のウィンドウ。
    #[save(8)]
    pub ime_windows: imewnd::ImeWindows,
    /// タイマ。
    #[save(9)]
    pub timers: Vec<Timer>,
    /// 作成の途中のウィンドウの CreateWindowExA の引数 (WM_CREATE にも同じ CREATESTRUCTA を渡す)。
    #[save(10)]
    pub creating: BTreeMap<Hwnd, [u32; 12]>,
    /// 子を作る前のダイアログのテンプレート (DialogBoxParamA の WM_SETFONT の後で子を作る)。
    #[save(11)]
    pub dialogs: BTreeMap<Hwnd, sake_user32_core::template::Template>,
    /// スレッドごとの、持ち主を止めるメッセージを送っている途中のダイアログ (入れ子の順)。
    #[save(12)]
    pub openings: BTreeMap<ThreadId, Vec<dialog::owner::Opening>>,
    /// 画面とポインタとキーボードと活性化。
    #[save(13)]
    pub desktop: input::Desktop,
    /// スレッドごとの、送っている途中のメッセージの列 (入れ子の順)。
    #[save(14)]
    pub sequences: BTreeMap<ThreadId, Vec<seq::Sequence>>,
    /// 渡したウィンドウの DC (GetDC・BeginPaint)。
    #[save(15)]
    pub dcs: paint::Dcs,
    /// キー操作の補助の設定。
    #[save(16)]
    pub access: accesskeys::AccessKeys,
    /// SetWindowPos で移している途中のウィンドウの、移す先の長方形 (WM_GETMINMAXINFO で収め、
    /// WM_NCCALCSIZE の答えで移す)。
    #[save(17)]
    pub placing: BTreeMap<Hwnd, Rect>,
    /// 渡したデスクトップとウィンドウステーションのハンドル。
    #[save(18)]
    pub station: station::Handed,
    /// 見えるまま動かしている途中のウィンドウの、次の WM_NCPAINT に渡す枠の描き直しの領域 (画面の座標。[`reshape`])。
    #[save(20)]
    pub exposed: BTreeMap<Hwnd, sake_gdi32::surface::Region>,
    /// CreateCursor のカーソルと、スレッドごとの今のカーソル。
    #[save(21)]
    pub cursors: cursor::Cursors,
    /// タッチの入力を受けるウィンドウと、登録の旗 (RegisterTouchWindow)。
    #[save(22)]
    pub touches: BTreeMap<Hwnd, u32>,
    /// システムのクラスを引き継いだゲストのクラスのウィンドウの、元の手続きの状態。
    #[save(23)]
    pub inherited: BTreeMap<Hwnd, inherited::Inherited>,
    /// アクセラレータの表。
    #[save(24)]
    pub accels: accel::Accels,
    /// スレッドごとの文字の挿入点。
    #[save(25)]
    pub carets: caret::Carets,
    /// スレッドごとの IME の状態。
    #[save(26)]
    pub ime: ime::Switches,
    /// ImmAssociateContext で付け替えたウィンドウの入力文脈 (0 は外した)。無いウィンドウはスレッドの既定。
    #[save(27)]
    pub ime_contexts: BTreeMap<Hwnd, u32>,
    /// メニュー。
    #[save(28)]
    pub menus: menu::Menus,
    /// スレッドごとの、途中のウィンドウの列挙 (入れ子の順)。
    #[save(29)]
    pub enumerations: BTreeMap<ThreadId, Vec<enumerate::Enumeration>>,
    /// スレッドごとの、フォーカスのある Edit のキャレット。
    #[save(30)]
    blinks: BTreeMap<ThreadId, control::caret::Blink>,
    /// 最後に取り除いたメッセージが WM_INPUT のスレッドの、そのハンドルと中身 (GetRawInputData)。
    #[save(31)]
    raws: BTreeMap<ThreadId, (u32, input::raw::Raw)>,
    /// 開いている WebBrowser の部品。
    #[save(32)]
    pages: page::Pages,
    /// プロセスごとの、生の入力の機器の登録。
    #[save(33)]
    pub(crate) raw_inputs: BTreeMap<kome::ProcessId, input::raw::Registrations>,
    /// PeekMessageA の「列が空」の印を立てたスレッド ([`peek`])。
    #[save(34)]
    quiet: peek::Quiet,
    /// 最小化したことのあるウィンドウ。
    #[save(42, absent = iconic::Iconics::default())]
    pub(crate) iconics: iconic::Iconics,
    #[save(36)]
    next_atom: u16,
    #[save(37)]
    next_hwnd: u32,
    #[save(38)]
    next_thread_timer: u32,
    #[save(39)]
    next_order: u64,
    /// BeginDeferWindowPos の、まだ終えていない束。
    #[save(43, absent = defer::Batches::default())]
    pub(crate) batches: defer::Batches,
    /// ShowScrollBar がバーを出したことがあるか (プロセスで初めての呼び出しは最後のエラーが 0)。
    #[save(44, absent = false)]
    pub(crate) scroll_shown: bool,
    /// MessageBoxA の箱と、その uType (箱は壊すと忘れる)。
    #[save(45, absent = Default::default())]
    pub message_boxes: BTreeMap<Hwnd, u32>,
    /// SetWindowLongPtr で書いた値の上の語。持つウィンドウは少ないので、ウィンドウの表と別に置く (ウィンドウを壊すと忘れる)。
    #[save(49, absent = Default::default())]
    pub(crate) long_highs: BTreeMap<Hwnd, longs::LongHighs>,
    /// ShowWindowAsync の頼んだ、まだ行っていない見せる・隠す (持ち主のスレッドごと、古い順)。持つスレッドは少ないので、
    /// スレッドの列と別に置く。
    #[save(50, absent = Default::default())]
    pub(crate) shows: BTreeMap<ThreadId, Vec<seq::Step>>,
}

impl Default for User {
    fn default() -> Self {
        User::new(sake::run::Screen::default())
    }
}

impl User {
    /// スレッド `thread` が次に行う見せる・隠すを外して返す。
    ///
    /// # 契約
    /// - 後: 最も古いものを外して返す。無ければ `None` @test(sake::guests showasync::the_default_host_matches_windows)
    /// - 変える: self.shows
    pub(crate) fn next_show(&mut self, thread: ThreadId) -> Option<seq::Step> {
        let shows = self.shows.get_mut(&thread)?;
        let show = (!shows.is_empty()).then(|| shows.remove(0));
        if shows.is_empty() {
            self.shows.remove(&thread);
        }
        show
    }

    /// 子のウィンドウ `hwnd` の親。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、子でなければ `None`
    /// - 後: 親 @test(sake::guests dxmenu::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn parent_of(&self, hwnd: Hwnd) -> Option<Hwnd> {
        match self.windows.get(&hwnd)?.family {
            Family::Child { parent, .. } => Some(parent),
            Family::Top | Family::Owned { .. } => None,
        }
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
        let (atom, next) = atoms::next_atom(self.next_atom)?;
        self.next_atom = next;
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
        let (hwnd, next) = desktop::next_window_handle(self.next_hwnd)?;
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
    pub fn window(&self, hwnd: u32) -> Option<&Window> {
        self.windows.get(&Hwnd(hwnd))
    }

    /// ウィンドウ `hwnd` の手続きの文字種 (クラスを登録した関数の文字種)。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウなら `None`
    /// - 後: W 版の関数で作ったダイアログとそのテンプレートの子は W、他はウィンドウのクラスの文字種 @test(sake::guests widewin::the_default_host_matches_windows) @test(sake::guests dlgwide::the_default_host_matches_windows)
    #[must_use]
    pub fn encoding(&self, hwnd: Hwnd) -> Option<Encoding> {
        let window = self.windows.get(&hwnd)?;
        if self.in_wide_dialog(window) {
            return Some(Encoding::Wide);
        }
        self.local.classes.get(&window.atom).map(|class| class.encoding)
    }

    /// `window` が W 版の関数で作ったダイアログか、その中のシステムのコントロールか。
    ///
    /// # 契約
    /// - 後: ダイアログなら W 版で作ったか。コントロールは親をたどって答える。他の窓は false @test(sake::guests dlgwide::the_default_host_matches_windows)
    fn in_wide_dialog(&self, window: &Window) -> bool {
        match (&window.role, window.family) {
            (Role::Dialog(modal), _) => modal.wide,
            (Role::Control(_), Family::Child { parent, .. }) => self.windows.get(&parent).is_some_and(|parent| self.in_wide_dialog(parent)),
            _ => false,
        }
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
        if let Some(at) = queue.posted().iter().position(|message| filter.accepts(Hwnd(message.hwnd), message.message)) {
            if remove {
                return queue.remove_posted(at);
            }
            return queue.posted().get(at).copied();
        }
        // WM_QUIT は列に投函が一つも残っていないときだけ出る (選び方に合わない投函が残っても出ない。
        // Windows 実機の guest/quitqueue.golden)。
        if !queue.posted().is_empty() {
            return None;
        }
        let code = queue.quit()?;
        if remove {
            queue.clear_quit();
        }
        Some(Message { hwnd: 0, message: WM_QUIT, wparam: code, lparam: 0, time: TickCount::at(now), pt })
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
    /// - 後: ウィンドウを外して親の子の並びからも外し、そのタイマ、列に残ったそのウィンドウ宛ての投函と入力、フォーカスとクリックの印、(クラスの分け合うものの他の) DC、デスクトップの印、メニュー (とサブメニュー) とシステムメニューを消し、スレッドの最後のウィンドウなら既定の IME のウィンドウも消し ([`ime::Switches::windowless`])、クラスのウィンドウの数を減らして、外したウィンドウを返す @test(the_gui_scenario_matches_windows)
    /// - 変える: self.local, self.carets, self.dcs, self.desktop, self.ime_windows, self.menus, self.queues, self.timers, self.touches, self.long_highs, self.windows, surfaces
    pub fn forget(&mut self, surfaces: &mut WindowSurfaces, hwnd: Hwnd) -> Option<Window> {
        let window = self.close(surfaces, hwnd)?;
        if let Family::Child { parent, .. } = window.family
            && let Some(entry) = self.windows.get_mut(parent)
        {
            entry.children.retain(|child| *child != hwnd);
        }
        if !self.windows.values().any(|other| other.thread == window.thread) {
            self.ime_windows.windowless(window.thread);
        }
        self.timers.retain(|timer| timer.hwnd != hwnd.0);
        // 壊したウィンドウのホットキーは消える。
        self.desktop.hot_keys.forget(|target| target.window == Some(hwnd));
        self.queues.forget_window(hwnd);
        self.desktop.forget(hwnd);
        self.desktop.popups.forget(hwnd, match window.family {
            Family::Owned { owner } => Some(owner),
            Family::Top | Family::Child { .. } => None,
        });
        self.dcs.forget(hwnd);
        self.iconics.forget(hwnd);
        self.touches.remove(&hwnd);
        self.long_highs.remove(&hwnd);
        if let Some(menu) = &window.menu {
            self.menus.destroy(menu.handle);
            self.menus.release(menu.handle);
        }
        for caret in self.carets.values_mut() {
            caret.forget(hwnd);
        }
        if let Some(menu) = window.system_menu {
            self.menus.destroy_system(menu);
        }
        if let Some(class) = self.local.classes.get_mut(&window.atom) {
            class.windows = class.windows.closed();
        }
        Some(window)
    }

    /// スレッドが終わった。そのウィンドウ (メッセージは送らない) とタイマを消し、列を返す
    /// (資源は呼び出し側が手放す)。
    ///
    /// # 契約
    /// - 拒む: そのスレッドの列が無ければ `None` (ウィンドウとタイマは消す)
    /// - 後: そのスレッドのウィンドウと既定の IME のウィンドウを (メッセージを送らずに) 忘れ、タイマと IME の状態を消し、列と忘れたウィンドウのプロパティを外して返す @test(the_gui_scenario_matches_windows)
    /// - 変える: self.local, self.blinks, self.carets, self.creating, self.dialogs, self.dcs, self.desktop, self.ime, self.ime_windows, self.menus, self.message_boxes, self.documents, self.openings, self.queues, self.quiet, self.raws, self.timers, self.touches, self.long_highs, self.windows, surfaces
    /// - 失敗: 変えうる self.local, self.blinks, self.carets, self.creating, self.dialogs, self.dcs, self.desktop, self.ime, self.ime_windows, self.menus, self.message_boxes, self.documents, self.openings, self.quiet, self.raws, self.timers, self.long_highs, self.windows, surfaces — 列が無くてもウィンドウとタイマは消す @test(the_gui_scenario_matches_windows)
    pub fn thread_exited(&mut self, surfaces: &mut WindowSurfaces, thread: ThreadId) -> (Option<Queue>, Vec<props::Prop>) {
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
            self.message_boxes.remove(&hwnd);
            if let Some(window) = self.forget(surfaces, hwnd) {
                props.extend(window.props);
            }
        }
        self.openings.remove(&thread);
        self.ime.exited(thread);
        self.local.hooks.exited(thread);
        self.timers.retain(|timer| timer.thread != thread);
        self.documents.retain(|_, (reader, _)| *reader != thread);
        self.carets.remove(&thread);
        self.blinks.remove(&thread);
        self.raws.remove(&thread);
        self.shows.remove(&thread);
        self.quiet.forget(thread);
        (self.queues.remove(&thread), props)
    }
}

/// 動いているプロセスが、一度だけの準備を `first` の分だけ進める関数を呼んだ。
///
/// # 契約
/// - 拒む: user32 が実行に入っていなければ `End`
/// - 後: 観測を `first` で進めた @test(sake::guests metrics::the_default_host_matches_windows)。最後のエラーを読めない 16 ビットの
///   プログラムでは観測を進めない @test(sake::win16gui a_timer_sends_its_message_until_killed)
/// - 変える: loans
/// - 失敗: 何も変えない
fn saw(loans: &mut sake::win::leaf::Loans<'_>, win: &sake::win::Windows, first: frame::FirstUse) -> Result<(), sake::end::End> {
    let desk = <Desk as sake::win::gui::Beneath>::lend(loans.gui(), win.process()).ok_or(sake::win::state("user32 の状態"))?;
    // 16 ビットのプログラムは最後のエラーを読めないので、一度だけの準備がどの関数で済んだかは結果に出ない。
    if !win.sixteen_bit() {
        desk.user.local.metrics.saw(first);
    }
    Ok(())
}

/// スレッド `thread` が終わった。ウィンドウとメッセージの列を捨て、答えを待つ送り手に答える。`alive` はプロセスが生きているか。
///
/// # 契約
/// - 拒む: プロセスが生きていて、スレッドがクリップボードを開いているか持っていれば `End`。kome の失敗なら `End`
/// - 後: [`User::thread_exited`] の表からの除き方、[`sent::thread_exited`] の答え方で、ウィンドウの属性の番号と列の合図を返す @test(sake::guests threadexit::the_default_host_matches_windows)
/// - 変える: desk, win, env
/// - 失敗: 変えうる desk, win, env — 表から除いた後で止まる
fn thread_exited(desk: &mut Desk, win: &mut sake::win::Windows, env: &mut sake::win::Env<'_>, thread: ThreadId, alive: bool) -> Result<(), sake::end::End> {
    if clipboard::thread_quits(&mut desk.user, thread) && alive {
        return Err(sake::win::api::unsupported("CloseClipboard", crate::clipboard::cases::ClipboardCase::ThreadEnded));
    }
    let (queue, props) = desk.user.thread_exited(&mut desk.gdi.windows, thread);
    sent::thread_exited(&mut desk.user, env, thread, queue.as_ref(), alive)?;
    props::release_props(win.atoms_mut(), &props);
    if let Some(queue) = queue.filter(|_| alive) {
        env.kernel.release_object(win.core.process, queue.wake)?;
    }
    Ok(())
}

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
pub(crate) static TABLES: &[&[sake::win::api::Api]] = &[
    &accel::APIS,
    &menu::tracking::APIS,
    &ancestry::APIS,
    &childpoint::APIS,
    &hook::APIS,
    &hung::APIS,
    &iconic::APIS,
    &threadinfo::APIS,
    &wininfo::APIS,
    &words::APIS,
    &filter::APIS,
    &ghosting::APIS,
    &shutdown::APIS,
    &sent::APIS,
    &msgwait::APIS,
    &api::APIS,
    &atoms::APIS,
    &caret::APIS,
    &bytemap::APIS,
    &charstep::APIS,
    &chartype::APIS,
    &classlong::APIS,
    &clipboard::APIS,
    &dialog::APIS,
    &dialog::checks::APIS,
    &defer::APIS,
    &dialog::items::APIS,
    &dialog::message::APIS,
    &family::APIS,
    &hotkey::APIS,
    &frompoint::APIS,
    &cursor::APIS,
    &iconinfo::APIS,
    &iconmake::APIS,
    &curfile::APIS,
    &desktop::APIS,
    &dpi::APIS,
    &display::APIS,
    &drawtext::APIS,
    &enumerate::APIS,
    &frame::APIS,
    &icons::APIS,
    &ime::APIS,
    &input::buttons::APIS,
    &input::capture::APIS,
    &input::keyboard::APIS,
    &input::keynames::APIS,
    &input::track::APIS,
    &menu::APIS,
    &menu::edit::APIS,
    &menu::info::APIS,
    &menu::marks::APIS,
    &menu::whole::APIS,
    &msgbox::APIS,
    &msgstate::APIS,
    &menu::names::APIS,
    &menu::resource::APIS,
    &menu::rect::APIS,
    &menu::set::APIS,
    &menu::state::APIS,
    &menu::system::APIS,
    &longs::APIS,
    &monitors::APIS,
    &station::APIS,
    &msgw::APIS,
    &place::APIS,
    &printf::APIS,
    &props::APIS,
    &rects::APIS,
    &scroll::APIS,
    &shift::APIS,
    &edge::APIS,
    &resource::APIS,
    &bitmap::APIS,
    &spi::APIS,
    &syscolor::APIS,
    &wintext::APIS,
    &picture::APIS,
    &notices::APIS,
    &rawinput::APIS,
    &touch::APIS,
    &validate::APIS,
];

impl sake::win::ctx::SetsLastError for User {}
