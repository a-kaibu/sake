//! 名前の引数を読んで、どの名前空間のどの名前かを決める。

use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::cases::Kernel32Case;
use crate::codepage::{CodePage, wide};
use crate::counts::Room;
use crate::sync::ObjectName;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 読む名前の単位の数の上限。
const WIDE_MOST: usize = 32766;

/// 名前の引数の番地と、その文字の幅。
#[derive(Clone, Copy, Debug)]
pub enum NameAt {
    /// 既定の ANSI コードページの 0 終端の列。
    Ansi(Va),
    /// 0 終端の UTF-16 の列。
    Wide(Va),
}

/// 名前の引数の読んだ結果。
#[derive(Debug)]
pub enum Name {
    /// NULL。
    Null,
    /// 空の列。
    Empty,
    /// 名前。
    Text(ObjectName),
    /// 名前空間の規則で拒む名前と、そのエラー。
    Refused(WinError),
}

impl Name {
    /// NULL でも空でもない名前を渡したか。
    #[must_use]
    pub const fn given(&self) -> bool {
        match self {
            Name::Null | Name::Empty => false,
            Name::Text(_) | Name::Refused(_) => true,
        }
    }

    /// 作る関数の名前。NULL と空は名前無し。
    ///
    /// # Errors
    /// 名前空間の規則で拒む名前。
    pub fn into_creation(self) -> Result<Option<ObjectName>, WinError> {
        match self {
            Name::Null | Name::Empty => Ok(None),
            Name::Text(name) => Ok(Some(name)),
            Name::Refused(error) => Err(error),
        }
    }

    /// 開く関数の名前。
    ///
    /// # Errors
    /// NULL は `ERROR_INVALID_PARAMETER`、空は `ERROR_INVALID_HANDLE`、他は名前空間の規則のエラー。
    pub fn into_opening(self) -> Result<ObjectName, WinError> {
        match self {
            Name::Null => Err(WinError::INVALID_PARAMETER),
            Name::Empty => Err(WinError::INVALID_HANDLE),
            Name::Text(name) => Ok(name),
            Name::Refused(error) => Err(error),
        }
    }
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

fn unreadable(halt: Halt) -> Halt {
    match halt {
        Halt::Fault(_) => refused(Kernel32Case::UnreadableName),
        other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_)) => other,
    }
}

/// 名前の引数を読む。
///
/// # Errors
/// 読めない名前、長すぎる名前、UTF-16 にできない名前は扱わない使い方。
///
/// # 契約
/// - 後: NULL は `Null`、空は `Empty`、他は名前空間の規則に通した名前 @test(names_keep_their_text_and_namespace) @test(sake::guests namedmutex::the_default_host_matches_windows)
pub fn read_name(mut guest: Guest<'_>, name: NameAt, code_page: CodePage) -> Result<Name, Halt> {
    let units = match name {
        NameAt::Ansi(at) | NameAt::Wide(at) if at.get() == 0 => return Ok(Name::Null),
        NameAt::Ansi(at) => {
            let text = guest.c_string(at, WIDE_MOST.saturating_add(1)).map_err(unreadable)?.ok_or(refused(Kernel32Case::ObjectNameTooLong))?;
            wide(&text, code_page).ok_or(refused(Kernel32Case::UndecodableObjectName))?
        }
        NameAt::Wide(at) => guest.wide_string(at, WIDE_MOST.saturating_add(1)).map_err(unreadable)?.ok_or(refused(Kernel32Case::ObjectNameTooLong))?,
    };
    Ok(named(units))
}

fn named(mut units: Vec<u16>) -> Name {
    if units.is_empty() {
        return Name::Empty;
    }
    match place(&units) {
        Ok(Place { global, dropped }) => {
            units.drain(..dropped);
            Name::Text(ObjectName { global, text: units })
        }
        Err(error) => Name::Refused(error),
    }
}

/// セッションの名前空間の印 (名前の無い印と同じ所、UTF-16 の単位)。
const LOCAL: [u16; 6] = [0x4C, 0x6F, 0x63, 0x61, 0x6C, 0x5C];

/// 全体の名前空間の印 (UTF-16 の単位)。
const GLOBAL: [u16; 7] = [0x47, 0x6C, 0x6F, 0x62, 0x61, 0x6C, 0x5C];

/// バックスラッシュの UTF-16 の単位。
const BACKSLASH: u16 = 0x5C;

/// 印で始まる名前 `text` の、印の後。
///
/// # 契約
/// - 拒む: 印で始まらなければ None
/// - 後: `Local\` か `Global\` で始まれば、それを外した残り @kani(object_name_namespaces) @kani(object_name_marks_nest)
pub(super) fn below(text: &[u16]) -> Option<&[u16]> {
    // 並びの長さの決まった比べ方にして、証明が比べる繰り返しを広げずに済むようにする。
    if text.first_chunk() == Some(&LOCAL) {
        text.get(LOCAL.len()..)
    } else if text.first_chunk() == Some(&GLOBAL) {
        text.get(GLOBAL.len()..)
    } else {
        None
    }
}

/// 名前 `text` の先頭に並ぶ印を全て辿った、全体の名前空間へ移ったかと、印の後。
///
/// # 契約
/// - 後: 残りは印で始まらず、外した印に `Global\` があれば真 @kani(object_name_marks_nest) @kani(object_name_namespaces)
fn follow(text: &[u16]) -> (bool, &[u16]) {
    let mut global = false;
    let mut rest = text;
    while let Some(inner) = below(rest) {
        global |= rest.first_chunk() == Some(&GLOBAL);
        rest = inner;
    }
    (global, rest)
}

/// 名前の指す所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    /// 全体の名前空間か。
    pub(super) global: bool,
    /// 先頭の印の単位の数。
    pub(super) dropped: usize,
}

/// 名前 `text` の指す所。印 (大文字と小文字を区別する) は、名前空間のディレクトリの中の同じ名前の繋がりなので、いくつ重ねてもよく、
/// 全体の名前空間へ一度移ればその中の `Local\` も全体を指す。印の他のバックスラッシュは、無いディレクトリを指す (guest/syncex.golden の
/// name・nested)。
///
/// # 契約
/// - 拒む: バックスラッシュで始まる名前は ERROR_BAD_PATHNAME、印の後が空かバックスラッシュで始まれば ERROR_INVALID_NAME、他のバックスラッシュは ERROR_PATH_NOT_FOUND
/// - 後: 先頭に並ぶ印を外した名前の始まりと、印に `Global\` があるか @kani(object_name_namespaces) @kani(object_name_directories) @kani(object_name_marks_nest) @test(sake::guests syncex::the_default_host_matches_windows)
pub(super) fn place(text: &[u16]) -> Result<Place, WinError> {
    if text.first() == Some(&BACKSLASH) {
        return Err(WinError::BAD_PATHNAME);
    }
    let (global, rest) = follow(text);
    let dropped = Room { capacity: text.len(), used: rest.len() }.left();
    if dropped != 0 && (rest.is_empty() || rest.first() == Some(&BACKSLASH)) {
        return Err(WinError::INVALID_NAME);
    }
    if rest.contains(&BACKSLASH) { Err(WinError::PATH_NOT_FOUND) } else { Ok(Place { global, dropped }) }
}
