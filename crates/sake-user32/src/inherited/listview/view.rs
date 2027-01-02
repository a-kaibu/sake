//! フォント・行の高さ・当たり判定・見える行 ([`super`])。

use sake_user32_core::listview::bars::Occasion;
use sake_user32_core::listview::repaint::{Ensuring, Redraw, Shift, Stale};
use sake_user32_core::invalidate::Change;
use super::{redraw, then};
use super::state::sized_list;
use sake_user32_core::listview::act::Act;
use sake_user32_core::listview::state::ListView;
use sake::win::abi::Guest;
use crate::User;
use crate::cases::User32Case;
use crate::inherited::text_at;
use sake::end::End;
use sake_user32_core::look::Draw;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi;
use sake::win::api::TRUE;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage::{self, cp932::Invalid};
use sake_gdi32::Hgdi;
use sake_num::Absent;
use sake_num::OrAbsent;
use sake_user32_core::listview::label;
use sake_user32_core::listview::label::Label;
use sake_user32_core::listview::spot;
use sake_user32_core::listview::scroll::RowHeight;
use sake_user32_core::listview::scroll::Width;
use super::{API, NONE, state::{state_of, count}};

/// 一覧の既定のフォントの高さ (Segoe UI 9 ポイント、96 DPI)。
const DEFAULT_HEIGHT: i32 = -12;

/// 当たり判定の欄。
const fn probed(list: &ListView) -> spot::Probed {
    spot::Probed { full: list.extended.full_row(), icon: list.images.icon.is_some(), header: list.rows_top() }
}

/// 一覧のフォント。WM_SETFONT の無い一覧は Segoe UI 9 ポイントで描く (guest/listfont.golden の default)。
pub(super) fn font_of(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Hgdi, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.font != 0 {
        return Ok(Hgdi(list.font));
    }
    if list.own_font != 0 {
        return Ok(Hgdi(list.own_font));
    }
    let code_page = ctx.core().code_page;
    let font = ctx.under_mut().message_font(DEFAULT_HEIGHT, code_page).ok_or(End::Limit(kome::Resource::Objects))?;
    state_of(ctx.dll_mut(), hwnd)?.own_font = font.0;
    Ok(font)
}

/// 一覧のフォントでの文字列 `bytes` の幅と tmHeight。
pub(super) fn measure(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, bytes: &[u8]) -> Result<(i32, i32), End> {
    let font = font_of(ctx, hwnd)?;
    crate::msgbox::measured(ctx, font, |ctx, dc| crate::needs::text_extent(ctx, API, dc.0, bytes))
}

/// 一覧のフォントでの文字列 `units` の幅と tmHeight。既定の ANSI コードページの文字だけなら A の文字と同じに測り、
/// 他の文字があれば一字ずつの幅の和。
pub(super) fn measure_wide(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, units: &[u16]) -> Result<(i32, i32), End> {
    let code_page = ctx.core().code_page;
    if let Some(bytes) = codepage::ansi(units, code_page).filter(|bytes| codepage::widen(bytes, code_page, Invalid::Replace).is_some_and(|back| back == units)) {
        return measure(ctx, hwnd, &bytes);
    }
    let (_, height) = measure(ctx, hwnd, &[])?;
    let font = font_of(ctx, hwnd)?;
    let mut letters = Vec::new();
    for &unit in units {
        letters.push(crate::msgbox::measured(ctx, font, |ctx, dc| crate::needs::text_letter(ctx, API, dc.0, unit))?);
    }
    let width = label::text_width(&letters).ok_or(unsupported(API, User32Case::ListItemForm))?;
    Ok((width, height))
}

/// 一覧のクライアントの高さ。
pub(super) fn height_of(user: &User, hwnd: Hwnd) -> Result<u32, End> {
    let window = user.window(hwnd.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?;
    Ok(window.client().size().height)
}

/// LVM_ENSUREVISIBLE。無い項目は FALSE。一部だけ見える行を許す指定は、レポート表示では効かない。
pub(super) fn ensure_visible(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (item, visible): (u32, bool)) -> Result<Reply, End> {
    let off = state_of(ctx.dll_mut(), hwnd)?.redraw != Redraw::On;
    // 描き直しを止めた画面の一覧の先頭を動かすのは、全体の描き直しを待つ間だけ測った。
    if visible && off && !redraw::deferring(ctx, hwnd)? {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    let shift = reveal(ctx, hwnd, item, visible && !off)?;
    let answer = u32::from(shift != Shift::Missing);
    if !visible || !matches!(shift, Shift::Moved { .. }) {
        return Ok(Reply::Return(answer));
    }
    let steps = vec![then(hwnd, Act::Bars(Occasion::Changed))];
    crate::seq::answering(ctx, steps, answer)
}

/// 項目 `item` が見えるように先頭の行を置く。`shown` の一覧は、動く行が少なければ画素を動かして現れた行だけを、多ければ全体を描き直しに回す
/// (Windows 実機 guest/listscroll.golden)。
///
/// # 契約
/// - 拒む: 一覧が無い、[`crate::shift::move_pixels`] の拒むウィンドウなら `End`
/// - 後: 上の通り @test(sake::guests listscroll::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 先頭の行を置いた後で止まる
pub(super) fn reveal(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, shown: bool) -> Result<Shift, End> {
    let (client, list) = sized_list(ctx, hwnd)?;
    let shift = list.ensure(Ensuring { item, height: client.height });
    let Shift::Moved { from } = shift else { return Ok(shift) };
    if !shown {
        return Ok(shift);
    }
    match list.shifted(client, from) {
        Some((part, by)) => {
            let done = crate::shift::move_pixels(ctx, API, hwnd, (0, by), Some(part), Some(part))?;
            crate::validate::change(ctx, hwnd, done.changed.areas(), Change::Add { erase: true })?;
        }
        None => redraw::stale(ctx, hwnd, Stale::All)?,
    }
    Ok(shift)
}

/// 列 0 を左端から動かした一覧の項目の位置は測っていない。
fn unmoved(list: &ListView) -> Result<(), End> {
    if list.order.leads_with_the_first() { Ok(()) } else { Err(unsupported(API, User32Case::ListItemForm)) }
}

/// 最初の列の項目 `item` の文字の矩形の元。親に問う文字の項目と列の無い一覧は測っていない。
pub(super) fn label_of(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32) -> Result<Label, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    unmoved(list)?;
    let column = list.columns.first().map(|column| column.width).ok_or(unsupported(API, User32Case::ListItemForm))?;
    let text = list.row(item).and_then(|row| row.cell(0).cloned()).ok_or(unsupported(API, User32Case::ListItemForm))?;
    let (width, _) = measure_wide(ctx, hwnd, &text)?;
    // 項目の文字の矩形は DrawText の幅で、詰め幅が入る (CI の Windows、guest/segwidth.golden)。
    let font = font_of(ctx, hwnd)?;
    let width = crate::msgbox::measured(ctx, font, |ctx, dc| Ok(crate::drawtext::kerns(ctx, API, dc.0, &text, false)?.total(width)))?;
    let icon = sake_user32_core::listview::images::width(state_of(ctx.dll_mut(), hwnd)?.images);
    Ok(Label { text: width, column, icon })
}

/// LVM_GETITEMRECT。番号が項目の数以上なら何も書かず FALSE (guest/listcolumns.golden)。番号 -1 の答えは測っていない。
pub(super) fn item_rect(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, rect: u32) -> Result<Reply, End> {
    let Ok([code, ..]) = ctx.read_or_raise::<[u32; 4]>(Va::new(rect))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let height = height_of(ctx.dll(), hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    unmoved(list)?;
    if item != NONE && list.row(item).is_none() {
        return Ok(Reply::Return(0));
    }
    if item == NONE || list.columns.is_empty() {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let mut widths = Vec::new();
    for column in &list.columns {
        widths.push(Width(column.width));
    }
    let [left, top, right, bottom] = list.view(height).bounds(item, &widths);
    let column = list.columns.first().map(|column| column.width).ok_or(unsupported(API, User32Case::ListItemForm))?;
    let after = label::text_start(sake_user32_core::listview::images::width(list.images));
    let line = spot::Line { bounds: [left, top, right, bottom], column, after, full: list.extended.full_row() };
    let words = match spot::item_rect(line, code).map_err(|case| unsupported(API, case))? {
        spot::ItemRect::Words(words) => words,
        spot::ItemRect::UpToText => [label::LEFT, top, label_of(ctx, hwnd, item)?.right(), bottom],
    };
    let mut bytes = Vec::new();
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    Ok(Reply::Return(TRUE))
}

/// LVM_HITTEST: 点が項目の像か文字 (行全体を選ぶ一覧は列の中) の上ならその旗と項目、他は LVHT_NOWHERE と -1。副項目は書かない。
pub(super) fn hit_test(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, info: u32) -> Result<Reply, End> {
    let Ok([x, y, _, _]) = ctx.read_or_raise::<[u32; 4]>(Va::new(info))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let (flags, item) = touched(ctx, hwnd, (x.cast_signed(), y.cast_signed()))?;
    let found = item.absent(Absent::NotFound, NONE);
    let mut bytes = Vec::new();
    for word in [x, y, flags, found] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(info), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    Ok(Reply::Return(found))
}

/// クライアントの点の LVHT_* の旗と項目。
fn touched(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (x, y): (i32, i32)) -> Result<(u32, Option<u32>), End> {
    let height = height_of(ctx.dll(), hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let full = list.extended.full_row();
    unmoved(list)?;
    spot::probeable(probed(list), y).map_err(|case| unsupported(API, case))?;
    let widths: Vec<Width> = list.columns.iter().map(|column| Width(column.width)).collect();
    let view = list.view(height);
    let count = count(list)?;
    let Some(item) = view.item_at(y, count) else {
        return Ok((spot::NOWHERE.flags, None));
    };
    let part = label_of(ctx, hwnd, item)?.part(x);
    let touch = spot::touch(part, full, x, &widths);
    Ok((touch.flags, touch.on_item.then_some(item)))
}

/// クライアントの点 `at` に文字のある項目。像か行全体の選びのある一覧の押した所は測っていない。
pub(super) fn hit_item(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, at: (i32, i32)) -> Result<Option<u32>, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    spot::clickable(probed(list)).map_err(|case| unsupported(API, case))?;
    Ok(touched(ctx, hwnd, at)?.1)
}

/// LVM_GETSTRINGWIDTHA: 一覧のフォントでの文字列の幅。
pub(super) fn string_width(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, text: u32) -> Result<Reply, End> {
    let Ok(bytes) = text_at(ctx, API, text)? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let (width, _) = measure(ctx, hwnd, &bytes)?;
    Ok(Reply::Return(width.cast_unsigned()))
}

/// WM_SETFONT: フォントを覚えて、行の高さを測り直す。0 は既定のフォント。
pub(super) fn set_font(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    spot::fontable(probed(list)).map_err(|case| unsupported(API, case))?;
    list.font = font;
    let line = if font == 0 { RowHeight::DEFAULT } else { RowHeight::of_text(measure(ctx, hwnd, &[])?.1) };
    state_of(ctx.dll_mut(), hwnd)?.line = line.0;
    super::header::relaid(ctx, hwnd)?;
    Ok(Reply::Return(0))
}

/// ウィンドウ `window` の DC に、一覧 `list` のフォントで `draws` を描いて画面に出す。
///
/// # 契約
/// - 拒む: DC を作れないか描けなければ `End`
/// - 後: 上の通り @test(sake::guests listshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — DC を作った後で止まる
pub(super) fn drawn(ctx: &mut Ctx<'_, '_, User>, window: Hwnd, list: Hwnd, draws: Vec<Draw<Hgdi>>) -> Result<(), End> {
    let font = font_of(ctx, list)?;
    let clip = crate::seq::outgoing::update_or_whole(ctx, window)?;
    let dc = crate::needs::window_dc(ctx, window, Some(clip))?;
    crate::needs::select_font(ctx, dc, font.0);
    crate::needs::draw_look(ctx, dc, &crate::control::look::all(draws))?;
    crate::needs::discard_dc(ctx, dc);
    crate::needs::present(ctx, window);
    Ok(())
}
