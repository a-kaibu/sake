//! ウィンドウの標準のスクロールバーの範囲: GetScrollInfo と、comctl32 の FlatSB_SetScrollInfo が使う SetScrollInfo の処理。
//!
//! Windows 実機 (guest/flatsb.golden。スクロールバーの様式の無い隠れたウィンドウ) で測った決まり:
//! - 範囲を一度も置いていないウィンドウは範囲の入れ物を持たず、GetScrollInfo は何も書かず ERROR_NO_SCROLLBARS で FALSE。
//! - 片方に範囲を置くと入れ物を作り、もう片方は 0 から 100 (大きさ 0、位置 0)。
//! - 大きさ (nPage) は範囲の幅 + 1 に収める。空の範囲 (0 から 0) なら 1 まで。
//! - 置いた後に縦横の両方の範囲が 0 から 0 なら入れ物を無くし、最後のエラーは ERROR_NO_SCROLLBARS。残れば 0。答えは位置の 0。
//! - ウィンドウの様式と長方形は変わらず、メッセージは送らない (まだ尋ねていない題名の欄のアイコンだけを尋ねる
//!   ([`super::caption::ask_icons`]))。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::{Reply, abi::{self, Guest}, state};

use super::Hwnd;
use super::seq::{self, Done, Step};

/// スクロールバーの範囲の関数。
pub static APIS: [Api; 1] = [
    api!(User32, "GetScrollInfo", get_scroll_info),
];

/// SCROLLINFO の大きさ。
const INFO_SIZE: u32 = 28;
/// SCROLLINFO の測った fMask (SIF_RANGE | SIF_PAGE | SIF_POS | SIF_TRACKPOS)。
const INFO_ALL: u32 = 0x17;
/// WS_HSCROLL | WS_VSCROLL。
const WS_SCROLLS: u32 = 0x0030_0000;

/// 一本のスクロールバーの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bar {
    /// 最小の位置。
    pub min: i32,
    /// 最大の位置。
    pub max: i32,
    /// 見えている大きさ。
    pub page: u32,
    /// 位置。
    pub pos: i32,
}

/// ウィンドウの縦横の標準のスクロールバーの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bars {
    /// 横 (SB_HORZ)。
    pub horizontal: Bar,
    /// 縦 (SB_VERT)。
    pub vertical: Bar,
}

/// どちらのスクロールバーか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// SB_HORZ。
    Horizontal,
    /// SB_VERT。
    Vertical,
}

/// 番号 `bar` (SB_HORZ 0・SB_VERT 1) のスクロールバー。
///
/// # 契約
/// - 拒む: 他の番号なら `None`
/// - 後: その側 @test(sake::guests flatsb::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<Side>)]
const fn side(bar: u32) -> Option<Side> {
    match bar {
        0 => Some(Side::Horizontal),
        1 => Some(Side::Vertical),
        _ => None,
    }
}

/// 今の範囲 `bars` の `side` に、大きさ `page` の空の範囲 (0 から 0、位置 0) を置いた後の範囲。
///
/// # 契約
/// - 拒む: 置いた後に縦横の両方の範囲が 0 から 0 なら `None` (範囲の入れ物を無くす)
/// - 後: `side` は 0 から 0、大きさは 1 までに収めた `page`、位置 0。もう片方は前のまま (無かったら 0 から 100) @test(sake::guests flatsb::the_default_host_matches_windows) @kani(user_scroll_set_empty)
///
/// 篩型で絞らない: 範囲と大きさはどの値でも (比べて写すだけ)
#[flux_rs::spec(fn(Option<Bars>, Side, u32) -> Option<Bars>)]
pub(super) const fn set_empty(bars: Option<Bars>, side: Side, page: u32) -> Option<Bars> {
    const NEW: Bar = Bar { min: 0, max: 100, page: 0, pos: 0 };
    let old = match bars {
        Some(bars) => bars,
        None => Bars { horizontal: NEW, vertical: NEW },
    };
    let set = Bar { min: 0, max: 0, page: if page == 0 { 0 } else { 1 }, pos: 0 };
    let (bars, other) = match side {
        Side::Horizontal => (Bars { horizontal: set, vertical: old.vertical }, old.vertical),
        Side::Vertical => (Bars { horizontal: old.horizontal, vertical: set }, old.horizontal),
    };
    if other.min == 0 && other.max == 0 { None } else { Some(bars) }
}

/// 範囲の入れ物 `bars` の `side` を、fMask が [`INFO_ALL`] の SCROLLINFO に書く 7 語。
///
/// # 契約
/// - 後: 大きさ、fMask、`side` の最小・最大・大きさ・位置と、引いている位置 (引いていないので位置と同じ) @test(sake::guests flatsb::the_default_host_matches_windows) @kani(user_scroll_info_words)
///
/// 篩型で絞らない: 範囲はどの値でも (写すだけ)
#[flux_rs::spec(fn(Bars, Side) -> [u32; 7])]
const fn info_words(bars: Bars, side: Side) -> [u32; 7] {
    let bar = match side {
        Side::Horizontal => bars.horizontal,
        Side::Vertical => bars.vertical,
    };
    [INFO_SIZE, INFO_ALL, bar.min.cast_unsigned(), bar.max.cast_unsigned(), bar.page, bar.pos.cast_unsigned(), bar.pos.cast_unsigned()]
}

/// SCROLLINFO の先頭の二語 (cbSize と fMask) を確かめて、7 語を読む。
///
/// # 契約
/// - 拒む: 読めないか、大きさが 28 でないか、fMask が [`INFO_ALL`] でなければ `api` の `End`
/// - 後: 7 語 @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<[u32; 7], End>)]
fn read_info(ctx: &mut Ctx<'_, '_, User>, api: &'static str, info: u32) -> Result<[u32; 7], End> {
    let words = ctx.read_or_raise::<[u32; 7]>(Va::new(info))?.or(Err(unsupported(api, User32Case::ScrollInfoForm)))?;
    let [size, mask, ..] = words;
    if size != INFO_SIZE || mask != INFO_ALL {
        return Err(unsupported(api, User32Case::ScrollInfoForm));
    }
    Ok(words)
}

/// # 契約
/// - 拒む: 無いウィンドウ、SB_HORZ・SB_VERT の他、[`read_info`] の拒む SCROLLINFO、書けない SCROLLINFO なら `End`
/// - 後: 範囲の入れ物があれば範囲・大きさ・位置・引いている位置 (位置と同じ) を書いて最後のエラーを変えずに TRUE、無ければ何も書かず ERROR_NO_SCROLLBARS で FALSE @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_scroll_info(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, info): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetScrollInfo";
    let bars = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?.scroll;
    let side = side(bar).ok_or(unsupported(API, User32Case::ScrollBarOther))?;
    read_info(ctx, API, info)?;
    let Some(bars) = bars else { return ctx.fail(WinError::NO_SCROLLBARS, FALSE) };
    let bytes: Vec<u8> = crate::guest::le_bytes(&info_words(bars, side));
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(info), &bytes).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::ScrollInfoForm));
    }
    Ok(Reply::Return(TRUE))
}

/// SetScrollInfo の処理 (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、SB_HORZ・SB_VERT の他、[`read_info`] の拒む SCROLLINFO、0 から 0 で位置 0 でない範囲、見えるか、題名の欄が無いか、メニューか WS_HSCROLL・WS_VSCROLL のあるウィンドウ、描き直しを求めない (`redraw` が偽) のにまだアイコンを尋ねていないウィンドウなら `End`
/// - 後: [`set_empty`] の範囲にし、まだならアイコンを尋ね、最後のエラーを 0 (入れ物を無くしたら ERROR_NO_SCROLLBARS) にして 0 @test(sake::guests flatsb::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲を替えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn set_scroll_info(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar, info, redraw): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    super::paint::own(ctx, api, hwnd)?;
    let side = side(bar).ok_or(unsupported(api, User32Case::ScrollBarOther))?;
    let [_, _, min, max, page, pos, _] = read_info(ctx, api, info)?;
    if (min, max, pos) != (0, 0, 0) {
        return Err(unsupported(api, User32Case::ScrollRange));
    }
    let handle = Hwnd(hwnd);
    let window = ctx.dll_mut().windows.get_mut(&handle).ok_or(state("ウィンドウが無い"))?;
    let captioned = window.style & super::frame::WS_CAPTION == super::frame::WS_CAPTION;
    if window.visible || !captioned || window.style & WS_SCROLLS != 0 || window.menu.is_some() || (redraw == 0 && !window.caption_icons_asked) {
        return Err(unsupported(api, User32Case::ScrollWindowForm));
    }
    let bars = set_empty(window.scroll, side, page);
    window.scroll = bars;
    let asked = window.caption_icons_asked;
    let mut steps = if asked { Vec::new() } else { super::caption::ask_icons(ctx.dll_mut(), handle) };
    steps.push(if bars.is_some() { Step::Succeed } else { Step::Error(WinError::NO_SCROLLBARS) });
    seq::run(ctx, at.thread, steps, Done::Value(0))
}
