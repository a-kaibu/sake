//! ファイルとフォルダーの記述子を引き、置く関数 (advapi32 の `GetNamedSecurityInfo`・`SetNamedSecurityInfo`・`GetSecurityInfo`・
//! `SetSecurityInfo`)。
//!
//! 記述子はファイルの表 ([`Files`]) が持ち、継承は [`sake_advapi32_core::inherit`] で作る。答えは戻り値の Win32 の番号である。断る順、
//! 出力と最後のエラーへの触れ方は Windows の実機の答え (guest/namedsec.golden・guest/handlesec.golden)。対象はファイルとフォルダーで、
//! イベントは測った答え (空の記述子と、置けないこと) を返す。

mod reading;
mod setting;
mod whole;
#[cfg(test)]
mod tests;

pub use self::reading::{get_named_security_info_a, get_named_security_info_w, get_security_info};
pub use self::setting::{set_named_security_info_a, set_named_security_info_w, set_security_info};
pub use self::whole::{get_file_security_a, get_file_security_w, set_file_security_a, set_file_security_w};

use sake_advapi32_core::cases::Advapi32Case;
use sake_advapi32_core::inherit::{Node, Record};
use sake_host::{FoldedPath, HostPath, Listed, StorageError};
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::handles::Object;
use sake_num::{Absent, OrAbsent};
use sake_winapi::alloc::Blocks;
use sake_winapi::args::{Flags, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::files::{Files, SecurityRights};
use crate::looking::Seen;
use crate::volume::Kind;

/// SE_FILE_OBJECT。
const FILE_OBJECT: u32 = 1;
/// SE_OBJECT_TYPE の知っている最後 (SE_REGISTRY_WOW64_64KEY)。
const LAST_OBJECT: u32 = 13;

const OWNER: u32 = 0x1;
const GROUP: u32 = 0x2;
const DACL: u32 = 0x4;
const SACL: u32 = 0x8;
const LABEL: u32 = 0x10;
const PROTECTED: u32 = 0x8000_0000;
const UNPROTECTED: u32 = 0x2000_0000;

/// 記述子の関数の触る所。
pub trait Securing {
    /// メモリとヒープ。
    fn blocks(&mut self) -> &mut dyn Blocks;

    /// ファイルの表。
    fn files(&mut self) -> &mut Files;

    /// 名前の引数 `name` の、有るもの ([`crate::looking::look`])。
    ///
    /// # Errors
    ///
    /// [`crate::looking::look`] の拒むもの。
    fn seen(&mut self, name: Va, chars: Encoding) -> Result<Result<Seen, WinError>, Halt>;

    /// ディレクトリ `dir` の中のもの。
    ///
    /// # Errors
    ///
    /// 記憶域の失敗。
    fn list(&mut self, dir: &HostPath) -> Result<Vec<Listed>, StorageError>;

    /// 呼んだプログラムの番地の幅。
    fn width(&self) -> Word;

    /// ハンドルの指すもの。開いていなければ `None`。
    fn object(&self, handle: Handle) -> Option<Object>;

    /// 管理者に上げたプロセスか。
    fn elevated(&self) -> bool;

    /// 呼んだスレッドがなりすましているか。
    fn impersonating(&self) -> bool;
}

/// 途中で終わる訳。
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    /// 答えて終わる。
    Told(Answer),
    /// 答えずに止まる。
    Halt(Halt),
}

impl From<Halt> for Stop {
    fn from(halt: Halt) -> Self {
        Self::Halt(halt)
    }
}

/// `error` を戻り値にする答え。最後のエラーは変えない。
const fn told(error: WinError) -> Stop {
    Stop::Told(Answer::new(error.number()))
}

/// `error` を戻り値と最後のエラーにする答え。
const fn kept(error: WinError) -> Stop {
    Stop::Told(Answer::fail(error, error.number()))
}

/// 理由 `case` で止まる。
fn refused(case: Advapi32Case) -> Stop {
    Stop::Halt(Halt::Refused(case.into()))
}

/// 途中で答えたものも答えにする。
const fn finish(done: Result<Answer, Stop>) -> Result<Answer, Halt> {
    match done {
        Ok(answer) | Err(Stop::Told(answer)) => Ok(answer),
        Err(Stop::Halt(halt)) => Err(halt),
    }
}

/// 呼んだプロセスのメモリ。
fn guest(state: &mut dyn Securing) -> Guest<'_> {
    let blocks = state.blocks();
    let process = blocks.process();
    Guest::new(blocks, process)
}

/// 対象の種類 `kind` と部分 `info` の呼び出しを扱えるか確かめる。扱うのはファイルの `parts` の部分で、知らない種類は
/// ERROR_INVALID_PARAMETER を戻り値にする。
fn of_file(kind: Number, info: Flags, parts: u32) -> Result<(), Stop> {
    if kind.0 == 0 || kind.0 > LAST_OBJECT {
        return Err(told(WinError::INVALID_PARAMETER));
    }
    if kind.0 != FILE_OBJECT {
        return Err(refused(Advapi32Case::OtherSecuredObject));
    }
    if info.0 & !parts != 0 {
        return Err(refused(Advapi32Case::OtherSecurityPart));
    }
    Ok(())
}

/// 名前 `name` のファイルかフォルダー。名前の誤りと無い名前は戻り値にする。
fn found(state: &mut dyn Securing, chars: Encoding, name: Va) -> Result<(FoldedPath, Node), Stop> {
    // 空の名前は ERROR_INVALID_NAME。
    let empty = match chars {
        Encoding::Ansi => guest(state).read::<1>(name)? == [0],
        Encoding::Wide => guest(state).read::<2>(name)? == [0; 2],
    };
    if empty {
        return Err(told(WinError::INVALID_NAME));
    }
    match state.seen(name, chars)? {
        Ok(seen) => Ok((seen.path.folded(), if seen.kind == Kind::Directory { Node::Folder } else { Node::File })),
        Err(error) => Err(told(error)),
    }
}

/// `path` の記述子。受け継ぐ中身を測っていないものは止まる。
fn record(state: &mut dyn Securing, path: &FoldedPath, node: Node) -> Result<Record, Stop> {
    state.files().security(path, node).ok_or_else(|| refused(Advapi32Case::UnmeasuredInheritance))
}

/// ハンドルの指すもの (記述子を読み書きする相手)。
enum Held {
    /// 開いたファイルかフォルダー。
    File {
        /// 開いた (移したなら移した後の) 道筋。
        path: FoldedPath,
        /// 種類。
        node: Node,
        /// 記述子に触れる権利。
        rights: SecurityRights,
    },
    /// イベント。
    Event,
    /// ほかのもの。
    Other,
    /// 開いていない。
    Nothing,
}

/// ハンドル `handle` の指すもの。
fn held(state: &mut dyn Securing, handle: Handle) -> Held {
    match state.object(handle) {
        Some(Object::File(key)) => {
            let file = state.files().get(key).map(|file| Held::File { path: file.path().clone(), node: Node::File, rights: file.security_rights() });
            file.absent(Absent::NotFound, Held::Nothing)
        }
        Some(Object::Directory(key)) => {
            let directory = state.files().directory(key).map(|directory| Held::File { path: directory.path().clone(), node: Node::Folder, rights: directory.security() });
            directory.absent(Absent::NotFound, Held::Nothing)
        }
        Some(Object::Event(_)) => Held::Event,
        Some(_) => Held::Other,
        None => Held::Nothing,
    }
}
