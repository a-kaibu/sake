//! ComboBoxEx32 の項目 (CBEM_INSERTITEMW・CBEM_GETITEMW・CB_SETCURSEL・CB_RESETCONTENT) と、親への知らせ。

use sake_num::host_len;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;

use super::{After, Combos, Family, Function, Held, Next, Procedure, Request, ask, done, edited, held, lacking, message};
use super::super::{Asked, Item, insertable, written};

/// CBEN_INSERTITEM と CBEN_DELETEITEM。
const INSERTED: u32 = 0xFFFF_FCDF;
const DELETED: u32 = 0xFFFF_FCDE;
/// CBEIF_LPARAM。
const LPARAM: u32 = 0x20;
/// 項目の文字の長さの上限。
const TEXT_LIMIT: usize = 0x7FFF;
/// WM_SETTEXT。
const WM_SETTEXT: u32 = 0x000C;
/// WM_NOTIFY。
const WM_NOTIFY: u32 = 0x004E;

/// NMCOMBOBOXEXW の番号の欄の無い 12 語を、相手を尋ねてから親に知らせる。
pub(super) const fn notify(hwnd: Hwnd, words: [u32; 12], after: After) -> Procedure {
    ask(Request::Family(hwnd), Next::Addressing(hwnd, words, after))
}

/// 知らせる相手が分かったので、構造体を置く。
///
/// # 契約
/// - 拒む: 子でないウィンドウ
/// - 後: 番号の欄を入れた 12 語を置く問い @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn addressed(mut words: [u32; 12], after: After, family: Option<Family>) -> Procedure {
    let Family { parent, id } = family.ok_or_else(lacking)?;
    let [_, place, ..] = &mut words;
    *place = id;
    ask(Request::Block(words.map(u32::to_le_bytes).concat()), Next::Blocked(parent, id, after))
}

/// 構造体を置いたので、親に送る。
///
/// # 契約
/// - 後: WM_NOTIFY の呼び出し @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn send(parent: Hwnd, id: u32, after: After, block: u32) -> Procedure {
    ask(Request::Call(Function::Send, vec![parent.0, WM_NOTIFY, id, block]), Next::Sent(block, after))
}

/// 知らせの後。
///
/// # 契約
/// - 後: 答えか次の知らせ @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn after(after: After) -> Procedure {
    match after {
        After::Answer(value) => done(value),
        After::Delete(hwnd, left) => deleting(hwnd, left),
        After::Filled { .. } => done(1),
    }
}

/// CBEM_INSERTITEMW: 項目を終わりに足して CBEN_INSERTITEM を知らせ、番号を返す。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウ、文字・画像・選んだ画像・字下げの揃っていない項目、途中への追加、長すぎる文字
/// - 失敗: 読めない番地
/// - 後: 項目が増える @test(sake::guests comboex::the_default_host_matches_windows) @test(sake::guests comboex6::the_default_host_matches_windows)
pub(super) fn insert(state: &mut Combos<'_>, hwnd: Hwnd, at: u32) -> Procedure {
    held(state.combos, hwnd)?;
    let [mask, index, text, room, image, selected, overlay, indent, lparam] = state.guest.words::<9>(Va::new(at))?;
    if !insertable(mask) || text == 0 || text == u32::MAX {
        return Err(message());
    }
    let found = state.guest.wide_string(Va::new(text), TEXT_LIMIT)?.ok_or_else(message)?;
    // 旗の無い lParam は持たない。
    let kept = if mask & LPARAM != 0 { lparam } else { 0 };
    let item = Item { text: found, image: image.cast_signed(), selected_image: selected.cast_signed(), indent: indent.cast_signed(), lparam: kept };
    let number = held(state.combos, hwnd)?.items.append(index, item).ok_or_else(message)?;
    // 知らせの項目の番号は、渡された番号 (-1 も) のまま。
    let words = [hwnd.0, 0, INSERTED, mask, index, text, room, image, selected, overlay, indent, kept];
    notify(hwnd, words, After::Answer(number))
}

/// CBEM_GETITEMW: `at` の COMBOBOXEXITEMW に、求めた欄を書いて TRUE。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウ、無い項目、記録していない欄、書けない番地、場所に収まらない文字
/// - 失敗: 読めない番地
/// - 後: 欄を書く。文字は呼び出し側の場所に終わりの NUL まで写す @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn get(state: &mut Combos<'_>, hwnd: Hwnd, at: u32) -> Procedure {
    let [mask, index, text, room, _, _, _, _, _] = state.guest.words::<9>(Va::new(at))?;
    if index == edited::EDIT {
        return edited::get(state, hwnd, at);
    }
    let Some(item) = held(state.combos, hwnd)?.items.items.get(host_len(index)).cloned() else {
        return done(0);
    };
    let (fields, texted) = written(Asked { at, mask }, &item).ok_or_else(message)?;
    for (field, value) in fields {
        state.guest.write(Va::new(field), &value.to_le_bytes()).map_err(|_| message())?;
    }
    if texted {
        // 場所に収まらない文字の切り方は測っていない。
        if item.text.len() >= host_len(room) {
            return Err(message());
        }
        let bytes: Vec<u8> = item.text.into_iter().chain([0]).flat_map(u16::to_le_bytes).collect();
        state.guest.write(Va::new(text), &bytes).map_err(|_| message())?;
    }
    done(1)
}

/// CB_SETCURSEL: 項目を選んで Edit にその文字を置き、番号を返す。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウ、無い項目 (-1 も)
/// - 後: Edit へ WM_SETTEXT @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn choose(combos: &mut BTreeMap<u32, Held>, hwnd: Hwnd, index: u32) -> Procedure {
    let held = held(combos, hwnd)?;
    let edit = held.edit;
    let text = held.items.choose(index).ok_or_else(message)?;
    let bytes = text.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect();
    ask(Request::Block(bytes), Next::Chosen(edit, index))
}

/// [`choose`] の文字を置いた。
///
/// # 契約
/// - 後: Edit へ WM_SETTEXT を送り、戻ったら番号 @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn chosen(edit: u32, index: u32, block: u32) -> Procedure {
    ask(Request::Call(Function::Send, vec![edit, WM_SETTEXT, 0, block]), Next::Sent(block, After::Answer(index)))
}

/// CB_RESETCONTENT の残りの項目 `left` を、後ろから順に CBEN_DELETEITEM で知らせる。
///
/// # 契約
/// - 後: 項目の番号と lParam だけを知らせ、全て知らせたら TRUE @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn deleting(hwnd: Hwnd, mut left: Vec<Item>) -> Procedure {
    let Some(item) = left.pop() else {
        return done(1);
    };
    let number = u32::try_from(left.len()).map_err(|_| message())?;
    let words = [hwnd.0, 0, DELETED, LPARAM, number, 0, 0, 0, 0, 0, 0, item.lparam];
    notify(hwnd, words, After::Delete(hwnd, left))
}
