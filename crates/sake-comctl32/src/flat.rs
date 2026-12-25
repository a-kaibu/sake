//! 平らなスクロールバー (comctl32 の `InitializeFlatSB`・`FlatSB_SetScrollProp`・`FlatSB_SetScrollInfo`・
//! `FlatSB_GetScrollPos`)。
//!
//! 版は実行ファイルの manifest が選ぶ ([`super::needs::is_version6`])。版 6 を求めなければ 5.82 で、どちらでも `FlatSB_SetScrollInfo` は
//! user32 の SetScrollInfo と同じ。
//!
//! 版 6 (Windows 実機 guest/flatsb.golden) は平らなスクロールバーを描かず:
//! - `InitializeFlatSB` はどのウィンドウでも (NULL でも、二度目でも) 何もせず TRUE。
//! - `FlatSB_SetScrollProp` は何もせず 0 (`InitializeFlatSB` の前も後も)。
//! - `FlatSB_GetScrollPos` は user32 の GetScrollPos と同じ (guest/qlieform.golden)。
//!
//! 版 5.82 (Windows 実機 guest/flatform.golden):
//! - `InitializeFlatSB` はウィンドウの手続きを自分の手続き ([`flat_proc`]) に差し替えて TRUE (二度目は何もせず TRUE)。NULL は
//!   ERROR_INVALID_WINDOW_HANDLE で 0。
//! - 差し替えた手続きは、FlatSB_SetScrollInfo を一度呼んだ後 (guest/formmenu.golden)、wParam 1 の WM_NCCALCSIZE を元の手続きへ渡した後、新しいウィンドウの長方形の wParam 0 の
//!   WM_NCCALCSIZE をもう一度渡し、その答えをクライアントの長方形にする。他のメッセージはそのまま元の手続きへ渡す。
//! - `FlatSB_SetScrollProp` は差し替えたウィンドウなら TRUE、他は 0。範囲の無いスクロールバーでは何も起きない。
//! - `FlatSB_GetScrollPos` は位置を返し、範囲を置いていなくても最後のエラーを変えない。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, TRUE, api, unsupported};
use sake::win::args::{Bool32, Index, Lparam, MessageNumber, ScrollBar, Wparam};
use crate::cases::Comctl32Case;
use crate::Comctl32;
use sake::win::ctx::Ctx;
use sake::win::callback::{Arg, Callback, Then};
use crate::Next;
use sake::win::leaf;
use sake::win::args::Hwnd;
use sake::win::{Reply, abi::{self, Guest}};

/// 平らなスクロールバーの関数。
pub static APIS: [Api; 4] = [
    api!(Comctl32, "FlatSB_GetScrollPos", flat_get_scroll_pos),
    api!(Comctl32, "FlatSB_SetScrollInfo", flat_set_scroll_info),
    api!(Comctl32, "FlatSB_SetScrollProp", flat_set_scroll_prop),
    api!(Comctl32, "InitializeFlatSB", initialize_flat_sb),
];

/// ウィンドウの手続きに差し替える入口。
pub static ENTRIES: [Api; 1] = [api!(Comctl32, "FlatProc", flat_proc)];

#[cfg(kani)]
mod proofs;

/// WM_NCCALCSIZE。
const WM_NCCALCSIZE: u32 = 0x0083;
/// WM_NCDESTROY。
const WM_NCDESTROY: u32 = 0x0082;
/// WSB_PROP_VBKGCOLOR・WSB_PROP_HBKGCOLOR・WSB_PROP_VSTYLE・WSB_PROP_HSTYLE。
const MEASURED_PROPS: u32 = 0x0040 | 0x0080 | 0x0100 | 0x0200;

/// FlatSB_SetScrollProp の答え (`version6` は版 6 か)。
///
/// # 契約
/// - 拒む: 版 5.82 で、番号 `index` が測った四つの他なら `None`
/// - 後: 版 6 は 0 @test(sake::guests flatsb::the_default_host_matches_windows)。版 5.82 は手続きを差し替えたウィンドウ (`initialized`) なら TRUE、他は 0 @test(sake::guests flatform::the_default_host_matches_windows) @kani(comctl_flat_idle)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
const fn prop_answer(version6: bool, index: u32, initialized: bool) -> Option<u32> {
    if version6 {
        return Some(0);
    }
    if index.count_ones() != 1 || index & MEASURED_PROPS == 0 {
        return None;
    }
    Some(if initialized { TRUE } else { 0 })
}

/// # 契約
/// - 拒む: manifest を読む途中か、手続きを差し替える途中の失敗、[`super::needs::absent`] の拒むハンドルなら `End`
/// - 後: 版 6 は何もせずに TRUE @test(sake::guests flatsb::the_default_host_matches_windows)。版 5.82 はウィンドウの手続きを [`flat_proc`] に差し替えて TRUE (差し替えてあれば何もせず TRUE)、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests flatform::the_default_host_matches_windows)。TRUE なら最後のエラーを変えない
/// - 変える: ctx
/// - 失敗: 変えうる ctx — manifest を調べた答えを覚えて止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (無ければ失敗の答え)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd,)) -> Result<Reply, End>)]
fn initialize_flat_sb(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if super::needs::is_version6(ctx)? {
        return Ok(Reply::Return(TRUE));
    }
    if let Some(error) = super::needs::absent(ctx, hwnd)? {
        return ctx.fail(error, 0);
    }
    if !ctx.dll().flat.contains_key(&hwnd)
        && let Some(old) = super::needs::subclass(ctx, hwnd)?
    {
        ctx.dll_mut().flat.insert(hwnd, Flat { old, adjusted: false });
    }
    Ok(Reply::Return(TRUE))
}

/// 版 5.82 の InitializeFlatSB が手続きを差し替えたウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Flat {
    /// 元の手続き。
    #[save(1)]
    old: u32,
    /// FlatSB_SetScrollProp か FlatSB_SetScrollInfo を呼んだか。呼ぶまでの手続きは WM_NCCALCSIZE もそのまま渡す (Windows 実機 guest/formmenu.golden)。
    #[save(2)]
    adjusted: bool,
}

/// WM_NCCALCSIZE を元の手続きへ渡している途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sizing {
    /// ウィンドウ。
    #[save(1)]
    hwnd: Hwnd,
    /// 元の手続き。
    #[save(2)]
    old: u32,
    /// NCCALCSIZE_PARAMS の番地。
    #[save(3)]
    params: u32,
    /// 新しいウィンドウの長方形 (渡す前の一つ目の長方形)。まだ wParam 0 で渡していない間だけある。
    #[save(4)]
    proposed: Option<[u32; 4]>,
}

/// 平らなスクロールバーの手続きに来たメッセージの、元の手続きへの渡し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Forward {
    /// そのまま渡して答えを返す。
    Plain,
    /// WM_NCCALCSIZE を渡した後、同じ長方形を wParam 0 でもう一度渡す。
    Twice,
    /// 渡して、差し替えの記録を捨てる。
    Last,
}

/// 番号 `message`、`wparam` のメッセージの渡し方。`adjusted` は、平らなスクロールバーの性質か範囲を一度でも置いたか。
///
/// # 契約
/// - 拒む: wParam が 1 でない WM_NCCALCSIZE は `None` @kani(comctl_flat_forwards)
/// - 後: 性質か範囲を置いた後の WM_NCCALCSIZE だけ二度渡し、WM_NCDESTROY で終わる @kani(comctl_flat_forwards) @test(sake::guests flatform::the_default_host_matches_windows)
///
/// 篩型で絞らない: メッセージはどの値でも (分けるだけ)
pub(super) const fn forward(message: u32, wparam: u32, adjusted: bool) -> Option<Forward> {
    match message {
        WM_NCCALCSIZE if wparam != 1 => None,
        WM_NCCALCSIZE if adjusted => Some(Forward::Twice),
        WM_NCDESTROY => Some(Forward::Last),
        _ => Some(Forward::Plain),
    }
}

/// 平らなスクロールバーの手続き ([`ENTRIES`])。InitializeFlatSB がウィンドウの手続きをこれに差し替える。
///
/// # 契約
/// - 拒む: 手続きを差し替えていないウィンドウ、wParam が 1 でない WM_NCCALCSIZE なら `End`
/// - 後: 元の手続きへ同じ引数で渡してその答えを返す。WM_NCCALCSIZE は [`size_returned`] へ続く。WM_NCDESTROY では差し替えの記録を捨てる @test(sake::guests flatform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長方形を読む途中で止まる
///
/// 篩型で絞らない: メッセージと引数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn flat_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    super::needs::procedure_called(ctx);
    let Flat { old, adjusted } = ctx.dll().flat.get(&hwnd).copied().ok_or(sake::win::state("平らなスクロールバーの元の手続きが無い"))?;
    let args = vec![Arg::Value(hwnd.0), Arg::Value(message.0), Arg::Value(wparam.0), Arg::Value(lparam.0)];
    let then = match forward(message.0, wparam.0, adjusted).ok_or(unsupported("FlatProc", Comctl32Case::FlatMessage))? {
        Forward::Twice => match ctx.read_or_raise::<[u32; 4]>(Va::new(lparam.0))? {
            Ok(proposed) => leaf::then::<Comctl32>(&Next::Sized(Sizing { hwnd, old, params: lparam.0, proposed: Some(proposed) })),
            Err(raise) => return Ok(raise),
        },
        Forward::Last => {
            ctx.dll_mut().flat.remove(&hwnd);
            Then::Result
        }
        Forward::Plain => Then::Result,
    };
    Ok(Reply::Call(Callback { target: old, args, then }))
}

/// 元の手続きが WM_NCCALCSIZE から答え `result` で戻った。
///
/// # 契約
/// - 拒む: 渡した長方形の中身が無ければ内部の不変条件の違反、答えを書く途中の kome の失敗なら `End`
/// - 後: wParam 1 の後なら、新しいウィンドウの長方形を wParam 0 でもう一度渡す。その後なら、戻った長方形を NCCALCSIZE_PARAMS の一つ目に書いて元の手続きの答えを返す @test(sake::guests flatform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長方形を書く途中で止まる
///
/// 篩型で絞らない: 答えはどの値でも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, Sizing, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn size_returned(ctx: &mut Ctx<'_, '_, Comctl32>, sizing: Sizing, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    if let Some(proposed) = sizing.proposed {
        let args = vec![Arg::Value(sizing.hwnd.0), Arg::Value(WM_NCCALCSIZE), Arg::Value(0), Arg::Block(sake::guest::le_bytes(&proposed))];
        return Ok(Reply::Call(Callback { target: sizing.old, args, then: leaf::then::<Comctl32>(&Next::Sized(Sizing { proposed: None, ..sizing })) }));
    }
    let client = contents.first().ok_or(sake::win::state("WM_NCCALCSIZE の長方形"))?;
    match abi::write_bytes(ctx.process(), ctx.env(), Va::new(sizing.params), client).or_fault()? {
        Ok(()) => Ok(Reply::Return(result)),
        Err(fault) => Ok(Reply::Raise(sake::win::access_violation(ctx.at().eip, fault))),
    }
}

/// # 契約
/// - 拒む: 版 5.82 で [`prop_answer`] の拒む番号なら `End`
/// - 後: 版 6 は何もせず 0 @test(sake::guests flatsb::the_default_host_matches_windows)。版 5.82 は [`prop_answer`] @test(sake::guests flatform::the_default_host_matches_windows)。最後のエラーは変えない
/// - 変える: ctx
/// - 失敗: 変えうる ctx — manifest を調べた答えを覚えて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, Index, Va, Bool32)) -> Result<Reply, End>)]
fn flat_set_scroll_prop(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, index, _value, _redraw): (Hwnd, Index, Va, Bool32)) -> Result<Reply, End> {
    let version6 = super::needs::is_version6(ctx)?;
    let answer = prop_answer(version6, index.0, ctx.dll().flat.contains_key(&hwnd)).ok_or(unsupported("FlatSB_SetScrollProp", Comctl32Case::FlatOtherProperty))?;
    if let Some(flat) = ctx.dll_mut().flat.get_mut(&hwnd) {
        flat.adjusted = true;
    }
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: [`super::needs::set_scroll_info`] の拒むものなら `End`
/// - 後: user32 の SetScrollInfo と同じ @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests flatform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲を替えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (user32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End>)]
fn flat_set_scroll_info(ctx: &mut Ctx<'_, '_, Comctl32>, args: (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End> {
    if let Some(flat) = ctx.dll_mut().flat.get_mut(&args.0) {
        flat.adjusted = true;
    }
    super::needs::set_scroll_info(ctx, "FlatSB_SetScrollInfo", args)
}

/// # 契約
/// - 拒む: 版 6 は [`super::needs::scroll_pos`] の拒むもの、版 5.82 は SB_HORZ・SB_VERT の他と無いウィンドウなら `End`
/// - 後: 版 6 は user32 の GetScrollPos と同じ @test(sake::guests qlieform::the_default_host_matches_windows)。版 5.82 はスクロールバーの位置 (置ける範囲は位置 0 だけ ([`sake::win::user32::scroll::Range`]) なので 0) で、最後のエラーは変えない @test(sake::guests flatform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (比べて渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, ScrollBar)) -> Result<Reply, End>)]
fn flat_get_scroll_pos(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, bar): (Hwnd, ScrollBar)) -> Result<Reply, End> {
    const API: &str = "FlatSB_GetScrollPos";
    if super::needs::is_version6(ctx)? {
        return super::needs::scroll_pos(ctx, API, (Hwnd(hwnd.0), ScrollBar(bar.0)));
    }
    if bar.0 > 1 || super::needs::absent(ctx, Hwnd(hwnd.0))?.is_some() {
        return Err(unsupported(API, Comctl32Case::FlatPositionBar));
    }
    Ok(Reply::Return(0))
}
