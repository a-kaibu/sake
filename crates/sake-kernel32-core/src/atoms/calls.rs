//! アトムの関数の処理: プロセスの表 (AddAtom・FindAtom・GetAtomName・DeleteAtom・InitAtomTable) と、グローバルの表
//! (GlobalAddAtom・GlobalFindAtom・GlobalGetAtomName・GlobalDeleteAtom)。
//!
//! Windows 実機 (guest/atoms.golden・guest/atomsw.golden、1252 の CI) で測った規則:
//! - 二つの表は分かれていて、A 版と W 版は同じ表を使う。
//! - 名前のアトムは 0xC000 から番号を振り、続けて足すと 1 ずつ増える。消した番号は後に消したものから先に使い直す。
//! - 名前は ASCII の大文字と小文字だけを区別せずに比べ (é と É は別の名前)、最初に足したときの綴りを覚える。同じ名前を足すと参照の数が増え、
//!   消す関数は参照の数を減らして 0 で消す (どちらも 0 を返し、最後のエラーは変えない)。消えた番号は
//!   ERROR_INVALID_HANDLE で 0。
//! - "#10 進" の名前と MAKEINTATOM(n) は整数のアトム: 1 から 0xBFFF はその数 (表に足さない)、0 と 0xC000 以上は
//!   ERROR_INVALID_PARAMETER で 0。10 進は 32 ビットで溢れれば上の桁を捨てる ("#4294967303" は 7)。MAKEINTATOM(0) (NULL) は
//!   最後のエラーを変えずに 0。数字でない文字のある "#12a" と "#" は名前のアトム。
//! - 空の名前は ERROR_INVALID_NAME、255 文字を超える名前は ERROR_INVALID_PARAMETER で 0 (プロセスの表を探すときだけは
//!   ERROR_FILE_NOT_FOUND)。読めない名前は例外にならず ERROR_NOACCESS で 0 (guest/rawptr.golden)。
//! - 名前を読む関数の大きさと答えは表と文字の形で違う ([`names`])。
//! - グローバルの表は、user32.dll を読み込んでいないプロセス (窓の端末につながっていない) では、名前と名前のアトムの全てを
//!   ERROR_ACCESS_DENIED で断る。

pub mod names;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{DataLength, Number};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Atoms, FIRST_STRING_ATOM, NAME_MAX, Named, classify};
use crate::cases::Kernel32Case;
use crate::codepage::{self, CodePage};
use crate::counts::{Cells, Grown, Word};
use sake_winapi::encoding::Encoding;
use crate::word::TRUE;

/// アトムの表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// プロセスの表。
    Local,
    /// グローバルの表。
    Global,
}

/// アトムの関数の触る所。
pub trait Desk {
    /// 表 `scope`。
    fn table(&mut self, scope: Scope) -> &mut Atoms;

    /// 呼んだプロセスが user32.dll を読み込んでいるか。
    ///
    /// # Errors
    ///
    /// 読み込まれているか分からなければ [`Halt`]。
    fn connected(&mut self) -> Result<bool, Halt>;

    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
}

/// アトムの名前の引数 `addr` を文字の形 `form` (A 版はコードページ `code_page`) で読む。HIWORD が 0 なら MAKEINTATOM。
///
/// # Errors
///
/// 触れなければ [`Halt::Fault`]。コードページ `code_page` に無い字の名前は扱わない使い方。
///
/// # 契約
/// - 後: 測った規則の読み方 (モジュールの説明) @test(names_and_numbers_are_read_from_the_argument) @test(sake::guests atomsw::the_default_host_matches_windows)
pub fn read_name(mut guest: Guest<'_>, addr: Va, (form, code_page): (Encoding, CodePage)) -> Result<Named, Halt> {
    if let Ok(value) = u16::try_from(addr.get()) {
        return Ok(match value {
            0 => Named::Null,
            FIRST_STRING_ATOM.. => Named::Reserved,
            atom => Named::Integer(atom),
        });
    }
    let text = match form {
        // 二バイトの字だけの名前でも、最も長い名前より長いと分かるまで読む。
        Encoding::Ansi => match guest.c_string(addr, Grown { len: Cells { count: NAME_MAX, width: 2 }.bytes(), more: 1 }.total())? {
            Some(bytes) => Some(codepage::wide(&bytes, code_page).ok_or(Halt::Refused(Kernel32Case::AtomNameOutsideCodePage.into()))?),
            None => None,
        },
        Encoding::Wide => guest.wide_string(addr, NAME_MAX.saturating_add(1))?,
    };
    Ok(text.map(classify).absent(Absent::Omitted, Named::Long))
}

/// 名前の引数を取る関数の目的。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    /// 足す。
    Add,
    /// 探す。
    Find,
}

/// 表 `scope` を引く名前を読む。引くまでもなく答えの決まる名前は、その答え。
fn wanted(desk: &mut dyn Desk, scope: Scope, form: Encoding, name: Va, purpose: Purpose) -> Result<Result<Vec<u16>, Answer>, Halt> {
    let code_page = desk.code_page();
    let named = match read_name(desk.guest(), name, (form, code_page)).or_fault()? {
        Ok(named) => named,
        Err(fault) => return Ok(Err(Answer::fail(WinError::of_buffer(fault, Side::Caught), 0))),
    };
    if named == Named::Empty && purpose == Purpose::Find {
        return Ok(Err(Answer::fail(WinError::INVALID_NAME, 0)));
    }
    if Word(name.get()).high() != 0 && scope == Scope::Global && !desk.connected()? {
        return Ok(Err(Answer::fail(WinError::ACCESS_DENIED, 0)));
    }
    let refused = match named {
        Named::Null => return Ok(Err(Answer::new(0))),
        Named::Integer(atom) => return Ok(Err(Answer::new(u32::from(atom)))),
        Named::Text(text) => return Ok(Ok(text)),
        Named::Empty => WinError::INVALID_NAME,
        Named::Long if scope == Scope::Local && purpose == Purpose::Find => WinError::FILE_NOT_FOUND,
        Named::Reserved | Named::ReservedText | Named::Long => WinError::INVALID_PARAMETER,
    };
    Ok(Err(Answer::fail(refused, 0)))
}

/// 表 `scope` に名前を足して、その番号を返す。
fn add(desk: &mut dyn Desk, scope: Scope, form: Encoding, name: Va) -> Result<Answer, Halt> {
    match wanted(desk, scope, form, name, Purpose::Add)? {
        Ok(text) => {
            let atom = desk.table(scope).add(&text).ok_or(Halt::Refused(Kernel32Case::AtomsExhausted.into()))?;
            Ok(Answer::new(u32::from(atom)))
        }
        Err(answer) => Ok(answer),
    }
}

/// 表 `scope` から名前を探す。無ければ ERROR_FILE_NOT_FOUND で 0。
fn find(desk: &mut dyn Desk, scope: Scope, form: Encoding, name: Va) -> Result<Answer, Halt> {
    let text = match wanted(desk, scope, form, name, Purpose::Find)? {
        Ok(text) => text,
        Err(answer) => return Ok(answer),
    };
    Ok(match desk.table(scope).find(&text) {
        Some(atom) => Answer::new(u32::from(atom)),
        None => Answer::fail(WinError::FILE_NOT_FOUND, 0),
    })
}

/// 表 `scope` の番号 (語の下の 16 ビット) の参照の数を減らす。整数のアトムは何もしない。
fn delete(desk: &mut dyn Desk, scope: Scope, atom: Number) -> Result<Answer, Halt> {
    let [low, high, ..] = Word(atom.0).low().to_le_bytes();
    let atom = u16::from_le_bytes([low, high]);
    if atom < FIRST_STRING_ATOM {
        return Ok(Answer::new(0));
    }
    if scope == Scope::Global && !desk.connected()? {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, 0));
    }
    Ok(if desk.table(scope).delete(atom) { Answer::new(0) } else { Answer::fail(WinError::INVALID_HANDLE, 0) })
}

/// `AddAtomA`。
///
/// # Errors
///
/// [`read_name`] の扱わない名前と、尽きた表。
pub fn add_atom_a(desk: &mut dyn Desk, (name,): (Va,)) -> Result<Answer, Halt> {
    add(desk, Scope::Local, Encoding::Ansi, name)
}

/// `AddAtomW`。
///
/// # Errors
///
/// 尽きた表。
pub fn add_atom_w(desk: &mut dyn Desk, (name,): (Va,)) -> Result<Answer, Halt> {
    add(desk, Scope::Local, Encoding::Wide, name)
}

/// `FindAtomA`。
///
/// # Errors
///
/// [`read_name`] の扱わない名前。
pub fn find_atom_a(desk: &mut dyn Desk, (name,): (Va,)) -> Result<Answer, Halt> {
    find(desk, Scope::Local, Encoding::Ansi, name)
}

/// `FindAtomW`。
///
/// # Errors
///
/// 内部の障害。
pub fn find_atom_w(desk: &mut dyn Desk, (name,): (Va,)) -> Result<Answer, Halt> {
    find(desk, Scope::Local, Encoding::Wide, name)
}

/// `DeleteAtom`。
///
/// # Errors
///
/// 内部の障害。
pub fn delete_atom(desk: &mut dyn Desk, (atom,): (Number,)) -> Result<Answer, Halt> {
    delete(desk, Scope::Local, atom)
}

/// `GlobalAddAtomA`。
///
/// # Errors
///
/// [`read_name`] の扱わない名前と、尽きた表。
pub fn global_add_atom_a(desk: &mut dyn Desk, (name,): (Va,)) -> Result<Answer, Halt> {
    add(desk, Scope::Global, Encoding::Ansi, name)
}

/// `GlobalAddAtomW`。
///
/// # Errors
///
/// 尽きた表。
pub fn global_add_atom_w(desk: &mut dyn Desk, (name,): (Va,)) -> Result<Answer, Halt> {
    add(desk, Scope::Global, Encoding::Wide, name)
}

/// `GlobalFindAtomA`。
///
/// # Errors
///
/// [`read_name`] の扱わない名前。
pub fn global_find_atom_a(desk: &mut dyn Desk, (name,): (Va,)) -> Result<Answer, Halt> {
    find(desk, Scope::Global, Encoding::Ansi, name)
}

/// `GlobalFindAtomW`。
///
/// # Errors
///
/// 内部の障害。
pub fn global_find_atom_w(desk: &mut dyn Desk, (name,): (Va,)) -> Result<Answer, Halt> {
    find(desk, Scope::Global, Encoding::Wide, name)
}

/// `GlobalDeleteAtom`。
///
/// # Errors
///
/// 内部の障害。
pub fn global_delete_atom(desk: &mut dyn Desk, (atom,): (Number,)) -> Result<Answer, Halt> {
    delete(desk, Scope::Global, atom)
}

/// `InitAtomTable`: 大きさによらず、表を変えずに TRUE。
///
/// # Errors
///
/// 無い。
pub fn init_atom_table(_desk: &mut dyn Desk, (_size,): (DataLength,)) -> Result<Answer, Halt> {
    Ok(Answer::new(TRUE))
}
