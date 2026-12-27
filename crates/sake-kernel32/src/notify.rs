//! ディレクトリの変化の通知 (kernel32 の `FindFirstChangeNotificationA`・`FindNextChangeNotification`・
//! `FindCloseChangeNotification`) と、記憶域を変える API の起こす変化。
//!
//! どの操作がどの種類の変化を何回起こすかは Windows 実機 (guest/chgkinds.golden) で測った。記憶域の名前か中身を変える
//! handler は、変えた後で [`created`]・[`removed`]・[`renamed`]・[`copied`]・[`written`]・[`changed`] のどれかを呼ぶ
//!。見張る表と、合図の後の変化の溜め方は [`crate::svc::watches`]。

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::thread::frames::Clear;
use sake::end::{End, or_limit};
use sake::host::{Create, FoldedPath, HostPath, OpenHow, StorageError};
use sake::svc::watches::{Kinds, Asked, Raised};
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::kernel32::look::Kind;
use sake::win::{Core, Env, Reply, state};
use sake::win::kernel32::notify::{ChangeWatch, changed, created};
use sake::guest::Va;
use sake::win::args::{Bool32, Flags};
use kome::{SignalMode, SignalOp, SignalSpec};
use sake::win::api::{Api, FALSE, TRUE, api, pseudo, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::error::{INVALID_HANDLE_VALUE, WinError};
use sake::win::handles::{Handle, Object};
use crate::folders::{Chars, Named, read_path_ending};
use crate::look::kind_of;

/// 変化の通知の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "FindFirstChangeNotificationA", find_first_change_notification_a),
    api!(Kernel32, "FindFirstChangeNotificationW", find_first_change_notification_w),
    api!(Kernel32, "FindNextChangeNotification", find_next_change_notification),
    api!(Kernel32, "FindCloseChangeNotification", find_close_change_notification),
];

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
const fn filter_of(bits: u32) -> Filter {
    match Kinds::of_filter(Clear { flags: bits, mask: UNMEASURED }.apply()) {
        Some(kinds) if bits & UNMEASURED == 0 => Filter::Kinds(kinds),
        Some(_) => Filter::Unmeasured,
        None if bits != 0 && Clear { flags: bits, mask: UNMEASURED }.apply() == 0 => Filter::Unmeasured,
        None => Filter::Invalid,
    }
}

/// `FindFirstChangeNotificationA(ディレクトリ, 下も見るか, フィルタ)`。
///
/// # 契約
/// - 拒む: `find_first_change_notification` の拒むもの
/// - 後: `find_first_change_notification` の答え (名前は ANSI) @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `find_first_change_notification` の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32, Flags)) -> Result<Reply, End>)]
fn find_first_change_notification_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Bool32, Flags)) -> Result<Reply, End> {
    find_first_change_notification(ctx, "FindFirstChangeNotificationA", Chars::Ansi, args)
}

/// `FindFirstChangeNotificationW(ディレクトリ, 下も見るか, フィルタ)`。
///
/// # 契約
/// - 拒む: `find_first_change_notification` の拒むもの
/// - 後: `find_first_change_notification` の答え (名前は UTF-16) @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — `find_first_change_notification` の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32, Flags)) -> Result<Reply, End>)]
fn find_first_change_notification_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Bool32, Flags)) -> Result<Reply, End> {
    find_first_change_notification(ctx, "FindFirstChangeNotificationW", Chars::Wide, args)
}

/// A 版か W 版の FindFirstChangeNotification。
///
/// # 契約
/// - 拒む: `read_path_ending` の拒む名前、途中の無い道筋、触れた時刻・作った時刻・セキュリティの変化を含むフィルタ (Windows で測っていないか、実行のたびに変わる) は `Unsupported`。ハンドルが尽きれば (合図と通知を放してから) `Limit`
/// - 後: 在るディレクトリなら合図の無い通知を作ってハンドルを返す (最後のエラーは変えない)。フィルタが空か知らないビットを含めば ERROR_INVALID_PARAMETER、無い名前は ERROR_FILE_NOT_FOUND、ファイルは ERROR_DIRECTORY、kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES で INVALID_HANDLE_VALUE @test(sake::guests chgnotif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を作った後で止まれば、放してから止まる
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
    let watch = ChangeWatch { key: needs::watches_mut(ctx).insert(path.folded(), subtree.0 != 0, filter, Raised { owner: process, signal }), signal };
    let Some(handle) = ctx.parts().1.handles.insert(Object::Change(watch)) else {
        release(ctx, watch)?;
        return Err(End::Limit(kome::Resource::HostMemory));
    };
    Ok(Reply::Return(handle.0))
}

/// ハンドル `handle` の通知 (無いハンドルは None)。
///
/// # 契約
/// - 拒む: INVALID_HANDLE_VALUE でない疑似ハンドルか、通知でないハンドル (Windows で測っていない) なら `Unsupported`
/// - 後: 通知のハンドルならその通知、INVALID_HANDLE_VALUE と閉じたハンドルは None @test(sake::guests chgnotif::the_default_host_matches_windows)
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
fn find_next_change_notification(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    let Some(watch) = watch_of(ctx, "FindNextChangeNotification", handle.0)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    let asked = needs::watches_mut(ctx).ask(watch.key).ok_or(state("ハンドルのある通知が表に無い"))?;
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

/// ファイル `to` へ `len` バイトを写した。`before` は在った先の長さ (無かったなら `None`)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 作ったか空にした変化、長さが 0 でなければ書いた変化、書いた時刻を元に合わせた変化を順に伝える (guest/chgkinds.golden の copy・copy.*) @test(sake::guests chgkinds::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Core, &mut Env, &FoldedPath, Option<u64>, u64) -> Result<(), End>)]
pub fn copied(core: &mut Core, env: &mut Env<'_>, to: &FoldedPath, before: Option<u64>, len: u64) -> Result<(), End> {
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
#[must_use]
pub const fn emptied(before: u64) -> Kinds {
    Kinds::ATTRIBUTES.with(Kinds::LAST_WRITE).with(Kinds::SIZE.when(before > 0))
}

/// 変化を伝えるために、変える前の `path` のファイルの長さを調べる (通知が一つも無ければ調べない)。
///
/// # 契約
/// - 拒む: 無い・途中が無い・ディレクトリ以外の記憶域の失敗なら `End`
/// - 後: 通知があり、`path` にファイルがあればその長さ。他は `None` @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &HostPath) -> Result<Option<u64>, End>)]
pub fn length_before(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> Result<Option<u64>, End> {
    if needs::watches(ctx).is_empty() {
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

/// 通知 `watch` を表から消し、合図を放す。CloseHandle と FindCloseChangeNotification、作る途中で止まるときに使う。
///
/// # 契約
/// - 前: `watch` のハンドルは表に無い (消した後か、入れる前) @caller
/// - 拒む: kome の失敗なら `End`
/// - 後: 通知は表に無く、合図の保持が一つ減る @test(sake::guests chgnotif::the_default_host_matches_windows)
pub fn release(ctx: &mut Ctx<'_, '_, Kernel32>, watch: ChangeWatch) -> Result<(), End> {
    let process = ctx.process();
    needs::watches_mut(ctx).remove(watch.key);
    ctx.env().kernel.release_object(process, watch.signal)?;
    Ok(())
}
