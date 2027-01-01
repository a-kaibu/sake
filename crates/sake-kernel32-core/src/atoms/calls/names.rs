//! 番号の名前を読む関数 (GetAtomName・GlobalGetAtomName の A と W)。

use sake_num::{Absent, OrAbsent as _, len32};
use sake_winapi::args::{DataLength, Number};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Desk, Scope};
use crate::atoms::FIRST_STRING_ATOM;
use crate::cases::Kernel32Case;
use crate::codepage;
use crate::counts::{Cells, Word};
use sake_winapi::encoding::Encoding;

/// 名前を読む関数の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plan {
    /// 何も書かずに断る。
    Refused(WinError),
    /// 名前の前から `kept` 文字と、`ended` なら終わりの 0 を書き、`whole` なら書いた文字の数を返し、違えば ERROR_MORE_DATA で断る。
    Written {
        /// 書く名前の文字の数。
        kept: usize,
        /// 終わりの 0 を書くか。
        ended: bool,
        /// 成功か。
        whole: bool,
    },
}

/// 長さ `len` の名前を、文字の数 `size` の入れ物へ書くときの書き方。
///
/// # 契約
/// - 後: 大きさ 0 は ERROR_MORE_DATA。プロセスの表は大きさ 1 が ERROR_INSUFFICIENT_BUFFER、他は大きさ - 1 文字までと終わりの 0 で成功。グローバルの表の A 版は入り切らなければ大きさ - 1 文字と終わりの 0 を書いて断り、W 版は負の大きさが ERROR_INSUFFICIENT_BUFFER、他は大きさの文字までを書いて成功 (終わりの 0 は入るときだけ)。W 版の他は、負の大きさは足りる大きさ @kani(atom_copies) @test(sake::guests atomsw::the_default_host_matches_windows)
pub(super) fn copy_plan(scope: Scope, form: Encoding, len: usize, size: u32) -> Plan {
    if size == 0 {
        return Plan::Refused(WinError::MORE_DATA);
    }
    let room = usize::try_from(size).ok();
    let fits = room.is_none_or(|room| room > len);
    let short = room.map(|room| room.saturating_sub(1).min(len)).absent(Absent::Omitted, len);
    match (scope, form) {
        (Scope::Local, Encoding::Ansi | Encoding::Wide) if size == 1 => Plan::Refused(WinError::INSUFFICIENT_BUFFER),
        (Scope::Local, Encoding::Ansi | Encoding::Wide) => Plan::Written { kept: short, ended: true, whole: true },
        (Scope::Global, Encoding::Ansi) => Plan::Written { kept: short, ended: true, whole: fits },
        (Scope::Global, Encoding::Wide) if size.cast_signed() < 0 => Plan::Refused(WinError::INSUFFICIENT_BUFFER),
        (Scope::Global, Encoding::Wide) => Plan::Written { kept: room.map(|room| room.min(len)).absent(Absent::Omitted, len), ended: fits, whole: true },
    }
}

/// 表 `scope` の番号 (語の下の 16 ビット) の名前を、`size` 文字の入れ物へ書いて、書いた文字の数を返す。
fn name_of(desk: &mut dyn Desk, scope: Scope, form: Encoding, (atom, buffer, size): (Number, Va, DataLength)) -> Result<Answer, Halt> {
    if size.0 == 0 {
        return Ok(Answer::fail(WinError::MORE_DATA, 0));
    }
    if scope == Scope::Global && !desk.connected()? {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, 0));
    }
    let [low, high, ..] = Word(atom.0).low().to_le_bytes();
    let name = match u16::from_le_bytes([low, high]) {
        0 => return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
        atom @ FIRST_STRING_ATOM.. => match desk.table(scope).name(atom) {
            Some(name) => name.to_vec(),
            None => return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
        },
        atom => format!("#{atom}").encode_utf16().collect(),
    };
    // 書く字 (A 版は既定のコードページのバイト) の並び。
    let letters = match form {
        Encoding::Ansi => {
            let bytes = codepage::ansi(&name, desk.code_page()).ok_or(Halt::Refused(Kernel32Case::AtomNameOutsideCodePage.into()))?;
            bytes.iter().map(|byte| u16::from(*byte)).collect()
        }
        Encoding::Wide => name,
    };
    let (kept, ended, whole) = match copy_plan(scope, form, letters.len(), size.0) {
        Plan::Refused(error) => return Ok(Answer::fail(error, 0)),
        Plan::Written { kept, ended, whole } => (kept, ended, whole),
    };
    let mut bytes = Vec::with_capacity(Cells { count: letters.len(), width: 2 }.terminated_bytes());
    for letter in letters.iter().take(kept).chain(ended.then_some(&0)) {
        let [low, high] = letter.to_le_bytes();
        bytes.push(low);
        if form == Encoding::Wide {
            bytes.push(high);
        }
    }
    if let Err(fault) = desk.guest().write(buffer, &bytes).or_fault()? {
        // プロセスの表の W 版だけは、例外を自分で受けて最後のエラーにする。
        return match (scope, form) {
            (Scope::Local, Encoding::Wide) => Ok(Answer::fail(WinError::of_buffer(fault, Side::Caught), 0)),
            (Scope::Local, Encoding::Ansi) | (Scope::Global, Encoding::Ansi | Encoding::Wide) => Err(Halt::Fault(fault)),
        };
    }
    Ok(match len32(kept) {
        Some(kept) if whole => Answer::new(kept),
        Some(_) | None => Answer::fail(WinError::MORE_DATA, 0),
    })
}

/// `GetAtomNameA`。
///
/// # Errors
///
/// 書けない入れ物と、コードページに無い字の名前。
pub fn get_atom_name_a(desk: &mut dyn Desk, args: (Number, Va, DataLength)) -> Result<Answer, Halt> {
    name_of(desk, Scope::Local, Encoding::Ansi, args)
}

/// `GetAtomNameW`。
///
/// # Errors
///
/// 内部の障害。
pub fn get_atom_name_w(desk: &mut dyn Desk, args: (Number, Va, DataLength)) -> Result<Answer, Halt> {
    name_of(desk, Scope::Local, Encoding::Wide, args)
}

/// `GlobalGetAtomNameA`。
///
/// # Errors
///
/// 書けない入れ物と、コードページに無い字の名前。
pub fn global_get_atom_name_a(desk: &mut dyn Desk, args: (Number, Va, DataLength)) -> Result<Answer, Halt> {
    name_of(desk, Scope::Global, Encoding::Ansi, args)
}

/// `GlobalGetAtomNameW`。
///
/// # Errors
///
/// 書けない入れ物。
pub fn global_get_atom_name_w(desk: &mut dyn Desk, args: (Number, Va, DataLength)) -> Result<Answer, Halt> {
    name_of(desk, Scope::Global, Encoding::Wide, args)
}
