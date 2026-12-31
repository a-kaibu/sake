//! ComboBoxEx32 の項目 -1 (選びの欄)。CBEM_SETITEMW は欄を置き、文字を置いたことがあれば Edit へ書き直す。CBEM_GETITEMW の
//! 文字は Edit の今の文字で、値の無い画像は CBEN_GETDISPINFOW で親に尋ねる (guest/comboex.golden の setitem と fresh)。

use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{After, Combos, Function, Next, Procedure, Request, ask, done, held, items, message};
use super::super::{Asked, Item, Numbers, asked_of_parent, changed, written};

/// CBEN_GETDISPINFOW。
const DISPINFO: u32 = 0xFFFF_FCD9;
/// WM_GETTEXT。
const WM_GETTEXT: u32 = 0x000D;
/// CBEIF_TEXT。
const TEXT: u32 = 0x01;
/// 項目の文字の長さの上限。
const TEXT_LIMIT: usize = 0x7FFF;
/// 項目の番号 -1。
pub(super) const EDIT: u32 = u32::MAX;

/// CBEM_SETITEMW: `at` の COMBOBOXEXITEMW の旗の欄を置く。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウ、記録していない欄、文字の無い旗の TEXT、選んだ項目の書き換え、長すぎる文字
/// - 失敗: 読めない番地
/// - 後: 無い項目は FALSE、他は TRUE @test(sake::guests comboex::the_default_host_matches_windows) @test(sake::guests comboex6::the_default_host_matches_windows)
pub(super) fn set(state: &mut Combos<'_>, hwnd: Hwnd, at: u32) -> Procedure {
    let [mask, index, text, _, image, selected, _, indent, lparam] = state.guest.words::<9>(Va::new(at))?;
    let mut change = changed(mask, Numbers { image, selected, indent, lparam }).ok_or_else(message)?;
    if mask & TEXT != 0 {
        if text == 0 || text == u32::MAX {
            return Err(message());
        }
        change.text = Some(state.guest.wide_string(Va::new(text), TEXT_LIMIT)?.ok_or_else(message)?);
    }
    let held = held(state.combos, hwnd)?;
    if index == EDIT {
        let edit = held.edit;
        return match held.edited.change(change) {
            Some(text) => ask(Request::Block(text.iter().copied().chain([0]).flat_map(u16::to_le_bytes).collect()), Next::Chosen(edit, 1)),
            None => done(1),
        };
    }
    // 選んでいる項目を書き換えたときの Edit は測っていない。
    if held.items.current() == index {
        return Err(message());
    }
    let Some(item) = usize::try_from(index).ok().and_then(|at| held.items.items.get_mut(at)) else {
        return done(0);
    };
    item.apply(change);
    done(1)
}

/// CBEM_GETITEMW の項目 -1: 文字を求めれば Edit の文字を写してから、残りの欄を書く。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウ
/// - 後: Edit への WM_GETTEXT か残りの欄 @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn get(state: &mut Combos<'_>, hwnd: Hwnd, at: u32) -> Procedure {
    let [mask, _, text, room, ..] = state.guest.words::<9>(Va::new(at))?;
    if mask & TEXT == 0 {
        return fields(state, hwnd, at);
    }
    let edit = held(state.combos, hwnd)?.edit;
    ask(Request::Call(Function::Send, vec![edit, WM_GETTEXT, room, text]), Next::Read(hwnd, at))
}

/// [`get`] の数の欄を書き、値の無い画像があれば親に尋ねる。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウ、記録していない欄、書けない番地
/// - 失敗: 読めない番地
/// - 後: 欄を書いて TRUE か、CBEN_GETDISPINFOW を知らせる相手の問い @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn fields(state: &mut Combos<'_>, hwnd: Hwnd, at: u32) -> Procedure {
    let [mask, _, text, room, _, _, _, _, _] = state.guest.words::<9>(Va::new(at))?;
    let edited = held(state.combos, hwnd)?.edited.clone();
    let item = Item { text: Vec::new(), image: edited.image, selected_image: edited.selected_image, indent: edited.indent, lparam: edited.lparam };
    copy(state, Asked { at, mask }, &item)?;
    let asked = asked_of_parent(mask, [edited.image, edited.selected_image]);
    if asked == 0 {
        return done(1);
    }
    let words = [hwnd.0, 0, DISPINFO, asked, EDIT, text, room, edited.image.cast_unsigned(), edited.selected_image.cast_unsigned(), 0, edited.indent.cast_unsigned(), edited.lparam];
    items::notify(hwnd, words, After::Filled { at, mask: asked })
}

/// CBEN_GETDISPINFOW の構造体 `block` に親が置いた画像を、呼び出し側の COMBOBOXEXITEMW に写す。
///
/// # 契約
/// - 拒む: 書けない番地
/// - 失敗: 読めない番地
/// - 後: 尋ねた画像の欄を写す @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn filled(state: &mut Combos<'_>, block: u32, at: u32, mask: u32) -> Result<(), Halt> {
    let [_, _, _, _, _, _, _, image, selected, _, _, _] = state.guest.words::<12>(Va::new(block))?;
    let item = Item { image: image.cast_signed(), selected_image: selected.cast_signed(), ..Item::default() };
    copy(state, Asked { at, mask }, &item)
}

/// `item` の数の欄を、呼び出し側の COMBOBOXEXITEMW の旗のある所に書く。
///
/// # 契約
/// - 拒む: 記録していない欄、書けない番地
/// - 後: 旗のある欄を書く @test(sake::guests comboex::the_default_host_matches_windows)
fn copy(state: &mut Combos<'_>, asked: Asked, item: &Item) -> Result<(), Halt> {
    let (fields, _) = written(asked, item).ok_or_else(message)?;
    for (field, value) in fields {
        state.guest.write(Va::new(field), &value.to_le_bytes()).map_err(|_| message())?;
    }
    Ok(())
}
