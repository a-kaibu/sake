//! 列と項目を足す・読む・消すメッセージ ([`super`])。

use sake::win::abi::Guest;
use crate::User;
use crate::cases::User32Case;
use crate::Encoding;
use sake_user32_core::listview::column;
use sake_user32_core::listview::rows::{ASKED_IMAGE, Column, Row};
use crate::seq;
use crate::seq::Check;
use crate::seq::Step;
use sake::end::End;
use sake::guest::Va;
use sake::guest::le_bytes;
use sake::win::Reply;
use sake::win::abi;
use sake::win::api::TRUE;
use sake::win::api::unsupported;
use sake_user32_core::listview::order::Added;
use sake_user32_core::listview::repaint::Stale;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::listview as model;
use sake_user32_core::listview::requests;
use sake_user32_core::listview::Wanted;
use sake_user32_core::listview::notice::Ask;
use super::fetch::{ask_image, fetch};
use sake_user32_core::listview::act::Wanted as Receive;
use sake_user32_core::listview::notice::Note;
use sake_user32_core::listview::act::Act;
use super::{header, API, LVIF_IMAGE, LVIF_PARAM, LVIF_STATE, LVIF_TEXT, text, notify, state::state_of, then};

/// LVITEMA の測った欄の語の数。
const ITEM_WORDS: usize = 9;

/// LPSTR_TEXTCALLBACK。
const CALLBACK: u32 = u32::MAX;


/// LVITEMA を読む。
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Result<[u32; _], Reply>, End>)]
pub(super) fn read_item(ctx: &mut Ctx<'_, '_, User>, addr: u32) -> Result<Result<[u32; ITEM_WORDS], Reply>, End> {
    ctx.read_or_raise::<[u32; ITEM_WORDS]>(Va::new(addr))
}

/// LVM_SETITEMSTATE。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn set_state(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32, lparam: u32) -> Result<Reply, End> {
    let [_, _, _, bits, mask, _, _, _, _] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let Some(stated) = requests::state_change(&list.states(), index, Wanted { mask, bits }, list.single).map_err(|case| unsupported(API, case))? else {
        return Ok(Reply::Return(0));
    };
    let steps = stated.plans.into_iter().map(|(plan, counts)| then(hwnd, Act::Start { plan, counts })).collect();
    seq::answering(ctx, steps, stated.answer)
}

/// LVM_INSERTCOLUMNA: 列を足す。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, (u32, Encoding)) -> Result<Reply, End>)]
pub(super) fn insert_column(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32, (lparam, encoding): (u32, Encoding)) -> Result<Reply, End> {
    let [mask, format, width, heading, _, subitem] = match ctx.read_or_raise::<[u32; 6]>(Va::new(lparam))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let mut position = None;
    if mask & column::ORDER != 0 {
        match ctx.read_or_raise::<u32>(Va::new(lparam.wrapping_add(28)))? {
            // 負の iOrder は Windows がゲストごと止めるので、答えが無い。
            Ok(order) if order.cast_signed() < 0 => return Err(unsupported(API, User32Case::ListItemForm)),
            Ok(order) => position = Some(order),
            Err(reply) => return Ok(reply),
        }
    }
    let text = match text::read(ctx, heading, encoding)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let at = sake::guest::host_len(index).min(list.columns.len());
    let place = u32::try_from(at).map_err(|_| sake::win::state("列の番号が 32 ビットを超えた"))?;
    let asked = column::Asked { mask, format, subitem };
    let format = column::inserted_format(asked, place).ok_or(unsupported(API, User32Case::ListItemForm))?;
    // 項目のある一覧の途中に列を足すと副項目の文字がずれるが、その並びは Windows で測っていない。
    if at < list.columns.len() && !list.rows.is_empty() {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    list.columns.insert(at, Column { text, width, format, subitem: column::kept_subitem(asked) });
    list.order.add(Added { column: place, position });
    header::recolumned(ctx, hwnd)?;
    Ok(Reply::Return(place))
}

/// ゲストの項目の文字 (LPSTR_TEXTCALLBACK は持たない)。
#[flux_rs::spec(fn(&mut Ctx<User>, u32, Encoding) -> Result<Result<Option<Vec<u16>>, Reply>, End>)]
pub(super) fn cell_at(ctx: &mut Ctx<'_, '_, User>, addr: u32, encoding: Encoding) -> Result<Result<Option<Vec<u16>>, Reply>, End> {
    if addr == CALLBACK {
        return Ok(Ok(None));
    }
    Ok(text::read(ctx, addr, encoding)?.map(Some))
}

/// LVM_INSERTITEMA: 項目を足し、状態を持たせるなら知らせてから LVN_INSERTITEM を送る。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, (u32, Encoding)) -> Result<Reply, End>)]
pub(super) fn insert(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (lparam, encoding): (u32, Encoding)) -> Result<Reply, End> {
    let [mask, item, subitem, bits, state_mask, given, _, image, param] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    requests::insertable(requests::Fields { mask, subitem }).map_err(|case| unsupported(API, case))?;
    let cell = match cell_at(ctx, given, encoding)? {
        Ok(cell) => cell,
        Err(reply) => return Ok(reply),
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let at = sake::guest::host_len(item).min(list.rows.len());
    let item = u32::try_from(at).map_err(|_| sake::win::state("項目の番号が 32 ビットを超えた"))?;
    let param = if mask & LVIF_PARAM != 0 { param } else { 0 };
    let image = if mask & LVIF_IMAGE != 0 { image } else { 0 };
    list.rows.insert(at, Row { cells: vec![cell], state: 0, param, image });
    list.mark = model::mark_inserted(list.mark, item);
    header::relaid(ctx, hwnd)?;
    super::redraw::stale(ctx, hwnd, Stale::From(item))?;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let mut steps = Vec::new();
    let initial = requests::initial_state(mask, Wanted { mask: state_mask, bits }).map_err(|case| unsupported(API, case))?;
    if let Some(wanted) = initial {
        let plans = model::inserted(&list.states(), item, wanted, list.single).ok_or(unsupported(API, User32Case::ListItemForm))?;
        steps.extend(plans.into_iter().map(|plan| then(hwnd, Act::Start { plan, counts: false })));
    }
    steps.extend(super::bars::placing_steps(hwnd));
    steps.push(then(hwnd, Act::Inserted(item)));
    seq::answering(ctx, steps, item)
}

/// LVM_SETITEMA: 項目か副項目の文字と、項目の利用者の値を替える。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, (u32, Encoding)) -> Result<Reply, End>)]
pub(super) fn set_item(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (lparam, encoding): (u32, Encoding)) -> Result<Reply, End> {
    let [mask, item, subitem, _, _, text, _, image, param] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    requests::settable(requests::Fields { mask, subitem }).map_err(|case| unsupported(API, case))?;
    edit(ctx, hwnd, Act::Edit { item, mask, subitem, text, param, image, wide: encoding == Encoding::Wide })
}

/// LVM_SETITEMTEXTA: LVITEMA の副項目と文字で、番号 `item` の項目の文字を替える。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, (u32, Encoding)) -> Result<Reply, End>)]
pub(super) fn set_text(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, (lparam, encoding): (u32, Encoding)) -> Result<Reply, End> {
    let [_, _, subitem, _, _, text, _, _, _] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    edit(ctx, hwnd, Act::Edit { item, mask: LVIF_TEXT, subitem, text, param: 0, image: 0, wide: encoding == Encoding::Wide })
}

/// 文字か利用者の値を替える。項目そのもの (副項目 0) は親に CHANGING を問うてから。無い項目と列は FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Act) -> Result<Reply, End>)]
pub(super) fn edit(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, act: Act) -> Result<Reply, End> {
    let Act::Edit { item, mask, subitem, .. } = act else {
        return Err(sake::win::state("替える段でない"));
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if list.row(item).is_none() || (subitem != 0 && sake::guest::host_len(subitem) >= list.columns.len()) {
        return Ok(Reply::Return(0));
    }
    let steps = if subitem == 0 {
        vec![notify(list, hwnd, Note::Edited { item, after: false, changed: mask }, Check::Answer), then(hwnd, act)]
    } else {
        vec![then(hwnd, act)]
    };
    seq::answering(ctx, steps, TRUE)
}

/// LVM_GETITEMTEXTA: 副項目の文字を入れ物に写し、長さを答える。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, (u32, Encoding)) -> Result<Reply, End>)]
pub(super) fn get_text(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, (lparam, encoding): (u32, Encoding)) -> Result<Reply, End> {
    let [_, _, subitem, _, _, buffer, room, _, _] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    fetch(ctx, hwnd, Ask { item, subitem, buffer, room, text: true, image: 0, number: 0 }, (Receive::Text, encoding))
}

/// LVM_GETITEMA: 求めた欄を LVITEMA に書く。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, (u32, Encoding)) -> Result<Reply, End>)]
pub(super) fn get_item(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (lparam, encoding): (u32, Encoding)) -> Result<Reply, End> {
    let [mask, item, subitem, state, state_mask, buffer, room, image, param] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    requests::readable(mask).map_err(|case| unsupported(API, case))?;
    let Some(row) = state_of(ctx.dll_mut(), hwnd)?.row(item) else {
        return Ok(Reply::Return(0));
    };
    let state = if mask & LVIF_STATE != 0 { model::Mask(state_mask).of(row.state) } else { state };
    let param = if mask & LVIF_PARAM != 0 { row.param } else { param };
    let wants_image = mask & LVIF_IMAGE != 0;
    // 副項目の像は拡張様式で出すもので、測っていない。
    if wants_image && subitem != 0 {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let asks_image = wants_image && row.image == ASKED_IMAGE;
    let image = if wants_image && !asks_image { row.image } else { image };
    let bytes = le_bytes(&[mask, item, subitem, state, state_mask, buffer, room, image, param]);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(lparam), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    // iImage は LVITEM の八つ目の語、pszText は六つ目の語。
    let image = if asks_image { lparam.wrapping_add(28) } else { 0 };
    let ask = Ask { item, subitem, buffer, room, text: mask & LVIF_TEXT != 0, image, number: 0 };
    if ask.text {
        let field = lparam.wrapping_add(20);
        return fetch(ctx, hwnd, ask, (Receive::Item(field), encoding));
    }
    if image == 0 {
        return Ok(Reply::Return(TRUE));
    }
    ask_image(ctx, hwnd, ask)
}

/// LVM_DELETEITEM。無い項目は FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn delete(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let Some(plans) = model::delete(&list.states(), item) else {
        return Ok(Reply::Return(0));
    };
    let mut steps: Vec<Step> = plans.into_iter().map(|plan| then(hwnd, Act::Start { plan, counts: false })).collect();
    steps.push(notify(list, hwnd, Note::Deleting(item), Check::Nothing));
    steps.push(then(hwnd, Act::Remove(item)));
    seq::answering(ctx, steps, TRUE)
}
