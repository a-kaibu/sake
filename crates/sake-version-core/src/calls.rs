//! `VerQueryValueA`・`VerQueryValueW`。ゲストのメモリは sake-winapi の口だけで読み書きする。
//!
//! 全て Windows 実機 (guest/krkrpaths.golden・guest/verinfow.golden) で測った。道筋の名前を `\` で区切り、子の名前を大文字と小文字を区別せずに
//! 辿る。二進の値は木の中の値の位置と wValueLength (バイト)、A 版の文字の値は ANSI にした写しを木の後ろへ書いてその位置と wValueLength を返す。
//! 成功は最後のエラーを 0、無い名前は FALSE と ERROR_RESOURCE_TYPE_NOT_FOUND で長さの出力に 0 を書き、値の出力は触らない。

#[cfg(test)]
mod tests;

use sake_kernel32_core::cases::Kernel32Case;
use sake_shell32_core::folders::Lookups;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::answers::ascii_unit;
use crate::places::{Base, Tree};
use crate::tree::{ansi_text, compares, find};
use crate::{SIGNATURE, VersionCase};

/// 道筋の名前の上限 (終わりの 0 を含めない)。
const SUB_LIMIT: usize = 259;

/// 関数の借りる状態。
pub struct Querying<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// shell32 の覚えた問い合わせ。名前を比べると、文書のフォルダーの初めの問い合わせの最後のエラーが変わる
    /// (guest/krkrpaths.golden の personal)。
    pub lookups: &'a mut Lookups,
}

/// 文字の形。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Ansi,
    Wide,
}

fn case(case: VersionCase) -> Halt {
    Halt::Refused(case.into())
}

fn kernel32(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 道筋の名前を読む。読めなければ access violation。
fn path_at(guest: &mut Guest<'_>, sub: Va, encoding: Encoding) -> Result<Vec<u8>, Halt> {
    if sub.get() == 0 {
        return Err(kernel32(Kernel32Case::NullName));
    }
    if encoding == Encoding::Ansi {
        return guest.c_string(sub, SUB_LIMIT.saturating_add(1))?.ok_or(kernel32(Kernel32Case::NameOverMaxPath));
    }
    let units = guest.wide_string(sub, SUB_LIMIT.saturating_add(1))?.ok_or(case(VersionCase::LongOrNonAsciiPath))?;
    units.iter().map(|unit| ascii_unit(*unit)).collect::<Option<Vec<u8>>>().ok_or(case(VersionCase::LongOrNonAsciiPath))
}

fn query(mut state: Querying<'_>, (block, sub, value, len): (Va, Va, WordOut, Va), encoding: Encoding) -> Result<Answer, Halt> {
    if block.get() == 0 {
        return Err(case(VersionCase::NullBuffer));
    }
    let path = path_at(&mut state.guest, sub, encoding)?;
    if path.len() > SUB_LIMIT || !path.is_ascii() {
        return Err(case(VersionCase::LongOrNonAsciiPath));
    }
    let head = refuse_fault(state.guest.read::<2>(block), VersionCase::UnreadableBuffer)?;
    let tree_len = usize::from(u16::from_le_bytes(head));
    let mut tree = vec![0; tree_len];
    refuse_fault(state.guest.read_into(block, &mut tree), VersionCase::UnreadableBuffer)?;
    if compares(&tree, &path) {
        state.lookups.names_compared();
    }
    let Some(found) = find(&tree, &path).map_err(|_| case(VersionCase::BrokenVersionInfo))? else {
        refuse_fault(state.guest.write(len, &0u32.to_le_bytes()), VersionCase::UnwritableLengthOut)?;
        return Ok(Answer::fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0));
    };
    let offset = if found.text && encoding == Encoding::Ansi {
        let mut mark = [0; SIGNATURE.len()];
        let tree_at = Tree { block: Base(block.get()), len: tree_len, mark_len: SIGNATURE.len() };
        let end = tree_at.mark().ok_or(case(VersionCase::ValuePosition))?;
        refuse_fault(state.guest.read_into(Va::new(end), &mut mark), VersionCase::BufferWithoutFe2x)?;
        if mark != SIGNATURE {
            return Err(case(VersionCase::BufferWithoutFe2x));
        }
        let ansi = ansi_text(&tree, found).ok_or(case(VersionCase::EmptyOrNonAsciiValue))?;
        let copy = tree_at.copy_of(found.at).ok_or(case(VersionCase::ValuePosition))?;
        refuse_fault(state.guest.write(Va::new(copy.address), &ansi), VersionCase::UnwritableBuffer)?;
        copy.offset
    } else {
        u32::try_from(found.at).map_err(|_| case(VersionCase::ValuePosition))?
    };
    refuse_fault(state.guest.write(value.at(), &value.encoded(Base(block.get()).plus(offset))), VersionCase::UnwritableValueOut)?;
    refuse_fault(state.guest.write(len, &u32::from(found.len).to_le_bytes()), VersionCase::UnwritableLengthOut)?;
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// `VerQueryValueA(版の情報, 道筋, 値の出力, 長さの出力)`。
///
/// # Errors
///
/// 読めない道筋と、測っていない使い方。
pub fn query_value_a(state: Querying<'_>, args: (Va, Va, WordOut, Va)) -> Result<Answer, Halt> {
    query(state, args, Encoding::Ansi)
}

/// `VerQueryValueW(版の情報, 道筋, 値の出力, 長さの出力)`。文字の値は木の中の UTF-16 の位置を返す。
///
/// # Errors
///
/// 読めない道筋と、測っていない使い方。
pub fn query_value_w(state: Querying<'_>, args: (Va, Va, WordOut, Va)) -> Result<Answer, Halt> {
    query(state, args, Encoding::Wide)
}
