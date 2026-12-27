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

use kome::{ObjectId, ProcessId, ProcessPhase, SignalOp, ThreadId};
use sake_kernel32_core::pipe::flow::{self, Reach, World};
use sake_kernel32_core::pipe::table;
use sake_winapi::guest::Memory as _;
use sake_winapi::step::Halt;

use crate::end::End;
use crate::guest::Va;
use crate::host::{FoldedPath, Written};
use crate::win::env::Env;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::ports::{self, Packet, PortKey};
use crate::win::kernel32::vm::ended;

pub use sake_kernel32_core::pipe::table::types::{After, Asked, Asker, Family, Lamp, LinkKey, Open, Outs};
pub use sake_kernel32_core::pipe::table::{Asking, short};

/// システムに一つのパイプの表。名前は畳んだホストのパス。
pub type Pipes = table::Pipes<FoldedPath>;
/// 表の中の一つのつながり。
pub type Pipe = table::types::Pipe<FoldedPath>;

pub mod calls;
pub mod later;
pub mod named;
pub mod waits;
pub use sake_kernel32_core::pipe::codes::NO_DATA;
pub use sake_kernel32_core::pipe::link::{Built, Done, Link, Mode, Side, Stage, Ticket, Work};

/// ERROR_MORE_DATA: メッセージに読み残しがある。
pub const MORE_DATA: WinError = WinError::code::<234>();

/// 呼び出しを進める所が触る、この実行の表と kome とゲストのメモリ。
struct Host<'a, 'e> {
    dll: &'a mut Kernel32,
    env: &'a mut Env<'e>,
}

impl Reach for Env<'_> {
    fn alive(&mut self, process: ProcessId) -> bool {
        self.kernel.process_phase(process) == Ok(ProcessPhase::Alive)
    }

    fn signal(&mut self, process: ProcessId, object: ObjectId, value: u64) -> Result<(), Halt> {
        self.kernel.signal(process, object, SignalOp::Set(value))?;
        Ok(())
    }

    fn release(&mut self, process: ProcessId, object: ObjectId) -> Result<(), Halt> {
        self.kernel.release_object(process, object)?;
        Ok(())
    }

    fn write(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.store(process, at, bytes)
    }
}

impl Reach for Host<'_, '_> {
    fn alive(&mut self, process: ProcessId) -> bool {
        self.env.alive(process)
    }

    fn signal(&mut self, process: ProcessId, object: ObjectId, value: u64) -> Result<(), Halt> {
        Reach::signal(self.env, process, object, value)
    }

    fn release(&mut self, process: ProcessId, object: ObjectId) -> Result<(), Halt> {
        Reach::release(self.env, process, object)
    }

    fn write(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        Reach::write(self.env, process, at, bytes)
    }
}

impl World for Host<'_, '_> {
    type Name = FoldedPath;

    fn pipes(&mut self) -> &mut Pipes {
        &mut self.dll.pipes
    }

    fn post(&mut self, process: ProcessId, port: PortKey, packet: Packet) -> Result<(), Halt> {
        ports::post_to(self.dll, process, self.env, port, packet)
    }
}

/// パイプを進める所の失敗を、実行の終わり方にする。拒むのは失われた OVERLAPPED だけ。
pub(super) const fn ending(halt: Halt) -> End {
    ended("GetOverlappedResult", halt)
}

/// [`flow::advance`]。
///
/// # Errors
///
/// 知らせられなければ `End`。
pub fn advance(dll: &mut Kernel32, env: &mut Env<'_>, key: LinkKey, who: (ProcessId, Option<ThreadId>)) -> Result<(), End> {
    flow::advance(&mut Host { dll, env }, key, who).map_err(ending)
}

/// 標準入力のパイプに足す。
pub(in crate::win) fn feed_input(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>, bytes: &[u8]) -> Result<Written, End> {
    let fed = flow::feed_input(&mut Host { dll, env }, current, bytes).map_err(ending)?;
    Ok(if fed { Written::All } else { Written::Unread })
}

/// 標準入力の書く側を閉じる。
pub(in crate::win) fn close_input(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>) -> Result<(), End> {
    flow::close_input(&mut Host { dll, env }, current).map_err(ending)
}

/// 終わったスレッドの頼んだものを取り消す。
pub(in crate::win) fn thread_exited(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>, thread: ThreadId) -> Result<(), End> {
    flow::thread_exited(&mut Host { dll, env }, current, thread).map_err(ending)
}

/// 端のハンドルを一つ閉じる。
///
/// # Errors
///
/// 端が無いか、知らせられなければ `End`。
pub fn close(dll: &mut Kernel32, current: ProcessId, env: &mut Env<'_>, end: EndKey) -> Result<(), End> {
    flow::close(&mut Host { dll, env }, current, end).map_err(ending)
}

