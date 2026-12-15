//! 枠つきのウィンドウの大きさ: GetSystemMetrics・AdjustWindowRectEx・AdjustWindowRect・GetWindowRect・
//! GetClientRect・ClientToScreen・ScreenToClient・GetMenu と、枠の幅 ([`insets`])・WM_GETMINMAXINFO の初めの値 ([`min_max`])。
//!
//! 96 DPI の Windows 実機で、題名の欄のある枠は左右と下が 8、上が 8 + 題名の欄の 23。
//! WS_THICKFRAME だけの枠は 7。点の移動と枠の拡張は 32 ビットで回る。

use super::api::{words, window_or_fail};
use super::input::SCREEN;
use super::{Point, Rect, Window};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, access_violation};

/// 枠の大きさの関数。
pub static APIS: [Api; 8] = [
    api!("user32", "GetSystemMetrics", get_system_metrics, 1),
    api!("user32", "AdjustWindowRectEx", adjust_window_rect_ex, 4),
    api!("user32", "AdjustWindowRect", adjust_window_rect, 3),
    api!("user32", "GetWindowRect", get_window_rect, 2),
    api!("user32", "GetClientRect", get_client_rect, 2),
    api!("user32", "ClientToScreen", client_to_screen, 2),
    api!("user32", "ScreenToClient", screen_to_client, 2),
    api!("user32", "GetMenu", get_menu, 1),
];

/// WS_POPUP。
pub const WS_POPUP: u32 = 0x8000_0000;
/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;
/// WS_CLIPSIBLINGS。
pub const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
/// WS_CLIPCHILDREN。
const WS_CLIPCHILDREN: u32 = 0x0200_0000;
/// WS_BORDER。
const WS_BORDER: u32 = 0x0080_0000;
/// WS_DLGFRAME。
const WS_DLGFRAME: u32 = 0x0040_0000;
/// WS_CAPTION。
pub const WS_CAPTION: u32 = WS_BORDER | WS_DLGFRAME;
/// WS_SYSMENU。
pub const WS_SYSMENU: u32 = 0x0008_0000;
/// WS_THICKFRAME。
const WS_THICKFRAME: u32 = 0x0004_0000;
/// WS_MINIMIZEBOX。
pub const WS_MINIMIZEBOX: u32 = 0x0002_0000;
/// WS_MAXIMIZEBOX。
const WS_MAXIMIZEBOX: u32 = 0x0001_0000;
/// WS_CHILD (0x40000000) — 枠に関わらない (membad プローブの frameadj.child/childcap)。
const WS_CHILD: u32 = 0x4000_0000;
/// WS_VSCROLL・WS_HSCROLL — 枠に関わらない (frameadj.vscroll/hscroll/capvscroll — スクロールバーは枠の幅を変えない)。
const WS_SCROLLS: u32 = 0x0030_0000;
/// WS_DISABLED・WS_MINIMIZE・WS_MAXIMIZE — 枠に関わらない (frameadj.disabled/minimize/maximize)。
const WS_STATES: u32 = 0x2900_0000;
/// 枠の幅を決める様式と、枠に関わらない様式 (これら以外の様式の枠は測っていない)。
// 実機: 下位の 16 ビット (コントロールの固有の様式) は全部枠に関わらない (membad プローブの
// frameadj.lo* — 全部幅は 0)。様式の 32 ビットは全部測った。
/// WS_EX_WINDOWEDGE。
pub const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
/// WS_EX_CLIENTEDGE。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;

/// GetSystemMetrics の番号の続き (`first` から `last`、両端を含む) の値と最後のエラー (`None` は変えない)。
#[derive(Clone, Copy, Debug)]
struct Metric {
    first: i32,
    last: i32,
    value: i32,
    error: Option<WinError>,
}

include!(concat!(env!("OUT_DIR"), "/metrics_table.rs"));

/// プロセスで一度だけ起きる、最後のエラーを 0 にする準備の状態 (Windows 実機: プロセスで最初の GetSystemMetrics と、
/// プロセスで最初の [`ONCE_TRIGGERS`] の番号 (SM_CXSIZE など) が 0 にする。スレッドごとではない)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Once {
    /// まだ起きていない (前に呼んだ user32 の関数は、測った前置き [`MEASURED_PREFIX`] だけ)。
    #[default]
    Pending,
    /// 起きた。
    Done,
    /// まだ起きていないが、測っていない user32 の関数を先に呼んだ (それが準備を済ませたかは測っていない)。
    Unknown,
}

/// GetSystemMetrics の、プロセスで一度だけの準備。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MetricsOnce {
    /// プロセスで最初の GetSystemMetrics。
    called: Once,
    /// プロセスで最初の [`ONCE_TRIGGERS`] の番号。
    sized: Once,
}

/// プロセスで最初の GetSystemMetrics (と準備を共にする [`CALLED_SHARING`]) の前に呼んでも、それが最後のエラーを 0 に
/// することを測った user32 の関数 (guest/metricfirst.c の前置き (吉里吉里2 と同じ) と、guest/createerr.c・oncemenu.c・
/// onceinfo.c・oncemisc.c・oncesetitem.c・onceinput.c・oncedraw.c・oncepeek.c・iconerr.c・iconfirst.c の CreateWindowExA・AdjustWindowRect の前置き)。
const MEASURED_PREFIX: [&str; 20] = [
    "GetKeyboardType",
    "LoadStringA",
    "RegisterClassA",
    "LoadMenuA",
    "LoadAcceleratorsA",
    "GetMenuItemCount",
    "GetSubMenu",
    "GetMenuItemID",
    "GetMenuState",
    "RegisterWindowMessageA",
    "LoadIconA",
    "SetMenuItemInfoA",
    "SendInput",
    "GetDC",
    "ReleaseDC",
    "FillRect",
    "LoadCursorA",
    "EnumDisplayMonitors",
    "SetCursorPos",
    "PeekMessageA",
];
/// 最初の SM_CXSIZE か SPI_GETNONCLIENTMETRICS の前に呼んでも、それが最後のエラーを 0 にすることを測った user32 の関数
/// (guest/spi.c の前置きと、guest/spikrkr.c の吉里吉里2 と同じ順の LoadCursorA・GetKeyboardLayout・EnumDisplayMonitors)。
const SIZED_PREFIX: [&str; 8] = ["GetKeyboardType", "LoadStringA", "GetDC", "ReleaseDC", "LoadIconA", "LoadCursorA", "GetKeyboardLayout", "EnumDisplayMonitors"];
/// プロセスで最初の GetSystemMetrics と同じ準備を、まだなら済ませて最後のエラーを 0 にする関数 (guest/onceadjust.c・
/// onceadjustex.c・oncemetrics.c・oncepopup.c・createerr.c・frame.c: 先に呼んだ GetSystemMetrics・AdjustWindowRect・
/// AdjustWindowRectEx かウィンドウの作成の後は 0 にせず、何も先に呼ばなければ 0 にする)。自分で [`MetricsOnce::first`]
/// を呼ぶ。
const CALLED_SHARING: [&str; 3] = ["AdjustWindowRect", "AdjustWindowRectEx", "CreateWindowExA"];
/// 一度だけの準備を共にする関数 (guest/spifirst.c: SystemParametersInfoA の最初の呼び出しは GetSystemMetrics の最初の
/// 呼び出しと、最初の SPI_GETNONCLIENTMETRICS は最初の SM_CXSIZE と同じ準備)。
const SHARING: [&str; 2] = ["GetSystemMetrics", "SystemParametersInfoA"];
/// プロセスで最初の呼び出しが最後のエラーを 0 にすることを測った番号 (guest/metrics.c の 0、guest/oncemetrics.c の
/// SM_CXSIZE と guest/metricfirst.c の SM_MIDEASTENABLED)。
const FIRST_MEASURED: [i32; 3] = [0, 0x1E, 0x4A];

/// 番号が、一度だけの準備 ([`ONCE_TRIGGERS`]) を共にするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Trigger,
    Clean,
    Unknown,
}

/// # 契約
/// - 前: なし
/// - 後: [`ONCE_TRIGGERS`] にあれば `Trigger`、[`ONCE_CLEAN`] の続きにあれば `Clean`、他は `Unknown` @test(the_metricfirst_scenario_translated_matches_windows)
fn role(index: i32) -> Role {
    if ONCE_TRIGGERS.contains(&index) {
        return Role::Trigger;
    }
    if ONCE_CLEAN.iter().any(|&(first, last)| first <= index && index <= last) {
        return Role::Clean;
    }
    Role::Unknown
}

impl MetricsOnce {
    /// user32 の関数 `name` を呼ぶ前に、まだ起きていない準備を、測っていない関数の後なら `Unknown` にする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `name` が準備を共にする関数なら変えない。他の関数は、それぞれの準備の測った前置きに無ければ `Pending` の準備を `Unknown` にする @test(the_metricfirst_scenario_translated_matches_windows)
    /// - 変える: self
    pub fn saw(&mut self, name: &str) {
        if SHARING.contains(&name) {
            return;
        }
        if self.called == Once::Pending && !MEASURED_PREFIX.contains(&name) && !CALLED_SHARING.contains(&name) {
            self.called = Once::Unknown;
        }
        if self.sized == Once::Pending && !SIZED_PREFIX.contains(&name) {
            self.sized = Once::Unknown;
        }
    }

    /// プロセスで最初の呼び出しの準備の状態。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: その状態 @test(the_spifirst_scenario_translated_matches_windows)
    #[must_use]
    pub const fn called(&self) -> Once {
        self.called
    }

    /// 最初の SM_CXSIZE と SPI_GETNONCLIENTMETRICS の準備の状態。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: その状態 @test(the_spifirst_scenario_translated_matches_windows)
    #[must_use]
    pub const fn sized(&self) -> Once {
        self.sized
    }

    /// プロセスで最初の GetSystemMetrics の準備を共にする関数 ([`CALLED_SHARING`]) の `api` が、まだなら準備を済ませる。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 準備の状態が分からない (測っていない user32 の関数の後) なら `api` の `End`
    /// - 後: まだなら `Done` にして真 (呼び手が最後のエラーを 0 にする)、済んでいれば偽 @test(sake::onceadjust onceadjust::the_default_host_matches_windows) @test(sake::oncemetrics oncemetrics::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(sake::onceadjust onceadjust::the_default_host_matches_windows)
    pub fn first(&mut self, api: &'static str) -> Result<bool, End> {
        match self.called {
            Once::Pending => {
                self.called = Once::Done;
                Ok(true)
            }
            Once::Done => Ok(false),
            Once::Unknown => Err(unsupported(api, "測っていない user32 の関数の後の、プロセスで最初の GetSystemMetrics の準備を共にする呼び出し")),
        }
    }

    /// 準備を済ませる (`sized` なら最初の SM_CXSIZE の準備も)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: プロセスで最初の呼び出しの準備を `Done` にし、`sized` なら最初の SM_CXSIZE の準備も `Done` にする @test(the_spifirst_scenario_translated_matches_windows)
    /// - 変える: self
    pub fn done(&mut self, sized: bool) {
        self.called = Once::Done;
        if sized {
            self.sized = Once::Done;
        }
    }
}

/// SM_CXFRAME・SM_CYFRAME。
const FRAME: i32 = SM_CXFRAME;
/// SM_CXPADDEDBORDER。
const PADDED_BORDER: i32 = SM_CXPADDEDBORDER;
/// SM_CYCAPTION。
const CAPTION: i32 = SM_CYCAPTION;
/// SM_CYMENU。
const MENU: i32 = SM_CYMENU;
/// SM_CXEDGE・SM_CYEDGE。
const EDGE: i32 = SM_CXEDGE;
/// SM_CXMINTRACK・SM_CYMINTRACK。
pub const MIN_TRACK: (i32, i32) = (SM_CXMINTRACK, SM_CYMINTRACK);
/// SM_CXMAXTRACK・SM_CYMAXTRACK。
const MAX_TRACK: (i32, i32) = (SM_CXMAXTRACK, SM_CYMAXTRACK);

/// ウィンドウの長方形からクライアントの長方形への、四辺の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Insets {
    /// 左右と下の枠。
    pub border: i32,
    /// 上の枠 (枠と題名の欄とメニュー)。
    pub top: i32,
}

impl Insets {
    /// `rect` (ウィンドウの長方形) の内側のクライアントの長方形。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 左・右・下を `border`、上を `top` だけ縮めた長方形 (32 ビットで回る)。その後で右を左より、下を上より
    ///   小さくせず左・上に揃える (実機の大きさ 0x0 のウィンドウ、guest/delphiapp.golden) @test(the_frame_scenario_translated_matches_windows) @test(the_delphiapp_scenario_translated_matches_windows)
    #[must_use]
    pub fn client(self, rect: Rect) -> Rect {
        let left = rect.left.wrapping_add(self.border);
        let top = rect.top.wrapping_add(self.top);
        Rect { left, top, right: rect.right.wrapping_sub(self.border).max(left), bottom: rect.bottom.wrapping_sub(self.border).max(top) }
    }

    /// `rect` (クライアントの長方形) を囲むウィンドウの長方形。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 枠の幅だけ外へ広げた長方形 (32 ビットで回る) @test(the_frame_scenario_translated_matches_windows)
    #[must_use]
    pub fn window(self, rect: Rect) -> Rect {
        Rect {
            left: rect.left.wrapping_sub(self.border),
            top: rect.top.wrapping_sub(self.top),
            right: rect.right.wrapping_add(self.border),
            bottom: rect.bottom.wrapping_add(self.border),
        }
    }
}

/// 様式 `style`・拡張の様式 `ex_style`・メニューの有無 `menu` の枠の幅 (AdjustWindowRectEx と
/// WM_NCCALCSIZE の既定の処理が使う)。
///
/// # 契約
/// - 前: なし
/// - 後: 96 DPI で題名つきは 8、太い枠のみは 7、WS_BORDER は 1、WS_DLGFRAME は 3、どちらも太い枠と合わせれば 8。上には題名とメニューの高さ、WS_EX_CLIENTEDGE なら四辺に SM_CXEDGE を足す @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn insets(style: u32, ex_style: u32, menu: bool) -> Insets {
    // 実機: WS_EX_TOOLWINDOW・TOPMOST・TRANSPARENT・LAYERED・APPWINDOW・LTRREADING は枠の幅に
    // 関わらない (membad プローブの frameadj.ex_* — 全部横幅は 0)。DLGMODALFRAME・STATICEDGE は効く。
    // 実機: 0x2・0x4・0x10・0x40・0x400・0x2000・0x4000・0x8000・0x10000 も枠に効かない
    // (membad プローブの frameadj.ex2/ex4/ex10/ex40/ex400/ex2000/ex4000/ex8000/ex10000 — 全部幅は 0)。
    // 0x100000-0x80000000 の高位と 0x80000・0x100000-0x800000 の中位も全部効かない (frameadj.exh*/exm*) —
    // 拡張の様式は全部測ったので、効くのは WINDOWEDGE・CLIENTEDGE・DLGMODALFRAME・STATICEDGE だけ。
    let edges = style & WS_CAPTION;
    let full = FRAME.saturating_add(PADDED_BORDER);
    let mut border = match (edges, style & WS_THICKFRAME != 0) {
        (0, false) => 0,
        (0, true) => full.saturating_sub(SM_CXBORDER),
        (WS_BORDER, false) => SM_CXBORDER,
        (WS_DLGFRAME, false) => SM_CXFIXEDFRAME,
        _ => full,
    };
    let mut top = border;
    if edges == WS_CAPTION {
        top = top.saturating_add(CAPTION);
    }
    if menu {
        top = top.saturating_add(MENU);
    }
    if ex_style & WS_EX_CLIENTEDGE != 0 {
        border = border.saturating_add(EDGE);
        top = top.saturating_add(EDGE);
    }
    // 実機: WS_EX_STATICEDGE の効き方は枠の族で分かれる (framemat プローブの行列で測定) —
    // 太い枠・WS_DLGFRAME・題名つきの枠の族があるときは四辺から 1 を引き (thick 7→6・caption 8/31→7/30・
    // dlgframe 3→2)、無ければ 1 を足す (border 1→2・clientedge 2→3・無印 0→1)。
    // WS_EX_DLGMODALFRAME は枠の無い様式に 3 の枠を与える (frameadj.ex_dlgmodal — 組合せは測っていない)。
    if ex_style & 0x2_0000 != 0 {
        let family = style & WS_THICKFRAME != 0 || edges == WS_DLGFRAME || edges == WS_CAPTION;
        if family {
            border = border.saturating_sub(1);
            top = top.saturating_sub(1);
        } else {
            border = border.saturating_add(1);
            top = top.saturating_add(1);
        }
    }
    if ex_style & 0x1 != 0 && border == 0 {
        border = 3;
        top = top.saturating_add(3);
    }
    Insets { border, top }
}

/// ウィンドウ `window` の枠 (メニューは無い)。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`insets`] の拒む様式は `api` の `End`
/// - 後: その様式の枠の幅 @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn window_insets(window: &Window) -> Insets {
    insets(window.style, window.ex_style, false)
}

/// WM_GETMINMAXINFO に入れて渡す初めの値 (MINMAXINFO の 40 バイト)。
///
/// # 契約
/// - 前: なし
/// - 後: ptReserved は 0、ptMaxSize は画面を枠の幅だけ四方に広げた大きさ、ptMaxPosition は枠の幅の負、ptMinTrackSize・ptMaxTrackSize は SM_CXMINTRACK・SM_CXMAXTRACK の組 @test(the_frame_scenario_translated_matches_windows)
#[must_use]
pub fn min_max(insets: Insets) -> Vec<u8> {
    let border = insets.border;
    let words = [
        0,
        0,
        SCREEN.x.saturating_add(border.saturating_mul(2)),
        SCREEN.y.saturating_add(border.saturating_mul(2)),
        border.saturating_neg(),
        border.saturating_neg(),
        MIN_TRACK.0,
        MIN_TRACK.1,
        MAX_TRACK.0,
        MAX_TRACK.1,
    ];
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// # 契約
/// - 前: なし
/// - 拒む: 測った範囲の外の番号、最後のエラーを 0 以外へ変える番号の一度だけの準備、プロセスで最初の呼び出しが測っていない番号か測っていない user32 の関数の後、一度だけの準備がまだなのに準備を共にするか測っていない番号は `End`
/// - 後: 測った値を返す。最後のエラーはプロセスで最初の呼び出しとプロセスで最初の SM_CXSIZE (と準備を共にする番号) なら 0、他は番号の測った通り (多くは変えない、0x61-0x17FF・0x1801-0x1FFF・0x2007-0x2710・-0x100 から -1 は ERROR_INVALID_PARAMETER、SM_MEDIACENTER は ERROR_FILE_NOT_FOUND) @test(the_metrics_scenario_translated_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env, win.user — 準備を済ませた後で最後のエラーを書く途中で止まる
fn get_system_metrics(win: &mut Windows, env: &mut Env<'_>, at: At, [index]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "GetSystemMetrics";
    let index = index.cast_signed();
    let found = MEASURED_METRICS.partition_point(|metric| metric.last < index);
    if VARYING_METRICS.contains(&index) {
        return Err(unsupported(API, "実行ごとに値が変わる番号"));
    }
    let Some(metric) = MEASURED_METRICS.get(found).copied().filter(|metric| metric.first <= index) else {
        return Err(unsupported(API, "測った範囲の外の番号"));
    };
    let value = metric.value.cast_unsigned();
    let once = win.user.metrics;
    let called = match once.called {
        Once::Pending if FIRST_MEASURED.contains(&index) => true,
        Once::Pending => return Err(unsupported(API, "測っていない番号のプロセスで最初の呼び出し")),
        Once::Unknown => return Err(unsupported(API, "測っていない user32 の関数の後の、プロセスで最初の呼び出し")),
        Once::Done => false,
    };
    let sized = match (once.sized, role(index)) {
        (Once::Pending, Role::Trigger) => true,
        (Once::Done, _) | (Once::Pending | Once::Unknown, Role::Clean) => false,
        (Once::Pending | Once::Unknown, Role::Unknown) => return Err(unsupported(API, "一度だけの準備 (SM_CXSIZE) を共にするか測っていない番号")),
        (Once::Unknown, Role::Trigger) => return Err(unsupported(API, "測っていない user32 の関数の後の、一度だけの準備 (SM_CXSIZE) を共にする番号")),
    };
    let error = match (called || sized, metric.error) {
        (true, None | Some(WinError::SUCCESS)) => Some(WinError::SUCCESS),
        (true, Some(_)) => return Err(unsupported(API, "最後のエラーを変える番号の一度だけの準備")),
        (false, error) => error,
    };
    win.user.metrics.done(sized);
    match error {
        Some(error) => win.fail(env, at.thread, error, value),
        None => Ok(Reply::Return(value)),
    }
}

/// `addr` の RECT を読み、`insets` の枠だけ広げて書き戻す。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 読み書きできれば広げた長方形を書いて TRUE。できなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn grow(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, insets: Insets) -> Result<Reply, End> {
    // 実機は枠の幅が全てゼロ (様式 0・WS_POPUP・WS_CHILD でメニュー無しなど) なら矩形を読みも
    // 書きもせず TRUE を返す — NULL でも縁またぎでもアクセス不可でも違反にならない (membad
    // プローブの awr.null/freed/edge と awrprobe5/6 の読み取り専用の測定)。枠のある様式では読みも
    // 書きも保護が無く、読めなければそのまま access violation (awr.ones)、書けなければ書く途中で
    // violation (awr.readonly)。
    if insets.border == 0 && insets.top == 0 {
        return Ok(Reply::Return(TRUE));
    }
    // 実機は矩形をその場で逐語に読み直して書き戻す — 最初に触るのは +4 (top) で、読めなくても
    // 書けなくても同じ番地で violation になる (membad プローブの awr.ones は mem=手+4、
    // awr.readonly も mem=矩形+4 で ip が一致する)。残りの語の順は測っていない。
    for order in [1u32, 0, 2, 3] {
        let at_word = addr.wrapping_add(4u32.wrapping_mul(order));
        let value = match env.mem(win.process, |mem| mem.read_u32(Va::new(at_word)))? {
            Ok(value) => value.cast_signed(),
            Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
        };
        let grown = match order {
            1 => value.wrapping_sub(insets.top),
            0 => value.wrapping_sub(insets.border),
            _ => value.wrapping_add(insets.border),
        };
        if let Err(fault) = env.mem(win.process, |mem| mem.write_u32(Va::new(at_word), grown.cast_unsigned()))? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
    }
    Ok(Reply::Return(TRUE))
}

/// `addr` へ長方形 `rect` を書き、`value` を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `value`、書けなければ access violation @test(the_frame_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn write_rect(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, rect: Rect, value: u32) -> Result<Reply, End> {
    match env.mem(win.process, |mem| mem.write(Va::new(addr), &rect.bytes()))? {
        Ok(()) => Ok(Reply::Return(value)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: 長方形をその様式の枠だけ広げて TRUE。最後のエラーは、プロセスで最初の GetSystemMetrics の準備がまだなら済ませて 0 にし、他は変えない。読み書きできなければ access violation @test(sake::onceadjustex onceadjustex::the_default_host_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env, win.user — 準備を済ませた後で、最後のエラーを書くか長方形を書く途中で止まる
fn adjust_window_rect_ex(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, style, menu, ex_style]: [u32; 4]) -> Result<Reply, End> {
    adjust("AdjustWindowRectEx", win, env, at, [rect, style, menu, ex_style])
}

/// # 契約
/// - 前: なし
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: 拡張の様式を 0 にした AdjustWindowRectEx と同じ。ただしプロセスで最初の GetSystemMetrics の準備がまだなら済ませて、最後のエラーを 0 にする @test(sake::onceadjust onceadjust::the_default_host_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env, win.user — 準備を済ませた後で、最後のエラーを書くか長方形を書く途中で止まる
fn adjust_window_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [rect, style, menu]: [u32; 3]) -> Result<Reply, End> {
    adjust("AdjustWindowRect", win, env, at, [rect, style, menu, 0])
}

/// AdjustWindowRect・AdjustWindowRectEx (`api`) の共通の処理。
///
/// # 契約
/// - 前: なし
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: プロセスで最初の GetSystemMetrics の準備がまだなら済ませて最後のエラーを 0 にし、長方形をその様式の枠だけ広げて TRUE。読み書きできなければ access violation @test(sake::onceadjust onceadjust::the_default_host_matches_windows)
/// - 変える: env, win.user
/// - 失敗: 変えうる env, win.user — 準備を済ませた後で、最後のエラーを書くか長方形を書く途中で止まる
fn adjust(api: &'static str, win: &mut Windows, env: &mut Env<'_>, at: At, [rect, style, menu, ex_style]: [u32; 4]) -> Result<Reply, End> {
    let insets = insets(style, ex_style, menu != 0);
    if win.user.metrics.first(api)? {
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    }
    grow(win, env, at, rect, insets)
}

/// `hwnd` の長方形 (`pick` が選ぶ) を `rect` に書く。
///
/// 長方形を出力先に書く: 実機は書けない出力先を ERROR_INVALID_WINDOW_HANDLE で FALSE とする
/// (違反を起こさない — membad プローブの winrect.null/ro・clientr.ro)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ TRUE。書けなければ ERROR_INVALID_WINDOW_HANDLE で FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn write_rect_graceful(win: &mut Windows, env: &mut Env<'_>, at: At, addr: u32, rect: Rect) -> Result<Reply, End> {
    match env.mem(win.process, |mem| mem.write(Va::new(addr), &rect.bytes()))? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(_) => win.fail(env, at.thread, WinError::INVALID_WINDOW_HANDLE, 0),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。あれば選んだ長方形を書いて TRUE。書けなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーか長方形を書く途中で止まる
fn put_rect(win: &mut Windows, env: &mut Env<'_>, at: At, hwnd: u32, rect: u32, pick: fn(&Window) -> Rect) -> Result<Reply, End> {
    let window = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let picked = pick(window);
    write_rect_graceful(win, env, at, rect, picked)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 画面の座標のウィンドウの長方形を書いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_window_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, rect]: [u32; 2]) -> Result<Reply, End> {
    // 実機は他のアプリの窓でも読み出しに成功する (membad プローブの winrect.control) —
    // 幾何は環境の値なのでゼロの長方形を書く。
    if hwnd == super::input_api::OTHER_APP_WINDOW {
        return write_rect_graceful(win, env, at, rect, Rect { left: 0, top: 0, right: 0, bottom: 0 });
    }
    put_rect(win, env, at, hwnd, rect, |window| window.window)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 左上を 0,0 にしたクライアントの長方形を書いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_client_rect(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, rect]: [u32; 2]) -> Result<Reply, End> {
    // 実機は他のアプリの窓でも読み出しに成功する — 幾何は環境の値なのでゼロの長方形を書く。
    if hwnd == super::input_api::OTHER_APP_WINDOW {
        return write_rect_graceful(win, env, at, rect, Rect { left: 0, top: 0, right: 0, bottom: 0 });
    }
    let window = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let (width, height) = window.client.size();
    let picked = Rect { left: 0, top: 0, right: width.cast_signed(), bottom: height.cast_signed() };
    write_rect_graceful(win, env, at, rect, picked)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 点にクライアントの左上の画面の座標を足して TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn client_to_screen(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, point]: [u32; 2]) -> Result<Reply, End> {
    move_point(win, env, at, hwnd, point, Rect::to_screen)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 点からクライアントの左上の画面の座標を引いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn screen_to_client(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd, point]: [u32; 2]) -> Result<Reply, End> {
    move_point(win, env, at, hwnd, point, Rect::to_client)
}

/// クライアントの左上を原点として点の座標を変換する。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 点を動かして TRUE (32 ビットで回る)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn move_point(win: &mut Windows, env: &mut Env<'_>, at: At, hwnd: u32, point: u32, convert: fn(Rect, Point) -> Point) -> Result<Reply, End> {
    let client = match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(window) => window.client,
        Err(reply) => return Ok(reply),
    };
    let [x, y] = match words::<2>(win, env, point)? {
        Ok(words) => words.map(u32::cast_signed),
        Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
    };
    let moved = convert(client, Point { x, y });
    write_point(win, env, at, point, [moved.x, moved.y])
}

/// POINT を書いて TRUE。書けなければ access violation。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: `addr` へ x と y を書いて TRUE。書けなければ access violation
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn write_point(win: &Windows, env: &mut Env<'_>, at: At, addr: u32, point: [i32; 2]) -> Result<Reply, End> {
    let bytes: Vec<u8> = point.iter().flat_map(|value| value.to_le_bytes()).collect();
    match env.mem(win.process, |mem| mem.write(Va::new(addr), &bytes))? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: あるウィンドウには作成に渡したメニュー (無ければ 0。最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_menu(win: &mut Windows, env: &mut Env<'_>, at: At, [hwnd]: [u32; 1]) -> Result<Reply, End> {
    match window_or_fail(win, env, at, hwnd, 0)? {
        Ok(_) => Ok(Reply::Return(win.user.window(hwnd).and_then(|window| window.menu.as_ref()).map_or(0, |menu| menu.handle))),
        Err(reply) => Ok(reply),
    }
}

/// CW_USEDEFAULT。
const CW_USEDEFAULT: u32 = 0x8000_0000;
/// CW_USEDEFAULT の重なるウィンドウの位置 (Windows 実機は重ねる位置を他のプロセスのウィンドウからも
/// 決めるので、ゲストは画面の中かだけを比べる)。
const DEFAULT_POSITION: (i32, i32) = (26, 26);
/// 重なるウィンドウの作れる様式 (題名の欄・システムメニュー・最小化のボタン・描画だけに効く様式)。
/// 題名の欄・システムメニュー・最小化のボタンのあるポップアップの、WS_POPUP と WS_CLIPCHILDREN の他の様式。
const CAPTIONED_POPUP: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPSIBLINGS;
const OVERLAPPED_STYLES: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;

/// CreateWindowExA が決める様式と長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// ウィンドウの様式。
    pub style: u32,
    /// 拡張の様式。
    pub ex_style: u32,
    /// 画面の座標のウィンドウの長方形 (WM_GETMINMAXINFO の前)。
    pub rect: Rect,
    /// 重なるウィンドウか (WM_GETMINMAXINFO を送り、大きさを追う大きさの範囲に収める)。
    pub overlapped: bool,
}

/// CreateWindowExA の様式 `style`・`ex_style` と位置・大きさ `[x, y, cx, cy]` から決めるもの。
///
/// # 契約
/// - 前: なし
/// - 拒む: 隠れたポップアップ (枠の無いものと、WS_CLIPSIBLINGS と題名の欄・システムメニュー・最小化のボタンのあるもの) と、題名の欄のある隠れた重なるウィンドウ以外の様式、拡張の様式、ポップアップの CW_USEDEFAULT、位置の片方だけか大きさの CW_USEDEFAULT は `End`
/// - 後: ポップアップは様式も長方形もそのままで、題名の欄があれば WS_EX_WINDOWEDGE を足す。重なるウィンドウは WS_CLIPSIBLINGS と WS_EX_WINDOWEDGE を足し、CW_USEDEFAULT の位置を決まった位置にする @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn placement(style: u32, ex_style: u32, [x, y, cx, cy]: [u32; 4]) -> Result<Placement, End> {
    const API: &str = "CreateWindowExA";
    if ex_style != 0 {
        return Err(unsupported(API, "拡張の様式"));
    }
    if [cx, cy].contains(&CW_USEDEFAULT) {
        return Err(unsupported(API, "CW_USEDEFAULT の大きさ"));
    }
    let overlapped = style & WS_POPUP == 0;
    let (style, ex_style, (left, top)) = if overlapped {
        if style & !OVERLAPPED_STYLES != 0 || style & WS_CAPTION != WS_CAPTION {
            return Err(unsupported(API, "題名の欄・システムメニュー・最小化のボタン以外の様式の重なるウィンドウ"));
        }
        let origin = match (x == CW_USEDEFAULT, y == CW_USEDEFAULT) {
            (true, true) => DEFAULT_POSITION,
            (false, false) => (x.cast_signed(), y.cast_signed()),
            (true, false) | (false, true) => return Err(unsupported(API, "位置の片方だけの CW_USEDEFAULT")),
        };
        (style | WS_CLIPSIBLINGS, WS_EX_WINDOWEDGE, origin)
    } else {
        // 実機で測った二つ: 枠の無いポップアップと、Delphi の TApplication の題名の欄・システムメニュー・最小化のボタンの
        // あるポップアップ (WS_CLIPSIBLINGS 付き。様式はそのままで WS_EX_WINDOWEDGE を足す、guest/delphiapp.golden)。
        let ex_style = match style & !(WS_POPUP | WS_CLIPCHILDREN) {
            0 | WS_CLIPSIBLINGS => 0,
            CAPTIONED_POPUP => WS_EX_WINDOWEDGE,
            _ => return Err(unsupported(API, "隠れたポップアップ以外の様式")),
        };
        if [x, y].contains(&CW_USEDEFAULT) {
            return Err(unsupported(API, "ポップアップの CW_USEDEFAULT の位置"));
        }
        (style, ex_style, (x.cast_signed(), y.cast_signed()))
    };
    let rect = Rect { left, top, right: left.saturating_add(cx.cast_signed()), bottom: top.saturating_add(cy.cast_signed()) };
    Ok(Placement { style, ex_style, rect, overlapped })
}

/// 題名の欄・システムメニュー・最小化のボタンのあるポップアップ (実機で測った Delphi の TApplication の様式) か。
///
/// # 契約
/// - 前: なし
/// - 後: WS_POPUP があり、WS_POPUP と WS_CLIPCHILDREN の他が `CAPTIONED_POPUP` なら真 @test(the_delphiapp_scenario_translated_matches_windows)
#[must_use]
pub fn is_captioned_popup(style: u32) -> bool {
    style & WS_POPUP != 0 && style & !(WS_POPUP | WS_CLIPCHILDREN) == CAPTIONED_POPUP
}

/// WM_GETMINMAXINFO の答え `info` (MINMAXINFO の 40 バイト) の追う大きさの範囲に収めた長方形 `rect`。
///
/// # 契約
/// - 前: なし
/// - 拒む: 40 バイトでなければ `None`
/// - 後: 幅と高さを ptMaxTrackSize 以下、ptMinTrackSize 以上にした (左上は同じ) 長方形 @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
#[must_use]
pub fn track(rect: Rect, info: &[u8]) -> Option<Rect> {
    let words: [u8; 40] = info.try_into().ok()?;
    let word = |at: usize| words.as_chunks::<4>().0.get(at).map(|bytes| i32::from_le_bytes(*bytes));
    let (min_x, min_y, max_x, max_y) = (word(6)?, word(7)?, word(8)?, word(9)?);
    let (width, height) = (rect.right.saturating_sub(rect.left), rect.bottom.saturating_sub(rect.top));
    let fit = |value: i32, min: i32, max: i32| value.min(max).max(min).max(0);
    Some(Rect { left: rect.left, top: rect.top, right: rect.left.saturating_add(fit(width, min_x, max_x)), bottom: rect.top.saturating_add(fit(height, min_y, max_y)) })
}
