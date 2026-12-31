//! 文の取り出しと差し込み (kernel32 の `FormatMessageA`・`FormatMessageW`)。
//!
//! 文の表と置き方は [`super`]、差し込みの書式は [`super::inserts`]。ここは引数を読み、文を作り、ゲストの頼んだ所へ置く。
//! - `FORMAT_MESSAGE_FROM_STRING` は W 版だけで、差し込みの値は並び (`va_list` か配列) から読む。
//! - 資源の無い言語は、文を測った番号でだけ測った。初めての言語は ERROR_MUI_FILE_NOT_FOUND、後は
//!   ERROR_MUI_FILE_NOT_LOADED。

use sake_winapi::encoding::Encoding;
use sake_winapi::args::{DataLength, Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::inserts::{self, Part};
use super::{Chosen, Found, Given, Laid, Language, Measured, Placed, Slot, Uncut, block_bytes, ended, find, given_of, language_of, lay_narrow, lay_wide, request_of, slot, speaks};
use crate::cases::Kernel32Case;
use crate::codepage::CodePage;

#[cfg(test)]
mod tests;

/// 差し込みの書式と文字列の引数の長さの上限。
const GIVEN_LIMIT: usize = 65_536;

/// 文の関数の触る所。
pub trait Formatting {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// 呼んだスレッドに設定した地域。無ければ `None`。
    fn thread_lcid(&self) -> Option<u32>;

    /// 資源の無い言語 `language` を頼まれたのが初めてか。覚える。
    fn first_missing(&mut self, language: u32) -> bool;

    /// プロセスのヒープから `size` バイトを確保する。取れなければ `None`。
    ///
    /// # Errors
    /// kome の失敗。
    fn alloc(&mut self, size: u32) -> Result<Option<u32>, Halt>;

    /// 単位の並びを `code_page` のバイトにする。そのコードページに無い文字があれば `None`。
    fn narrow(&self, units: &[u16]) -> Option<Vec<u8>>;
}

/// `FormatMessageA` の引数 (旗、元、番号、言語、入れ物、大きさ、差し込みの値)。
pub type NarrowArgs = (Flags, Va, Number, Number, Va, DataLength, Va);

/// `FormatMessageW` の引数。
pub type WideArgs = (Flags, Va, Number, Number, WordOut, DataLength, WordOut);

/// 扱わない使い方。
fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 文の置き先。
#[derive(Clone, Copy)]
struct Target {
    /// 入れ物を作る (FORMAT_MESSAGE_ALLOCATE_BUFFER)。
    allocate: bool,
    /// 入れ物か、作った入れ物の番地を書く所。
    out: WordOut,
    /// 入れ物の大きさ (要素の数)。
    size: u32,
}

/// 番地 `at` の番地の幅の語が指す番地。4 GiB より上は扱わない。
fn pointer(state: &mut dyn Formatting, at: Va, wide: bool) -> Result<u32, Halt> {
    let unreadable = Kernel32Case::MessageTextUnreadable;
    if !wide {
        let [word] = refuse_fault(state.guest().words::<1>(at), unreadable)?;
        return Ok(word);
    }
    let bytes = refuse_fault(state.guest().read::<8>(at), unreadable)?;
    u32::try_from(u64::from_le_bytes(bytes)).map_err(|_| refused(unreadable))
}

/// 番地 `at` の 0 で終わる書式か文字列。
fn given_text(state: &mut dyn Formatting, at: Va) -> Result<Vec<u16>, Halt> {
    refuse_fault(state.guest().wide_string(at, GIVEN_LIMIT), Kernel32Case::MessageTextUnreadable)?.ok_or_else(|| refused(Kernel32Case::MessageTextUnmeasured))
}

/// 書式 `source` に差し込みの値 `arguments` を差し込んだ文。`va_list` なら読んだ値の後の番地を書き戻す。
fn inserted(state: &mut dyn Formatting, given: Given, source: Va, arguments: WordOut) -> Result<Vec<u16>, Halt> {
    let unmeasured = || refused(Kernel32Case::MessageTextUnmeasured);
    let unreadable = Kernel32Case::MessageTextUnreadable;
    let text = given_text(state, source)?;
    if given.raw {
        return inserts::ignored(&text).ok_or_else(unmeasured);
    }
    let parts = inserts::parts(&text).ok_or_else(unmeasured)?;
    let wide = !arguments.is_narrow();
    let mut list = None;
    let mut taken = 0u32;
    let mut made = Vec::new();
    for part in parts {
        match part {
            Part::Unit(unit) => made.push(unit),
            Part::Insert { at, form } => {
                let list = match list {
                    Some(list) => list,
                    None if given.array => *list.insert(arguments.at().get()),
                    None => *list.insert(pointer(state, arguments.at(), wide)?),
                };
                taken = taken.max(at.saturating_add(1));
                let place = slot(Slot { list, count: at, wide }).ok_or_else(|| refused(unreadable))?;
                let [low] = refuse_fault(state.guest().words::<1>(Va::new(place)), unreadable)?;
                if let Some(number) = inserts::written(form, low) {
                    made.extend(number.encode_utf16());
                } else {
                    let word = pointer(state, Va::new(place), wide)?;
                    made.extend(given_text(state, Va::new(word))?);
                }
            }
        }
    }
    if let Some(list) = list.filter(|_| !given.array) {
        let after = slot(Slot { list, count: taken, wide }).ok_or_else(|| refused(unreadable))?;
        refuse_fault(state.guest().write(arguments.at(), &arguments.encoded(after)), unreadable)?;
    }
    Ok(made)
}

/// 文を要素にして、置く分を決める。
fn laid(state: &dyn Formatting, width: Encoding, units: &[u16], size: u32) -> Result<Laid, Halt> {
    let over = || refused(Kernel32Case::ConversionOver4GiB);
    let placed = match width {
        Encoding::Wide => lay_wide(units, size),
        Encoding::Ansi => {
            let bytes = state.narrow(units).ok_or_else(|| refused(Kernel32Case::CharNotIn932))?;
            let wide = u32::try_from(units.len()).map_err(|_| over())?;
            lay_narrow(bytes, Measured { len: wide, size })
        }
    };
    placed.map_err(|uncut| match uncut {
        Uncut::TooLong => over(),
        Uncut::InsideChar => refused(Kernel32Case::MessageCutInsideChar),
    })
}

/// 文 `text` をゲストの頼んだ所へ置く。
///
/// `allocate` なら文と 0 を入れた LocalAlloc のブロック (大きさ `size` 要素より小さくしない) の指し先を書いて長さ (空の文は
/// NULL を書いて ERROR_NO_WORK_DONE で 0、取れなければ ERROR_NOT_ENOUGH_MEMORY で 0)。他は [`Placed`] の通りに置いて、
/// 全てなら長さ (最後のエラーは変えないが、空の文は ERROR_NO_WORK_DONE)、他は ERROR_INSUFFICIENT_BUFFER で 0。
fn lay(state: &mut dyn Formatting, width: Encoding, text: &[u16], Target { allocate, out, size }: Target) -> Result<Answer, Halt> {
    let unwritable = Kernel32Case::MessageBufferUnwritable;
    let buffer = out.at();
    if allocate {
        let Laid { mut bytes, len, .. } = laid(state, width, text, u32::MAX)?;
        if len == 0 {
            refuse_fault(state.guest().write(buffer, &out.encoded(0)), unwritable)?;
            return Ok(Answer::fail(WinError::NO_WORK_DONE, 0));
        }
        bytes.extend_from_slice(&width.spelled(""));
        let wanted = block_bytes(width, Measured { len, size }).ok_or_else(|| refused(Kernel32Case::ConversionOver4GiB))?;
        let Some(block) = state.alloc(wanted)? else {
            return Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0));
        };
        refuse_fault(state.guest().write(Va::new(block), &bytes), unwritable)?;
        refuse_fault(state.guest().write(buffer, &out.encoded(block)), unwritable)?;
        return Ok(Answer::new(len));
    }
    let Laid { mut bytes, len, placed } = laid(state, width, text, size)?;
    if placed == Placed::Nothing {
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    bytes.extend_from_slice(&width.spelled(""));
    refuse_fault(state.guest().write(buffer, &bytes), unwritable)?;
    Ok(match placed {
        Placed::All if len == 0 => Answer::fail(WinError::NO_WORK_DONE, 0),
        Placed::All => Answer::new(len),
        Placed::Cut(_) | Placed::Nothing => Answer::fail(WinError::INSUFFICIENT_BUFFER, 0),
    })
}

/// 番号の文を置く (二つの版の共通)。
fn message(state: &mut dyn Formatting, width: Encoding, (flags, id, requested): (u32, u32, u32), target: Target) -> Result<Answer, Halt> {
    let code_page = state.code_page();
    let request = request_of(flags).ok_or_else(|| refused(Kernel32Case::MessageFlagsUnmeasured))?;
    if requested == 0 && state.thread_lcid().is_some_and(|lcid| !speaks(lcid, code_page)) {
        return Err(refused(Kernel32Case::ThreadLocaleMessage));
    }
    let language = match language_of(requested, code_page).ok_or_else(|| refused(Kernel32Case::MessageLanguageUnmeasured))? {
        Chosen::Text(language) => language,
        Chosen::Missing => {
            return match find(id, Language::English) {
                Found::Text(_) => {
                    let error = if state.first_missing(requested) { WinError::MUI_FILE_NOT_FOUND } else { WinError::MUI_FILE_NOT_LOADED };
                    Ok(Answer::fail(error, 0))
                }
                Found::Absent | Found::Unmeasured => Err(refused(Kernel32Case::MessageLanguageUnmeasured)),
            };
        }
    };
    let text = match find(id, language) {
        Found::Text(text) => ended(text, request.ending),
        Found::Absent => return Ok(Answer::fail(WinError::MR_MID_NOT_FOUND, 0)),
        Found::Unmeasured => return Err(refused(Kernel32Case::MessageIdUnmeasured)),
    };
    lay(state, width, &text, Target { allocate: request.allocate, ..target })
}

/// `FormatMessageA(旗, 元, 番号, 言語, 入れ物, 大きさ, 差し込みの値)`。
///
/// # Errors
/// 測っていない旗・言語・番号・置き方と、書けない入れ物は扱わない使い方。kome の失敗。
pub fn format_message_a(state: &mut dyn Formatting, (flags, _source, id, language, buffer, size, _arguments): NarrowArgs) -> Result<Answer, Halt> {
    message(state, Encoding::Ansi, (flags.0, id.0, language.0), Target { allocate: false, out: WordOut::narrow(buffer), size: size.0 })
}

/// `FormatMessageW`。`FORMAT_MESSAGE_FROM_STRING` は書式に値を差し込む。
///
/// # Errors
/// [`format_message_a`] のものと、読めない書式と値。
pub fn format_message_w(state: &mut dyn Formatting, (flags, source, id, language, buffer, size, arguments): WideArgs) -> Result<Answer, Halt> {
    let target = Target { allocate: false, out: buffer, size: size.0 };
    if let Some(given) = given_of(flags.0) {
        let text = inserted(state, given, source, arguments)?;
        return lay(state, Encoding::Wide, &text, Target { allocate: given.allocate, ..target });
    }
    message(state, Encoding::Wide, (flags.0, id.0, language.0), target)
}
