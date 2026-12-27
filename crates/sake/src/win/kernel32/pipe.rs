//! パイプ (kernel32 の CreatePipe・CreateNamedPipe の端と、その ReadFile・WriteFile・FlushFileBuffers・CloseHandle)。
//!
//! 中身と待ちの規則は [`link`] にある。仕事を済ませた答えは待っているスレッドの分として覚え、スレッドが起きてから自分の
//! バッファへ書く。書いたバイトは済んだときに渡っているので、起きるまでの間に他のスレッドが読んでも混ざらない
//! (Windows 実機 guest/pipe.golden と guest/nuldevice.golden)。
//!
//! パイプの表はシステム全体に一つで、別のプロセスの端ともつながる ([`crate::win::Windows::exchange`])。名前の読み方は [`names`]、作って
//! 開くのは [`named`]、端への問い合わせと頼みは [`control`] にある。

pub use sake_kernel32_core::sync::EndKey;
pub use sake_kernel32_core::pipe::rights::Rights;

use kome::{ProcessId, ProcessPhase, SignalOp, ThreadId};

use crate::end::End;
use crate::host::{FoldedPath, Written};
use crate::win::env::Env;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::state;

pub use sake_kernel32_core::pipe::table::types::{After, Asked, Asker, Family, Lamp, LinkKey, Open, Outs};
pub use sake_kernel32_core::pipe::table::{Asking, short};

/// システムに一つのパイプの表。名前は畳んだホストのパス。
pub type Pipes = table::Pipes<FoldedPath>;
/// 表の中の一つのつながり。
pub type Pipe = table::types::Pipe<FoldedPath>;

pub mod later;
pub mod named;
pub mod waits;
use self::later::{Signal as _, Apply as _};
use sake_kernel32_core::pipe::table;
pub use sake_kernel32_core::pipe::codes::NO_DATA;
pub use sake_kernel32_core::pipe::link::{Built, Done, Link, Mode, Side, Stage, Ticket, Work};

/// ERROR_MORE_DATA: メッセージに読み残しがある。
pub const MORE_DATA: WinError = WinError::code::<234>();

/// つながり `key` の呼び出しを進め、済んだものの答えを覚えて待っているスレッドを起こす。`me` は今呼んでいる (待っていない) スレッド。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 進められる呼び出しを全て済ませ、`me` の他のスレッドを済んだ順に起こす。終わったプロセスのスレッドは起こさない。サーバーが切ればクライアントの端は外れ、両方の端が無くなればつながりを忘れる @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
pub fn advance(dll: &mut Kernel32, env: &mut Env<'_>, key: LinkKey, (current, me): (ProcessId, Option<ThreadId>)) -> Result<(), End> {
    let Some(pipe) = dll.pipes.links.get_mut(&key) else { return Ok(()) };
    for (ticket, done) in pipe.link.settle() {
        let Some(asker) = dll.pipes.askers.remove(&ticket) else { continue };
        if let Some(request) = asker.later {
            later::finished(dll, env, (current, asker.process), &request, done)?;
            continue;
        }
        if env.kernel.process_phase(asker.process) != Ok(ProcessPhase::Alive) {
            continue;
        }
        if let Some(after) = asker.after {
            after.apply(env, &done)?;
        }
        dll.pipes.done.insert(asker.thread, done);
        if Some(asker.thread) != me {
            let signal = asker.signal.ok_or(state("待っているスレッドを起こす合図が無い"))?;
            env.kernel.signal(asker.process, signal, SignalOp::Set(1))?;
        }
    }
    let pipes = &mut dll.pipes;
    let Some(pipe) = pipes.links.get_mut(&key) else { return Ok(()) };
    match pipe.link.stage() {
        Stage::Listening | Stage::Disconnected => {
            pipe.client = None;
            pipe.caller = None;
        }
        Stage::Connected | Stage::Closing => {}
    }
    let name = if pipes.waiters.is_empty() { None } else { pipe.name.clone() };
    if !pipe.served && pipe.client.is_none() {
        pipes.links.remove(&key);
    }
    match name {
        Some(name) => waits::stir(dll, env, &name),
        None => Ok(()),
    }
}

/// 後から書く標準入力へ `bytes` を書き、待つ読みを起こす。読む端が全て閉じたか、書く側を閉じた後なら
/// [`Written::Unread`]。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 読む端があれば、書いた順に読まれる @test(a_session_reads_input_as_it_is_fed)
pub(in crate::win) fn feed_input(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>, bytes: &[u8]) -> Result<Written, End> {
    let Some(key) = dll.pipes.input else { return Ok(Written::Unread) };
    let Some(pipe) = dll.pipes.links.get_mut(&key) else { return Ok(Written::Unread) };
    pipe.link.feed(bytes);
    advance(dll, env, key, (current, None))?;
    Ok(Written::All)
}

/// 後から書く標準入力の書く側を閉じる。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: ゲストは残りを読むと ERROR_BROKEN_PIPE。もう一度呼んでも何もしない @test(a_session_reads_input_as_it_is_fed)
pub(in crate::win) fn close_input(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>) -> Result<(), End> {
    let Some(key) = dll.pipes.input.take() else { return Ok(()) };
    let Some(pipe) = dll.pipes.links.get_mut(&key) else { return Ok(()) };
    pipe.link.close(Side::Client);
    advance(dll, env, key, (current, None))
}

/// スレッド `thread` が終わった。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: `thread` の呼び出しも答えも残らず、その呼び出しの後ろに並んでいた呼び出しを進める @test(sake::guests pipe::the_default_host_matches_windows)
pub(in crate::win) fn thread_exited(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
    for (end, process) in dll.pipes.requested(thread) {
        later::cancel(dll, env, end, (current, process), later::Which::Thread(thread))?;
    }
    for key in dll.pipes.forget(thread) {
        advance(dll, env, key, (current, None))?;
    }
    Ok(())
}

/// パイプの端のハンドルを閉じる。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 最後のハンドルなら端を閉じ、相手の端で待つ呼び出しを済ませ、両方の端が無くなればつながりを忘れる @test(sake::guests pipe::the_default_host_matches_windows) @test(sake::guests npstate::the_default_host_matches_windows)
pub fn close(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>, end: EndKey) -> Result<(), End> {
    let (key, lamp) = dll.pipes.closed(end)?;
    if let Some(key) = key {
        advance(dll, env, key, (current, None))?;
    }
    match lamp {
        Some(lamp) => lamp.release(env),
        None => Ok(()),
    }
}

