//! ウィンドウの標準のスクロールバーの範囲: GetScrollInfo と、comctl32 の FlatSB_SetScrollInfo が使う SetScrollInfo の処理。
//!
//! Windows 実機 (guest/flatsb.golden・qlieform.golden。スクロールバーの様式の無いウィンドウ) で測った決まり:
//! - 範囲を一度も置いていないウィンドウは範囲の入れ物を持たず、GetScrollInfo は何も書かず ERROR_NO_SCROLLBARS で FALSE。
//! - 片方に範囲を置くと入れ物を作り、もう片方は 0 から 100 (大きさ 0、位置 0)。
//! - 大きさ (nPage) は範囲の幅 + 1 に収める。空の範囲 (0 から 0) なら 1 まで。
//! - 置いた後に縦横の両方の範囲が 0 から 0 なら入れ物を無くし、最後のエラーは ERROR_NO_SCROLLBARS。残れば 0。答えは位置の 0。
//! - WM_NCCREATE の間は範囲を置くだけで、両方が空でも入れ物が残り、最後のエラーも変えない。
//! - ウィンドウの様式と長方形は変わらず、メッセージは送らない (まだ尋ねていない題名の欄のアイコンだけを尋ねる
//!   ([`super::caption::ask_icons`]))。メニューの行があれば、その後に WM_UAHINITMENU を、入れ物が残れば二度、無くなれば一度送る
//!   (guest/formmenu.golden)。
//! - 子 (guest/flatform.golden) は入れ物を無くさず、両方が 0 から 0 になるともう片方を 0 から 100 に戻す。最後のエラーは ERROR_INVALID_HANDLE。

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
pub(super) const WS_SCROLLS: u32 = 0x0030_0000;

/// どちらのスクロールバーか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// SB_HORZ。
    Horizontal,
    /// SB_VERT。
    Vertical,
}

/// スクロールバーの片方の範囲 (位置はどれも 0)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    /// 0 から 100、大きさ 0 (まだ置いていない)。
    Unset,
    /// 0 から 0、大きさ 0。
    Empty,
    /// 0 から 0、大きさ 1 (0 でない大きさは、範囲の幅 + 1 の 1 に収まる)。
    EmptyPaged,
}

/// ウィンドウの標準のスクロールバーの範囲の入れ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bars {
    /// SB_HORZ の範囲。
    pub horizontal: Range,
    /// SB_VERT の範囲。
    pub vertical: Range,
}

/// 縦横の両方の範囲が 0 から 0 になったときの、範囲の入れ物の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Emptied {
    /// 入れ物を無くす (作り終えた、題名の欄のあるウィンドウ)。
    Dropped,
    /// 両方の範囲を残す (作る間の、クライアントを決める前のウィンドウ)。
    Kept,
    /// 置いた側だけを残し、もう片方を初めの 0 から 100 に戻す (子)。
    OtherReset,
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

/// 範囲の入れ物 `scroll` の `side` に、大きさ `page` の空の範囲 (0 から 0、位置 0) を置いた後の入れ物。
///
/// # 契約
/// - 拒む: もう片方の範囲も 0 から 0 で、`emptied` が入れ物を無くすなら `None`
/// - 後: `side` に空の範囲を置いた入れ物 (大きさは 1 までに収める。もう片方は前のまま、入れ物が無かったか、両方が空になって `emptied` が戻すなら 0 から 100) @test(sake::guests flatform::the_default_host_matches_windows) @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests qlieform::the_default_host_matches_windows) @kani(user_scroll_set_empty)
///
/// 篩型で絞らない: 入れ物と大きさはどの値でも (比べて写すだけ)
#[flux_rs::spec(fn(Option<Bars>, Side, u32, Emptied) -> Option<Bars>)]
pub(super) const fn set_empty(scroll: Option<Bars>, side: Side, page: u32, emptied: Emptied) -> Option<Bars> {
    let old = match scroll {
        Some(old) => old,
        None => Bars { horizontal: Range::Unset, vertical: Range::Unset },
    };
    let placed = if page == 0 { Range::Empty } else { Range::EmptyPaged };
    let other = match side {
        Side::Horizontal => old.vertical,
        Side::Vertical => old.horizontal,
    };
    let other = match (other, emptied) {
        (Range::Unset, _) | (Range::Empty | Range::EmptyPaged, Emptied::Kept) => other,
        (Range::Empty | Range::EmptyPaged, Emptied::OtherReset) => Range::Unset,
        (Range::Empty | Range::EmptyPaged, Emptied::Dropped) => return None,
    };
    Some(match side {
        Side::Horizontal => Bars { horizontal: placed, vertical: other },
        Side::Vertical => Bars { horizontal: other, vertical: placed },
    })
}

/// 範囲の入れ物 `scroll` の `side` を、fMask が [`INFO_ALL`] の SCROLLINFO に書く 7 語。
///
/// # 契約
/// - 後: 大きさ、fMask、`side` の最小・最大・大きさ・位置と、引いている位置。空の範囲を置いた側は 0・0・1 までの大きさ、まだ置いていない側は 0・100・0。位置はどれも 0 @test(sake::guests flatsb::the_default_host_matches_windows) @kani(user_scroll_info_words)
///
/// 篩型で絞らない: 入れ物はどの値でも (写すだけ)
#[flux_rs::spec(fn(Bars, Side) -> [u32; 7])]
const fn info_words(scroll: Bars, side: Side) -> [u32; 7] {
    let range = match side {
        Side::Horizontal => scroll.horizontal,
        Side::Vertical => scroll.vertical,
    };
    let (max, page) = match range {
        Range::Unset => (100, 0),
        Range::Empty => (0, 0),
        Range::EmptyPaged => (0, 1),
    };
    [INFO_SIZE, INFO_ALL, 0, max, page, 0, 0]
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
    let scroll = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?.scroll.as_deref().copied();
    let side = side(bar).ok_or(unsupported(API, User32Case::ScrollBarOther))?;
    read_info(ctx, API, info)?;
    let Some(scroll) = scroll else { return ctx.fail(WinError::NO_SCROLLBARS, FALSE) };
    let bytes: Vec<u8> = crate::guest::le_bytes(&info_words(scroll, side));
    if abi::write_bytes(ctx.core().process, ctx.env(), Va::new(info), &bytes).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::ScrollInfoForm));
    }
    Ok(Reply::Return(TRUE))
}

/// SetScrollInfo の処理 (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、SB_HORZ・SB_VERT の他、[`read_info`] の拒む SCROLLINFO、0 から 0 で位置 0 でない範囲、題名の欄が無い (隠れた子の他の) か、WS_HSCROLL・WS_VSCROLL のあるウィンドウ、見えるかメニューの行があるか描き直しを求めない (`redraw` が偽) のにまだアイコンを尋ねていないウィンドウなら `End`
/// - 後: 作る間でクライアントを決める前は [`set_empty`] の範囲にする (両方が空でも入れ物を残す) だけで、最後のエラーも変えずに 0 @test(sake::guests qlieform::the_default_host_matches_windows)。他は [`set_empty`] の範囲にし、最後のエラーを 0 にしてから、まだならアイコンを尋ね、入れ物を無くしたら最後のエラーを ERROR_NO_SCROLLBARS にし、メニューの行があれば WM_UAHINITMENU を、入れ物が残れば二度、無くなれば一度送って 0 @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests formmenu::the_default_host_matches_windows)。子は最後のエラーを ERROR_INVALID_HANDLE にするだけ @test(sake::guests flatform::the_default_host_matches_windows)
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
    let row = ctx.dll().window(hwnd).is_some_and(|window| super::menu::init::has_row(ctx.dll(), window));
    let window = ctx.dll_mut().windows.get_mut(&handle).ok_or(state("ウィンドウが無い"))?;
    let captioned = window.style & super::frame::WS_CAPTION == super::frame::WS_CAPTION;
    let child = window.style & (super::frame::WS_CAPTION | super::frame::WS_POPUP | super::family::WS_CHILD) == super::family::WS_CHILD;
    let unasked = !window.caption_icons_asked && (redraw == 0 || window.visible || row);
    let measured = if captioned { !unasked } else { child && !window.visible };
    if !measured || window.style & WS_SCROLLS != 0 {
        return Err(unsupported(api, User32Case::ScrollWindowForm));
    }
    // 作る間でクライアントをまだ決めていなければ、範囲を置くだけで枠を変えず、空になった入れ物も残る (guest/flatsb.golden)。
    if window.life == super::Life::Creating && window.border == super::Border::Raw {
        window.scroll = set_empty(window.scroll.as_deref().copied(), side, page, Emptied::Kept).map(Box::new);
        return Ok(Reply::Return(0));
    }
    let scroll = set_empty(window.scroll.as_deref().copied(), side, page, if child { Emptied::OtherReset } else { Emptied::Dropped });
    window.scroll = scroll.map(Box::new);
    let mut steps = if child { vec![Step::Error(WinError::INVALID_HANDLE)] } else { vec![Step::Succeed, Step::AskIcons(handle)] };
    if scroll.is_none() {
        steps.push(Step::Error(WinError::NO_SCROLLBARS));
    }
    if row {
        steps.extend(core::iter::repeat_n(super::menu::init::init_step(handle), if scroll.is_some() { 2 } else { 1 }));
    }
    seq::run(ctx, at.thread, steps, Done::Value(0))
}

/// GetScrollPos の処理 (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: 無いウィンドウ、SB_HORZ・SB_VERT の他なら `End`
/// - 後: 位置の 0。範囲の入れ物があれば最後のエラーは変えず、無ければ ERROR_NO_SCROLLBARS (Windows 実機 guest/qlieform.golden の flat.pos) @test(sake::guests qlieform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win) fn scroll_pos(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar): (u32, u32)) -> Result<Reply, End> {
    let held = ctx.dll().window(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?.scroll.is_some();
    side(bar).ok_or(unsupported(api, User32Case::ScrollBarOther))?;
    if held { Ok(Reply::Return(0)) } else { ctx.fail(WinError::NO_SCROLLBARS, 0) }
}
