//! ハンドルを写す関数と、ハンドルの印 (kernel32 の `DuplicateHandle`・`GetHandleInformation`・`SetHandleInformation`)。
//!
//! 写したハンドルは同じものを指す (イベントの合図、ファイルの位置、mutex の持ち主を共にする) 新しい数値で、疑似ハンドルは本物の
//! ハンドルになる。元を閉じても写しは残る。DUPLICATE_CLOSE_SOURCE では、元の欄が先に空くので写しは元と同じ数値になる
//! (guest/dupself.golden)。

use sake::win::kernel32::{needs, Kernel32};
use sake::win::portable::HandleOut;
use sake::win::args::{AccessMask, Bool32, Flags};
use kome::Resource;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, FALSE, TRUE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object, ThreadRef};
use crate::affinity::ALL_ACCESS;
use crate::close::close;
use sake::win::kernel32::objects::Shared;
use sake::win::{Reply, state};

/// ハンドルを写す関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "DuplicateHandle", portable duplicate_handle),
    api!(Kernel32, "GetHandleInformation", get_handle_information),
    api!(Kernel32, "SetHandleInformation", set_handle_information),
];

/// DUPLICATE_CLOSE_SOURCE。
const CLOSE_SOURCE: u32 = 1;
/// DUPLICATE_SAME_ACCESS。
const SAME_ACCESS: u32 = 2;
/// Windows XP までの SDK の THREAD_ALL_ACCESS (mono.dll は、旗 0 でこの権利を求めて自分のスレッドの疑似ハンドルを写す)。
const OLD_THREAD_ALL_ACCESS: u32 = 0x001F_03FF;
/// HANDLE_FLAG_INHERIT。
const FLAG_INHERIT: u32 = 1;

/// DuplicateHandle の求めること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asked {
    /// 元を閉じる。
    close: bool,
    /// 元と同じ権利。
    same: bool,
}

/// 旗 `options` の求めること。
///
/// # 契約
/// - 拒む: DUPLICATE_CLOSE_SOURCE と DUPLICATE_SAME_ACCESS の他のビットは `None`
/// - 後: 二つの旗のそれぞれ @kani(duplicate_options)
const fn options_of(options: u32) -> Option<Asked> {
    if options & !(CLOSE_SOURCE | SAME_ACCESS) != 0 {
        return None;
    }
    Some(Asked { close: options & CLOSE_SOURCE != 0, same: options & SAME_ACCESS != 0 })
}

/// `object` を写すとき、求めた権利 `access` (`same` なら元と同じ) が測ってある組か。
///
/// # 契約
/// - 後: `same` か、全ての権利を持つスレッドで [`OLD_THREAD_ALL_ACCESS`] なら真 (他の権利の写しは、権利の足りない関数の答えが元と違う) @test(sake::guests dupself::the_default_host_matches_windows)
const fn full_access(object: Object, access: u32, same: bool) -> bool {
    same || matches!(object, Object::Shared(_)) || (matches!(object, Object::Thread(ThreadRef { access: ThreadRef::ALL_ACCESS, .. })) && access == OLD_THREAD_ALL_ACCESS)
}

/// 写す元 `source` の指すもの。疑似ハンドルは自分のプロセスと呼んだスレッド。
///
/// # 契約
/// - 拒む: 開いていないハンドルは `None`。呼んだスレッドの状態が無ければ `state` の失敗
/// - 後: 指すもの @test(sake::guests dupself::the_default_host_matches_windows)
fn source_object(ctx: &Ctx<'_, '_, Kernel32>, source: u32) -> Result<Option<Object>, End> {
    match source {
        CURRENT_PROCESS => Ok(Some(Object::Process(ALL_ACCESS))),
        CURRENT_THREAD => {
            Ok(Some(Object::Thread(ThreadRef { id: needs::current_thread_id(ctx)?, access: ThreadRef::ALL_ACCESS })))
        }
        _ => Ok(ctx.core().handles.get(Handle(source))),
    }
}

/// `object` を指す新しいハンドル。
///
/// # 契約
/// - 拒む: レジストリのキー・写像・プロセスの一覧の写しは `api` の `Unsupported`、ハンドルが尽きれば `Limit`
/// - 後: 同じものを指す新しいハンドルで、指すもののハンドルの数を一つ増やす。kome の資源が尽きれば `None` @test(sake::guests dupself::the_default_host_matches_windows) @test(sake::guests dupstd::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ハンドルを入れた後で数えられなければ止まる
fn another(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, object: Object) -> Result<Option<Handle>, End> {
    let plain = |ctx: &mut Ctx<'_, '_, Kernel32>| ctx.parts().1.handles.insert(object).ok_or(End::Limit(Resource::HostMemory));
    match object {
        Object::Event(event) => sake::win::kernel32::namespace::another(ctx, "DuplicateHandle", Shared::Event(event.object), event.rights),
        Object::Semaphore(semaphore) => sake::win::kernel32::namespace::another(ctx, "DuplicateHandle", Shared::Semaphore(semaphore.object), semaphore.rights),
        Object::Timer(timer) => sake::win::kernel32::namespace::another(ctx, "DuplicateHandle", Shared::Timer(timer.object), timer.rights),
        Object::Mutex(mutex) => sake::win::kernel32::namespace::another(ctx, "DuplicateHandle", Shared::Mutex(mutex.key), mutex.rights),
        Object::Thread(thread) => {
            let handle = plain(ctx)?;
            needs::count_thread_handle(ctx, thread.id).ok_or(state("写すスレッドの記録が無い"))?;
            Ok(Some(handle))
        }
        Object::File(key) => {
            let handle = plain(ctx)?;
            ctx.parts().1.files.duplicated(key);
            Ok(Some(handle))
        }
        Object::Directory(key) => {
            let handle = plain(ctx)?;
            ctx.parts().1.files.duplicated_directory(key);
            Ok(Some(handle))
        }
        Object::Pipe(end) => {
            let handle = plain(ctx)?;
            ctx.dll_mut().pipes.duplicated(end).ok_or(state("写すハンドルの指すパイプが無い"))?;
            Ok(Some(handle))
        }
        Object::Shared(shared) => {
            let handle = plain(ctx)?;
            ctx.dll_mut().objects.opened(Shared::Resource(shared.key)).map_err(state)?;
            Ok(Some(handle))
        }
        Object::Process(_) | Object::Null | Object::ConsoleOutput(_) => plain(ctx).map(Some),
        Object::Key(..) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_) | Object::Desktop | Object::Station => Err(unsupported(api, Kernel32Case::DuplicateUnmeasuredKind)),
    }
}

/// # 契約
/// - 拒む: 二つの旗の外のビット、本物のプロセスのハンドル、写す先のプロセスの無い (NULL) 写し、[`full_access`] でない権利、[`another`] の拒む種類は `Unsupported`
/// - 後: 書き先があれば初めに 0 を書く。元のプロセスが NULL か元が開いていなければ ERROR_INVALID_HANDLE で FALSE。写したハンドルに継承の印を付けて書き (書き先は NULL でもよい) TRUE。DUPLICATE_CLOSE_SOURCE は元を閉じて同じ数値で写し、写す先のプロセスが NULL なら閉じるだけ。成功は最後のエラーを変えない @test(sake::guests dupself::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 写した後で書けずに例外か止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Handle, Handle, HandleOut, AccessMask, Bool32, Flags)) -> Result<Reply, End>)]
fn duplicate_handle(ctx: &mut Ctx<'_, '_, Kernel32>, (from, source, to, target, access, inherit, options): (Handle, Handle, Handle, HandleOut, AccessMask, Bool32, Flags)) -> Result<Reply, End> {
    const API: &str = "DuplicateHandle";
    let options = options_of(options.0).ok_or(unsupported(API, Kernel32Case::UnmeasuredDuplicateOptions))?;
    for process in [from, to] {
        if process.0 != CURRENT_PROCESS && process.0 != 0 {
            return Err(unsupported(API, Kernel32Case::DuplicateOtherProcess));
        }
    }
    if target.at().get() != 0
        && let Err(reply) = ctx.write_or_raise(target.at(), &target.encoded(0))?
    {
        return Ok(reply);
    }
    if from.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, FALSE);
    }
    let Some(object) = source_object(ctx, source.0)? else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    let pseudo = source.0 == CURRENT_PROCESS || source.0 == CURRENT_THREAD;
    if to.0 == 0 {
        if !options.close || pseudo {
            return Err(unsupported(API, Kernel32Case::DuplicateOtherProcess));
        }
        close(ctx, source, object)?;
        return Ok(Reply::Return(TRUE));
    }
    if !full_access(object, access.0, options.same) {
        return Err(unsupported(API, Kernel32Case::UnmeasuredRights));
    }
    // 共有の資源の写しは、同じ権利の指定が無ければ求めた権利を持つ (guest/d3d11nthandle.golden の dup.*)。
    let mut object = object;
    if let Object::Shared(shared) = &mut object
        && !options.same
    {
        if options.close {
            return Err(unsupported(API, Kernel32Case::UnmeasuredRights));
        }
        shared.access = access.0;
    }
    let handle = if options.close && !pseudo {
        // 元を閉じた欄に写すので、元のハンドルをそのまま写しにするのと同じ。
        source
    } else {
        let Some(handle) = another(ctx, API, object)? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE) };
        handle
    };
    ctx.parts().1.handles.set_inherited(handle, inherit.0 != 0);
    if target.at().get() != 0
        && let Err(reply) = ctx.write_or_raise(target.at(), &target.encoded(handle.0))?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// 子に継ぐか `inherited` のハンドルの旗。
///
/// # 契約
/// - 後: 継ぐなら HANDLE_FLAG_INHERIT だけ、継がなければ 0 @kani(handle_information_flags)
#[flux_rs::sig(fn(bool) -> u32{v: v <= 1})]
const fn information(inherited: bool) -> u32 {
    if inherited { FLAG_INHERIT } else { 0 }
}

/// # 契約
/// - 拒む: 疑似ハンドルと開いていないハンドルは測っていないので `Unsupported`
/// - 後: 継承の印 (HANDLE_FLAG_INHERIT) を書いて TRUE (最後のエラーは変えない) @test(sake::guests dupself::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書けずに例外か止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn get_handle_information(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, out): (Handle, Va)) -> Result<Reply, End> {
    let inherited = ctx.core().handles.inherited(handle).ok_or(unsupported("GetHandleInformation", Kernel32Case::InformationOfNoHandle))?;
    if let Err(reply) = ctx.write_or_raise(out, &information(inherited).to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 疑似ハンドルと開いていないハンドル、HANDLE_FLAG_INHERIT の他の印を変える求めは測っていないので `Unsupported`
/// - 後: 印が求めに入れば、継承の印を `flags` の HANDLE_FLAG_INHERIT にして TRUE (最後のエラーは変えない) @test(sake::guests childpipe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 例外か止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Flags, Flags)) -> Result<Reply, End>)]
fn set_handle_information(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, mask, flags): (Handle, Flags, Flags)) -> Result<Reply, End> {
    const API: &str = "SetHandleInformation";
    if mask.0 & !FLAG_INHERIT != 0 {
        return Err(unsupported(API, Kernel32Case::UnmeasuredHandleMask));
    }
    ctx.core().handles.inherited(handle).ok_or(unsupported(API, Kernel32Case::InformationOfNoHandle))?;
    if mask.0 != 0 {
        ctx.parts().1.handles.set_inherited(handle, flags.0 & FLAG_INHERIT != 0);
    }
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
