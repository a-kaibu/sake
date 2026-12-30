//! フォント・行の高さ・当たり判定・見える行 ([`super`])。

use sake::win::abi::Guest;
use crate::User;
use crate::cases::User32Case;
use crate::inherited::text_at;
use sake::end::End;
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
use sake_user32_core::listview::label::{Label, Part};
use sake_user32_core::listview::scroll::Header;
use sake_user32_core::listview::scroll::Height;
use sake_user32_core::listview::scroll::RowHeight;
use sake_user32_core::listview::scroll::View;
use sake_user32_core::listview::scroll::Width;
use super::{API, images, state::ListView, NONE, state::state_of};

/// 一覧の既定のフォントの高さ (Segoe UI 9 ポイント、96 DPI)。
const DEFAULT_HEIGHT: i32 = -12;

const LVHT_ONITEMLABEL: u32 = 0x0004;
const LVHT_ONITEMICON: u32 = 0x0002;
/// 行全体を選ぶ一覧の、像と文字の外の列の中。
const LVHT_ONITEM: u32 = 0x000E;

const LVHT_NOWHERE: u32 = 0x0001;

const LVIR_SELECTBOUNDS: u32 = 3;

const LVIR_LABEL: u32 = 2;

const LVIR_ICON: u32 = 1;

/// LVM_GETITEMRECT の、行の全体。
const LVIR_BOUNDS: u32 = 0;

/// 見えている行。`height` はクライアントの高さ。
pub(super) fn viewed(list: &ListView, height: u32) -> View {
    View::of(list.top.absent(Absent::Unset, 0), Height(height), RowHeight(list.line), Header(list.header))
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
    Ok(window.client().size().1)
}

/// LVM_ENSUREVISIBLE。無い項目は FALSE。一部だけ見える行を許す指定は、レポート表示では効かない。
pub(super) fn ensure_visible(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32) -> Result<Reply, End> {
    let height = height_of(ctx.dll(), hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.row(item).is_none() {
        return Ok(Reply::Return(0));
    }
    list.top = Some(viewed(list, height).shown(item));
    Ok(Reply::Return(TRUE))
}

/// 最初の列の項目 `item` の文字の矩形の元。親に問う文字の項目と列の無い一覧は測っていない。
pub(super) fn label_of(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32) -> Result<Label, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let column = list.columns.first().map(|column| column.width).ok_or(unsupported(API, User32Case::ListItemForm))?;
    let text = list.row(item).and_then(|row| row.cell(0).cloned()).ok_or(unsupported(API, User32Case::ListItemForm))?;
    let (width, _) = measure_wide(ctx, hwnd, &text)?;
    let icon = images::width(state_of(ctx.dll_mut(), hwnd)?.images);
    Ok(Label { text: width, column, icon })
}

/// LVM_GETITEMRECT。無い項目の答えは測っていない。
pub(super) fn item_rect(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, rect: u32) -> Result<Reply, End> {
    let Ok([code, ..]) = ctx.read_or_raise::<[u32; 4]>(Va::new(rect))? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let height = height_of(ctx.dll(), hwnd)?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.row(item).is_none() || list.columns.is_empty() {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let mut widths = Vec::new();
    for column in &list.columns {
        widths.push(Width(column.width));
    }
    let [left, top, right, bottom] = viewed(list, height).bounds(item, &widths);
    let column = list.columns.first().map(|column| column.width).ok_or(unsupported(API, User32Case::ListItemForm))?;
    let after = label::text_start(images::width(list.images));
    let full = list.extended.full_row();
    let words = match code {
        LVIR_BOUNDS => [left, top, right, bottom],
        LVIR_ICON => [label::LEFT, top, after, bottom],
        LVIR_LABEL => [after, top, column, bottom],
        LVIR_SELECTBOUNDS if full => [left, top, right, bottom],
        LVIR_SELECTBOUNDS => [label::LEFT, top, label_of(ctx, hwnd, item)?.right(), bottom],
        _ => return Err(unsupported(API, User32Case::ListItemForm)),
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
    // 像の無い行全体の選びは測っていない。
    if full && list.images.icon.is_none() {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let widths: Vec<Width> = list.columns.iter().map(|column| Width(column.width)).collect();
    let head = list.header;
    let view = viewed(list, height);
    let count = list.count()?;
    // 見出しの上の点は測っていない。
    if y >= 0 && y.cast_unsigned() < head {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let Some(item) = view.item_at(y, count) else {
        return Ok((LVHT_NOWHERE, None));
    };
    let flags = match label_of(ctx, hwnd, item)?.part(x) {
        Some(Part::Icon) => LVHT_ONITEMICON,
        Some(Part::Label) => LVHT_ONITEMLABEL,
        None => {
            if !full || x < 0 || label::missed(x, &widths) == Some(-1) {
                return Ok((LVHT_NOWHERE, None));
            }
            LVHT_ONITEM
        }
    };
    Ok((flags, Some(item)))
}

/// クライアントの点 `at` に文字のある項目。像か行全体の選びのある一覧の押した所は測っていない。
pub(super) fn hit_item(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, at: (i32, i32)) -> Result<Option<u32>, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.images.icon.is_some() || list.extended.full_row() {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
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
    // 見出しや像のある一覧のフォントを替えた後の行は測っていない。
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.header != 0 || list.images.icon.is_some() {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    list.font = font;
    let line = if font == 0 { RowHeight::DEFAULT } else { RowHeight::of_text(measure(ctx, hwnd, &[])?.1) };
    state_of(ctx.dll_mut(), hwnd)?.line = line.0;
    Ok(Reply::Return(0))
}
