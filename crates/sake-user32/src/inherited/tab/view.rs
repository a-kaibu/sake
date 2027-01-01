//! タブの見出しの寸法と絵を、ゲストの求めで返す ([`super`])。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing};
use sake_geom::{Rect, Size};
use sake_user32_core::tab::Draw;
use sake_user32_core::tab::body::{self, Adjust, Band, Side};
use sake_user32_core::tab::owner::{Font, Padding, cell as measured_cell};

use super::{API, BUTTON_TEXT, ROW_EXTRA, TCS_MULTILINE, inner, owner, state_of};
use super::super::Holder;
use crate::User;
use crate::cases::User32Case;
use crate::needs;
use crate::rects::{read_rect_at, write_rect_at};
use crate::seq;
use crate::syscolor::system_color;

/// TCM_ADJUSTRECT: 番地 `address` の長方形を、wParam が 0 なら中身の長方形、そうでなければタブの長方形にして 0。
///
/// # 契約
/// - 拒む: 寸法を決めていないか、長方形を読み書きできないか、自分で描かないタブの wParam が 0 でなければ `End`
/// - 後: 自分で描くタブは [`body::adjusted`]、他は [`inner`] の長方形を書いて 0 @test(sake::guests qlieconf::the_default_host_matches_windows) @test(sake::guests tabown::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読んだ後で書けずに止まる
pub(super) fn adjust(ctx: &mut Ctx<'_, '_, User>, holder: Holder, outer: u32, address: u32) -> Result<Reply, End> {
    let tab = state_of(ctx.dll_mut(), holder)?;
    let (owner, font, themed, vacant) = (tab.owner, tab.font, tab.themed, tab.items.is_empty());
    let (height, row) = match owner {
        // 見出しが無ければ行の高さを取らず、四方を縁だけ縮める (guest/tabown.golden の vacant)。
        _ if vacant => (0, sake_user32_core::shapes::TAB_EDGE),
        Some(owner) => (owner.row(holder.style).ok_or(unsupported(API, User32Case::UnmeasuredControlFace))?, sake_user32_core::shapes::TAB_EDGE),
        None => (needs::font_height(ctx, API, font)?, if themed { ROW_EXTRA.wrapping_add(1) } else { ROW_EXTRA }),
    };
    let rect = read_rect_at(ctx, API, address)?;
    let adjusted = match (owner, outer) {
        (Some(_), outer) => {
            let adjust = if outer == 0 { Adjust::Inner } else { Adjust::Outer };
            let [left, top, right, bottom] = rect;
            let body = body::adjusted(Rect { left, top, right, bottom }, Band { height, side: Side::of(holder.style), adjust });
            [body.left, body.top, body.right, body.bottom]
        }
        (None, 0) => inner(rect, height, row),
        (None, _) => return Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    };
    write_rect_at(ctx, API, address, adjusted)?;
    Ok(Reply::Return(0))
}

/// TCS_MULTILINE のタブは、見出し `items` が一行に入る形だけを測った。
///
/// # 契約
/// - 拒む: TCS_MULTILINE のタブで一行に入らないか、幅を 32 ビットにできなければ `End`
/// - 後: 何も変えない @test(sake::guests tabown::the_default_host_matches_windows)
pub(super) fn fits_one_row(ctx: &Ctx<'_, '_, User>, holder: Holder, items: &[[i32; 4]]) -> Result<(), End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    if holder.style & TCS_MULTILINE == 0 {
        return Ok(());
    }
    let width = i32::try_from(seq::window_bounds(ctx, holder.hwnd)?.right).map_err(|_| refuse())?;
    if sake_user32_core::tab::one_row(items, width) { Ok(()) } else { Err(refuse()) }
}

/// タブ `holder` の見出しの長方形と、そのフォント。
///
/// # 契約
/// - 拒む: 版 6 のタブ、WM_SETFONT の無いフォント、ニーモニック (`&`) のある文字、幅を測れない文字、一行に入らない TCS_MULTILINE のタブなら `End`
/// - 後: [`sake_user32_core::tab::items`] の長方形 @test(sake::guests tabpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Holder) -> Result<(Vec<[i32; 4]>, u32), End>)]
pub(super) fn layout(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<(Vec<[i32; 4]>, u32), End> {
    let tab = state_of(ctx.dll_mut(), holder)?;
    if tab.owner.is_some() {
        return owner::layout(ctx, holder);
    }
    if tab.themed || tab.font == 0 || holder.style & sake_user32_core::tab::TCS_BUTTONS != 0 {
        return Err(unsupported(API, User32Case::UnmeasuredControlFace));
    }
    let (font, texts) = (tab.font, tab.items.iter().map(|item| item.text.clone()).collect::<Vec<_>>());
    if texts.iter().any(|text| text.contains(&b'&')) {
        return Err(unsupported(API, User32Case::ControlTextMarks));
    }
    let (tall, average, widths) = crate::msgbox::measured(ctx, Hgdi(font), |ctx, dc| {
        let (tall, average) = sake_gdi32::text::extent::line_cell(ctx.under(), API, dc.0)?;
        let widths = texts.iter().map(|text| needs::text_extent(ctx, API, dc.0, text).map(|(width, _)| width)).collect::<Result<Vec<_>, End>>()?;
        Ok((tall, average, widths))
    })?;
    let cell = measured_cell(Font { average, tall }, None, Padding::default()).ok_or(unsupported(API, User32Case::UnmeasuredControlFace))?;
    let items = sake_user32_core::tab::items(&widths, cell).ok_or(unsupported(API, User32Case::UnmeasuredControlFace))?;
    fits_one_row(ctx, holder, &items)?;
    Ok((items, font))
}

/// TCM_GETITEMRECT: `index` 番目の見出しの長方形を `out` に書いて TRUE。自分で描くタブの無い見出しは、下だけが行の高さの長方形を書いて
/// FALSE (guest/tabown.golden の past end と vacant)。
///
/// # 契約
/// - 拒む: [`layout`] の拒むもの、自分で描かないタブの範囲の外、書けない番地なら `End`
/// - 後: 上の長方形を書いて TRUE か FALSE @test(sake::guests tabpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 測った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Holder, u32, u32) -> Result<Reply, End>)]
pub(super) fn item_rect(ctx: &mut Ctx<'_, '_, User>, holder: Holder, index: u32, out: u32) -> Result<Reply, End> {
    let (items, _) = layout(ctx, holder)?;
    let (rect, found) = if let Some(&rect) = items.get(sake::guest::host_len(index)) {
        (rect, TRUE)
    } else {
        let height = state_of(ctx.dll_mut(), holder)?.owner.and_then(|owner| owner.row(holder.style));
        ([0, 0, 0, height.ok_or(unsupported(API, User32Case::TabItemForm))?], 0)
    };
    write_rect_at(ctx, API, out, rect)?;
    Ok(Reply::Return(found))
}

/// WM_PAINT (wParam の DC): タブを描いて 0。
///
/// # 契約
/// - 拒む: [`layout`] と [`sake_user32_core::tab::paint`] の拒むもの、DC でないハンドルなら `End`
/// - 後: 本体と見出しを DC に描く。DC に選んでいるフォントは変えない @test(sake::guests tabpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Holder, u32) -> Result<Reply, End>)]
pub(super) fn paint(ctx: &mut Ctx<'_, '_, User>, holder: Holder, dc: u32) -> Result<Reply, End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    // 自分で描くタブの絵は、親の WM_DRAWITEM を含めて測っていない。
    if state_of(ctx.dll_mut(), holder)?.owner.is_some() {
        return Err(refuse());
    }
    let (items, font) = layout(ctx, holder)?;
    let whole = seq::window_bounds(ctx, holder.hwnd)?;
    let client = Size { width: i32::try_from(whole.right).map_err(|_| refuse())?, height: i32::try_from(whole.bottom).map_err(|_| refuse())? };
    let tab = state_of(ctx.dll_mut(), holder)?;
    let texts: Vec<Vec<u8>> = tab.items.iter().map(|item| item.text.clone()).collect();
    let selected = sake::guest::host_len(tab.selected);
    state_of(ctx.dll_mut(), holder)?.drawn(&items);
    let focused = crate::child::focused(ctx.dll(), holder.hwnd);
    let draws = sake_user32_core::tab::paint(client, &items, selected, focused).ok_or_else(refuse)?;
    let mut ops = Vec::with_capacity(draws.len());
    for draw in draws {
        ops.push(match draw {
            Draw::Fill(rect, color) => Op::Fill(needs::logical_area(ctx, API, dc, rect)?, system_color(color)),
            Draw::Within(rect) => Op::Within(needs::logical_area(ctx, API, dc, rect)?),
            Draw::Dots(rect, color) => Op::Dots(needs::logical_area(ctx, API, dc, rect)?, system_color(color)),
            Draw::Label { index, at: (x, y) } => {
                let area = needs::logical_area(ctx, API, dc, [x, y, x, y])?;
                Op::Text((area.left, area.top), texts.get(index).cloned().ok_or_else(refuse)?, system_color(BUTTON_TEXT), Smoothing::Font)
            }
        });
    }
    let before = needs::lend_font(ctx, Hgdi(dc), font).ok_or_else(refuse)?;
    let drawn = needs::draw_look(ctx, Hgdi(dc), &ops);
    needs::restore_font(ctx, Hgdi(dc), before);
    drawn?;
    Ok(Reply::Return(0))
}
