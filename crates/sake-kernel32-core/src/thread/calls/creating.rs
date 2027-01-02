//! スレッドを作る関数 (kernel32 の `CreateThread`・`CreateRemoteThread`・`CreateRemoteThreadEx`)。

#[cfg(test)]
mod tests;

use kome::{Resource, Start};
use sake_core::end::Broken;
use sake_mem::guest::PageLen;
use sake_pe::StackSizes;
use sake_winapi::args::{DataLength, Flags, Handle, Param};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{ByteSize, CodeAt, SecurityIn};
use sake_winapi::security::plain;
use sake_winapi::step::{Answer, Halt};

use super::{Roster, refused};
use crate::cases::Kernel32Case;
use crate::handles::{Object, ThreadRef};
use crate::thread::access::CURRENT_PROCESS;
use crate::thread::stack::{Asked, reservation};

/// CreateThread の CREATE_SUSPENDED。
const CREATE_SUSPENDED: u32 = 0x4;

/// 作るスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Newborn {
    /// 開始関数。
    pub start: Va,
    /// 開始関数に渡す値。
    pub parameter: Param,
    /// スタックの予約の大きさ。
    pub stack: PageLen,
    /// すぐに走るか、止めて作るか。
    pub begin: Start,
}

/// スレッドを作る関数の触る所。
pub trait Creating: Roster {
    /// 呼んだプロセスのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 実行ファイルのヘッダのスタックの大きさ。
    fn image_stack(&self) -> StackSizes;

    /// スレッドを作り、番号を返す。資源が足りなければ `None`。
    ///
    /// # Errors
    /// kome の失敗。
    fn bear(&mut self, newborn: Newborn) -> Result<Option<u32>, Halt>;
}

/// スレッドを作ってハンドルを返す。
fn started(state: &mut dyn Creating, (security, stack, start, parameter, flags, id_out): (SecurityIn, ByteSize, Va, Param, Flags, Va)) -> Result<Answer, Halt> {
    plain(state.guest(), security)?;
    let begin = if flags.0 & CREATE_SUSPENDED == 0 { Start::Ready } else { Start::Suspended };
    let stack = match reservation(state.image_stack(), Asked::of(stack.0, flags)) {
        Ok(stack) => stack,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    let Some(id) = state.bear(Newborn { start, parameter, stack, begin })? else {
        return Ok(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0));
    };
    let handle = state.insert(Object::Thread(ThreadRef { id, access: ThreadRef::ALL_ACCESS })).ok_or(Halt::Exhausted(Resource::HostMemory))?;
    state.records().open_handle(id).ok_or(Halt::Broken(Broken::State("作ったスレッドの記録が無い")))?;
    if id_out.get() != 0 {
        // ID は作成の後に呼び出し元のスレッドの中で書く。書けなければ、スレッドは動いたまま例外になる。
        state.guest().write(id_out, &id.to_le_bytes())?;
    }
    Ok(Answer::new(handle.0))
}

/// `CreateThread(属性, スタック, 開始関数, 値, 旗, ID の出力先)`。
///
/// # 契約
/// - 拒む: 測っていないセキュリティ属性は扱わない使い方。ハンドルが尽きれば資源の限り
/// - 後: スレッドを (CREATE_SUSPENDED なら止めて) 作ってハンドルを返し、求めれば ID を書く (書けなければスレッドは動いたまま access violation)。決まりの無いフラグは見ない (guest/threadflags.golden)。スタックが利用者の範囲に入らない大きさなら [`reservation`] のエラー、作れなければ ERROR_NOT_ENOUGH_MEMORY で 0 @test(a_thread_is_born_with_its_handle) @test(sake::guests threadflags::the_default_host_matches_windows) @test(sake::guests threadstack::the_default_host_matches_windows)
/// - 失敗: 変えうる 状態 — スレッドを作った後でハンドルが尽きるか ID を書けずに止まる
/// - 順序: スレッドを作ってからハンドルを作り、その後で ID を書く
///
/// # Errors
/// 上の拒むもの。
pub fn create_thread(state: &mut dyn Creating, (security, stack, start, parameter, flags, id_out): (SecurityIn, ByteSize, CodeAt, Param, Flags, Va)) -> Result<Answer, Halt> {
    started(state, (security, stack, start.at(), parameter, flags, id_out))
}

/// `CreateRemoteThread(プロセス, …CreateThread の引数)`。
///
/// # 契約
/// - 拒む: 子のプロセスのハンドルは扱わない使い方、他は [`create_thread`] の拒むもの
/// - 後: 自分のプロセスのハンドル (疑似ハンドルか OpenProcess のハンドル。権利は問わない、guest/crthread.golden) なら [`create_thread`]、他は ERROR_INVALID_HANDLE で 0 (ID は書かない) @test(a_thread_is_born_with_its_handle) @test(sake::guests crthread::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn create_remote_thread(state: &mut dyn Creating, (process, security, stack, start, parameter, flags, id_out): (Handle, Va, DataLength, Va, Param, Flags, Va)) -> Result<Answer, Halt> {
    if process != CURRENT_PROCESS {
        match state.object(process) {
            Some(Object::Process(_)) => {}
            Some(Object::ChildProcess(_)) => return Err(refused(Kernel32Case::ChildProcessSettings)),
            Some(
                Object::Null
                | Object::Pipe(_)
                | Object::ConsoleOutput(_)
                | Object::File(_)
                | Object::Event(_)
                | Object::Thread(_)
                | Object::Mutex(_)
                | Object::Change(_)
                | Object::Port(_)
                | Object::Shared(_)
                | Object::Semaphore(_)
                | Object::Timer(_)
                | Object::ChildThread(_)
                | Object::Token(..)
                | Object::Socket(_)
                | Object::Section(..)
                | Object::Snapshot(_)
                | Object::Directory(_)
                | Object::Key(..)
                | Object::Desktop
                | Object::Station,
            )
            | None => return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
        }
    }
    started(state, (SecurityIn::narrow(security), ByteSize(stack.0), start, parameter, flags, id_out))
}

/// `CreateRemoteThreadEx(プロセス, …, 旗, 属性の並び, ID の出力先)`。
///
/// # 契約
/// - 拒む: 属性の並びは扱わない使い方 (測っていない)、他は [`create_remote_thread`] の拒むもの
/// - 後: [`create_remote_thread`] の通り @test(a_thread_is_born_with_its_handle) @test(sake::guests crthread::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn create_remote_thread_ex(state: &mut dyn Creating, (process, security, stack, start, parameter, flags, attributes, id_out): (Handle, Va, DataLength, Va, Param, Flags, Va, Va)) -> Result<Answer, Halt> {
    if attributes.get() != 0 {
        return Err(refused(Kernel32Case::ThreadAttributeList));
    }
    create_remote_thread(state, (process, security, stack, start, parameter, flags, id_out))
}
