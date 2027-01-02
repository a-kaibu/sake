//! タブの見出しの寸法と絵を、ゲストの求めで返す ([`super`])。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Dll, TRUE, unsupported};
use kome::ThreadId;
use sake::win::args::Hwnd;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing};
use sake_geom::{Rect, Size};
use sake_user32_core::tab::{Draw, Icons, row_font};
use sake_user32_core::tab::body::{self, Adjust, Band, Side};
use sake_user32_core::tab::owner::{Font, Label, Padding, Strip, cell as measured_cell, items as owner_items};

use super::{API, BUTTON_TEXT, NONE, ROW_EXTRA, TCS_MULTILINE, inner, owner, state_of};
use super::super::Holder;
use crate::User;
use crate::cases::User32Case;
use crate::needs;
use crate::rects::{read_rect_at, write_rect_at};
use crate::seq::{self, Done, Step};
use crate::syscolor::system_color;
use crate::then::UserThen;

/// ImageList_DrawEx の CLR_DEFAULT。
const CLR_DEFAULT: u32 = 0xFF00_0000;
/// ImageList_DrawEx の ILD_TRANSPARENT。
const ILD_TRANSPARENT: u32 = 1;

/// 像の幅と高さを 32 ビットの符号付きにする。
fn picture(size: Option<(u32, u32)>) -> Result<Option<(i32, i32)>, End> {
    let side = |length: u32| i32::try_from(length).map_err(|_| unsupported(API, User32Case::UnmeasuredControlFace));
    match size {
        Some((width, height)) => Ok(Some((side(width)?, side(height)?))),
        None => Ok(None),
    }
}

/// TCM_ADJUSTRECT: 番地 `address` の長方形を、wParam が 0 なら中身の長方形、そうでなければタブの長方形にして 0。
///
/// # 契約
/// - 拒む: 寸法を決めていないか、長方形を読み書きできないか、自分で描かないタブの wParam が 0 でなければ `End`
/// - 後: 自分で描くタブは [`body::adjusted`]、他は [`inner`] の長方形を書いて 0 @test(sake::guests qlieconf::the_default_host_matches_windows) @test(sake::guests tabown::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読んだ後で書けずに止まる
pub(super) fn adjust(ctx: &mut Ctx<'_, '_, User>, holder: Holder, outer: u32, address: u32) -> Result<Reply, End> {
    let tab = state_of(ctx.dll_mut(), holder)?;
    let (owner, font, themed, vacant, size) = (tab.owner, tab.font, tab.themed, tab.items.is_empty(), tab.icon);
    let (height, row) = match owner {
        // 見出しが無ければ行の高さを取らず、四方を縁だけ縮める (guest/tabown.golden の vacant)。
        _ if vacant => (0, sake_user32_core::shapes::TAB_EDGE),
        Some(owner) => (owner.row(holder.style).ok_or(unsupported(API, User32Case::UnmeasuredControlFace))?, sake_user32_core::shapes::TAB_EDGE),
        None => {
            let tall = needs::font_height(ctx, API, font)?;
            let tall = row_font(tall, picture(size)?.map(|(_, height)| height)).ok_or(unsupported(API, User32Case::UnmeasuredControlFace))?;
            (tall, if themed { ROW_EXTRA.wrapping_add(1) } else { ROW_EXTRA })
        }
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
    let tab = state_of(ctx.dll_mut(), holder)?;
    let shown: Vec<bool> = tab.items.iter().map(|item| item.image != NONE).collect();
    let icon = picture(tab.icon)?;
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    let cell = measured_cell(Font { average, tall }, icon.map(|(_, height)| height), Padding::default()).ok_or_else(refuse)?;
    let items = match icon {
        Some((width, _)) => {
            let labels = widths.into_iter().zip(shown).map(|(text, image)| Label { text, image }).collect::<Vec<_>>();
            owner_items(&labels, Some(width), Padding::default(), cell, Strip::Tabs)
        }
        None => sake_user32_core::tab::items(&widths, cell),
    }
    .ok_or_else(refuse)?;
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

/// WM_PAINT (wParam の DC): タブを描く列を始めて 0。
///
/// # 契約
/// - 拒む: [`segment`] の拒むものなら `End`
/// - 後: 本体と見出しを DC に描く。DC に選んでいるフォントは変えない @test(sake::guests tabpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Holder, u32) -> Result<Reply, End>)]
pub(super) fn paint(ctx: &mut Ctx<'_, '_, User>, holder: Holder, dc: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    seq::run(ctx, thread, vec![Step::TabDraw { hwnd: holder.hwnd, dc: Hgdi(dc), from: 0 }], Done::Value(0))
}

/// [`segment`] を一度進める。像の呼び出しがあれば、続きの段を列の先頭に置いて返す。
///
/// # 契約
/// - 拒む: [`segment`] の拒むものと、列が無ければ `End`
/// - 後: 上の呼び出し @test(sake::guests tabicon::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, (Hwnd, Hgdi, u32)) -> Result<Option<Reply>, End>)]
pub(crate) fn draw_step(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, (hwnd, dc, from): (Hwnd, Hgdi, u32)) -> Result<Option<Reply>, End> {
    let Some((call, next)) = segment(ctx, hwnd, dc, from)? else {
        return Ok(None);
    };
    seq::step::again(ctx, thread, Step::TabDraw { hwnd, dc, from: next })?;
    Ok(Some(Reply::Call(call)))
}

/// タブ `hwnd` の絵の、`from` 番目から次の像の前までを DC に描き、像があればそれを描く ImageList_DrawEx の呼び出しと、その次の番号を
/// 返す。描き終えたら `None`。
///
/// # 契約
/// - 拒む: [`layout`] と [`sake_user32_core::tab::paint`] の拒むもの、DC でないハンドルなら `End`
/// - 後: 上の範囲を描く @test(sake::guests tabpaint::the_default_host_matches_windows) @test(sake::guests tabicon::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hgdi, u32) -> Result<Option<(Callback, u32)>, End>)]
pub(super) fn segment(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, from: u32) -> Result<Option<(Callback, u32)>, End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    let holder = super::super::holder(ctx.dll(), API, hwnd.0)?;
    // 自分で描くタブの絵は、親の WM_DRAWITEM を含めて測っていない。
    if state_of(ctx.dll_mut(), holder)?.owner.is_some() {
        return Err(refuse());
    }
    let (items, font) = layout(ctx, holder)?;
    let whole = seq::window_bounds(ctx, holder.hwnd)?;
    let client = Size { width: i32::try_from(whole.right).map_err(|_| refuse())?, height: i32::try_from(whole.bottom).map_err(|_| refuse())? };
    let tab = state_of(ctx.dll_mut(), holder)?;
    let texts: Vec<Vec<u8>> = tab.items.iter().map(|item| item.text.clone()).collect();
    let pictures: Vec<u32> = tab.items.iter().map(|item| item.image).collect();
    let (images, size) = (tab.images, tab.icon);
    let selected = sake::guest::host_len(tab.selected);
    tab.drawn(&items);
    let focused = crate::child::focused(ctx.dll(), holder.hwnd);
    let shown: Vec<bool> = pictures.iter().map(|&image| image != NONE).collect();
    let icons = picture(size)?.map(|(width, height)| Icons { width, height, shown: &shown });
    let draws = sake_user32_core::tab::paint(client, &items, icons, selected, focused).ok_or_else(refuse)?;
    let mut ops = Vec::with_capacity(draws.len());
    let mut call = None;
    for (at, draw) in (0u32..).zip(draws) {
        // 切り抜きは描く呼び出しごとに掛け直すので、済んだ所の分も積む。
        let done = at < from;
        if done && !matches!(draw, Draw::Within(_)) {
            continue;
        }
        match draw {
            Draw::Within(rect) => ops.push(Op::Within(needs::logical_area(ctx, API, dc.0, rect)?)),
            Draw::Fill(rect, color) => ops.push(Op::Fill(needs::logical_area(ctx, API, dc.0, rect)?, system_color(color))),
            Draw::Dots(rect, color) => ops.push(Op::Dots(needs::logical_area(ctx, API, dc.0, rect)?, system_color(color))),
            Draw::Label { index, at: (x, y) } => {
                let area = needs::logical_area(ctx, API, dc.0, [x, y, x, y])?;
                ops.push(Op::Text((area.left, area.top), texts.get(index).cloned().ok_or_else(refuse)?, system_color(BUTTON_TEXT), Smoothing::Font));
            }
            Draw::Image { index, at: (x, y), height } => {
                let area = needs::logical_area(ctx, API, dc.0, [x, y, x, y])?;
                let image = *pictures.get(index).ok_or_else(refuse)?;
                let coordinate = |value: i64| i32::try_from(value).map(i32::cast_unsigned).map_err(|_| refuse());
                let (x, y) = (coordinate(area.left)?, coordinate(area.top)?);
                // 幅の 0 は像の幅の全部。
                let args = [images, image, dc.0, x, y, 0, height.cast_unsigned(), CLR_DEFAULT, CLR_DEFAULT, ILD_TRANSPARENT].map(Arg::Value).to_vec();
                let target = needs::api_gate(ctx, Dll::Comctl32, "ImageList_DrawEx")?;
                call = Some((Callback { target, args: args.into(), then: UserThen::Resume.then() }, at.checked_add(1).ok_or_else(refuse)?));
                break;
            }
        }
    }
    let before = needs::lend_font(ctx, dc, font).ok_or_else(refuse)?;
    let drawn = needs::draw_look(ctx, dc, &ops);
    needs::restore_font(ctx, dc, before);
    drawn?;
    Ok(call)
}
