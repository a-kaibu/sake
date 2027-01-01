//! DuplicateHandle: 同じものを指すハンドルを作る。
//!
//! 写したハンドルは同じものを指す (イベントの合図、ファイルの位置、mutex の持ち主を共にする) 新しい数値で、疑似ハンドルは本物の
//! ハンドルになる。元を閉じても写しは残る。DUPLICATE_CLOSE_SOURCE では、元の欄が先に空くので写しは元と同じ数値になる
//! (guest/dupself.golden)。

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::handles::{Object, ThreadRef};
use sake_kernel32_core::thread::calls::ALL_ACCESS;
use sake_winapi::args::{AccessMask, Bool32, Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use crate::releasing::{CURRENT_PROCESS, CURRENT_THREAD, Releasing, close};

/// DUPLICATE_CLOSE_SOURCE。
const CLOSE_SOURCE: u32 = 1;
/// DUPLICATE_SAME_ACCESS。
const SAME_ACCESS: u32 = 2;
/// Windows XP までの SDK の THREAD_ALL_ACCESS (mono.dll は、旗 0 でこの権利を求めて自分のスレッドの疑似ハンドルを写す)。
const OLD_THREAD_ALL_ACCESS: u32 = 0x001F_03FF;

/// ハンドルを写す処理の触る所。
pub trait Duplicating: Releasing {
    /// 呼んだスレッドの番号。
    ///
    /// # Errors
    ///
    /// 呼んだスレッドの状態が無い。
    fn current_thread(&self) -> Result<u32, Halt>;

    /// `object` を指す新しいハンドルを作り、指すもののハンドルの数を一つ増やす。kome の資源が尽きれば `None`。
    ///
    /// # Errors
    ///
    /// ハンドルが尽きることと、数えられないもの。
    fn another(&mut self, object: Object) -> Result<Option<Handle>, Halt>;
}

/// `DuplicateHandle` の引数。
pub type DuplicateArgs = (Handle, Handle, Handle, HandleOut, AccessMask, Bool32, Flags);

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

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 写す元 `source` の指すもの。疑似ハンドルは自分のプロセスと呼んだスレッド。
fn source_object(state: &mut dyn Duplicating, source: u32) -> Result<Option<Object>, Halt> {
    match source {
        CURRENT_PROCESS => Ok(Some(Object::Process(ALL_ACCESS))),
        CURRENT_THREAD => Ok(Some(Object::Thread(ThreadRef { id: state.current_thread()?, access: ThreadRef::ALL_ACCESS }))),
        _ => Ok(state.handles().get(Handle(source))),
    }
}

/// `object` の写しを作る。写し方を測っていない種類は止める。
fn copied(state: &mut dyn Duplicating, object: Object) -> Result<Option<Handle>, Halt> {
    match object {
        Object::Key(..)
        | Object::ChildProcess(_)
        | Object::ChildThread(_)
        | Object::Token(..)
        | Object::Socket(_)
        | Object::Section(..)
        | Object::Snapshot(_)
        | Object::Change(_)
        | Object::Port(_)
        | Object::Desktop
        | Object::Station => Err(refused(Kernel32Case::DuplicateUnmeasuredKind)),
        Object::Null
        | Object::ConsoleOutput(_)
        | Object::Process(_)
        | Object::Thread(_)
        | Object::Event(_)
        | Object::Semaphore(_)
        | Object::Mutex(_)
        | Object::Timer(_)
        | Object::File(_)
        | Object::Directory(_)
        | Object::Pipe(_)
        | Object::Shared(_) => state.another(object),
    }
}

/// `DuplicateHandle(元のプロセス, 元, 先のプロセス, 書き先, 権利, 継承, 旗)`。
///
/// 書き先があれば初めに 0 を書く。
/// 元のプロセスが NULL か元が開いていなければ ERROR_INVALID_HANDLE で FALSE。写したハンドルに継承の印を付けて書き
/// (書き先は NULL でもよい) TRUE。DUPLICATE_CLOSE_SOURCE は元を閉じて同じ数値で写し、写す先のプロセスが NULL なら
/// 閉じるだけ。成功は最後のエラーを変えない。
///
/// # Errors
///
/// 二つの旗の外のビット、本物のプロセスのハンドル、写す先のプロセスの無い (NULL) 写し、測っていない権利と種類は止まる。
/// 書き先に書けなければ [`Halt::Fault`]。
pub fn duplicate_handle(state: &mut dyn Duplicating, (from, source, to, target, access, inherit, options): DuplicateArgs) -> Result<Answer, Halt> {
    let options = options_of(options.0).ok_or(refused(Kernel32Case::UnmeasuredDuplicateOptions))?;
    if [from, to].iter().any(|process| process.0 != CURRENT_PROCESS && process.0 != 0) {
        return Err(refused(Kernel32Case::DuplicateOtherProcess));
    }
    if target.at().get() != 0 {
        state.write(target.at(), &target.encoded(0))?;
    }
    let invalid = Answer::fail(WinError::INVALID_HANDLE, 0);
    if from.0 == 0 {
        return Ok(invalid);
    }
    let Some(object) = source_object(state, source.0)? else { return Ok(invalid) };
    let pseudo = source.0 == CURRENT_PROCESS || source.0 == CURRENT_THREAD;
    if to.0 == 0 {
        if !options.close || pseudo {
            return Err(refused(Kernel32Case::DuplicateOtherProcess));
        }
        close(state, source, object)?;
        return Ok(Answer::new(1));
    }
    if !full_access(object, access.0, options.same) {
        return Err(refused(Kernel32Case::UnmeasuredRights));
    }
    // 共有の資源の写しは、同じ権利の指定が無ければ求めた権利を持つ (guest/d3d11nthandle.golden の dup.*)。
    let mut object = object;
    if let Object::Shared(shared) = &mut object
        && !options.same
    {
        if options.close {
            return Err(refused(Kernel32Case::UnmeasuredRights));
        }
        shared.access = access.0;
    }
    let handle = if options.close && !pseudo {
        // 元を閉じた欄に写すので、元のハンドルをそのまま写しにするのと同じ。
        source
    } else {
        let Some(handle) = copied(state, object)? else { return Ok(Answer::fail(WinError::NO_SYSTEM_RESOURCES, 0)) };
        handle
    };
    state.handles().set_inherited(handle, inherit.0 != 0);
    if target.at().get() != 0 {
        state.write(target.at(), &target.encoded(handle.0))?;
    }
    Ok(Answer::new(1))
}
