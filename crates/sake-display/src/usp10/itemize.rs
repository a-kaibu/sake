//! 文字列の区切り (ScriptItemize) と改行の位置 (ScriptBreak)。
//!
//! 答えは Windows 実機 (guest/uspitem.golden) で測った。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_usp10_core::itemize::{CONTEXTUAL, CONTROL, Mode, Pieces, Room, SUBSTITUTE, divided, mode_of, room_for};
use sake_usp10_core::kinds::breaks;

use super::Usp10;
use super::memory::{read_units, read_word, store_bytes, write_words};
use super::script::{E_INVALIDARG, S_OK};
use crate::usp10::cases::Usp10Case;

sake::word_args! {
    i32, u32::cast_signed;
    /// 文字列の UTF-16 の語の数。
    TextUnits,
    /// SCRIPT_ITEM の部屋の数。
    ItemRoom,
}

/// 実装している関数。
pub static APIS: [Api; 2] = [
    api!(Usp10, "ScriptBreak", script_break),
    api!(Usp10, "ScriptItemize", script_itemize),
];

/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;

/// 渡された SCRIPT_CONTROL と SCRIPT_STATE の語。
///
/// # 契約
/// - 拒む: 読めない場所と、測っていない設定 (数字の言語と fContextDigits の他の SCRIPT_CONTROL、fDigitSubstitute の他の SCRIPT_STATE) なら `Unsupported`
/// - 後: 片方でも NULL なら `None` (Windows は渡した方も見ない)、他は二つの語 @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, Va, Va) -> Result<Option<(u32, u16)>, End>)]
pub(super) fn settings(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, control: Va, state: Va) -> Result<Option<(u32, u16)>, End> {
    if control.get() == 0 || state.get() == 0 {
        return Ok(None);
    }
    let control = read_word(ctx, api, control.get())?;
    let state = read_units(ctx, api, state.get(), 1)?.first().copied().unwrap_or(0);
    if control & !(CONTEXTUAL | 0xFFFF) != 0 || state & !SUBSTITUTE != 0 {
        return Err(unsupported(api, Usp10Case::OtherItemSettings));
    }
    Ok(Some((control, state)))
}

/// 数の出力先 `found` が NULL でなければ `count` を書く。
///
/// # 契約
/// - 拒む: 書けなければ `Unsupported`
/// - 後: NULL でない出力先に `count` @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, Va, u32) -> Result<(), End>)]
fn tell(ctx: &mut Ctx<'_, '_, Usp10>, found: Va, count: u32) -> Result<(), End> {
    if found.get() == 0 { Ok(()) } else { write_words(ctx, "ScriptItemize", found.get(), &[count]) }
}

/// ScriptItemize: 文字列を文字の種類で区切り、SCRIPT_ITEM の並びを書く。
///
/// # 契約
/// - 拒む: 読めない引数、測っていない文字、[`settings`] の拒むもの、Windows が内部の途中の数で足りるかを決める部屋の数 (区切りの数より多く、文字の数以下)、書けない出力先なら `Unsupported`
/// - 後: 数の出力先が NULL でなければ、断るとき 0 を書く。NULL の文字列か出力先・1 より少ない文字・2 より少ない部屋は E_INVALIDARG、足りない部屋は E_OUTOFMEMORY。他は [`divided`] の部分と、終わりの一つと、部分の数を書いて S_OK。最後のエラーは変えない @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (Va, TextUnits, ItemRoom, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn script_itemize(ctx: &mut Ctx<'_, '_, Usp10>, (text, units_count, room, control, state, out, found): (Va, TextUnits, ItemRoom, Va, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ScriptItemize";
    let (units_count, room) = (units_count.0, room.0);
    tell(ctx, found, 0)?;
    if text.get() == 0 || out.get() == 0 || units_count <= 0 || room < 2 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let count = units_count.cast_unsigned();
    let units = read_units(ctx, API, text.get(), count)?;
    let (mode, given) = match settings(ctx, API, control, state)? {
        Some((control, state)) => (mode_of(&units, control, state), state),
        None => (Mode::Plain, 0),
    };
    let Some(items) = divided(&units, mode) else { return Err(unsupported(API, Usp10Case::UnmeasuredCharacter)) };
    let count_items = u32::try_from(items.len()).map_err(|_| unsupported(API, Usp10Case::UnreadableArgs))?;
    match room_for(Pieces { items: count_items, chars: count }, room.cast_unsigned()) {
        Room::Short => return Ok(Reply::Return(E_OUTOFMEMORY)),
        Room::Undecided => return Err(unsupported(API, Usp10Case::UndecidedItemRoom)),
        Room::Enough => {}
    }
    let mut bytes = Vec::with_capacity(items.len().saturating_add(1).saturating_mul(8));
    for item in &items {
        let at = u32::try_from(item.at).map_err(|_| unsupported(API, Usp10Case::UnreadableArgs))?;
        bytes.extend(at.to_le_bytes());
        bytes.extend(u16::from(item.script).to_le_bytes());
        bytes.extend((given | item.level).to_le_bytes());
    }
    bytes.extend(count.to_le_bytes());
    bytes.extend(u32::from(if mode == Mode::Plain { CONTROL } else { 0 }).to_le_bytes());
    store_bytes(ctx, API, out.get(), &bytes)?;
    tell(ctx, found, count_items)?;
    Ok(Reply::Return(S_OK))
}

/// ScriptBreak: 文字ごとの改行と文字と語の切れ目 (SCRIPT_LOGATTR) を書く。
///
/// # 契約
/// - 拒む: 読めない文字列、測っていない文字、書けない出力先なら `Unsupported`
/// - 後: NULL の引数と負の数は E_INVALIDARG で最後のエラーを変えず、0 文字は E_FAIL で最後のエラーを 0 にする。他は [`breaks`] を書いて最後のエラーを 0 にし、S_OK @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, (Va, TextUnits, Va, Va)) -> Result<Reply, End>)]
fn script_break(ctx: &mut Ctx<'_, '_, Usp10>, (text, count, analysis, out): (Va, TextUnits, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ScriptBreak";
    let count = count.0;
    if text.get() == 0 || analysis.get() == 0 || out.get() == 0 || count < 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if count == 0 {
        return ctx.fail(WinError::SUCCESS, E_FAIL);
    }
    let units = read_units(ctx, API, text.get(), count.cast_unsigned())?;
    let Some(attributes) = breaks(&units) else { return Err(unsupported(API, Usp10Case::UnmeasuredCharacter)) };
    store_bytes(ctx, API, out.get(), &attributes)?;
    ctx.fail(WinError::SUCCESS, S_OK)
}
