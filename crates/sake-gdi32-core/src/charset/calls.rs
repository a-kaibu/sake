//! `TranslateCharsetInfo`。

use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{Flags, Param};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{Key, Place, Set, oem_bits, place, set_of};
use crate::cases::Gdi32Case;
use crate::measures::low_word;

#[cfg(test)]
mod tests;

/// TCI_SRCCHARSET・TCI_SRCCODEPAGE・TCI_SRCFONTSIG・TCI_SRCLOCALE。
const SOURCE_CHARSET: u32 = 1;
const SOURCE_CODEPAGE: u32 = 2;
const SOURCE_SIGNATURE: u32 = 3;
const SOURCE_LOCALE: u32 = 0x1000;
/// CHARSETINFO の語の数。
const INFO_WORDS: usize = 8;

/// 文字セットの組の関数の借りる状態。
pub struct Translating<'a> {
    /// 機械の既定の ANSI コードページ。
    pub pages: CodePage,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 組を CHARSETINFO の語にする。
const fn info_words(set: Set) -> [u32; INFO_WORDS] {
    [set.charset, set.page, 0, 0, 0, 0, set.bits[0], set.bits[1]]
}

/// `TranslateCharsetInfo`: 鍵の組を CHARSETINFO に書いて TRUE を答える。
///
/// 鍵は、フラグ 1 なら `source` の下の 16 ビットの文字セット、2 はコードページ、3 は指す DWORD の fsCsb、
/// 0x1000 はロケール。組が無いか、NULL の署名か NULL の出力先なら
/// 何も書かずに FALSE (最後のエラーは変えない)。知らないロケールと他のフラグは ERROR_INVALID_PARAMETER で FALSE。
///
/// # Errors
///
/// 測っていないロケール、NULL でない読めない署名か書けない出力先 (Windows で測っていない)。
pub fn translate_charset_info(lent: Translating<'_>, (source, info, flags): (Param, Va, Flags)) -> Result<Answer, Halt> {
    let Translating { pages, mut guest } = lent;
    let unknown = Answer::fail(WinError::INVALID_PARAMETER, 0);
    let found = match flags.0 {
        SOURCE_CHARSET => set_of(Key::Charset(u32::from(low_word(source.0)))),
        SOURCE_CODEPAGE => set_of(Key::Page(source.0)),
        SOURCE_SIGNATURE if source.0 == 0 => None,
        SOURCE_SIGNATURE => {
            let word = refuse_fault(guest.read::<4>(Va::new(source.0)), Gdi32Case::UnreadableSignature)?;
            set_of(Key::Bits(u32::from_le_bytes(word)))
        }
        SOURCE_LOCALE => match place(source.0, pages) {
            Place::Page(page) => set_of(Key::Page(page)).map(|set| Set { bits: [set.bits[0], oem_bits(set.bits[0])], ..set }),
            Place::Unknown => return Ok(unknown),
            Place::Unmeasured => return Err(Halt::Refused(Gdi32Case::UnmeasuredLocale.into())),
        },
        _ => return Ok(unknown),
    };
    let Some(set) = found else {
        return Ok(Answer::new(0));
    };
    if info.get() == 0 {
        return Ok(Answer::new(0));
    }
    refuse_fault(guest.write_words(info, &info_words(set)), Gdi32Case::UnwritableOut)?;
    Ok(Answer::new(1))
}
