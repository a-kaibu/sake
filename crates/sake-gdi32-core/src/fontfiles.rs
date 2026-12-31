//! ファイルのフォントの登録 (`AddFontResourceA`・`AddFontResourceW`・`AddFontResourceExA`・`AddFontResourceExW` と、
//! 外す `RemoveFontResource` の同じ 4 つ)。
//!
//! Windows 実機で測った:
//! - 無いファイルの名前は、旗が `FR_PRIVATE` でも 0 でも、登録は 0 で最後のエラーは `ERROR_FILE_NOT_FOUND`
//!   (guest/fontfile.golden の missing.private・missing.public)。外すのも同じ (missing.remove)。
//! - NULL の名前は登録も外すのも 0 で最後のエラーは変えない。空の名前は 0 と `ERROR_INVALID_PARAMETER`
//!   (guest/fontpub.golden・guest/fontpubmix.golden の null.*・empty.*)。
//! - あるファイルの登録はフォントの数を返し、成功しても最後のエラーを `ERROR_FILE_NOT_FOUND` にする (guest/fontfilew.ja-golden
//!   の add)。ただし、プロセスで初めての旗の無い登録だけは `ERROR_INSUFFICIENT_BUFFER` にする (guest/fontpub.golden の made.a、
//!   guest/fontpubmix.golden の public)。登録したフォントは名前で選べる。
//! - 外すのは道筋と範囲 (旗) が同じ登録の数だけ `TRUE`、残りが無ければ 0 で、どちらも最後のエラーは
//!   `ERROR_FILE_NOT_FOUND` (guest/fontpubmix.golden の remove.*)。
//! - A 版は名前を既定の ANSI コードページから読むだけで同じ (Windows の A 版は名前を UTF-16 にして W 版に渡す)。
//!
//! 名前を道筋にして開き、ファイル全体を読み終えるまで待つのは、頼み ([`Wanted`]) を運ぶ側。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use std::marker::PhantomData;

use sake_font::ttf;
use sake_host::FoldedPath;
use sake_kernel32_core::handles::FileKey;
use sake_save::Save;
use sake_winapi::args::{Flags, Reserved};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::Gdi32Case;
use crate::memfonts::{Registry, Scope, Source, face_count};

/// TRUE。
const TRUE: u32 = 1;
/// プロセスだけの登録 (`FR_PRIVATE`)。
const FR_PRIVATE: u32 = 0x10;

/// 名前を読んでファイルを扱う頼み。名前は番地 `name` の、`wide` なら UTF-16、他は既定の ANSI コードページの文字列。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 名前の道筋を知る。
    Locate {
        /// 名前の番地。
        name: Va,
        /// UTF-16 か。
        wide: bool,
    },
    /// 名前のファイルを開いて全体を読む。
    Open {
        /// 名前の番地。
        name: Va,
        /// UTF-16 か。
        wide: bool,
    },
    /// ファイル `file` を `read` バイト読んだとして閉じる。
    Finish {
        /// ファイル。
        file: FileKey,
        /// 読んだバイト数。
        read: u64,
    },
}

/// [`Wanted`] の済み方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Got {
    /// 名前の道筋。
    Located(FoldedPath),
    /// ファイルが無い。
    Missing,
    /// 全体を読んだ。ファイルは開いたまま。
    Read {
        /// 道筋。
        path: FoldedPath,
        /// ファイル。
        file: FileKey,
        /// 中身。
        data: Vec<u8>,
    },
    /// ファイルを閉じた。
    Done,
}

impl Ask for Wanted {
    type Reply = Got;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 開いて読んだ後、範囲 `0` で登録する。
    Register(Scope),
    /// 道筋を知った後、範囲 `0` の登録を一つ外す。
    Remove(Scope),
    /// ファイルを閉じた後、値と最後のエラーを答える。
    Answer {
        /// 返す値。
        value: u32,
        /// 最後のエラー。
        error: WinError,
    },
}

/// 借りるもの。
pub struct Fonting<'a> {
    /// 登録したフォント。
    pub registry: &'a mut Registry,
    /// このプロセスで旗の無い登録をしたか。
    pub public_added: &'a mut bool,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// Windows で測った旗 (0 と `FR_PRIVATE`) と NULL の予約の組の範囲。他の組は `None`。
///
/// # 契約
/// - 後: 予約が NULL で、旗が 0 なら `Public`、`FR_PRIVATE` なら `Private` @kani(gdi_font_file_flags)
const fn measured_scope(flags: u32, reserved: u32) -> Option<Scope> {
    match (flags, reserved) {
        (0, 0) => Some(Scope::Public),
        (FR_PRIVATE, 0) => Some(Scope::Private),
        _ => None,
    }
}

/// 名前を確かめて `wanted` を頼む。NULL の名前は 0 で最後のエラーは変えない。空の名前は 0 と `ERROR_INVALID_PARAMETER`。
fn named(state: &mut Fonting<'_>, (name, wide): (Va, bool), wanted: Wanted, next: Next) -> Result<Step<Wanted, Next>, Halt> {
    if name.get() == 0 {
        return Ok(Step::Done(Answer::new(0)));
    }
    let empty = if wide { state.guest.read::<2>(name)? == [0, 0] } else { state.guest.read::<1>(name)? == [0] };
    if empty {
        return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }
    Ok(Step::Ask(wanted, next))
}

/// 測った旗と予約の範囲。
fn scope_of(flags: Flags, reserved: Reserved) -> Result<Scope, Halt> {
    measured_scope(flags.0, reserved.0).ok_or(refused(Gdi32Case::UnmeasuredFontFileFlags))
}

/// 登録の始め。
fn adding(mut state: Fonting<'_>, (name, wide): (Va, bool), scope: Scope) -> Result<Step<Wanted, Next>, Halt> {
    named(&mut state, (name, wide), Wanted::Open { name, wide }, Next::Register(scope))
}

/// 外すことの始め。
fn removing(mut state: Fonting<'_>, (name, wide): (Va, bool), scope: Scope) -> Result<Step<Wanted, Next>, Halt> {
    named(&mut state, (name, wide), Wanted::Locate { name, wide }, Next::Remove(scope))
}

/// 頼みが済んだ後の一手。
///
/// # Errors
///
/// TrueType として読めない中身 (Windows で測っていない) と、続きに合わない済み方。
fn settled(state: Fonting<'_>, next: Next, got: Got) -> Result<Step<Wanted, Next>, Halt> {
    Ok(match (next, got) {
        (Next::Register(_) | Next::Remove(_), Got::Missing) => Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, 0)),
        (Next::Register(scope), Got::Read { path, file, data }) => {
            let parsed = ttf::parse(&data).ok_or(refused(Gdi32Case::UnreadableTrueTypeFont))?;
            let value = face_count(&parsed);
            state.registry.register(Source::File(path, scope), parsed, &data);
            let first_public = scope == Scope::Public && !std::mem::replace(state.public_added, true);
            let error = if first_public { WinError::INSUFFICIENT_BUFFER } else { WinError::FILE_NOT_FOUND };
            let read = u64::try_from(data.len()).map_err(|_| refused(Gdi32Case::FontFileReadFailed))?;
            Step::Ask(Wanted::Finish { file, read }, Next::Answer { value, error })
        }
        (Next::Remove(scope), Got::Located(path)) => {
            let removed = state.registry.remove_source(&Source::File(path, scope));
            Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, if removed { TRUE } else { 0 }))
        }
        (Next::Answer { value, error }, Got::Done) => Step::Done(Answer::fail(error, value)),
        (Next::Register(_) | Next::Remove(_) | Next::Answer { .. }, _) => return Err(Halt::Broken(sake_core::end::Broken::State("フォントのファイルの続きに、違う済み方が届いた"))),
    })
}

/// 一つの行の、引数の読み方と始め方。
pub trait Row {
    /// 引数の組。
    type Args: PortableArgs;

    /// 呼ばれたとき。`wide` なら名前は UTF-16。
    ///
    /// # Errors
    ///
    /// 測っていない旗と予約、触れられない名前。
    fn begin(state: Fonting<'_>, args: Self::Args, wide: bool) -> Result<Step<Wanted, Next>, Halt>;
}

/// `AddFontResourceA`・`AddFontResourceW` (旗の無い登録)。
#[derive(Debug)]
pub struct Adding;

/// `AddFontResourceExA`・`AddFontResourceExW`。
#[derive(Debug)]
pub struct AddingEx;

/// `RemoveFontResourceA`・`RemoveFontResourceW` (旗の無い登録を外す)。
#[derive(Debug)]
pub struct Removing;

/// `RemoveFontResourceExA`・`RemoveFontResourceExW`。
#[derive(Debug)]
pub struct RemovingEx;

impl Row for Adding {
    type Args = (Va,);

    fn begin(state: Fonting<'_>, (name,): Self::Args, wide: bool) -> Result<Step<Wanted, Next>, Halt> {
        adding(state, (name, wide), Scope::Public)
    }
}

impl Row for AddingEx {
    type Args = (Va, Flags, Reserved);

    fn begin(state: Fonting<'_>, (name, flags, reserved): Self::Args, wide: bool) -> Result<Step<Wanted, Next>, Halt> {
        adding(state, (name, wide), scope_of(flags, reserved)?)
    }
}

impl Row for Removing {
    type Args = (Va,);

    fn begin(state: Fonting<'_>, (name,): Self::Args, wide: bool) -> Result<Step<Wanted, Next>, Halt> {
        removing(state, (name, wide), Scope::Public)
    }
}

impl Row for RemovingEx {
    type Args = (Va, Flags, Reserved);

    fn begin(state: Fonting<'_>, (name, flags, reserved): Self::Args, wide: bool) -> Result<Step<Wanted, Next>, Halt> {
        removing(state, (name, wide), scope_of(flags, reserved)?)
    }
}

/// 行 `R` の関数。`WIDE` なら名前は UTF-16。
#[derive(Debug)]
pub struct FontFile<R, const WIDE: bool>(PhantomData<R>);

impl<R: Row, const WIDE: bool> Operation for FontFile<R, WIDE> {
    type Args = R::Args;
    type State<'a> = Fonting<'a>;
    type Ask = Wanted;
    type Next = Next;

    fn start(state: Fonting<'_>, args: R::Args) -> Result<Step<Wanted, Next>, Halt> {
        R::begin(state, args, WIDE)
    }

    fn resume(state: Fonting<'_>, next: Next, got: Got) -> Result<Step<Wanted, Next>, Halt> {
        settled(state, next, got)
    }
}

/// `AddFontResourceA`・`AddFontResourceW`。
pub type Add<const WIDE: bool> = FontFile<Adding, WIDE>;
/// `AddFontResourceExA`・`AddFontResourceExW`。
pub type AddEx<const WIDE: bool> = FontFile<AddingEx, WIDE>;
/// `RemoveFontResourceA`・`RemoveFontResourceW`。
pub type Remove<const WIDE: bool> = FontFile<Removing, WIDE>;
/// `RemoveFontResourceExA`・`RemoveFontResourceExW`。
pub type RemoveEx<const WIDE: bool> = FontFile<RemovingEx, WIDE>;
