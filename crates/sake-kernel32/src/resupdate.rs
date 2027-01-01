//! 資源の書き換え (kernel32 の `BeginUpdateResourceA`・`UpdateResourceA`・`EndUpdateResourceA` と W 版)。
//!
//! 開いた時点のファイルの資源を覚え、`UpdateResource` はその表を変え、`EndUpdateResource` がその時のファイルを読んで資源の
//! 節を書き直した内容で置き換える ([`sake_pe::update`])。更新のハンドルは Windows と同じくプロセスのヒープの番地で、
//! CloseHandle のハンドルではない。規則は全て Windows 実機で測った (guest/upres.golden)。

use sake_pe::update;
use sake_pe::update::Tree;
use sake::win::leaf::Finished;
use sake::end::End;
use sake::host::{Change, Create, HostPath, OpenHow, StorageError};
use sake::svc::files::{Access, FileKey, Opening, Share};
use sake::svc::stamps::Entry;
use sake::svc::watches::Kinds;
use sake::win::api::{FALSE, TRUE, unsupported, Api, api};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::{Kernel32, notify, needs};
use sake::win::kernel32::file::{Started, Unstarted, Writers, issue, read_whole, whole_bytes, writing};
use crate::folders::{file_removed, Chars, Named, read_path_in, read_text};
use sake::win::kernel32::stat::file_time;
use sake::win::pending::Answered;
use sake::win::{Outgoing, Pending, Reply, Whole, state};
use sake::win::kernel32::resupdate::{Stage, Update, updating};
use sake::win::step;
use sake_winfiles::resupdate::{Held, locked, update_resource_a, update_resource_w};
use sake::guest::Va;
use sake::svc::attributes;
use sake::win::args::Bool32;
use sake::win::handles::Handle;
use sake::win::kernel32::look::{Kind, marks_of_name};
use crate::look::kind_of;
use crate::mapping::backed::held;
use sake::win::kernel32::path::Ending;
use crate::path::resolve_wide;
use crate::relocate::guarded;
use sake::text::Wide;

/// 関数の表。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "BeginUpdateResourceA", begin_update_resource_a),
    api!(Kernel32, "BeginUpdateResourceW", begin_update_resource_w),
    api!(Kernel32, "UpdateResourceA", narrow pure(updating) update_resource_a),
    api!(Kernel32, "UpdateResourceW", narrow pure(updating) update_resource_w),
    api!(Kernel32, "EndUpdateResourceA", end_update_resource_a),
    api!(Kernel32, "EndUpdateResourceW", end_update_resource_w),
];

fn begin_update_resource_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, discard): (Va, Bool32)) -> Result<Reply, End> {
    begin(ctx, "BeginUpdateResourceA", Chars::Ansi, name, discard)
}

fn begin_update_resource_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, discard): (Va, Bool32)) -> Result<Reply, End> {
    begin(ctx, "BeginUpdateResourceW", Chars::Wide, name, discard)
}

/// 名前のファイルを開けるかを確かめ、中身を読む。
fn begin(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, name: Va, discard: Bool32) -> Result<Reply, End> {
    if name.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    match read_text(ctx, api, name.get(), chars)? {
        Ok(text) if text.units().is_empty() => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        Ok(_) => {}
        Err(reply) => return Ok(reply),
    }
    let path = match read_path_in(ctx, api, name.get(), chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return ctx.fail(error, 0),
        Named::Raise(reply) => return Ok(reply),
    };
    match kind_of(ctx, &path, Ending::Name)? {
        Ok(Kind::File) => {}
        Ok(Kind::Directory) => return ctx.fail(WinError::WRITE_PROTECT, 0),
        Err(error) => return ctx.fail(error, 0),
    }
    let marks = marks_of_name(ctx, &path.folded());
    if guarded(marks, attributes::READONLY | attributes::HIDDEN | attributes::SYSTEM) {
        return ctx.fail(WinError::WRITE_PROTECT, 0);
    }
    let stage = Stage::Begin { path: path.clone(), discard: discard.0 != 0 };
    read(ctx, api, &path, stage, Missing::File)
}

fn end_update_resource_a(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, discard): (Handle, Bool32)) -> Result<Reply, End> {
    end(ctx, "EndUpdateResourceA", handle, discard)
}

fn end_update_resource_w(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, discard): (Handle, Bool32)) -> Result<Reply, End> {
    end(ctx, "EndUpdateResourceW", handle, discard)
}

/// 更新のハンドル `handle` を固定して見る ([`locked`])。欄に触れられなければ例外の返し。
fn held_update(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle) -> Result<Result<Held, Reply>, End> {
    let at = ctx.at();
    match locked(updating(ctx), handle) {
        Ok(held) => Ok(Ok(held)),
        Err(halt) => step::halted(api, at, halt).map(Err),
    }
}

/// 更新を閉じる。捨てなければ今のファイルを読み、資源の節を書き直して置き換える。
fn end(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, discard: Bool32) -> Result<Reply, End> {
    if handle.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some(open) = ctx.dll().updates.open.get(&handle.0) else {
        return match held_update(ctx, api, handle)? {
            // 固定できないハンドルを捨てるのは、何も書かずに成功する。
            Ok(Held::Nothing) if discard.0 != 0 => {
                ctx.set_last_error(WinError::SUCCESS)?;
                Ok(Reply::Return(TRUE))
            }
            Ok(Held::Open | Held::Nothing) => ctx.fail(WinError::INVALID_HANDLE, FALSE),
            Err(reply) => Ok(reply),
        };
    };
    if discard.0 == 0 && open.poisoned {
        return ctx.fail(WinError::INTERNAL_ERROR, FALSE);
    }
    let Update { path, tree, poisoned: _ } = ctx.dll_mut().updates.open.remove(&handle.0).ok_or(state("確かめた更新が無い"))?;
    ctx.heap_return(handle.0, "資源の書き換えのハンドル")?;
    if discard.0 != 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(TRUE));
    }
    let folded = path.folded();
    if running(ctx, &path) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    if ctx.core().files.held_at(&folded) || held(ctx, &folded).is_some() {
        return ctx.fail(WinError::OPEN_FAILED, FALSE);
    }
    // 途中で読み取り専用にしたファイルは置き換えない (隠しとシステムの属性は置き換えた新しいファイルには残らない)。
    let marks = marks_of_name(ctx, &folded);
    if guarded(marks, attributes::READONLY) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    let stage = Stage::End { path: path.clone(), tree, data: Vec::new() };
    read(ctx, api, &path, stage, Missing::Output)
}

/// `path` が動いているプロセスの実行ファイルか読み込んだ DLL か。
fn running(ctx: &Ctx<'_, '_, Kernel32>, path: &HostPath) -> bool {
    let folded = path.folded();
    let mut paths = vec![ctx.dll().process_text.exe_units()];
    for module in needs::modules(ctx) {
        paths.push(module.path.encode_utf16().collect());
    }
    paths.into_iter().any(|units| resolve_wide(&Wide::new(units), &ctx.dll().current_dir).is_ok_and(|loaded| loaded.folded() == folded))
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
pub(crate) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, finished: Finished<'_>) -> Result<Answered, End> {
    let Finished { io, file, outcome, data } = finished;
    let stage = ctx.dll_mut().updates.stages.remove(&io).ok_or(state("続きの無い資源の書き換えの読み書き"))?;
    if matches!(stage, Stage::Write) {
        let kome::IoOutcome::Done { transferred } = outcome else { return Err(unsupported("EndUpdateResourceA", Kernel32Case::UpdateWriteFailed)) };
        let now = file_time(ctx);
        let (_, core, env) = ctx.parts();
        core.files.finish_writing(file, sake::svc::files::Length { len: transferred, now }, env.host);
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
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Kernel32>, io: kome::IoId) -> Result<Option<Reply>, End> {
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
    let transfer = writing(ctx, (key, token), 0, sake::host::Payload::new(data))?;
    let Some(io) = issue(ctx, Outgoing::Storage(transfer), Some(key))? else { return Err(unsupported(API, Kernel32Case::UpdateNoSystemResources)) };
    ctx.dll_mut().updates.stages.insert(io, Stage::Write);
    Ok(Reply::Block(Pending::Whole { io, file: key, reader: Whole::Update, answer: None }))
}
