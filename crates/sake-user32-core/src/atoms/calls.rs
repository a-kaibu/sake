//! RegisterWindowMessageA・W と RegisterClipboardFormatA・W。
//!
//! Windows 実機 (guest/atoms.golden) で測った規則: 0xC000 以上の番号を返し、大文字と小文字を区別しない同じ名前に
//! 同じ番号を返す。空の名前は最後のエラーを変えずに 0。二つの関数は同じ表で、番号はクラスのアトムと同じ列から取る。
//! RegisterClipboardFormat も同じ表を使う (guest/delphiapp.golden・guest/clipboard.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::Atoms;
use crate::cases::User32Case;

/// 測った最も長い名前。
pub const NAME_MAX: usize = 255;

/// 名前の引数を読む単位の数 (終わりの 0 を含む)。
const NAME_UNITS: usize = 256;

/// 登録したクラスの名前 (大文字の形) を知る状態。
pub trait ClassNames {
    /// 大文字の形が `key` のクラスがあるか。
    fn class_named(&self, key: &[u8]) -> bool;
}

/// 登録の関数の借りる状態。
pub struct Registry<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// user32 の表。
    pub atoms: &'a mut Atoms,
    /// 登録したクラスの名前。
    pub classes: &'a dyn ClassNames,
}

/// 番号を付けられない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unregistered {
    /// 扱わない使い方。
    Refused(User32Case),
    /// 番号が尽きた。
    Spent,
}

impl From<Unregistered> for Halt {
    fn from(reason: Unregistered) -> Self {
        match reason {
            Unregistered::Refused(case) => refused(case),
            Unregistered::Spent => Self::Exhausted(kome::Resource::HostMemory),
        }
    }
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 名前 `text` の表の番号。まだ無ければ新しい番号を付ける。
///
/// # Errors
///
/// 255 バイトを超えるか ASCII でない名前と、クラスと同じ名前は扱わない。番号が尽きれば [`Unregistered::Spent`]。
///
/// # 契約
/// - 後: 大文字と小文字を区別しない同じ名前には同じ番号、新しい名前には表の新しい番号 @test(a_name_has_one_number_across_the_functions) @test(sake::translated guest::atoms::the_translated_run_matches_windows)
pub fn number(atoms: &mut Atoms, classes: &dyn ClassNames, text: Vec<u8>) -> Result<u16, Unregistered> {
    if text.len() > NAME_MAX || !text.is_ascii() {
        return Err(Unregistered::Refused(User32Case::NameOver255BytesOrNonAscii));
    }
    let key = text.to_ascii_uppercase();
    if let Some(atom) = atoms.message(&key) {
        return Ok(atom);
    }
    if classes.class_named(&key) {
        return Err(Unregistered::Refused(User32Case::ClassNameSameAsWindow));
    }
    atoms.register(key, text).ok_or(Unregistered::Spent)
}

/// 読んだ名前を登録する。空の名前は最後のエラーを変えずに 0。
fn register(state: &mut Registry<'_>, text: Vec<u8>) -> Result<Answer, Halt> {
    if text.is_empty() {
        return Ok(Answer::new(0));
    }
    Ok(Answer::new(u32::from(number(state.atoms, state.classes, text)?)))
}

/// HIWORD が 0 の引数 (MAKEINTATOM) は扱わない。
fn named(name: Va) -> Result<Va, Halt> {
    if name.get() >> 16 == 0 {
        return Err(refused(User32Case::IntAtomName));
    }
    Ok(name)
}

/// バイトの名前の引数。
fn ansi_name(guest: &mut Guest<'_>, name: Va) -> Result<Vec<u8>, Halt> {
    guest.c_string(named(name)?, NAME_UNITS)?.ok_or_else(|| refused(User32Case::NameOver256Bytes))
}

/// UTF-16 の名前の引数を ASCII のバイトにする。`long` は 256 単位までに終わらない名前、`wide` は ASCII でない名前の場合。
fn wide_name(guest: &mut Guest<'_>, name: Va, (long, wide): (User32Case, User32Case)) -> Result<Vec<u8>, Halt> {
    let units = guest.wide_string(named(name)?, NAME_UNITS)?.ok_or_else(|| refused(long))?;
    units.into_iter().map(|unit| u8::try_from(unit).ok().filter(u8::is_ascii)).collect::<Option<Vec<u8>>>().ok_or_else(|| refused(wide))
}

/// `RegisterWindowMessageA`。`RegisterClipboardFormatA` も同じ。
///
/// # Errors
///
/// 読めない名前は access violation。MAKEINTATOM、256 バイトを超える名前、[`number`] の拒むものは扱わない。
pub fn register_a(mut state: Registry<'_>, (name,): (Va,)) -> Result<Answer, Halt> {
    let text = ansi_name(&mut state.guest, name)?;
    register(&mut state, text)
}

/// `RegisterWindowMessageW`。
///
/// # Errors
///
/// 読めない名前は access violation。MAKEINTATOM、長いか ASCII でない名前、[`number`] の拒むものは扱わない。
pub fn register_message_w(mut state: Registry<'_>, (name,): (Va,)) -> Result<Answer, Halt> {
    let text = wide_name(&mut state.guest, name, (User32Case::ClassNameOver256Words, User32Case::NonAsciiClassName))?;
    register(&mut state, text)
}

/// `RegisterClipboardFormatW`。
///
/// # Errors
///
/// 読めない名前は access violation。MAKEINTATOM、長いか ASCII でない名前、[`number`] の拒むものは扱わない。
pub fn register_format_w(mut state: Registry<'_>, (name,): (Va,)) -> Result<Answer, Halt> {
    let case = User32Case::NameOver255BytesOrNonAscii;
    let text = wide_name(&mut state.guest, name, (case, case))?;
    register(&mut state, text)
}
