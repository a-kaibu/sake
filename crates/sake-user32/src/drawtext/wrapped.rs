//! 長方形の幅で折り返して字を描く DrawTextA (Castle of the Winds の知らせの文。旗は DT_WORDBREAK と、DT_EXPANDTABS・
//! DT_NOCLIP・DT_NOPREFIX)。
//!
//! CI の Windows (コードページ 1252、guest/wrapdraw.golden) で測った規則:
//! - 答えは描いた行の数 × tmHeight。長方形は変えず、描けば最後のエラーは 0。長さ 0 は 0、長さ -1 の空の文字列は 1 を返して何も変えない。
//! - 左上から描き、行の分け方は [`sake_user32_core::drawtext::wrap::paragraph`]。
//! - 背景を塗る DC では、行ごとに行の幅と高さの長方形を背景の色で塗る (空の行は塗らない)。
//! - DT_NOCLIP が無ければ長方形の中だけに描く。

use sake_geom::Point;
use sake_user32_core::drawtext::wrap::{self, paragraph::{Height, Item, backgrounds, kept, paragraph}};
use sake_user32_core::drawtext::{Align, Metrics, Piece, TabStep, Tabs, pieces};
use super::super::User;
use super::super::needs::{self, text_letter};
use super::caption::{API, painted, shapes};
use super::{NO_CLIP, NO_PREFIX, WORD_BREAK, refused};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_gdi32::look::Op;
use sake_gdi32::surface::Area;
use sake::win::kernel32::codepage;

/// DT_EXPANDTABS。
const EXPAND_TABS: u32 = 0x40;
/// DT_CENTER。
const CENTER: u32 = 0x1;

/// 折り返して描く旗の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Style {
    /// 長方形で切るか。
    clipped: bool,
    /// `&` を印と読むか。
    marks: bool,
    /// タブの扱い。
    tabs: Tabs,
    /// 行の寄せ方。
    align: Align,
}

/// 旗 `flags` の読み方。
///
/// # 契約
/// - 拒む: DT_WORDBREAK が無いか、DT_CENTER・DT_EXPANDTABS・DT_NOCLIP・DT_NOPREFIX の他のビットのある旗は `None`
/// - 後: DT_NOCLIP が無ければ切り、DT_NOPREFIX が無ければ印があり、DT_EXPANDTABS が無ければタブは幅の無い空白。DT_CENTER があれば中央に寄せる @test(sake::guests wrapdraw::the_default_host_matches_windows) @test(sake::guests wrapalign::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(u32) -> Option<Style>)]
pub(super) const fn style_of(flags: u32) -> Option<Style> {
    if flags & !(NO_CLIP | NO_PREFIX | EXPAND_TABS | CENTER) != WORD_BREAK {
        return None;
    }
    let align = if flags & CENTER != 0 { Align::Center } else { Align::Left };
    Some(Style { clipped: flags & NO_CLIP == 0, marks: flags & NO_PREFIX == 0, tabs: Tabs::of(flags), align })
}

/// DC `dc` の書体で幅を測った、並び `text` の一つ分ずつ。
///
/// # 契約
/// - 拒む: 測っていない文字
/// - 後: 上から順の一つ分 @test(sake::guests wrapdraw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, u32, &[u16], (bool, Tabs)) -> Result<Vec<Item>, End>)]
fn items(ctx: &Ctx<'_, '_, User>, dc: u32, text: &[u16], (marks, tabs): (bool, Tabs)) -> Result<Vec<Item>, End> {
    let mut items = Vec::with_capacity(text.len());
    let mut kerns = super::kerns(ctx, API, dc, text, marks)?;
    for next in pieces(text, marks) {
        items.push(match next {
            Piece::Break => Item::Break,
            Piece::Tab => match tabs {
                Tabs::Expanded => Item::Tab,
                Tabs::Bare => Item::Gap,
            },
            Piece::Mark => Item::Mark,
            Piece::Letter(letter) => Item::Letter { letter, width: text_letter(ctx, API, dc, letter)?, kern: kerns.take(), class: wrap::class_of(letter).map_err(|why| refused(API, why))? },
        });
    }
    Ok(items)
}

/// 折り返して描く `DrawTextA`。書体の行の高さと平均の文字の幅は `(height, average)`。
///
/// # 契約
/// - 拒む: TA_* のある DC、幅か高さの無い長方形、[`items`] と [`paragraph`] の拒むもの、文字集合に無い文字
/// - 後: このファイルの頭の規則の答えと絵 @test(sake::guests wrapdraw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Style, Hgdi, (&[u8], [i32; 4]), (i32, i32)) -> Result<Reply, End>)]
pub(super) fn draw(ctx: &mut Ctx<'_, '_, User>, Style { clipped, marks, tabs, align }: Style, dc: Hgdi, (bytes, sides): (&[u8], [i32; 4]), (height, average): (i32, i32)) -> Result<Reply, End> {
    let turned_down = |case: User32Case| unsupported(API, case);
    let [left, top, right, bottom] = sides.map(i64::from);
    let width = sake_user32_core::extents::width_between(Point { x: sides[0], y: sides[2] }).filter(|width| *width > 0 && bottom > top).ok_or(turned_down(User32Case::UnmeasuredDrawTextRoom))?;
    let code_page = ctx.core().code_page;
    let letterless = || turned_down(User32Case::UnreadableDrawText);
    let units = codepage::wide(bytes, code_page).ok_or_else(letterless)?;
    let step = TabStep::of(average).ok_or_else(|| turned_down(User32Case::DrawTextTooLong))?;
    let items = items(ctx, dc.0, &units, (marks, tabs))?;
    let mut lines = paragraph(&items, width, step).map_err(|why| refused(API, why))?;
    let room = Area { left, top, right, bottom };
    if align != Align::Left {
        for line in &mut lines {
            line.width = line.ink;
        }
    }
    lines.truncate(kept(lines.len(), room, Height { height: i64::from(height), clipped }));
    let (color, back) = needs::text_colors(ctx, dc).ok_or(turned_down(User32Case::UnmeasuredDrawTextDc))?;
    let ascent = needs::text_size(ctx, dc, &[])?.ascent;
    let mut ops: Vec<Op> = clipped.then_some(Op::Within(room)).into_iter().collect();
    if let Some(back) = back {
        for area in backgrounds(&lines, room, align, i64::from(height)) {
            ops.push(Op::Fill(area, back));
        }
    }
    ops.extend(shapes(&lines, room, align, Metrics { height: i64::from(height), ascent }, color, code_page).ok_or_else(letterless)?);
    painted(ctx, dc, &ops, (height, lines.len()))
}
