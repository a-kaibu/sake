//! 資源の書き換え (kernel32 の `BeginUpdateResourceA`・`UpdateResourceA`・`EndUpdateResourceA` と W 版)。
//!
//! 開いた時点のファイルの資源を覚え、`UpdateResource` はその表を変え、`EndUpdateResource` がその時のファイルを読んで資源の
//! 節を書き直した内容で置き換える ([`sake_pe::update`])。更新のハンドルは Windows と同じくプロセスのヒープの番地で、
//! CloseHandle のハンドルではない。規則は全て Windows 実機で測った (guest/upres.golden)。

use sake_ordered::BTreeMap;
use sake_pe::update::{self, Tree};
use sake_save::Save;

use crate::end::End;
use crate::host::{Change, Create, HostPath, OpenHow, StorageError};
use crate::svc::files::{Access, FileKey, Opening, Share};
use crate::svc::stamps::Entry;
use crate::svc::watches::Kinds;
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::file::{Started, Unstarted, Writers, issue, read_whole, whole_bytes, writing};
use crate::win::kernel32::folders::file_removed;
use crate::win::kernel32::notify;
use crate::win::kernel32::stat::file_time;
use crate::win::pending::Answered;
use crate::win::{Outgoing, Pending, Reply, Whole, state};

/// 開いている更新。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Update {
    /// 書き直すファイル。
    #[save(1)]
    pub path: HostPath,
    /// 書き直す資源の表。
    #[save(2)]
    pub tree: Tree,
    /// 無い資源を消したか (以後は何も書かない)。
    #[save(3)]
    pub poisoned: bool,
}

/// ファイルを読み書きする間の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 開くために読んでいる。
    #[save(1)]
    Begin {
        /// 書き直すファイル。
        #[save(1)]
        path: HostPath,
        /// 今の資源を捨てる。
        #[save(2)]
        discard: bool,
    },
    /// 書き直すために読んでいる。
    #[save(2)]
    End {
        /// 書き直すファイル。
        #[save(1)]
        path: HostPath,
        /// 書き直した後の資源の木。
        #[save(2)]
        tree: Tree,
        /// 書き直した中身 (読み終えるまで空)。
        #[save(3)]
        data: Vec<u8>,
    },
    /// 書き直した中身を書いている。
    #[save(3)]
    Write,
}

/// 開いている更新と、読み書きの続き。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Updates {
    /// ハンドル (ヒープの番地) ごとの更新。
    #[save(1)]
    pub open: BTreeMap<u32, Update>,
    /// 読み書きの要求ごとの続き。
    #[save(2)]
    stages: BTreeMap<kome::IoId, Stage>,
}

impl Updates {
    /// 要求 `io` の続きを忘れる。
    pub(in crate::win) fn forget(&mut self, io: kome::IoId) {
        self.stages.remove(&io);
    }
}

/// 読むファイルが無いときの扱い。
#[derive(Clone, Copy)]
pub enum Missing {
    /// 開くとき (ERROR_FILE_NOT_FOUND)。
    File,
    /// 書き直すとき (ERROR_OPEN_FAILED)。
    Output,
}

impl Missing {
    const fn error(self, directory: bool) -> WinError {
        match (self, directory) {
            (Missing::Output, _) => WinError::OPEN_FAILED,
            (Missing::File, false) => WinError::FILE_NOT_FOUND,
            (Missing::File, true) => WinError::PATH_NOT_FOUND,
        }
    }
}

/// `path` を読み始め、続き `stage` を覚えて待つ。
pub fn read(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, path: &HostPath, stage: Stage, missing: Missing) -> Result<Reply, End> {
    let data: &[u8] = match read_whole(ctx, path, Writers::Allowed)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().updates.stages.insert(io, stage);
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Update, answer: None }));
        }
        Ok(Started::Empty) => &[],
        Ok(Started::Missing) => return ctx.fail(missing.error(false), 0),
        Err(Unstarted::NoDirectory) => return ctx.fail(missing.error(true), 0),
        Err(Unstarted::Shared) => return ctx.fail(if matches!(missing, Missing::Output) { WinError::OPEN_FAILED } else { WinError::SHARING_VIOLATION }, 0),
        Err(Unstarted::Unopenable) => return ctx.fail(WinError::ACCESS_DENIED, 0),
        Err(Unstarted::TooLarge) => return Err(unsupported(api, Kernel32Case::UpdateFileTooLarge)),
        Err(Unstarted::NoResources) => return ctx.fail(WinError::NOT_ENOUGH_MEMORY, 0),
    };
    let answered = match stage {
        Stage::Begin { path, discard } => opened(ctx, path, data, discard)?,
        Stage::End { .. } | Stage::Write => return Err(state("空のファイルの書き直し")),
    };
    ctx.set_last_error(answered.error)?;
    Ok(Reply::Return(answered.value))
}

/// 読んだ中身から更新のハンドルを作る。
fn opened(ctx: &mut Ctx<'_, '_, Kernel32>, path: HostPath, data: &[u8], discard: bool) -> Result<Answered, End> {
    let Ok(mut tree) = update::read(data) else {
        return Ok(Answered { value: 0, error: WinError::BAD_EXE_FORMAT });
    };
    if discard {
        tree = Tree::default();
    }
    let Some(handle) = ctx.heap_alloc(4)? else { return Ok(Answered { value: 0, error: WinError::NOT_ENOUGH_MEMORY }) };
    ctx.dll_mut().updates.open.insert(handle, Update { path, tree, poisoned: false });
    Ok(Answered { value: handle, error: WinError::SUCCESS })
}

/// 読み込みが終端した。開く読みならハンドルを作り、書き直す読みなら新しい中身を作る。
///
/// # 契約
/// - 拒む: 覚えていない要求、失敗や取消の終端、読む途中で変わったファイルは `End`
pub(in crate::win) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, io: kome::IoId, file: FileKey, outcome: kome::IoOutcome, data: &[u8]) -> Result<Answered, End> {
    let stage = ctx.dll_mut().updates.stages.remove(&io).ok_or(state("続きの無い資源の書き換えの読み書き"))?;
    if matches!(stage, Stage::Write) {
        let kome::IoOutcome::Done { transferred } = outcome else { return Err(unsupported("EndUpdateResourceA", Kernel32Case::UpdateWriteFailed)) };
        let now = file_time(ctx);
        let (_, core, env) = ctx.parts();
        core.files.finish_writing(file, crate::svc::files::Length { len: transferred, now }, env.host);
        return Ok(Answered { value: TRUE, error: WinError::SUCCESS });
    }
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる書き換えのファイルが表に無い"))?;
    let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported("BeginUpdateResourceA", Kernel32Case::UpdateFileChanged))?;
    let answered = match stage {
        Stage::Begin { path, discard } => opened(ctx, path, bytes, discard)?,
        Stage::End { path, tree, data: _ } => match update::rewrite(bytes, &tree) {
            Ok(rewritten) => {
                ctx.dll_mut().updates.stages.insert(io, Stage::End { path, tree: Tree::default(), data: rewritten });
                Answered { value: TRUE, error: WinError::SUCCESS }
            }
            Err(_) => Answered { value: FALSE, error: WinError::READ_FAULT },
        },
        Stage::Write => return Err(state("書き込みの終端の扱いの後")),
    };
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(answered)
}

/// 読みの終端の後の続き。書き直した中身があれば、ファイルを新しいものに置き換える。
pub(in crate::win) fn resumed(ctx: &mut Ctx<'_, '_, Kernel32>, io: kome::IoId) -> Result<Option<Reply>, End> {
    match ctx.dll_mut().updates.stages.remove(&io) {
        Some(Stage::End { path, data, .. }) => replace(ctx, &path, data).map(Some),
        Some(Stage::Write) => Ok(Some(Reply::Return(TRUE))),
        Some(Stage::Begin { .. }) => Err(state("開く読みの続きが残っている")),
        None => Ok(None),
    }
}

/// ファイル `path` を消して、同じ名前の中身 `data` の新しいファイルを作る (他のハードリンクは前の中身のまま)。
fn replace(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath, data: Vec<u8>) -> Result<Reply, End> {
    const API: &str = "EndUpdateResourceA";
    let folded = path.folded();
    match ctx.env().host.change(path, Change::RemoveFile) {
        Ok(()) => {}
        Err(StorageError::AccessDenied) => return ctx.fail(WinError::ACCESS_DENIED, FALSE),
        Err(error) => return Err(End::Host(error)),
    }
    let now = file_time(ctx);
    file_removed(ctx, &folded, now)?;
    let opened = ctx.env().host.open(path, OpenHow { read: false, write: true, create: Create::New, truncate: false }).map_err(End::Host)?;
    let (_, core, env) = ctx.parts();
    notify::created(core, env, &folded, Kinds::FILE_NAME, Kinds::NONE)?;
    core.files.forget_vacated(&folded);
    core.files.born(folded.clone(), Entry::File, now);
    let token = opened.file;
    let opening = Opening { access: Access::WRITE, share: Share { read: true, write: false, delete: false }, vanishes: false };
    let key: FileKey = core.files.insert(token, folded, opening, opened.len);
    let transfer = writing(ctx, (key, token), 0, data)?;
    let Some(io) = issue(ctx, Outgoing::Storage(transfer), Some(key))? else { return Err(unsupported(API, Kernel32Case::UpdateNoSystemResources)) };
    ctx.dll_mut().updates.stages.insert(io, Stage::Write);
    Ok(Reply::Block(Pending::Whole { io, file: key, reader: Whole::Update, answer: None }))
}
