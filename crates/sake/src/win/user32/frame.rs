//! 枠つきのウィンドウの大きさ: GetSystemMetrics・AdjustWindowRectEx・AdjustWindowRect・GetWindowRect・
//! GetClientRect・ClientToScreen・ScreenToClient・GetMenu と、枠の幅 ([`insets`])・WM_GETMINMAXINFO の初めの値 ([`min_max`])。
//!
//! 96 DPI の Windows 実機で、題名の欄のある枠は左右と下が 8、上が 8 + 題名の欄の 23。
//! WS_THICKFRAME だけの枠は 7。点の移動と枠の拡張は 32 ビットで回る。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use super::api::window_or_fail;
use super::input::SCREEN;
use super::input::api::OTHER_APP_WINDOW;
use super::{Point, Rect, Window};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, At, FirstUse, Measured, TRUE, api, unsupported};
use crate::win::user32::desktop;
use crate::win::error::WinError;
use crate::win::{Reply, access_violation};

/// 枠の大きさの関数。
pub static APIS: [Api; 8] = [
    api!(User32, "GetSystemMetrics", get_system_metrics, crate::win::api::FirstUse::Metrics),
    api!(User32, "AdjustWindowRectEx", adjust_window_rect_ex, crate::win::api::FirstUse::CALLED),
    api!(User32, "AdjustWindowRect", adjust_window_rect, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetWindowRect", get_window_rect, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetClientRect", get_client_rect),
    api!(User32, "ClientToScreen", client_to_screen),
    api!(User32, "ScreenToClient", screen_to_client),
    api!(User32, "GetMenu", get_menu),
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
/// 枠の幅を決める様式と、枠に関わらない様式 (これら以外の様式の枠は測っていない)。
const KNOWN_STYLES: u32 = WS_POPUP | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
/// WS_EX_WINDOWEDGE。
pub const WS_EX_WINDOWEDGE: u32 = 0x0000_0100;
/// WS_EX_CLIENTEDGE。
const WS_EX_CLIENTEDGE: u32 = 0x0000_0200;
/// WS_EX_STATICEDGE。
const WS_EX_STATICEDGE: u32 = 0x0002_0000;

/// 枠の大きさを変えない拡張の様式: WS_EX_ACCEPTFILES・WS_EX_CONTROLPARENT・WS_EX_APPWINDOW (Windows 実機 guest/exbits.golden:
/// AdjustWindowRectEx の長方形も、作った重なるウィンドウの長方形も拡張の様式 0 と同じで、GetWindowLongA はそのまま返す)。
const FRAME_NEUTRAL_EX: u32 = 0x0000_0010 | 0x0001_0000 | 0x0004_0000;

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
    /// まだ起きていない (前に呼んだ user32 の関数は、測った前置き [`FirstUse::Prefix`] の測った関数 だけ)。
    #[default]
    Pending,
    /// 起きた。
    Done,
    /// まだ起きていないが、測っていない user32 の関数を先に呼んだ (それが準備を済ませたかは測っていない)。
    Unknown,
}

/// GetSystemMetrics だけで使える LoadStringW の観測を、共有する呼出しの状態と区別する。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum History {
    #[default]
    Pending,
    SharedPending,
    WidePending,
    Done,
    Unknown,
}

impl History {
    /// # 契約
    /// - 後: 未処理の実測の準備か
    const fn awaiting(self) -> bool {
        matches!(self, Self::Pending | Self::SharedPending | Self::WidePending)
    }

    /// # 契約
    /// - 前: LoadStringW 後の観測
    /// - 後: 空の前置きなら W 限定の未処理、共有の前置きと混じれば不明。済みと不明は変えない
    const fn after_wide(self) -> Self {
        match self {
            Self::Pending => Self::WidePending,
            Self::SharedPending => Self::Unknown,
            Self::WidePending | Self::Done | Self::Unknown => self,
        }
    }

    /// # 契約
    /// - 前: 共有する準備に対して測った別の呼出し
    /// - 後: 未処理なら共有の前置き、W と混じれば不明。済みと不明は変えない
    const fn after_shared_prefix(self) -> Self {
        match self {
            Self::Pending => Self::SharedPending,
            Self::WidePending => Self::Unknown,
            Self::SharedPending | Self::Done | Self::Unknown => self,
        }
    }

    /// # 契約
    /// - 前: 未測定の前置き
    /// - 後: 未処理なら不明。済みと不明は変えない
    const fn unmeasured(self) -> Self {
        if self.awaiting() { Self::Unknown } else { self }
    }

    /// # 契約
    /// - 後: 測った前置きなら [`History::after_shared_prefix`]、測っていなければ [`History::unmeasured`]
    const fn after_prefix(self, measured: Measured) -> Self {
        match measured {
            Measured::Yes => self.after_shared_prefix(),
            Measured::No => self.unmeasured(),
        }
    }

    /// # 契約
    /// - 後: 共有 API から見た準備。W 限定の観測は不明
    const fn for_shared_api(self) -> Once {
        match self {
            Self::Pending | Self::SharedPending => Once::Pending,
            Self::Done => Once::Done,
            Self::WidePending | Self::Unknown => Once::Unknown,
        }
    }
}

/// GetSystemMetrics の、プロセスで一度だけの準備。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MetricsOnce {
    /// プロセスで最初の GetSystemMetrics。
    called: History,
    /// プロセスで最初の [`ONCE_TRIGGERS`] の番号。
    sized: History,
}

/// GetSystemMetrics の一般の準備を先に済ませる実測の番号 (guest/metrics.c)。
const SM_CXSCREEN: i32 = 0;
/// 題名と幅の要求番号。生成表の SM_CYCAPTION は番号ではなく実測した高さ。
const CAPTION_INDEX: i32 = 4;
const SM_CXSIZE: i32 = 0x1E;
/// マウスがあるか (プロセスで最初の呼び出しの準備を済ませる、guest/oncemouse.golden)。
const SM_MOUSEPRESENT: i32 = 19;

/// 番号が、一度だけの準備 ([`ONCE_TRIGGERS`]) を共にするか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Trigger,
    Clean,
    Unknown,
}

/// # 契約
/// - 後: [`ONCE_TRIGGERS`] にあれば `Trigger`、[`ONCE_CLEAN`] の続きにあれば `Clean`、他は `Unknown` @test(the_metricfirst_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i32) -> Role)]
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
    /// user32 の関数を呼ぶ前に、その行の [`FirstUse`] で、まだ起きていない準備の観測を進める。測っていない関数の後なら
    /// `Unknown` にする。
    ///
    /// 測った前置き: 最初の GetSystemMetrics は guest/metricfirst.c (吉里吉里2 と同じ) と createerr.c・oncemenu.c・
    /// onceinfo.c・oncemisc.c・oncesetitem.c・onceinput.c・oncedraw.c・oncepeek.c・iconerr.c・iconfirst.c、
    /// 準備を共にする AdjustWindowRect・AdjustWindowRectEx・CreateWindowExA は onceadjust.c・onceadjustex.c・
    /// oncemetrics.c・oncepopup.c・frame.c。最初の SM_CXSIZE は guest/spi.c と spikrkr.c。
    ///
    /// # 契約
    /// - 後: user32 でない関数と GetSystemMetrics なら変えない。SystemParametersInfoA は準備を共にする前置き。LoadStringW は未処理の準備を GetSystemMetrics 限定の観測に移す。他の関数は、測った前置きでなければ未処理の準備を不明にする @test(the_metricfirst_scenario_translated_matches_windows) @test(sake::metricwide observed_metric_transitions_match_windows)
    /// - 変える: self
    pub const fn saw(&mut self, first_use: FirstUse) {
        if !self.called.awaiting() && !self.sized.awaiting() {
            return;
        }
        match first_use {
            FirstUse::Outside | FirstUse::Metrics => {}
            FirstUse::SharesMetrics => {
                self.called = self.called.after_shared_prefix();
                self.sized = self.sized.after_shared_prefix();
            }
            FirstUse::WideString => {
                // 実測の範囲は正の容量で戻る呼出し (全文・切詰め・空欄・ない塊)。
                // それ以外は LoadStringW の処理で End になり、後続のゲスト呼出しに進まない。
                self.called = self.called.after_wide();
                self.sized = self.sized.after_wide();
            }
            FirstUse::Prefix { called, sized } => {
                self.called = History::after_prefix(self.called, called);
                self.sized = History::after_prefix(self.sized, sized);
            }
        }
    }

    /// プロセスで最初の呼び出しの準備の状態。
    ///
    /// # 契約
    /// - 後: その状態 @test(the_spifirst_scenario_translated_matches_windows)
    #[must_use]
    pub const fn called(&self) -> Once {
        self.called.for_shared_api()
    }

    /// 最初の SM_CXSIZE と SPI_GETNONCLIENTMETRICS の準備の状態。
    ///
    /// # 契約
    /// - 後: その状態 @test(the_spifirst_scenario_translated_matches_windows)
    #[must_use]
    pub const fn sized(&self) -> Once {
        self.sized.for_shared_api()
    }

    /// プロセスで最初の GetSystemMetrics の準備を共にする関数 (AdjustWindowRect・AdjustWindowRectEx・CreateWindowExA) の `api` が、まだなら準備を済ませる。
    ///
    /// # 契約
    /// - 拒む: 準備の状態が分からない (測っていない user32 の関数の後) なら `api` の `End`
    /// - 後: まだなら `Done` にして真 (呼び手が最後のエラーを 0 にする)、済んでいれば偽 @test(sake::guests onceadjust::the_default_host_matches_windows) @test(sake::guests oncemetrics::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(sake::guests onceadjust::the_default_host_matches_windows)
    pub fn first(&mut self, api: &'static str) -> Result<bool, End> {
        match self.called() {
            Once::Pending => {
                self.called = History::Done;
                Ok(true)
            }
            Once::Done => Ok(false),
            Once::Unknown => Err(unsupported(api, User32Case::FirstSharedMetricsCall)),
        }
    }

    /// 準備を済ませる (`sized` なら最初の SM_CXSIZE の準備も)。
    ///
    /// # 契約
    /// - 後: プロセスで最初の呼び出しの準備を `Done` にし、`sized` なら最初の SM_CXSIZE の準備も `Done` にする @test(the_spifirst_scenario_translated_matches_windows)
    /// - 変える: self
    pub const fn done(&mut self, sized: bool) {
        self.called = History::Done;
        if sized {
            self.sized = History::Done;
        }
    }

    /// 最初の SM_CXSCREEN は一般の準備だけを済ませる。W の後の SM_CYCAPTION は幅の観測を残す。
    /// # 契約
    /// - 前: 通る GetSystemMetrics の番号と幅の準備を消費するか
    /// - 後: 一般と消費する幅の準備を済ませる。後続の W の観測範囲を広げない
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, i32, bool))]
    fn finish_metric(&mut self, index: i32, sized: bool) {
        let seed = self.called == History::Pending && index == SM_CXSCREEN;
        let caption_after_wide = self.sized == History::WidePending && index == CAPTION_INDEX;
        if !sized && !seed && !caption_after_wide {
            self.sized = self.sized.after_shared_prefix();
        }
        self.done(sized);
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
    /// - 後: 枠の幅だけ外へ広げた長方形 (32 ビットで回る) @test(the_frame_scenario_translated_matches_windows)
    #[must_use]
    pub const fn window(self, rect: Rect) -> Rect {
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
/// - 拒む: 測っていない様式 (WS_CHILD、スクロールバー、WS_EX_WINDOWEDGE・WS_EX_CLIENTEDGE・WS_EX_STATICEDGE と枠に関わらない [`FRAME_NEUTRAL_EX`] 以外の拡張の様式など) は `api` の `End`
/// - 後: 96 DPI で題名つきは 8、太い枠のみは 7、WS_BORDER は 1、WS_DLGFRAME は 3、どちらも太い枠と合わせれば 8。上には題名とメニューの高さ、WS_EX_CLIENTEDGE なら四辺に SM_CXEDGE を足し、WS_EX_STATICEDGE は枠の族なら四辺から 1 を引き、無ければ 1 を足す。[`FRAME_NEUTRAL_EX`] は幅を変えない @test(the_frame_scenario_translated_matches_windows) @test(sake::guests exbits::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, u32, u32, bool) -> Result<Insets, End>)]
pub fn insets(api: &'static str, style: u32, ex_style: u32, menu: bool) -> Result<Insets, End> {
    if style & !KNOWN_STYLES != 0 {
        return Err(unsupported(api, User32Case::UnmeasuredStyleFrame));
    }
    if ex_style & !(WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_STATICEDGE | FRAME_NEUTRAL_EX) != 0 {
        return Err(unsupported(api, User32Case::UnmeasuredExtendedStyleFrame));
    }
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
    if ex_style & WS_EX_STATICEDGE != 0 {
        let family = style & WS_THICKFRAME != 0 || edges == WS_DLGFRAME || edges == WS_CAPTION;
        if family {
            border = border.saturating_sub(1);
            top = top.saturating_sub(1);
        } else {
            border = border.saturating_add(1);
            top = top.saturating_add(1);
        }
    }
    Ok(Insets { border, top })
}

/// ウィンドウ `window` の枠 (メニューは無い)。
///
/// # 契約
/// - 拒む: [`insets`] の拒む様式は `api` の `End`
/// - 後: その様式の枠の幅 @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
pub fn window_insets(api: &'static str, window: &Window) -> Result<Insets, End> {
    insets(api, window.style, window.ex_style, false)
}

/// WM_GETMINMAXINFO に入れて渡す初めの値 (MINMAXINFO の 40 バイト)。
///
/// # 契約
/// - 後: ptReserved は 0、ptMaxSize は画面を枠の幅だけ四方に広げた大きさ、ptMaxPosition は枠の幅の負、ptMinTrackSize・ptMaxTrackSize は SM_CXMINTRACK・SM_CXMAXTRACK の組 @test(the_frame_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(Insets) -> Vec<u8>)]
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
    crate::guest::le_bytes(&words)
}

/// # 契約
/// - 拒む: 測った範囲の外の番号、最後のエラーを 0 以外へ変える番号の一度だけの準備、プロセスで最初の呼び出しが測っていない番号か測っていない user32 の関数の後、一度だけの準備がまだなのに準備を共にするか測っていない番号は `End`
/// - 後: 測った値を返す。最後のエラーはプロセスで最初の呼び出しとプロセスで最初の SM_CXSIZE (と準備を共にする番号) なら 0、他は番号の測った通り (多くは変えない、0x61-0x17FF・0x1801-0x1FFF・0x2007-0x2710・-0x100 から -1 は ERROR_INVALID_PARAMETER、SM_MEDIACENTER は ERROR_FILE_NOT_FOUND) @test(the_metrics_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備を済ませた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_system_metrics(ctx: &mut Ctx<'_, '_, User>, (index,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GetSystemMetrics";
    let index = index.cast_signed();
    let found = MEASURED_METRICS.partition_point(|metric| metric.last < index);
    if VARYING_METRICS.contains(&index) {
        return Err(unsupported(API, User32Case::VaryingIndex));
    }
    let Some(metric) = MEASURED_METRICS.get(found).copied().filter(|metric| metric.first <= index) else {
        return Err(unsupported(API, User32Case::IndexOutsideMeasured));
    };
    let value = metric.value.cast_unsigned();
    let (called, sized) = metric_preparation(ctx.dll().metrics, index, role(index))?;
    let error = match (called || sized, metric.error) {
        (true, None | Some(WinError::SUCCESS)) => Some(WinError::SUCCESS),
        (true, Some(_)) => return Err(unsupported(API, User32Case::LastErrorSetupIndex)),
        (false, error) => error,
    };
    ctx.dll_mut().metrics.finish_metric(index, sized);
    match error {
        Some(error) => ctx.fail(error, value),
        None => Ok(Reply::Return(value)),
    }
}

/// 二つの準備のうち、この GetSystemMetrics が消費するもの。W 経由では実測した番号だけ。
///
/// # 契約
/// - 前: role は index の測った幅の準備の役割
/// - 拒む: 未測定の番号、履歴、一度だけの準備は End
/// - 後: 一般の準備と幅の準備を消費するか。状態を変えない @test(sake::metricwide observed_metric_transitions_match_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(MetricsOnce, i32, Role) -> Result<(bool, bool), End>)]
fn metric_preparation(once: MetricsOnce, index: i32, role: Role) -> Result<(bool, bool), End> {
    const API: &str = "GetSystemMetrics";
    let called = match once.called {
        // 0・SM_CXSIZE・SM_MIDEASTENABLED は従来の実測、SM_MOUSEPRESENT は guest/oncemouse.golden。題名は空の前置きか W だけで測った。
        History::Pending | History::SharedPending if matches!(index, SM_CXSCREEN | SM_CXSIZE | SM_MOUSEPRESENT | 0x4A) => true,
        History::Pending | History::WidePending if index == CAPTION_INDEX => true,
        History::Pending | History::SharedPending => return Err(unsupported(API, User32Case::FirstCallUnmeasuredIndex)),
        History::WidePending | History::Unknown => return Err(unsupported(API, User32Case::FirstCallAfterUnmeasured)),
        History::Done => false,
    };
    let sized = match (once.sized, role) {
        (History::Pending | History::SharedPending, Role::Trigger) => true,
        (History::WidePending, Role::Trigger) if index == SM_CXSIZE => true,
        (History::Done, _) | (_, Role::Clean) => false,
        (_, Role::Unknown) => return Err(unsupported(API, User32Case::SharedSetupOrUnmeasured)),
        (History::WidePending | History::Unknown, Role::Trigger) => return Err(unsupported(API, User32Case::SharedSetupIndexAfterUnmeasured)),
    };
    Ok((called, sized))
}

/// `addr` の RECT を読み、`insets` の枠だけ広げて書き戻す。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 枠の幅が全てゼロなら矩形に触れず TRUE。他は読み書きできれば広げた長方形を書いて TRUE。できなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, Insets) -> Result<Reply, End>)]
fn grow(ctx: &mut Ctx<'_, '_, User>, addr: u32, insets: Insets) -> Result<Reply, End> {
    // 実機は枠の幅が全てゼロ (様式 0・WS_POPUP・WS_CHILD でメニュー無しなど) なら矩形を読みも
    // 書きもせず TRUE を返す — NULL でも縁またぎでもアクセス不可でも違反にならない (membad
    // プローブの awr.null/freed/edge と awrprobe5/6 の読み取り専用の測定)。
    if insets.border == 0 && insets.top == 0 {
        return Ok(Reply::Return(TRUE));
    }
    // 枠のある様式では矩形をその場で逐語に読み直して書き戻す — 最初に触るのは +4 (top) で、
    // 読めなくても書けなくても同じ番地で violation になる (membad プローブの awr.ones は
    // mem=手+4、awr.readonly も mem=矩形+4 で ip が一致する)。残りの語の順は測っていない。
    let at = ctx.at();
    for order in [1u32, 0, 2, 3] {
        let at_word = addr.wrapping_add(4u32.wrapping_mul(order));
        let value = match abi::read_value::<u32>(ctx.core().process, ctx.env(), Va::new(at_word)).or_fault()? {
            Ok(value) => value.cast_signed(),
            Err(fault) => return Ok(Reply::Raise(access_violation(at.eip, fault))),
        };
        let grown = match order {
            1 => value.wrapping_sub(insets.top),
            0 => value.wrapping_sub(insets.border),
            _ => value.wrapping_add(insets.border),
        };
        if let Err(fault) = abi::write_u32(ctx.core().process, ctx.env(), Va::new(at_word), grown.cast_unsigned()).or_fault()? {
            return Ok(Reply::Raise(access_violation(at.eip, fault)));
        }
    }
    Ok(Reply::Return(TRUE))
}

/// `addr` へ長方形 `rect` を書き、`value` を返す。書けなければ `at` の呼び出しの例外。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `value`、書けなければ access violation @test(the_frame_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, At, u32, Rect, u32) -> Result<Reply, End>)]
pub(super) fn write_rect(ctx: &mut Ctx<'_, '_, User>, at: At, addr: u32, rect: Rect, value: u32) -> Result<Reply, End> {
    match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &rect.bytes()).or_fault()? {
        Ok(()) => Ok(Reply::Return(value)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// # 契約
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: 長方形をその様式の枠だけ広げて TRUE。最後のエラーは、プロセスで最初の GetSystemMetrics の準備がまだなら済ませて 0 にし、他は変えない。読み書きできなければ access violation @test(sake::guests onceadjustex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備を済ませた後で、最後のエラーを書くか長方形を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn adjust_window_rect_ex(ctx: &mut Ctx<'_, '_, User>, (rect, style, menu, ex_style): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    adjust("AdjustWindowRectEx", ctx, at, [rect, style, menu, ex_style])
}

/// # 契約
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: 拡張の様式を 0 にした AdjustWindowRectEx と同じ。ただしプロセスで最初の GetSystemMetrics の準備がまだなら済ませて、最後のエラーを 0 にする @test(sake::guests onceadjust::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備を済ませた後で、最後のエラーを書くか長方形を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn adjust_window_rect(ctx: &mut Ctx<'_, '_, User>, (rect, style, menu): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    adjust("AdjustWindowRect", ctx, at, [rect, style, menu, 0])
}

/// AdjustWindowRect・AdjustWindowRectEx (`api`) の共通の処理。
///
/// # 契約
/// - 拒む: [`insets`] の拒む様式、[`MetricsOnce::first`] の拒むものなら `End`
/// - 後: プロセスで最初の GetSystemMetrics の準備がまだなら済ませて最後のエラーを 0 にし、長方形をその様式の枠だけ広げて TRUE。読み書きできなければ access violation @test(sake::guests onceadjust::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 準備を済ませた後で、最後のエラーを書くか長方形を書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&str, &mut Ctx<User>, At, [u32; 4]) -> Result<Reply, End>)]
fn adjust(api: &'static str, ctx: &mut Ctx<'_, '_, User>, _at: At, [rect, style, menu, ex_style]: [u32; 4]) -> Result<Reply, End> {
    let insets = insets(api, style, ex_style, menu != 0)?;
    if ctx.dll_mut().metrics.first(api)? {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    grow(ctx, rect, insets)
}

/// `hwnd` の長方形 (`pick` が選ぶ) を `rect` に書く。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: デスクトップは画面の全体を書いて TRUE (guest/desktopwin.golden)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。他のアプリの窓はゼロの長方形。あれば選んだ長方形を書いて TRUE。書けなければ ERROR_INVALID_WINDOW_HANDLE で FALSE (membad プローブの winrect.null/ro — 違反を起こさない) @test(sake::guests desktopwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーか長方形を書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, fn(&Window) -> Rect) -> Result<Reply, End>)]
fn put_rect(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, rect: u32, pick: fn(&Window) -> Rect) -> Result<Reply, End> {
    if hwnd == desktop::DESKTOP {
        let at = ctx.at();
        return write_rect(ctx, at, rect, desktop::desktop_rect(), TRUE);
    }
    // 実機は他のアプリの窓でも読み出しに成功する (membad プローブの winrect.control) —
    // 幾何は環境の値なのでゼロの長方形を書く。
    let picked = if hwnd == OTHER_APP_WINDOW {
        Rect { left: 0, top: 0, right: 0, bottom: 0 }
    } else {
        let window = match window_or_fail(ctx, hwnd, 0)? {
            Ok(window) => window,
            Err(reply) => return Ok(reply),
        };
        pick(window)
    };
    // 実機は書けない出力先を ERROR_INVALID_WINDOW_HANDLE で FALSE とする
    // (違反を起こさない — membad プローブの winrect.null/ro・clientr.ro)。
    match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &picked.bytes()).or_fault()? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(_) => ctx.fail(WinError::INVALID_WINDOW_HANDLE, 0),
    }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 画面の座標のウィンドウの長方形を書いて TRUE。他のアプリの窓はゼロの長方形。無いウィンドウや書けない出力先は ERROR_INVALID_WINDOW_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (u32, u32)) -> Result<Reply, End> {
    put_rect(ctx, hwnd, rect, |window| window.window)
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 左上を 0,0 にしたクライアントの長方形を書いて TRUE。他のアプリの窓はゼロの長方形。無いウィンドウや書けない出力先は ERROR_INVALID_WINDOW_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_client_rect(ctx: &mut Ctx<'_, '_, User>, (hwnd, rect): (u32, u32)) -> Result<Reply, End> {
    put_rect(ctx, hwnd, rect, |window| {
        let (width, height) = window.client.size();
        Rect { left: 0, top: 0, right: width.cast_signed(), bottom: height.cast_signed() }
    })
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 点にクライアントの左上の画面の座標を足して TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn client_to_screen(ctx: &mut Ctx<'_, '_, User>, (hwnd, point): (u32, u32)) -> Result<Reply, End> {
    move_point(ctx, hwnd, point, Rect::to_screen)
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 点からクライアントの左上の画面の座標を引いて TRUE。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn screen_to_client(ctx: &mut Ctx<'_, '_, User>, (hwnd, point): (u32, u32)) -> Result<Reply, End> {
    move_point(ctx, hwnd, point, Rect::to_client)
}

/// クライアントの左上を原点として点の座標を変換する。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 点を動かして TRUE (32 ビットで回る)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE (点は変えない)。読み書きできなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32, fn(Rect, Point) -> Point) -> Result<Reply, End>)]
fn move_point(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, point: u32, convert: fn(Rect, Point) -> Point) -> Result<Reply, End> {
    let client = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window.client,
        Err(reply) => return Ok(reply),
    };
    let [x, y] = match ctx.read_or_raise::<[u32; 2]>(Va::new(point))? {
        Ok(words) => words.map(u32::cast_signed),
        Err(reply) => return Ok(reply),
    };
    let moved = convert(client, Point { x, y });
    write_point(ctx, point, [moved.x, moved.y])
}

/// POINT を書いて TRUE。書けなければ access violation。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: `addr` へ x と y を書いて TRUE。書けなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, [i32; 2]) -> Result<Reply, End>)]
pub(super) fn write_point(ctx: &mut Ctx<'_, '_, User>, addr: u32, point: [i32; 2]) -> Result<Reply, End> {
    let at = ctx.at();
    let bytes: Vec<u8> = crate::guest::le_bytes(&point);
    match abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &bytes).or_fault()? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(fault) => Ok(Reply::Raise(access_violation(at.eip, fault))),
    }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: あるウィンドウには作成に渡したメニュー (無ければ 0。子のウィンドウは子の番号。最後のエラーは変えない)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests childmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_menu(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    match window_or_fail(ctx, hwnd, 0)? {
        Ok(_) => Ok(Reply::Return(ctx.dll().window(hwnd).map_or(0, |window| super::family::menu_field(window.family, window.menu.as_ref().map(|menu| menu.handle))))),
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
const CAPTIONED_POPUP: u32 = CAPTIONED_POPUP_BODY | WS_CLIPSIBLINGS;
/// 題名の欄・システムメニュー・最小化のボタン (ポップアップの WS_CLIPSIBLINGS を除いた様式)。
const CAPTIONED_POPUP_BODY: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
/// 重なるウィンドウの作れる様式。大きさを変える枠と最大化のボタン (WS_OVERLAPPEDWINDOW) も受ける (guest/thickframe.golden)。
const OVERLAPPED_STYLES: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_THICKFRAME | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;

/// CreateWindowExA が決める様式と長方形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// ウィンドウの様式。
    pub style: u32,
    /// 拡張の様式。
    pub ex_style: u32,
    /// 画面の座標のウィンドウの長方形 (WM_GETMINMAXINFO の前)。
    pub rect: Rect,
    /// 重なるウィンドウか (メニューを持て、IDI_APPLICATION のアイコンで最後のエラーを書き、作った後で大きさを知らせる)。
    pub overlapped: bool,
    /// WM_GETMINMAXINFO を送り、大きさを追う大きさの範囲に収めるか (重なるウィンドウと、大きさを変える枠のポップアップ)。
    pub min_max: bool,
}

/// CreateWindowExA の様式 `style`・`ex_style` と位置・大きさ `[x, y, cx, cy]` から決めるもの。
///
/// # 契約
/// - 拒む: 隠れたポップアップ ([`popup_frame`] の受ける様式) と、題名の欄のある隠れた重なるウィンドウ以外の様式、重なるウィンドウの [`FRAME_NEUTRAL_EX`] 以外の拡張の様式、四つの全てでないポップアップの CW_USEDEFAULT、重なるウィンドウの位置の片方だけか大きさの CW_USEDEFAULT は `End`
/// - 後: ポップアップは WS_CLIPSIBLINGS を足し、拡張の様式と WM_GETMINMAXINFO を送るかは [`popup_frame`]。長方形はそのままで、四つとも CW_USEDEFAULT なら左上 (0, 0) と大きさ 0 @test(sake::guests popdefault::the_default_host_matches_windows)。重なるウィンドウは WS_CLIPSIBLINGS と WS_EX_WINDOWEDGE を足し (渡した拡張の様式は残す。guest/exbits.golden)、CW_USEDEFAULT の位置を決まった位置にして WM_GETMINMAXINFO を送る @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32, [u32; 4]) -> Result<Placement, End>)]
pub fn placement(style: u32, ex_style: u32, [x, y, cx, cy]: [u32; 4]) -> Result<Placement, End> {
    const API: &str = "CreateWindowExA";
    let overlapped = style & WS_POPUP == 0;
    // 重なるウィンドウの枠に関わらない拡張の様式だけを測った (guest/exbits.golden)。
    if ex_style & !FRAME_NEUTRAL_EX != 0 || (ex_style != 0 && !overlapped) {
        return Err(unsupported(API, User32Case::ExtendedStyle));
    }
    let (style, ex_style, (left, top), (cx, cy)) = if overlapped {
        if [cx, cy].contains(&CW_USEDEFAULT) {
            return Err(unsupported(API, User32Case::DefaultSize));
        }
        let style = overlapped_style(style).ok_or(unsupported(API, User32Case::OtherOverlappedStyle))?;
        let origin = match (x == CW_USEDEFAULT, y == CW_USEDEFAULT) {
            (true, true) => DEFAULT_POSITION,
            (false, false) => (x.cast_signed(), y.cast_signed()),
            (true, false) | (false, true) => return Err(unsupported(API, User32Case::DefaultOnlyOneCoordinate)),
        };
        (style | WS_CLIPSIBLINGS, WS_EX_WINDOWEDGE | ex_style, origin, (cx, cy))
    } else {
        // 実機で測った様式: 枠の無いポップアップと、題名の欄・システムメニュー・最小化のボタンのあるポップアップ (Delphi の
        // TApplication の WS_CLIPSIBLINGS 付きと、guest/popdefault.golden の WS_CLIPSIBLINGS 無し)。どちらも WS_CLIPSIBLINGS を
        // 足し (guest/popdefault.golden の style)、題名の欄があれば WS_EX_WINDOWEDGE を足す (guest/delphiapp.golden)。
        // 最大化のボタン・大きさを変える枠を足したもの (guest/popsized.golden の maximizable・thick) も同じく WS_EX_WINDOWEDGE を
        // 足し、大きさを変える枠のあるものだけが WM_GETMINMAXINFO を受ける。
        let Some((ex_style, min_max)) = popup_frame(style) else { return Err(unsupported(API, User32Case::OtherThanHiddenPopup)) };
        let (origin, size) = popup_default([x, y, cx, cy]).ok_or(unsupported(API, User32Case::PopupDefaultPosition))?;
        let rect = Rect { left: origin.0, top: origin.1, right: origin.0.saturating_add(size.0.cast_signed()), bottom: origin.1.saturating_add(size.1.cast_signed()) };
        return Ok(Placement { style: style | WS_CLIPSIBLINGS, ex_style, rect, overlapped, min_max });
    };
    let rect = Rect { left, top, right: left.saturating_add(cx.cast_signed()), bottom: top.saturating_add(cy.cast_signed()) };
    Ok(Placement { style, ex_style, rect, overlapped, min_max: true })
}

/// ポップアップの様式 `style` の拡張の様式と、WM_GETMINMAXINFO を送るか。
///
/// # 契約
/// - 拒む: WS_POPUP・WS_CLIPCHILDREN・WS_CLIPSIBLINGS の他が、枠の無いもの、題名の欄・システムメニュー・最小化のボタン、それに最大化のボタンか大きさを変える枠 (か両方) を足したもの以外 (Windows で測っていない) なら `None`
/// - 後: 枠の無いものは (0, 偽)。題名の欄のあるものは WS_EX_WINDOWEDGE と、大きさを変える枠があるときだけ真 (guest/popsized.golden の maximizable・captioned・thick・plain) @test(sake::guests popsized::the_default_host_matches_windows) @kani(user_popup_frame)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<(u32, bool)>)]
#[must_use]
pub const fn popup_frame(style: u32) -> Option<(u32, bool)> {
    let body = style & !(WS_POPUP | WS_CLIPCHILDREN | WS_CLIPSIBLINGS);
    if body == 0 {
        return Some((0, false));
    }
    if body & !(WS_MAXIMIZEBOX | WS_THICKFRAME) == CAPTIONED_POPUP_BODY {
        return Some((WS_EX_WINDOWEDGE, body & WS_THICKFRAME != 0));
    }
    None
}

/// ポップアップの位置と大きさ `[x, y, cx, cy]` の、CW_USEDEFAULT を除いた左上と大きさ。
///
/// # 契約
/// - 拒む: CW_USEDEFAULT が四つの全てでも、どれでもないのでもなければ (Windows で測っていない) `None`
/// - 後: 四つとも CW_USEDEFAULT なら左上 (0, 0) と大きさ 0 (guest/popdefault.golden の window)。どれでもなければ渡した値 @test(sake::guests popdefault::the_default_host_matches_windows) @kani(user_popup_default_placement)
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn([u32; 4]) -> Option<((i32, i32), (u32, u32))>)]
#[must_use]
pub fn popup_default(given: [u32; 4]) -> Option<((i32, i32), (u32, u32))> {
    let defaults = given.iter().filter(|value| **value == CW_USEDEFAULT).count();
    let [x, y, cx, cy] = given;
    match defaults {
        0 => Some(((x.cast_signed(), y.cast_signed()), (cx, cy))),
        4 => Some(((0, 0), (0, 0))),
        _ => None,
    }
}

/// 題名の欄・システムメニュー・最小化のボタンのあるポップアップ (実機で測った Delphi の TApplication の様式) か。
///
/// # 契約
/// - 後: WS_POPUP があり、WS_POPUP と WS_CLIPCHILDREN の他が `CAPTIONED_POPUP` なら真 @test(the_delphiapp_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32) -> bool)]
pub const fn is_captioned_popup(style: u32) -> bool {
    style & WS_POPUP != 0 && style & !(WS_POPUP | WS_CLIPCHILDREN) == CAPTIONED_POPUP
}

/// 大きさを変える枠と最大化のボタンのある重なるウィンドウ (WS_OVERLAPPEDWINDOW と、CreateWindowExA が足す WS_CLIPSIBLINGS)。
const OVERLAPPED_WINDOW: u32 = WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_CLIPSIBLINGS;

/// システムメニューを Windows 実機で測った様式か: 題名の欄のあるポップアップ (guest/delphiapp.golden) と、WS_OVERLAPPEDWINDOW の
/// 重なるウィンドウ (WS_CLIPCHILDREN はあってもなくても。guest/sysmenuthick.golden)。どちらも項目は同じ 7 つ。
///
/// # 契約
/// - 後: [`is_captioned_popup`] か、WS_POPUP が無く WS_CLIPCHILDREN の他が WS_OVERLAPPEDWINDOW | WS_CLIPSIBLINGS なら真 @test(sake::guests sysmenuthick::the_default_host_matches_windows) @kani(user_measured_system_menu_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32) -> bool)]
#[must_use]
pub const fn has_measured_system_menu(style: u32) -> bool {
    is_captioned_popup(style) || (style & WS_POPUP == 0 && style & !WS_CLIPCHILDREN == OVERLAPPED_WINDOW)
}

/// WM_GETMINMAXINFO の答え `info` (MINMAXINFO の 40 バイト) の追う大きさの範囲に収めた長方形 `rect`。
///
/// # 契約
/// - 拒む: 40 バイトでなければ `None`
/// - 後: 幅と高さを ptMaxTrackSize 以下、ptMinTrackSize 以上にした (左上は同じ) 長方形 @test(the_frame_scenario_translated_matches_windows)
/// - 失敗: 何も変えない @test(the_frame_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(Rect, &[u8]) -> Option<Rect>)]
pub fn track(rect: Rect, info: &[u8]) -> Option<Rect> {
    let words: [u8; 40] = info.try_into().ok()?;
    let word = |at: usize| words.as_chunks::<4>().0.get(at).map(|bytes| i32::from_le_bytes(*bytes));
    let (min_x, min_y, max_x, max_y) = (word(6)?, word(7)?, word(8)?, word(9)?);
    let (width, height) = (rect.right.saturating_sub(rect.left), rect.bottom.saturating_sub(rect.top));
    let fit = |value: i32, min: i32, max: i32| value.min(max).max(min).max(0);
    Some(Rect { left: rect.left, top: rect.top, right: rect.left.saturating_add(fit(width, min_x, max_x)), bottom: rect.top.saturating_add(fit(height, min_y, max_y)) })
}

mod styles;
pub use styles::overlapped_style;

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
