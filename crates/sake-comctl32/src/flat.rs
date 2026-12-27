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
use sake_comctl32_core::flat::{Forward, Init, Installed, Sent, Uninit, WM_NCCALCSIZE, Window, forward, initialize, prop_answer, uninitialize};
use sake::win::leaf;
use sake::win::args::Hwnd;
use sake::win::{Reply, abi::{self, Guest}};

/// 平らなスクロールバーの関数。
pub static APIS: [Api; 5] = [
    api!(Comctl32, "FlatSB_GetScrollPos", flat_get_scroll_pos),
    api!(Comctl32, "FlatSB_SetScrollInfo", flat_set_scroll_info),
    api!(Comctl32, "FlatSB_SetScrollProp", flat_set_scroll_prop),
    api!(Comctl32, "InitializeFlatSB", initialize_flat_sb),
    api!(Comctl32, "UninitializeFlatSB", uninitialize_flat_sb),
];

/// WS_VSCROLL と WS_HSCROLL。
const SCROLL_STYLES: u32 = 0x0030_0000;
/// 版 5.82 の UninitializeFlatSB の S_FALSE。
const S_FALSE: u32 = 1;

/// ウィンドウの手続きに差し替える入口。
pub static ENTRY: Api = api!(Comctl32, "FlatProc", flat_proc);


/// # 契約
/// - 拒む: manifest を読む途中か、手続きを差し替える途中の失敗、[`super::needs::absent`] の拒むハンドル、版 5.82 のスクロールバーの様式のあるウィンドウ (実機は枠を計算し直す、docs/measured/comctl32.md) なら `End`
/// - 後: 版 6 は何もせずに TRUE @test(sake::guests flatsb::the_default_host_matches_windows)。版 5.82 は [`initialize`] の通り手続きを [`flat_proc`] にして TRUE @test(sake::guests flatform::the_default_host_matches_windows) @test(sake::guests flatuninit::the_default_host_matches_windows)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。TRUE なら最後のエラーを変えない
/// - 失敗: 変えうる ctx — manifest を調べた答えを覚えて止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd,)) -> Result<Reply, End>)]
fn initialize_flat_sb(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if super::needs::is_version6(ctx)? {
        return Ok(Reply::Return(TRUE));
    }
    if let Some(error) = super::needs::absent(ctx, hwnd)? {
        return ctx.fail(error, 0);
    }
    if ctx.under().user.window(hwnd.0).is_some_and(|window| window.style & SCROLL_STYLES != 0) {
        return Err(unsupported("InitializeFlatSB", Comctl32Case::FlatScrollStyles));
    }
    match initialize(installed(ctx, hwnd)) {
        Init::Nothing => {}
        Init::Replace => {
            if let Some(old) = super::needs::replace_proc(ctx, hwnd, ENTRY.name)? {
                ctx.dll_mut().flat.insert(hwnd, Flat { old, adjusted: false, active: true });
            }
        }
        Init::Reactivate => {
            if let Some(flat) = ctx.dll_mut().flat.get_mut(&hwnd) {
                flat.active = true;
            }
        }
    }
    Ok(Reply::Return(TRUE))
}

/// UninitializeFlatSB。
///
/// # 契約
/// - 拒む: [`uninitialize`] の拒むウィンドウと、手続きを戻す途中の失敗なら `End`
/// - 後: 版 6 は何もせず S_OK @test(sake::guests flatuninit6::the_default_host_matches_windows)。版 5.82 は [`uninitialize`] の通り解いて S_FALSE (アプリが上に差し替えた手続きはそのまま残して下の手続きを止める) @test(sake::guests flatuninit::the_default_host_matches_windows)。最後のエラーは変えない
/// - 失敗: 変えうる ctx — 手続きを戻した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd,)) -> Result<Reply, End>)]
fn uninitialize_flat_sb(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if super::needs::is_version6(ctx)? {
        return Ok(Reply::Return(0));
    }
    let what = uninitialize(installed(ctx, hwnd)).ok_or(unsupported("UninitializeFlatSB", Comctl32Case::FlatAdjustedRelease))?;
    if what == Uninit::Release && let Some(flat) = ctx.dll().flat.get(&hwnd).copied() {
        if super::needs::restore(ctx, hwnd, ENTRY.name, flat.old)? {
            ctx.dll_mut().flat.remove(&hwnd);
        } else {
            ctx.dll_mut().flat.insert(hwnd, Flat { active: false, ..flat });
        }
    }
    Ok(Reply::Return(S_FALSE))
}

/// ウィンドウ `hwnd` の今の差し替え。
fn installed(ctx: &Ctx<'_, '_, Comctl32>, hwnd: Hwnd) -> Option<Installed> {
    ctx.dll().flat.get(&hwnd).map(|flat| Installed { active: flat.active, adjusted: flat.adjusted })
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
    /// UninitializeFlatSB で解いていないか (アプリの手続きの下に残る間は偽)。
    #[save(3)]
    active: bool,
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

/// 平らなスクロールバーの手続き ([`ENTRY`])。InitializeFlatSB がウィンドウの手続きをこれに差し替える。
///
/// # 契約
/// - 拒む: 手続きを差し替えていないウィンドウ、wParam が 1 でない WM_NCCALCSIZE なら `End`
/// - 後: 元の手続きへ同じ引数で渡してその答えを返す。WM_NCCALCSIZE は [`size_returned`] へ続く。WM_NCDESTROY では差し替えの記録を捨てる @test(sake::guests flatform::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn flat_proc(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    super::needs::procedure_called(ctx);
    let Flat { old, adjusted, active: _ } = ctx.dll().flat.get(&hwnd).copied().ok_or(sake::win::state("平らなスクロールバーの元の手続きが無い"))?;
    let args = vec![Arg::Value(hwnd.0), Arg::Value(message.0), Arg::Value(wparam.0), Arg::Value(lparam.0)];
    let then = match forward(Sent { message: message.0, wparam: wparam.0 }, adjusted).ok_or(unsupported("FlatProc", Comctl32Case::FlatMessage))? {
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
/// - 失敗: 変えうる ctx — manifest を調べた答えを覚えて止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, Index, Va, Bool32)) -> Result<Reply, End>)]
fn flat_set_scroll_prop(ctx: &mut Ctx<'_, '_, Comctl32>, (hwnd, index, _value, _redraw): (Hwnd, Index, Va, Bool32)) -> Result<Reply, End> {
    let window = Window { version6: super::needs::is_version6(ctx)?, initialized: installed(ctx, hwnd).is_some_and(|installed| installed.active) };
    let answer = prop_answer(window, index.0).ok_or(unsupported("FlatSB_SetScrollProp", Comctl32Case::FlatOtherProperty))?;
    if let Some(flat) = ctx.dll_mut().flat.get_mut(&hwnd).filter(|flat| flat.active) {
        flat.adjusted = true;
    }
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: [`super::needs::set_scroll_info`] の拒むものなら `End`
/// - 後: user32 の SetScrollInfo と同じ @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests flatform::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End>)]
fn flat_set_scroll_info(ctx: &mut Ctx<'_, '_, Comctl32>, args: (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End> {
    if let Some(flat) = ctx.dll_mut().flat.get_mut(&args.0).filter(|flat| flat.active) {
        flat.adjusted = true;
    }
    super::needs::set_scroll_info(ctx, "FlatSB_SetScrollInfo", args)
}

/// # 契約
/// - 拒む: 版 6 は [`super::needs::scroll_pos`] の拒むもの、版 5.82 は SB_HORZ・SB_VERT の他と無いウィンドウなら `End`
/// - 後: 版 6 は user32 の GetScrollPos と同じ @test(sake::guests qlieform::the_default_host_matches_windows)。版 5.82 はスクロールバーの位置 (置ける範囲は位置 0 だけ ([`sake_user32::scroll::Range`]) なので 0) で、最後のエラーは変えない @test(sake::guests flatform::the_default_host_matches_windows)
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
