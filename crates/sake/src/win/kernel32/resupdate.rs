//! 資源の書き換え (kernel32 の `BeginUpdateResourceA`・`UpdateResourceA`・`EndUpdateResourceA` と W 版)。
//!
//! 開いた時点のファイルの資源を覚え、`UpdateResource` はその表を変え、`EndUpdateResource` がその時のファイルを読んで資源の
//! 節を書き直した内容で置き換える ([`sake_pe::update`])。更新のハンドルは Windows と同じくプロセスのヒープの番地で、
//! CloseHandle のハンドルではない。規則は全て Windows 実機で測った (guest/upres.golden)。

use sake_ordered::BTreeMap;
use sake_pe::update::{self, ResourceId, Tree};
use sake_save::Save;

use crate::end::End;
use crate::guest::Va;
use crate::host::{Change, Create, HostPath, OpenHow, StorageError};
use crate::pe::{Key, MAX_IMAGE};
use crate::svc::attributes;
use crate::svc::files::{Access, FileKey, Opening, Share};
use crate::svc::stamps::Entry;
use crate::svc::watches::Kinds;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::{Bool32, DataLength, Number};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::Handle;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::file::{Started, Unstarted, Writers, issue, read_whole, whole_bytes, writing};
use crate::win::kernel32::folders::{Chars, Named, file_removed, read_path_in, read_text};
use crate::win::kernel32::look::{Kind, kind_of, marks_of_name};
use crate::win::kernel32::mapping::held;
use crate::win::kernel32::names::name_page;
use crate::win::kernel32::notify;
use crate::win::kernel32::path::{Ending, decode, resolve_wide};
use crate::win::kernel32::relocate::guarded;
use crate::win::kernel32::stat::file_time;
use crate::win::pending::Answered;
use crate::win::{Outgoing, Pending, Reply, Whole, access_violation, state};
use crate::text::Wide;

/// 関数の表。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "BeginUpdateResourceA", begin_update_resource_a),
    api!(Kernel32, "BeginUpdateResourceW", begin_update_resource_w),
    api!(Kernel32, "UpdateResourceA", update_resource_a),
    api!(Kernel32, "UpdateResourceW", update_resource_w),
    api!(Kernel32, "EndUpdateResourceA", end_update_resource_a),
    api!(Kernel32, "EndUpdateResourceW", end_update_resource_w),
];

/// 利用者の番地の終わり。
const USER_END: u32 = 0x8000_0000;
/// 固定のブロックとして見たハンドルから、`UpdateResource`・`EndUpdateResource` が最初に読む欄までのバイトの数。
const UPDATE_FIELD: u32 = 0x18;

/// 資源の名前の最も長い文字の数 (ディレクトリの文字列の長さは 16 ビット)。
const NAME_LIMIT: usize = 0xFFFF;

/// 開いている更新。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Update {
    /// 書き直すファイル。
    #[save(1)]
    path: HostPath,
    /// 書き直す資源の表。
    #[save(2)]
    tree: Tree,
    /// 無い資源を消したか (以後は何も書かない)。
    #[save(3)]
    poisoned: bool,
}

/// ファイルを読み書きする間の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 開くために読んでいる。
    #[save(1)]
    Begin {
        #[save(1)]
        path: HostPath,
        /// 今の資源を捨てる。
        #[save(2)]
        discard: bool,
    },
    /// 書き直すために読んでいる。
    #[save(2)]
    End {
        #[save(1)]
        path: HostPath,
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
    open: BTreeMap<u32, Update>,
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

/// 読むファイルが無いときの扱い。
#[derive(Clone, Copy)]
enum Missing {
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
fn read(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, path: &HostPath, stage: Stage, missing: Missing) -> Result<Reply, End> {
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

/// UpdateResource の引数。
type UpdateArgs = (Handle, Va, Va, Number, Va, DataLength);

fn update_resource_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: UpdateArgs) -> Result<Reply, End> {
    update_resource(ctx, "UpdateResourceA", Chars::Ansi, args)
}

fn update_resource_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: UpdateArgs) -> Result<Reply, End> {
    update_resource(ctx, "UpdateResourceW", Chars::Wide, args)
}

fn update_resource(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (handle, kind, name, language, data, size): UpdateArgs) -> Result<Reply, End> {
    if kind.get() == 0 || name.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    // A 版は文字列を UTF-16 へ直してから、データと大きさの食い違いとハンドルを見る。W 版は文字列を後で読む。
    let mismatched = (data.get() == 0) != (size.0 == 0);
    let read = match chars {
        Chars::Ansi => match keys(ctx, api, chars, [kind, name])? {
            Ok(read) => updatable(ctx, handle, mismatched)?.map(|()| read),
            Err(reply) => Err(reply),
        },
        Chars::Wide => match updatable(ctx, handle, mismatched)? {
            Ok(()) => keys(ctx, api, chars, [kind, name])?,
            Err(reply) => Err(reply),
        },
    };
    let [kind, name] = match read {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let leaf = if data.get() == 0 {
        None
    } else {
        if size.0 > MAX_IMAGE {
            return ctx.fail(WinError::NOT_ENOUGH_MEMORY, FALSE);
        }
        match ctx.read_vec_or_raise(data, usize::try_from(size.0).map_err(|_| state("32 ビットのホストの大きさ"))?)? {
            Ok(bytes) => Some(bytes),
            Err(reply) => return Ok(reply),
        }
    };
    let [low, high, ..] = language.0.to_le_bytes();
    let id = ResourceId { kind, name, language: u16::from_le_bytes([low, high]) };
    let open = ctx.dll_mut().updates.open.get_mut(&handle.0).ok_or(state("確かめた更新が無い"))?;
    if open.poisoned {
        return ctx.fail(WinError::INTERNAL_ERROR, FALSE);
    }
    match leaf {
        Some(leaf) => open.tree.set(id, leaf),
        None => {
            if !open.tree.delete(&id) {
                open.poisoned = true;
                return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
            }
        }
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// 資源の種類か名前の引数 `given`。0x10000 未満は番号、他は文字列で、ASCII の英小文字は大文字にする。読めなければ例外。
fn key(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, given: Va) -> Result<Result<Key, Reply>, End> {
    if let [low, high, 0, 0] = given.get().to_le_bytes() {
        return Ok(Ok(Key::Id(u16::from_le_bytes([low, high]))));
    }
    let at = ctx.at();
    let too_long = || unsupported(api, Kernel32Case::UpdateNameTooLong);
    let units = match chars {
        Chars::Ansi => {
            let text = match abi::read_name(ctx.process(), ctx.env(), given, NAME_LIMIT, too_long()).or_fault()? {
                Ok(text) => text,
                Err(fault) => return Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
            };
            decode(&text, name_page(ctx)).map_err(|error| crate::win::kernel32::folders::tree::refused(api, error))?
        }
        Chars::Wide => match abi::read_wide(ctx.process(), ctx.env(), given, NAME_LIMIT.saturating_add(1)).or_fault()? {
            Ok(Some(text)) => text.units().to_vec(),
            Ok(None) => return Err(too_long()),
            Err(fault) => return Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
        },
    };
    let mut upper = Vec::with_capacity(units.len());
    for unit in units {
        upper.push(match unit {
            0x61..=0x7A => unit.wrapping_sub(0x20),
            _ => unit,
        });
    }
    Ok(Ok(Key::Name(upper)))
}

fn end_update_resource_a(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, discard): (Handle, Bool32)) -> Result<Reply, End> {
    end(ctx, "EndUpdateResourceA", handle, discard)
}

fn end_update_resource_w(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, discard): (Handle, Bool32)) -> Result<Reply, End> {
    end(ctx, "EndUpdateResourceW", handle, discard)
}

/// ハンドルを固定した結果。
enum Held {
    /// 開いている更新。
    Open,
    /// どの更新も指さず、固定しても番地が得られない。
    Nothing,
    /// 固定のブロックとして読もうとして例外になった。
    Raised(Reply),
}

/// 更新のハンドル `handle` を、Windows の `GlobalLock` と同じく見る。開いていないハンドルは、下 3 ビットが 4 の
/// 動かせるブロックの手か利用者の番地でなければ固定のブロックの番地で、0x18 バイト先の欄を読む。
fn locked(ctx: &mut Ctx<'_, '_, Kernel32>, handle: Handle) -> Result<Held, End> {
    if ctx.dll().updates.open.contains_key(&handle.0) {
        return Ok(Held::Open);
    }
    if handle.0 == 0 || handle.0 & 7 == 4 || handle.0 >= USER_END {
        return Ok(Held::Nothing);
    }
    Ok(match ctx.read_vec_or_raise(Va::new(handle.0.wrapping_add(UPDATE_FIELD)), 4)? {
        Ok(_) => Held::Nothing,
        Err(reply) => Held::Raised(reply),
    })
}

/// `UpdateResource` の種類と名前を順に読む。読めなければ例外の返し。
fn keys(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, [kind, name]: [Va; 2]) -> Result<Result<[Key; 2], Reply>, End> {
    Ok(match key(ctx, api, chars, kind)? {
        Ok(kind) => key(ctx, api, chars, name)?.map(|name| [kind, name]),
        Err(reply) => Err(reply),
    })
}

/// データと大きさが食い違う (`mismatched`) か `handle` が開いている更新でなければ、`UpdateResource` の返し。
/// 食い違いはハンドルより先に断る。
fn updatable(ctx: &mut Ctx<'_, '_, Kernel32>, handle: Handle, mismatched: bool) -> Result<Result<(), Reply>, End> {
    if mismatched {
        return Ok(Err(ctx.fail(WinError::INVALID_PARAMETER, FALSE)?));
    }
    Ok(match locked(ctx, handle)? {
        Held::Open => Ok(()),
        Held::Nothing => Err(ctx.fail(WinError::INVALID_PARAMETER, FALSE)?),
        Held::Raised(reply) => Err(reply),
    })
}

/// 更新を閉じる。捨てなければ今のファイルを読み、資源の節を書き直して置き換える。
fn end(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, discard: Bool32) -> Result<Reply, End> {
    if handle.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some(open) = ctx.dll().updates.open.get(&handle.0) else {
        return match locked(ctx, handle)? {
            // 固定できないハンドルを捨てるのは、何も書かずに成功する。
            Held::Nothing if discard.0 != 0 => {
                ctx.set_last_error(WinError::SUCCESS)?;
                Ok(Reply::Return(TRUE))
            }
            Held::Open | Held::Nothing => ctx.fail(WinError::INVALID_HANDLE, FALSE),
            Held::Raised(reply) => Ok(reply),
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
    for module in &ctx.core().modules {
        paths.push(module.path.encode_utf16().collect());
    }
    paths.into_iter().any(|units| resolve_wide(&Wide::new(units), &ctx.dll().current_dir).is_ok_and(|loaded| loaded.folded() == folded))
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
    let opening = Opening { access: Access { read: false, write: true, delete: false, attributes: true }, share: Share { read: true, write: false, delete: false }, vanishes: false };
    let key: FileKey = core.files.insert(token, folded, opening, opened.len);
    let transfer = writing(ctx, (key, token), 0, data)?;
    let Some(io) = issue(ctx, Outgoing::Storage(transfer), Some(key))? else { return Err(unsupported(API, Kernel32Case::UpdateNoSystemResources)) };
    ctx.dll_mut().updates.stages.insert(io, Stage::Write);
    Ok(Reply::Block(Pending::Whole { io, file: key, reader: Whole::Update, answer: None }))
}
