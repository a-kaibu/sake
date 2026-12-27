//! SB_CTL の範囲と位置の関数 (SetScrollRange など)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_user32_core::scroll::{Range, SIF_ALL, SIZE};
use sake_user32_core::scrollctl::Shape;
use sake_user32_core::scrollctl::press::Held;

use super::{bar, keep, paint_steps};
use crate::cases::User32Case;
use crate::seq::{self, Done, Step};
use crate::{Hwnd, User};

/// SB_CTL を扱う関数の相手の棒。
fn named(ctx: &Ctx<'_, '_, User>, api: &'static str, (hwnd, bar_of): (Hwnd, u32)) -> Result<(Shape, Held), End> {
    if bar_of != 2 {
        return Err(unsupported(api, User32Case::ScrollOtherBar));
    }
    bar(ctx.dll(), hwnd).ok_or(unsupported(api, User32Case::ScrollOtherBar))
}

/// 範囲と位置を `range` にし、`redraw` なら描き直して `answer` を返す。
fn place(ctx: &mut Ctx<'_, '_, User>, (hwnd, held): (Hwnd, Held), range: Range, (redraw, answer): (bool, u32)) -> Result<Reply, End> {
    keep(ctx.dll_mut(), hwnd, Held { range, ..held })?;
    let mut steps = if redraw { paint_steps(ctx, hwnd, false)? } else { Vec::new() };
    let thread = ctx.thread();
    // 描き直しはキャレットを隠そうとし、持たなければ ERROR_ACCESS_DENIED が残る (guest/scrollmsg.golden の range・pos)。
    if !steps.is_empty() && !super::super::caret::holds(ctx.dll(), thread, hwnd) {
        steps.insert(0, Step::Error(WinError::ACCESS_DENIED));
    }
    seq::run(ctx, thread, steps, Done::Value(answer))
}

/// SB_CTL の SetScrollRange。
///
/// # 契約
/// - 拒む: ScrollBar でないウィンドウと SB_CTL でないバー、長さが 31 ビットに収まらない範囲
/// - 後: 範囲を置いて TRUE @test(sake::guests scrollctl::the_default_host_matches_windows) @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn set_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: (Hwnd, u32), (min, max, redraw): (i32, i32, bool)) -> Result<Reply, End> {
    let (_, held) = named(ctx, api, at)?;
    let range = (Range { min, max, ..held.range }).fitted().ok_or(unsupported(api, User32Case::ScrollReversedRange))?;
    place(ctx, (at.0, held), range, (redraw, TRUE))
}

/// SB_CTL の SetScrollPos。
///
/// # 契約
/// - 拒む: ScrollBar でないウィンドウと SB_CTL でないバー
/// - 後: 位置を収めて置き、前の位置を返す @test(sake::guests scrollctl::the_default_host_matches_windows) @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn set_pos(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: (Hwnd, u32), (pos, redraw): (i32, bool)) -> Result<Reply, End> {
    let (_, held) = named(ctx, api, at)?;
    let range = (Range { pos, ..held.range }).fitted().ok_or(unsupported(api, User32Case::ScrollReversedRange))?;
    place(ctx, (at.0, held), range, (redraw, held.range.pos.cast_unsigned()))
}

/// SCROLLINFO の大きさと mask と範囲。
pub(crate) struct Info {
    /// cbSize。
    pub(crate) size: u32,
    /// fMask。
    pub(crate) mask: u32,
    /// nMin・nMax・nPage・nPos。
    pub(crate) given: Range,
}

/// 番地 `info` の SCROLLINFO を読む。
///
/// # 契約
/// - 後: 読めなければ access violation の答え @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests scrollctl::the_default_host_matches_windows)
pub(crate) fn read_info(ctx: &mut Ctx<'_, '_, User>, info: u32) -> Result<Result<Info, Reply>, End> {
    Ok(ctx.read_or_raise::<[u32; 7]>(Va::new(info))?.map(|[size, mask, min, max, page, pos, _]| Info { size, mask, given: Range { min: min.cast_signed(), max: max.cast_signed(), page, pos: pos.cast_signed() } }))
}

/// SB_CTL の SetScrollInfo (SIF_ALL)。
///
/// # 契約
/// - 拒む: ScrollBar でないウィンドウと SB_CTL でないバー、大きさが 28 でないか mask が SIF_ALL でない SCROLLINFO
/// - 後: 範囲・ページ・位置を置いて位置を返す。読めない SCROLLINFO は access violation @test(sake::guests scrollctl::the_default_host_matches_windows)
pub(crate) fn set_info(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: (Hwnd, u32), (info, redraw): (u32, bool)) -> Result<Reply, End> {
    let (_, held) = named(ctx, api, at)?;
    let Info { size, mask, given } = match read_info(ctx, info)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    if size != SIZE || mask != SIF_ALL {
        return Err(unsupported(api, User32Case::ScrollOtherCall));
    }
    let range = given.fitted().ok_or(unsupported(api, User32Case::ScrollReversedRange))?;
    place(ctx, (at.0, held), range, (redraw, range.pos.cast_unsigned()))
}

/// SB_CTL の GetScrollPos。
///
/// # 契約
/// - 拒む: ScrollBar でないウィンドウと SB_CTL でないバー
/// - 後: 今の位置 @test(sake::guests scrollctl::the_default_host_matches_windows)
pub(crate) fn position(ctx: &Ctx<'_, '_, User>, api: &'static str, at: (Hwnd, u32)) -> Result<Reply, End> {
    Ok(Reply::Return(named(ctx, api, at)?.1.range.pos.cast_unsigned()))
}

/// SB_CTL の GetScrollRange。
///
/// # 契約
/// - 拒む: ScrollBar でないウィンドウと SB_CTL でないバー
/// - 後: 最小と最大を書いて TRUE。書けなければ access violation で FALSE にはしない @test(sake::guests scrollctl::the_default_host_matches_windows)
pub(crate) fn range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: (Hwnd, u32), (min, max): (Va, Va)) -> Result<Reply, End> {
    let held = named(ctx, api, at)?.1;
    for (to, value) in [(min, held.range.min), (max, held.range.max)] {
        if let Err(reply) = ctx.write_or_raise(to, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(if held.range.max >= held.range.min { TRUE } else { FALSE }))
}
