//! ディレクトリの変化の通知 (kernel32 の `FindFirstChangeNotificationA`・`FindNextChangeNotification`・
//! `FindCloseChangeNotification`) と、記憶域を変える API の起こす変化。
//!
//! どの操作がどの種類の変化を何回起こすかは Windows 実機 (guest/chgkinds.golden) で測った。記憶域の名前か中身を変える
//! handler は、変えた後で [`created`]・[`removed`]・[`renamed`]・[`copied`]・[`written`]・[`changed`] のどれかを呼ぶ
//!。見張る表と、合図の後の変化の溜め方は [`crate::svc::watches`]。

use sake_save::Save;
use crate::guest::Va;
use crate::win::args::{Bool32, Flags};
use kome::{ObjectId, SignalMode, SignalOp, SignalSpec};

use crate::end::{End, or_limit};
use crate::host::{Create, FoldedPath, HostPath, OpenHow, StorageError};
use crate::svc::files::Written;
use crate::svc::watches::{Asked, Kinds, Raised, WatchKey};
use crate::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::{INVALID_HANDLE_VALUE, WinError};
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::folders::{Chars, Named, read_path_ending};
use crate::win::kernel32::look::{Kind, kind_of};
use crate::win::{Core, Env, Reply, state};

/// 変化の通知の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "FindFirstChangeNotificationA", find_first_change_notification_a),
    api!(Kernel32, "FindFirstChangeNotificationW", find_first_change_notification_w),
    api!(Kernel32, "FindNextChangeNotification", find_next_change_notification),
    api!(Kernel32, "FindCloseChangeNotification", find_close_change_notification),
];

/// 変化の通知のハンドルが指すもの。名前を持てないので、ハンドルはいつも一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ChangeWatch {
    #[save(1)]
    key: WatchKey,
    /// 待つ合図 (このハンドルの分を保持している)。
    #[save(2)]
    pub(in crate::win) signal: ObjectId,
}

/// 通知のフィルタの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filter {
    /// 測った種類の組。
    Kinds(Kinds),
    /// 空か、知らないビット (ERROR_INVALID_PARAMETER)。
    Invalid,
    /// 触れた時刻・作った時刻・セキュリティの変化を含む組 (同じ操作でも実行のたびに変わるか、測っていない)。
    Unmeasured,
}

/// 触れた時刻 (0x20)・作った時刻 (0x40)・セキュリティ (0x100) の変化。
const UNMEASURED: u32 = 0x160;

/// FindFirstChangeNotificationA のフィルタを読む。
///
/// # 契約
/// - 後: 空か、FILE_NOTIFY_CHANGE_* でないビットがあれば `Invalid`、[`UNMEASURED`] があれば `Unmeasured`、他はその種類の組 @kani(change_filter) @test(sake::guests chgnotif::the_default_host_matches_windows)
///
/// 篩型で絞らない: フィルタはどの値でも (範囲で分けるだけ)
const fn filter_of(bits: u32) -> Filter {
    match Kinds::of_filter(bits & !UNMEASURED) {
        Some(kinds) if bits & UNMEASURED == 0 => Filter::Kinds(kinds),
        Some(_) => Filter::Unmeasured,
        None if bits != 0 && bits & !UNMEASURED == 0 => Filter::Unmeasured,
        None => Filter::Invalid,
    }
}

/// 通知の合図 `signals` を、それぞれを作ったプロセスの保持で全部立てる。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 全ての合図の数が 1 @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 途中まで立てて止まる
fn raise(env: &mut Env<'_>, signals: Vec<Raised>) -> Result<(), End> {
    for Raised { owner, signal } in signals {
        env.kernel.signal(owner, signal, SignalOp::Set(1))?;
    }
    Ok(())
}

/// 道筋 `path` に種類 `kinds` の変化が一つ起きたことを、見張る通知へ伝える。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 変化を待つ通知が合図される。`kinds` が空なら何もしない @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 変える: core, env
/// - 失敗: 変えうる core, env — 合図を立てる途中で止まる
pub(in crate::win) fn changed(core: &mut Core, env: &mut Env<'_>, path: &FoldedPath, kinds: Kinds) -> Result<(), End> {
    let signals = core.watches.note(path, kinds);
    raise(env, signals)
}

/// ディレクトリの中に名前 `path` が増えた (種類 `name` に、同時に変わったもの `also` を足す)。増えたディレクトリ自身の
/// 書いた時刻も変わる (guest/chgkinds.golden の sub.create・sub.mkdir・move.down。減ったときは伝わらない: sub.delete)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: `path` へ `name` と `also`、その上のディレクトリへ LAST_WRITE の変化を一つずつ伝える @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 変える: core, env
/// - 失敗: 変えうる core, env — 合図を立てる途中で止まる
pub(in crate::win) fn created(core: &mut Core, env: &mut Env<'_>, path: &FoldedPath, name: Kinds, also: Kinds) -> Result<(), End> {
    changed(core, env, path, name.with(also))?;
    match path.parent() {
        Some(parent) if !core.watches.is_empty() => changed(core, env, &parent, Kinds::LAST_WRITE),
        Some(_) | None => Ok(()),
    }
}

/// 名前 `path` (種類 `kind`) が消えた。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 名前の変化を一つ伝える。ディレクトリなら、それを見張る通知は全て合図され、消えたものになる @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 変える: core, env
/// - 失敗: 変えうる core, env — 合図を立てる途中で止まる
pub(in crate::win) fn removed(core: &mut Core, env: &mut Env<'_>, path: &FoldedPath, kind: Kind) -> Result<(), End> {
    changed(core, env, path, name_kind(kind))?;
    if kind == Kind::Directory {
        let signals = core.watches.vanished(path);
        raise(env, signals)?;
    }
    Ok(())
}

/// 種類 `kind` のものの名前の変化。
///
/// # 契約
/// - 後: ファイルなら FILE_NAME、ディレクトリなら DIR_NAME @kani(change_filter)
pub(in crate::win) const fn name_kind(kind: Kind) -> Kinds {
    match kind {
        Kind::File => Kinds::FILE_NAME,
        Kind::Directory => Kinds::DIR_NAME,
    }
}

/// 名前 `from` (種類 `kind`) を `to` へ移した。`replaced` は置き換えたファイルがあったか、`archived` は ARCHIVE が新しく付いたか。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 置き換えたなら先の名前が消えた変化、続けて同じディレクトリの中なら名前の変化を一つ、違うディレクトリなら元から消えた変化と先に増えた変化を伝え、見張るディレクトリの道筋を付け替える (guest/chgkinds.golden の move・move.*・mvdir・own.move) @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 変える: core, env
/// - 失敗: 変えうる core, env — 合図を立てる途中で止まる
/// - 順序: 変化を伝えてから道筋を付け替える
pub(in crate::win) fn renamed(core: &mut Core, env: &mut Env<'_>, (from, to): (&FoldedPath, &FoldedPath), kind: Kind, replaced: bool, archived: bool) -> Result<(), End> {
    let name = name_kind(kind);
    let also = Kinds::ATTRIBUTES.when(archived);
    if replaced {
        changed(core, env, to, Kinds::FILE_NAME)?;
    }
    if from.parent() == to.parent() {
        changed(core, env, to, name.with(also))?;
    } else {
        changed(core, env, from, name)?;
        created(core, env, to, name, also)?;
    }
    core.watches.renamed(from, to);
    Ok(())
}

/// ファイル `to` へ `len` バイトを写した。`before` は在った先の長さ (無かったなら `None`)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 作ったか空にした変化、長さが 0 でなければ書いた変化、書いた時刻を元に合わせた変化を順に伝える (guest/chgkinds.golden の copy・copy.*) @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 変える: core, env
/// - 失敗: 変えうる core, env — 合図を立てる途中で止まる
///
/// 篩型で絞らない: 長さはどの値でも (0 と比べるだけ)
#[flux_rs::spec(fn(&mut Core, &mut Env, &FoldedPath, Option<u64>, u64) -> Result<(), End>)]
pub(in crate::win) fn copied(core: &mut Core, env: &mut Env<'_>, to: &FoldedPath, before: Option<u64>, len: u64) -> Result<(), End> {
    match before {
        None => created(core, env, to, Kinds::FILE_NAME, Kinds::NONE)?,
        Some(before) => changed(core, env, to, emptied(before))?,
    }
    changed(core, env, to, Kinds::SIZE.with(Kinds::LAST_WRITE).when(len > 0))?;
    changed(core, env, to, Kinds::LAST_WRITE)
}

/// 長さ `before` の在るファイルを CREATE_ALWAYS で置き換えた変化。
///
/// # 契約
/// - 後: 属性と書いた時刻、`before` が 0 でなければ大きさも (guest/chgkinds.golden の truncate・truncate.empty) @kani(replaced_file_kinds)
///
/// 篩型で絞らない: 長さはどの値でも (0 と比べるだけ)
pub(in crate::win) const fn emptied(before: u64) -> Kinds {
    Kinds::ATTRIBUTES.with(Kinds::LAST_WRITE).with(Kinds::SIZE.when(before > 0))
}

/// 書いたファイルを閉じたか、長さを変えた (`written` が `None` なら変わっていない)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書いた時刻と、変わっていれば大きさと属性の変化を一つ伝える (guest/chgkinds.golden の close.written・rewrite・set_end・fill.again) @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 変える: core, env
/// - 失敗: 変えうる core, env — 合図を立てる途中で止まる
pub(in crate::win) fn written(core: &mut Core, env: &mut Env<'_>, written: Option<Written>) -> Result<(), End> {
    match written {
        Some(written) => changed(core, env, &written.path, Kinds::LAST_WRITE.with(Kinds::SIZE.when(written.sized)).with(Kinds::ATTRIBUTES.when(written.archived))),
        None => Ok(()),
    }
}

/// 伝わる変化を測っていない変更を、見張る通知が一つでもあれば拒む。
///
/// # 契約
/// - 拒む: 開いている通知があれば `case` の `Unsupported`
/// - 後: 通知が一つも無い (伝える相手がいない) @test(sake::guests filelock::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前と場合はどの値でも (返すだけ)
pub(in crate::win) fn refuse_watched(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, case: Kernel32Case) -> Result<(), End> {
    if ctx.core().watches.is_empty() { Ok(()) } else { Err(unsupported(api, case)) }
}

/// 変化を伝えるために、変える前の `path` のファイルの長さを調べる (通知が一つも無ければ調べない)。
///
/// # 契約
/// - 拒む: 無い・途中が無い・ディレクトリ以外の記憶域の失敗なら `End`
/// - 後: 通知があり、`path` にファイルがあればその長さ。他は `None` @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
///
/// 篩型で絞らない: 長さはどの値でも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &HostPath) -> Result<Option<u64>, End>)]
pub(in crate::win) fn length_before(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> Result<Option<u64>, End> {
    if ctx.core().watches.is_empty() {
        return Ok(None);
    }
    match ctx.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Ok(opened) => {
            ctx.env().host.close(opened.file);
            Ok(Some(opened.len))
        }
        Err(StorageError::NotFound | StorageError::PathNotFound | StorageError::IsDirectory) => Ok(None),
        Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => Err(End::Host(error)),
    }
}

/// `FindFirstChangeNotificationA(ディレクトリ, 下も見るか, フィルタ)`。
///
/// # 契約
/// - 拒む: `find_first_change_notification` の拒むもの
/// - 後: `find_first_change_notification` の答え (名前は ANSI) @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `find_first_change_notification` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32, Flags)) -> Result<Reply, End>)]
fn find_first_change_notification_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Bool32, Flags)) -> Result<Reply, End> {
    find_first_change_notification(ctx, "FindFirstChangeNotificationA", Chars::Ansi, args)
}

/// `FindFirstChangeNotificationW(ディレクトリ, 下も見るか, フィルタ)`。
///
/// # 契約
/// - 拒む: `find_first_change_notification` の拒むもの
/// - 後: `find_first_change_notification` の答え (名前は UTF-16) @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `find_first_change_notification` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32, Flags)) -> Result<Reply, End>)]
fn find_first_change_notification_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Bool32, Flags)) -> Result<Reply, End> {
    find_first_change_notification(ctx, "FindFirstChangeNotificationW", Chars::Wide, args)
}

/// A 版か W 版の FindFirstChangeNotification。
///
/// # 契約
/// - 拒む: `read_path_ending` の拒む名前、途中の無い道筋、触れた時刻・作った時刻・セキュリティの変化を含むフィルタ (Windows で測っていないか、実行のたびに変わる) は `Unsupported`。ハンドルが尽きれば (合図と通知を放してから) `Limit`
/// - 後: 在るディレクトリなら合図の無い通知を作ってハンドルを返す (最後のエラーは変えない)。フィルタが空か知らないビットを含めば ERROR_INVALID_PARAMETER、無い名前は ERROR_FILE_NOT_FOUND、ファイルは ERROR_DIRECTORY、kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES で INVALID_HANDLE_VALUE @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後で止まれば、放してから止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Bool32, Flags)) -> Result<Reply, End>)]
fn find_first_change_notification(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, subtree, filter): (Va, Bool32, Flags)) -> Result<Reply, End> {
    let (path, ending) = match read_path_ending(ctx, api, name.get(), chars)? {
        (Named::Path(path), ending) => (path, ending),
        (Named::Fail(error), _) => return ctx.fail(error, INVALID_HANDLE_VALUE),
        (Named::Raise(reply), _) => return Ok(reply),
    };
    let filter = match filter_of(filter.0) {
        Filter::Kinds(kinds) => kinds,
        Filter::Invalid => return ctx.fail(WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE),
        Filter::Unmeasured => return Err(unsupported(api, Kernel32Case::ChangeFilterUnmeasured)),
    };
    if !path.parts().is_empty() {
        match kind_of(ctx, &path, ending)? {
            Ok(Kind::Directory) => {}
            Ok(Kind::File) | Err(WinError::DIRECTORY) => return ctx.fail(WinError::DIRECTORY, INVALID_HANDLE_VALUE),
            Err(WinError::FILE_NOT_FOUND) => return ctx.fail(WinError::FILE_NOT_FOUND, INVALID_HANDLE_VALUE),
            Err(_) => return Err(unsupported(api, Kernel32Case::ChangeUnderMissingDirectory)),
        }
    }
    let process = ctx.process();
    let Ok(signal) = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)))? else {
        return ctx.fail(WinError::NO_SYSTEM_RESOURCES, INVALID_HANDLE_VALUE);
    };
    let core = ctx.parts().1;
    let watch = ChangeWatch { key: core.watches.insert(path.folded(), subtree.0 != 0, filter, Raised { owner: process, signal }), signal };
    let Some(handle) = core.handles.insert(Object::Change(watch)) else {
        release(ctx, watch)?;
        return Err(End::Limit(kome::Resource::HostMemory));
    };
    Ok(Reply::Return(handle.0))
}

/// 通知 `watch` を表から消し、合図を放す。CloseHandle と FindCloseChangeNotification、作る途中で止まるときに使う。
///
/// # 契約
/// - 前: `watch` のハンドルは表に無い (消した後か、入れる前) @caller
/// - 拒む: kome の失敗なら `End`
/// - 後: 通知は表に無く、合図の保持が一つ減る @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表から消した後で合図を放す途中で止まる
pub(in crate::win) fn release(ctx: &mut Ctx<'_, '_, Kernel32>, watch: ChangeWatch) -> Result<(), End> {
    let process = ctx.process();
    ctx.parts().1.watches.remove(watch.key);
    ctx.env().kernel.release_object(process, watch.signal)?;
    Ok(())
}

/// ハンドル `handle` の通知 (無いハンドルは None)。
///
/// # 契約
/// - 拒む: INVALID_HANDLE_VALUE でない疑似ハンドルか、通知でないハンドル (Windows で測っていない) なら `Unsupported`
/// - 後: 通知のハンドルならその通知、INVALID_HANDLE_VALUE と閉じたハンドルは None @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
fn watch_of(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: u32) -> Result<Option<ChangeWatch>, End> {
    if handle == INVALID_HANDLE_VALUE {
        return Ok(None);
    }
    pseudo(api, handle)?;
    match ctx.core().handles.get(Handle(handle)) {
        Some(Object::Change(watch)) => Ok(Some(watch)),
        None => Ok(None),
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Key(..) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Port(_) | Object::Desktop | Object::Station) => {
            Err(unsupported(api, Kernel32Case::OtherHandleAsChange))
        }
    }
}

/// `FindNextChangeNotification(通知)`。
///
/// # 契約
/// - 拒む: [`watch_of`] の拒むハンドルは `Unsupported`
/// - 後: 合図の後に溜まった変化があれば合図のまま、無ければ合図を消して TRUE (最後のエラーは変えない)。見張るディレクトリが消えていれば合図を消して ERROR_ACCESS_DENIED、INVALID_HANDLE_VALUE か閉じたハンドルは ERROR_INVALID_HANDLE で FALSE @test(sake::guests chgnotif::the_default_host_matches_windows) @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn find_next_change_notification(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    let Some(watch) = watch_of(ctx, "FindNextChangeNotification", handle.0)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    let asked = ctx.parts().1.watches.ask(watch.key).ok_or(state("ハンドルのある通知が表に無い"))?;
    if asked == Asked::Ready {
        return Ok(Reply::Return(TRUE));
    }
    let process = ctx.process();
    ctx.env().kernel.signal(process, watch.signal, SignalOp::Set(0))?;
    if asked == Asked::Gone { ctx.fail(WinError::ACCESS_DENIED, FALSE) } else { Ok(Reply::Return(TRUE)) }
}

/// `FindCloseChangeNotification(通知)`。
///
/// # 契約
/// - 拒む: [`watch_of`] の拒むハンドルは `Unsupported`
/// - 後: 通知を閉じて TRUE、INVALID_HANDLE_VALUE は何も閉じずに TRUE (どちらも最後のエラーは変えない)。閉じたハンドルは ERROR_INVALID_HANDLE で FALSE @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを消した後で合図を放す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn find_close_change_notification(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    if handle.0 == INVALID_HANDLE_VALUE {
        // 現在のプロセスの疑似ハンドルと同じ値で、CloseHandle と同じく成功する (close.invalid)。
        return Ok(Reply::Return(TRUE));
    }
    let Some(watch) = watch_of(ctx, "FindCloseChangeNotification", handle.0)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    ctx.parts().1.handles.remove(handle);
    release(ctx, watch)?;
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
