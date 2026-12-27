//! 列と項目を足す・読む・消すメッセージ ([`super`])。

use sake::win::abi::Guest;
use crate::User;
use crate::cases::User32Case;
use crate::defproc::WM_NOTIFY;
use crate::inherited::tab::cut;
use crate::inherited::text_at;
use crate::seq;
use crate::seq::Check;
use crate::seq::Param;
use crate::seq::Send;
use crate::seq::Step;
use sake::end::End;
use sake::guest::Va;
use sake::guest::le_bytes;
use sake::win::Reply;
use sake::win::abi;
use sake::win::api::TRUE;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::listview as model;
use sake_user32_core::listview::Target;
use sake_user32_core::listview::Wanted;
use super::note::Ask;
use super::note::Note;
use super::{API, act::Act, state::Column, LVIF_PARAM, LVIF_STATE, LVIF_TEXT, NONE, state::Row, notify, state::state_of, then};

/// LVITEMA の測った欄の語の数。
const ITEM_WORDS: usize = 9;

/// LPSTR_TEXTCALLBACK。
const CALLBACK: u32 = u32::MAX;

/// LVCF_FMT・LVCF_WIDTH・LVCF_TEXT。
const LVCF_MEASURED: u32 = 0x0007;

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
    let wanted = Wanted { mask, bits };
    if !wanted.held() {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let states = list.states();
    let target = if index == NONE { Target::All } else if list.row(index).is_some() { Target::One(index) } else { return Ok(Reply::Return(0)) };
    let plans = model::set_state(&states, target, wanted, list.single).ok_or(unsupported(API, User32Case::ListItemForm))?;
    let nothing = list.single && index == NONE && wanted.selects();
    // 呼び出しが FALSE になるのは、相手の項目の変更を親が拒んだときだけ。他の項目の選びを外すのを拒んでも、全ての項目の変更の
    // 一つを拒んでも TRUE。
    let steps = plans.into_iter().map(|plan| then(hwnd, Act::Start { plan, counts: target == Target::One(plan.target.item) })).collect();
    seq::answering(ctx, steps, if nothing { 0 } else { TRUE })
}

/// LVM_INSERTCOLUMNA: 列を足す。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn insert_column(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: u32, lparam: u32) -> Result<Reply, End> {
    let [mask, format, width, text] = match ctx.read_or_raise::<[u32; 4]>(Va::new(lparam))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if mask != LVCF_MEASURED {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let text = match text_at(ctx, API, text)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let at = sake::guest::host_len(index).min(list.columns.len());
    // 項目のある一覧の途中に列を足すと副項目の文字がずれるが、その並びは Windows で測っていない。
    if at < list.columns.len() && !list.rows.is_empty() {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    list.columns.insert(at, Column { text, width, format });
    Ok(Reply::Return(u32::try_from(at).map_err(|_| sake::win::state("列の番号が 32 ビットを超えた"))?))
}

/// ゲストの項目の文字 (LPSTR_TEXTCALLBACK は持たない)。
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Result<Option<Vec<u8>>, Reply>, End>)]
pub(super) fn cell_at(ctx: &mut Ctx<'_, '_, User>, addr: u32) -> Result<Result<Option<Vec<u8>>, Reply>, End> {
    if addr == CALLBACK {
        return Ok(Ok(None));
    }
    Ok(text_at(ctx, API, addr)?.map(Some))
}

/// LVM_INSERTITEMA: 項目を足し、状態を持たせるなら知らせてから LVN_INSERTITEM を送る。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn insert(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, lparam: u32) -> Result<Reply, End> {
    let [mask, item, subitem, bits, state_mask, text, _, _, param] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if mask & LVIF_TEXT == 0 || mask & !(LVIF_TEXT | LVIF_PARAM | LVIF_STATE) != 0 || subitem != 0 {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let cell = match cell_at(ctx, text)? {
        Ok(cell) => cell,
        Err(reply) => return Ok(reply),
    };
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let at = sake::guest::host_len(item).min(list.rows.len());
    let item = u32::try_from(at).map_err(|_| sake::win::state("項目の番号が 32 ビットを超えた"))?;
    let param = if mask & LVIF_PARAM != 0 { param } else { 0 };
    list.rows.insert(at, Row { cells: vec![cell], state: 0, param });
    list.mark = model::mark_inserted(list.mark, item);
    let mut steps = Vec::new();
    if mask & LVIF_STATE != 0 && model::Mask(state_mask).of(bits) != 0 {
        let wanted = Wanted { mask: state_mask, bits };
        if !wanted.held() {
            return Err(unsupported(API, User32Case::ListItemForm));
        }
        let plans = model::inserted(&list.states(), item, wanted, list.single).ok_or(unsupported(API, User32Case::ListItemForm))?;
        steps.extend(plans.into_iter().map(|plan| then(hwnd, Act::Start { plan, counts: false })));
    }
    steps.push(then(hwnd, Act::Inserted(item)));
    seq::answering(ctx, steps, item)
}

/// LVM_SETITEMA: 項目か副項目の文字と、項目の利用者の値を替える。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn set_item(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, lparam: u32) -> Result<Reply, End> {
    let [mask, item, subitem, _, _, text, _, _, param] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if mask == 0 || mask & !(LVIF_TEXT | LVIF_PARAM) != 0 || (subitem != 0 && mask != LVIF_TEXT) {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    edit(ctx, hwnd, Act::Edit { item, mask, subitem, text, param })
}

/// LVM_SETITEMTEXTA: LVITEMA の副項目と文字で、番号 `item` の項目の文字を替える。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn set_text(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, lparam: u32) -> Result<Reply, End> {
    let [_, _, subitem, _, _, text, _, _, _] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    edit(ctx, hwnd, Act::Edit { item, mask: LVIF_TEXT, subitem, text, param: 0 })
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
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn get_text(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, lparam: u32) -> Result<Reply, End> {
    let [_, _, subitem, _, _, buffer, room, _, _] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    fetch(ctx, hwnd, Ask { item, subitem, buffer, room }, true)
}

/// 項目の文字を入れ物に写す。持たない文字は親に問う。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Ask, bool) -> Result<Reply, End>)]
pub(super) fn fetch(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, ask: Ask, length: bool) -> Result<Reply, End> {
    let Ask { item, subitem, buffer, room } = ask;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let row = list.row(item).ok_or(unsupported(API, User32Case::ListItemForm))?;
    // 列の無い副項目も親に問う。
    if room == 0 {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    if let Some(text) = row.cell(subitem).cloned() {
        let copied = copy(ctx, &text, buffer, room)?;
        return Ok(Reply::Return(if length { copied } else { TRUE }));
    }
    let send = Step::Send(Send { hwnd: Hwnd(list.parent), message: WM_NOTIFY, wparam: Param::Value(list.id), lparam: Param::ListAsk { list: hwnd, ask }, check: Check::ListText });
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &[0]).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    seq::answering(ctx, vec![send, then(hwnd, Act::Copy { buffer, room, length })], 0)
}

/// `text` を `room` バイトの入れ物 `buffer` に写し、写した長さを返す。
#[flux_rs::spec(fn(&mut Ctx<User>, &[u8], u32, u32) -> Result<u32, End>)]
pub(super) fn copy(ctx: &mut Ctx<'_, '_, User>, text: &[u8], buffer: u32, room: u32) -> Result<u32, End> {
    let bytes = cut(text, sake::guest::host_len(room)).ok_or(unsupported(API, User32Case::ListItemForm))?;
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    let length = bytes.iter().take_while(|&&byte| byte != 0).count();
    u32::try_from(length).map_err(|_| sake::win::state("文字の長さが 32 ビットを超えた"))
}

/// LVM_GETITEMA: 求めた欄を LVITEMA に書く。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<Reply, End>)]
pub(super) fn get_item(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, lparam: u32) -> Result<Reply, End> {
    let [mask, item, subitem, state, state_mask, buffer, room, image, param] = match read_item(ctx, lparam)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if mask & !(LVIF_TEXT | LVIF_PARAM | LVIF_STATE) != 0 {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    let Some(row) = state_of(ctx.dll_mut(), hwnd)?.row(item) else {
        return Ok(Reply::Return(0));
    };
    let state = if mask & LVIF_STATE != 0 { model::Mask(state_mask).of(row.state) } else { state };
    let param = if mask & LVIF_PARAM != 0 { row.param } else { param };
    let bytes = le_bytes(&[mask, item, subitem, state, state_mask, buffer, room, image, param]);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(lparam), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    if mask & LVIF_TEXT == 0 {
        return Ok(Reply::Return(TRUE));
    }
    fetch(ctx, hwnd, Ask { item, subitem, buffer, room }, false)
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
