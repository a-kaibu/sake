//! 一覧の行の文字を描き、測る DrawTextA (Inno Setup の TNewCheckListBox。旗は DT_WORDBREAK | DT_NOCLIP | DT_WORD_ELLIPSIS と、
//! DT_CALCRECT・DT_NOPREFIX・DT_HIDEPREFIX)。
//!
//! 808 の日本語版 Windows (guest/wizlist.ja-golden) で測った規則:
//! - DT_CALCRECT は、同じ印の旗の DrawTextW と同じに折り返して測る。折れない語が幅より広ければ、長方形の右は渡した所より右になる。
//! - 描くときは長方形の左上から始め、一行に収まれば文字だけを描いて高さを返す。長方形は変えず、最後のエラーは 0。背景を塗る DC では文字の
//!   進みの幅と高さの長方形を背景の色で塗る。
//! - `&` の下線は、DT_HIDEPREFIX があれば引かない。DT_NOPREFIX では `&` も文字。

use super::super::User;
use super::super::needs;
use super::caption::{API, Align, lines, picture, read};
use super::{NO_PREFIX, settle, text_cell};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{read_rect_16, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::Hgdi;
use crate::win::gdi32::look::Op;
use crate::win::gdi32::surface::Area;
use crate::win::kernel32::codepage;

/// DT_WORDBREAK | DT_NOCLIP | DT_WORD_ELLIPSIS。
const ROW: u32 = 0x4_0110;
/// DT_CALCRECT。
const CALCULATE: u32 = 0x400;
/// DT_HIDEPREFIX。
const HIDE_PREFIX: u32 = 0x10_0000;

/// 行の旗の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Style {
    /// 測るだけか。
    calculate: bool,
    /// `&` を印と読むか。
    marks: bool,
    /// 印の下線を引くか。
    underlined: bool,
}

/// 旗 `flags` の読み方。
///
/// # 契約
/// - 拒む: DT_WORDBREAK | DT_NOCLIP | DT_WORD_ELLIPSIS が揃わないか、測った三つの他のビットのある旗は `None`
/// - 後: DT_CALCRECT があれば測るだけ、DT_NOPREFIX が無ければ印があり、DT_HIDEPREFIX も無ければ下線を引く @kani(user_row_style)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Option<Style>)]
pub(super) const fn style_of(flags: u32) -> Option<Style> {
    if flags & !(CALCULATE | NO_PREFIX | HIDE_PREFIX) != ROW {
        return None;
    }
    let marks = flags & NO_PREFIX == 0;
    Some(Style { calculate: flags & CALCULATE != 0, marks, underlined: marks && flags & HIDE_PREFIX == 0 })
}

/// 行の旗 `style` の `DrawTextA`。
///
/// # 契約
/// - 拒む: 空の文字列、幅の無い長方形、描くときの一行に収まらない文字とタブ、TA_* のある DC、読めないか書けない引数
/// - 後: 上の規則の答えと絵 @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Style, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, User>, style: Style, (dc, text, count, rect): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let refused = |case: User32Case| unsupported(API, case);
    text_cell(ctx, API, dc)?;
    let code_page = ctx.core().code_page;
    let bytes = read(ctx, text, count)?;
    let units = codepage::wide(&bytes, code_page).ok_or(refused(User32Case::UnreadableDrawText))?;
    let at = ctx.at();
    let Ok([left, top, right, _]) = read_rect_16(ctx.core().process, ctx.env(), at, rect)? else { return Err(refused(User32Case::UnreadableRect)) };
    let room = right.checked_sub(left).filter(|room| *room > 0 && !units.is_empty()).ok_or(refused(User32Case::UnmeasuredDrawTextRoom))?;
    if style.calculate {
        return settle(ctx, (dc, rect), (left, top), (&units, style.marks), Some(room));
    }
    let (mut lines, height) = lines(ctx, dc, &units, style.marks)?;
    let ([line], false) = (lines.as_mut_slice(), units.contains(&0x09)) else { return Err(refused(User32Case::UnmeasuredDrawTextRoom)) };
    if line.width > room {
        return Err(refused(User32Case::UnmeasuredDrawTextRoom));
    }
    if !style.underlined {
        line.mark = None;
    }
    let (color, back) = needs::text_colors(ctx, Hgdi(dc)).ok_or(refused(User32Case::UnmeasuredDrawTextDc))?;
    let (x, y) = (i64::from(left), i64::from(top));
    let cell = Area::at(x, y, i64::from(line.width), i64::from(height));
    let ascent = needs::text_size(ctx, Hgdi(dc), &[])?.ascent;
    let mut ops: Vec<Op> = back.map(|back| Op::Fill(cell, back)).into_iter().collect();
    ops.extend(picture(&lines, cell, Align::Left, (i64::from(height), ascent), color, code_page).ok_or(refused(User32Case::UnreadableDrawText))?);
    needs::draw_look(ctx, Hgdi(dc), &ops)?;
    if ctx.parts().1.texts.clears_error(false) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(height.cast_unsigned()))
}

#[cfg(kani)]
mod proofs;
