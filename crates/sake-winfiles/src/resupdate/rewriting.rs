//! `BeginUpdateResource` と `EndUpdateResource`: ファイル全体を読み、書き直した中身の新しいファイルに置き換える。

use sake_host::{Change, Create, HostPath, OpenHow, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes;
use sake_kernel32_core::files::chars::Chars;
use sake_pe::update;
use sake_pe::update::Tree;
use sake_save::Save;
use sake_winapi::args::{Bool32, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::{OrFault as _, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Held, Update, Updating, locked};
use crate::changing::file_removed;
use crate::files::{Access, Opening, Share};
use crate::opening::Creating;
use crate::path::Ending;
use crate::path::reading::read_path;
use crate::relocating::rules::guarded;
use crate::stamps::Entry;
use crate::volume::Kind;
use crate::whole::{Transfer, Unread, reading, storing};

/// 書き直しの触る所。
pub trait Rewriting: Creating + Updating {
    /// 更新のハンドルにする、プロセスのヒープのブロックを取る。取れなければ `None`。
    ///
    /// # Errors
    ///
    /// ヒープを読み書きできない。
    fn handle_block(&mut self) -> Result<Option<u32>, Halt>;

    /// 更新のハンドルのブロックを返す。
    ///
    /// # Errors
    ///
    /// 使っているブロックでない。
    fn return_block(&mut self, handle: u32) -> Result<(), Halt>;

    /// 動いているプロセスの実行ファイルか読み込んだ DLL か。
    fn running(&self, path: &sake_host::FoldedPath) -> bool;
}

/// 読み書きの後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 開くために読んでいる。
    Opening {
        /// 書き直すファイル。
        path: HostPath,
        /// 今の資源を捨てる。
        discard: bool,
    },
    /// 書き直すために読んでいる。
    Rewriting {
        /// 書き直すファイル。
        path: HostPath,
        /// 書き直した後の資源の木。
        tree: Tree,
    },
    /// 書き直した中身を書いている。
    Stored,
}

type Moved = Result<Step<Transfer, Next>, Halt>;

const fn done(answer: Answer) -> Step<Transfer, Next> {
    Step::Done(answer)
}

/// 最後のエラーを `error` にして 0 (FALSE・NULL) を返す。
const fn failed(error: WinError) -> Step<Transfer, Next> {
    done(Answer::fail(error, 0))
}

/// 最後のエラーを 0 にして `value` を返す。
const fn succeeded(value: u32) -> Step<Transfer, Next> {
    done(Answer::fail(WinError::SUCCESS, value))
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 名前のファイルを開けるかを確かめ、中身を読む。
fn begin(state: &mut dyn Rewriting, chars: Chars, (name, discard): (Va, Bool32)) -> Moved {
    if name.get() == 0 {
        return Ok(failed(WinError::INVALID_PARAMETER));
    }
    let unit = match chars {
        Chars::Ansi => 1,
        Chars::Wide => 2,
    };
    if state.guest().read_vec(name, unit).or_fault()?.is_ok_and(|first| first.iter().all(|&byte| byte == 0)) {
        return Ok(failed(WinError::INVALID_PARAMETER));
    }
    let path = match read_path(state, name, chars)? {
        Ok((path, _)) => path,
        Err(error) => return Ok(failed(error)),
    };
    match state.kind_of(&path, Ending::Name)? {
        Ok(Kind::File) => {}
        Ok(Kind::Directory) => return Ok(failed(WinError::WRITE_PROTECT)),
        Err(error) => return Ok(failed(error)),
    }
    if guarded(state.remembered(&path.folded()), attributes::READONLY | attributes::HIDDEN | attributes::SYSTEM) {
        return Ok(failed(WinError::WRITE_PROTECT));
    }
    Ok(reading(path.clone(), Next::Opening { path, discard: discard.0 != 0 }))
}

/// 更新を閉じる。捨てなければ今のファイルを読む。
fn end(state: &mut dyn Rewriting, (handle, discard): (Handle, Bool32)) -> Moved {
    if handle.0 == 0 {
        return Ok(failed(WinError::INVALID_PARAMETER));
    }
    let discard = discard.0 != 0;
    let Some(open) = state.updates().open.get(&handle.0) else {
        return Ok(match locked(state, handle)? {
            // 固定できないハンドルを捨てるのは、何も書かずに成功する。
            Held::Nothing if discard => succeeded(1),
            Held::Open | Held::Nothing => failed(WinError::INVALID_HANDLE),
        });
    };
    if !discard && open.poisoned {
        return Ok(failed(WinError::INTERNAL_ERROR));
    }
    let Some(Update { path, tree, poisoned: _ }) = state.updates().open.remove(&handle.0) else {
        return Ok(failed(WinError::INVALID_HANDLE));
    };
    state.return_block(handle.0)?;
    if discard {
        return Ok(succeeded(1));
    }
    let folded = path.folded();
    if state.running(&folded) {
        return Ok(failed(WinError::ACCESS_DENIED));
    }
    if state.table().held_at(&folded) || state.mapped(&folded).is_some() {
        return Ok(failed(WinError::OPEN_FAILED));
    }
    // 途中で読み取り専用にしたファイルは置き換えない (隠しとシステムの属性は置き換えた新しいファイルには残らない)。
    if guarded(state.remembered(&folded), attributes::READONLY) {
        return Ok(failed(WinError::ACCESS_DENIED));
    }
    Ok(reading(path.clone(), Next::Rewriting { path, tree }))
}

/// 開くために読んだ中身から、更新のハンドルを作る。
fn opened(state: &mut dyn Rewriting, path: HostPath, discard: bool, read: Result<Vec<u8>, Unread>) -> Moved {
    let data = match read {
        Ok(data) => data,
        Err(Unread::Empty) => Vec::new(),
        Err(Unread::Missing) => return Ok(failed(WinError::FILE_NOT_FOUND)),
        Err(Unread::NoDirectory) => return Ok(failed(WinError::PATH_NOT_FOUND)),
        Err(Unread::Shared) => return Ok(failed(WinError::SHARING_VIOLATION)),
        Err(Unread::Unopenable) => return Ok(failed(WinError::ACCESS_DENIED)),
        Err(Unread::NoResources) => return Ok(failed(WinError::NOT_ENOUGH_MEMORY)),
        Err(Unread::TooLarge) => return Err(refused(Kernel32Case::UpdateFileTooLarge)),
        Err(Unread::Changed) => return Err(refused(Kernel32Case::UpdateFileChanged)),
    };
    let Ok(mut tree) = update::read(&data) else {
        return Ok(failed(WinError::BAD_EXE_FORMAT));
    };
    if discard {
        tree = Tree::default();
    }
    let Some(handle) = state.handle_block()? else { return Ok(failed(WinError::NOT_ENOUGH_MEMORY)) };
    state.updates().open.insert(handle, Update { path, tree, poisoned: false });
    Ok(succeeded(handle))
}

/// 読み直した中身の資源の節を書き直して、ファイルを置き換える。
fn rewritten(state: &mut dyn Rewriting, path: &HostPath, tree: &Tree, read: Result<Vec<u8>, Unread>) -> Moved {
    let data = match read {
        Ok(data) => data,
        Err(Unread::Missing | Unread::NoDirectory | Unread::Shared) => return Ok(failed(WinError::OPEN_FAILED)),
        Err(Unread::Unopenable) => return Ok(failed(WinError::ACCESS_DENIED)),
        Err(Unread::NoResources) => return Ok(failed(WinError::NOT_ENOUGH_MEMORY)),
        Err(Unread::TooLarge) => return Err(refused(Kernel32Case::UpdateFileTooLarge)),
        // 空のファイルは開くときに拒むので、ここで空なら読む間に変わった。
        Err(Unread::Empty | Unread::Changed) => return Err(refused(Kernel32Case::UpdateFileChanged)),
    };
    match update::rewrite(&data, tree) {
        Ok(data) => replace(state, path, data),
        Err(_) => Ok(failed(WinError::READ_FAULT)),
    }
}

/// ファイル `path` を消して、同じ名前の中身 `data` の新しいファイルを作る (他のハードリンクは前の中身のまま)。
fn replace(state: &mut dyn Rewriting, path: &HostPath, data: Vec<u8>) -> Moved {
    let folded = path.folded();
    match state.apply(path, Change::RemoveFile) {
        Ok(()) => {}
        Err(StorageError::AccessDenied) => return Ok(failed(WinError::ACCESS_DENIED)),
        Err(error) => return Err(Halt::Storage(error)),
    }
    let now = state.clock();
    file_removed(state, &folded, now)?;
    let opened = state.open_stored(path, OpenHow { read: false, write: true, create: Create::New, truncate: false }).map_err(Halt::Storage)?;
    state.created(&folded, Kind::File)?;
    state.table().forget_vacated(&folded);
    state.table().born(folded.clone(), Entry::File, now);
    let opening = Opening { access: Access::WRITE, share: Share { read: true, write: false, delete: false }, vanishes: false };
    Ok(storing(state, (opened, folded, opening), data, Next::Stored))
}

fn resumed(state: &mut dyn Rewriting, next: Next, reply: Result<Vec<u8>, Unread>) -> Moved {
    match next {
        Next::Opening { path, discard } => opened(state, path, discard, reply),
        Next::Rewriting { path, tree } => rewritten(state, &path, &tree, reply),
        Next::Stored => match reply {
            Ok(_) => Ok(succeeded(1)),
            Err(Unread::NoResources) => Err(refused(Kernel32Case::UpdateNoSystemResources)),
            Err(Unread::Missing | Unread::Empty | Unread::NoDirectory | Unread::Unopenable | Unread::Shared | Unread::TooLarge | Unread::Changed) => {
                Err(refused(Kernel32Case::UpdateWriteFailed))
            }
        },
    }
}

/// `BeginUpdateResourceA(名前, 今の資源を捨てる)`。
#[derive(Debug)]
pub struct BeginUpdateResourceA;

/// `BeginUpdateResourceW(名前, 今の資源を捨てる)`。
#[derive(Debug)]
pub struct BeginUpdateResourceW;

/// `EndUpdateResourceA`・`EndUpdateResourceW(更新, 捨てる)`。
#[derive(Debug)]
pub struct EndUpdateResource;

macro_rules! operation {
    ($name:ident, $args:ty, $start:expr) => {
        impl Operation for $name {
            type State<'a> = &'a mut dyn Rewriting;
            type Args = $args;
            type Ask = Transfer;
            type Next = Next;

            fn start(state: &mut dyn Rewriting, args: $args) -> Moved {
                $start(state, args)
            }

            fn resume(state: &mut dyn Rewriting, next: Next, reply: Result<Vec<u8>, Unread>) -> Moved {
                resumed(state, next, reply)
            }
        }
    };
}

operation!(BeginUpdateResourceA, (Va, Bool32), |state, args| begin(state, Chars::Ansi, args));
operation!(BeginUpdateResourceW, (Va, Bool32), |state, args| begin(state, Chars::Wide, args));
operation!(EndUpdateResource, (Handle, Bool32), end);
