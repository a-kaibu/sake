//! 文字列の区切り (ScriptItemize) と改行の位置 (ScriptBreak)。
//!
//! 答えは Windows 実機 (guest/uspitem.golden) で測った。

use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::step::Halt;
use crate::cases::Usp10Case;
use crate::Uniscribe;
use crate::refused;
use crate::cleared;
use sake_usp10_core::itemize::{CONTEXTUAL, CONTROL, Mode, Pieces, Room, SUBSTITUTE, divided, mode_of, room_for};
use sake_usp10_core::kinds::breaks;

use crate::memory::{read_unit, read_units, read_word, store_bytes, write_words};
use crate::script::{E_INVALIDARG, S_OK};

sake_winapi::word_args! {
    i32, u32::cast_signed;
    /// 文字列の UTF-16 の語の数。
    TextUnits,
    /// SCRIPT_ITEM の部屋の数。
    ItemRoom,
}
sake_winapi::portable_low!(TextUnits, ItemRoom);

/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;

/// 渡された SCRIPT_CONTROL と SCRIPT_STATE の語。
///
/// # 契約
/// - 拒む: 読めない場所と、測っていない設定 (数字の言語と fContextDigits の他の SCRIPT_CONTROL、fDigitSubstitute の他の SCRIPT_STATE) なら `Refused`
/// - 後: 片方でも NULL なら `None` (Windows は渡した方も見ない)、他は二つの語 @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
pub(crate) fn settings(view: &mut dyn Uniscribe, control: Va, state: Va) -> Result<Option<(u32, u16)>, Halt> {
    if control.get() == 0 || state.get() == 0 {
        return Ok(None);
    }
    let control = read_word(view, control.get())?;
    let state = read_unit(view, state.get())?;
    if control & !(CONTEXTUAL | 0xFFFF) != 0 || state & !SUBSTITUTE != 0 {
        return Err(refused(Usp10Case::OtherItemSettings));
    }
    Ok(Some((control, state)))
}

/// 数の出力先 `found` が NULL でなければ `count` を書く。
///
/// # 契約
/// - 拒む: 書けなければ `Refused`
/// - 後: NULL でない出力先に `count` @test(sake::guests uspitem::the_default_host_matches_windows)
fn tell(view: &mut dyn Uniscribe, found: Va, count: u32) -> Result<(), Halt> {
    if found.get() == 0 { Ok(()) } else { write_words(view, found.get(), &[count]) }
}

/// ScriptItemize: 文字列を文字の種類で区切り、SCRIPT_ITEM の並びを書く。
///
/// # 契約
/// - 拒む: 読めない引数、測っていない文字、[`settings`] の拒むもの、Windows が内部の途中の数で足りるかを決める部屋の数 (区切りの数より多く、文字の数以下)、書けない出力先なら `Refused`
/// - 後: 数の出力先が NULL でなければ、断るとき 0 を書く。NULL の文字列か出力先・1 より少ない文字・2 より少ない部屋は E_INVALIDARG、足りない部屋は E_OUTOFMEMORY。他は [`divided`] の部分と、終わりの一つと、部分の数を書いて S_OK。最後のエラーは変えない @test(sake::guests uspitem::the_default_host_matches_windows)
pub fn script_itemize(view: &mut dyn Uniscribe, (text, units_count, room, control, state, out, found): (Va, TextUnits, ItemRoom, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let (units_count, room) = (units_count.0, room.0);
    tell(view, found, 0)?;
    if text.get() == 0 || out.get() == 0 || units_count <= 0 || room < 2 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    let count = units_count.cast_unsigned();
    let units = read_units(view, text.get(), count)?;
    let (mode, given) = match settings(view, control, state)? {
        Some((control, state)) => (mode_of(&units, control, state), state),
        None => (Mode::Plain, 0),
    };
    let Some(items) = divided(&units, mode) else { return Err(refused(Usp10Case::UnmeasuredCharacter)) };
    let count_items = u32::try_from(items.len()).map_err(|_| refused(Usp10Case::UnreadableArgs))?;
    match room_for(Pieces { items: count_items, chars: count }, room.cast_unsigned()) {
        Room::Short => return Ok(Answer::new(E_OUTOFMEMORY)),
        Room::Undecided => return Err(refused(Usp10Case::UndecidedItemRoom)),
        Room::Enough => {}
    }
    let mut bytes = Vec::new();
    for item in &items {
        let at = u32::try_from(item.at).map_err(|_| refused(Usp10Case::UnreadableArgs))?;
        bytes.extend(at.to_le_bytes());
        bytes.extend(u16::from(item.script).to_le_bytes());
        bytes.extend((given | item.level).to_le_bytes());
    }
    bytes.extend(count.to_le_bytes());
    bytes.extend(u32::from(if mode == Mode::Plain { CONTROL } else { 0 }).to_le_bytes());
    store_bytes(view, out.get(), &bytes)?;
    tell(view, found, count_items)?;
    Ok(Answer::new(S_OK))
}

/// ScriptBreak: 文字ごとの改行と文字と語の切れ目 (SCRIPT_LOGATTR) を書く。
///
/// # 契約
/// - 拒む: 読めない文字列、測っていない文字、書けない出力先なら `Refused`
/// - 後: NULL の引数と負の数は E_INVALIDARG で最後のエラーを変えず、0 文字は E_FAIL で最後のエラーを 0 にする。他は [`breaks`] を書いて最後のエラーを 0 にし、S_OK @test(sake::guests uspitem::the_default_host_matches_windows)
pub fn script_break(view: &mut dyn Uniscribe, (text, count, analysis, out): (Va, TextUnits, Va, Va)) -> Result<Answer, Halt> {
    let count = count.0;
    if text.get() == 0 || analysis.get() == 0 || out.get() == 0 || count < 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    if count == 0 {
        return Ok(cleared(E_FAIL));
    }
    let units = read_units(view, text.get(), count.cast_unsigned())?;
    let Some(attributes) = breaks(&units) else { return Err(refused(Usp10Case::UnmeasuredCharacter)) };
    store_bytes(view, out.get(), &attributes)?;
    Ok(cleared(S_OK))
}
