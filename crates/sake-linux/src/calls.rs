//! Linux のシステムコールの意味。番号と引数をどのレジスタで受け、答えをどこへ戻すかは [`crate::machine`]、番号の表は
//! [`numbers`] が持つ。番地と長さは 64 ビットで受け、構造体の中の `long` の幅は [`Abi`] で決まる。

pub(crate) use self::signal::smallest_stack;
use crate::thread::Living;
use sake_linux_core::userns::View;
use sake_num::{Absent, OrAbsent as _};
use sake_files::Told;
use std::ffi::CStr;

use kome::{Instant, ProcessId};
use sake_mem::guest::host_len;
use sake_core::host::{Clock, Console, Control};
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_process::space::page_down;

use sake_files::Watch;
use sake_linux_core::remap::{Asked, Stretch};
use sake_linux_core::robust;
use sake_linux_core::ipc::spaces::Spaces;
use sake_linux_core::clone::{self, Cloning, Refused};
pub use sake_linux_core::clone::Kind;
use sake_linux_core::waiting::{self, Wanting};
pub use sake_linux_core::clone::Sharing;
use crate::abi::Abi;
use sake_linux_core::persona::{self, ThirtyTwo};
pub use self::runtime::Futexes;
use crate::disk::Disk;
use crate::end::{Case, End, Signal, Unsupported};
use crate::errno::Errno;
pub use crate::groups::Wanted;
use crate::input::Input;
use crate::mman::{FileMap, Failure, ProcessMemory, Waits};
use crate::signals::Signals;
use crate::thread::{ProcessState, Thread};

mod call;
mod userns;
mod uts;
mod values;
mod outcome;
mod perform;
mod process;
pub use self::call::{Call, Request, SchedulerCall};
pub use self::outcome::{Outcome, ToldRead, JobCall, Sending, Tracing, Await, Information, PeerMemory};
pub use self::process::Spawn;
use self::process::{kill, thread_kill, spawned, unmade, await_child};
use self::values::{answer, narrow, transfer, widen};
pub(crate) use self::values::sent_from;
mod attributes;
mod control;
mod copy;
mod epoll;
mod execute;
pub(crate) mod files;
mod interrupted;
mod listing;
mod limits;
mod locks;
mod namespaces;
mod netlink;
mod opening;
pub mod numbers;
mod poll;
mod privileged;
mod runtime;
pub(crate) use runtime::shared_key;
pub(crate) use self::time::since_1970;
mod ipc;
pub use ipc::MessageCall;
mod semaphores;
pub use semaphores::SemaphoreCall;
mod shared_memory;
pub use shared_memory::SegmentCall;
mod inotify;
mod pidfd;
mod processor;
use self::pidfd::process_descriptor;
pub use inotify::NotifyCall;
pub(crate) use inotify::Notifiers;
mod signal;
mod usage;
mod sleep;
pub(crate) mod timer;
mod socket;
pub(crate) use socket::socket_kind;
pub(crate) mod stat;
pub(crate) mod volume;
pub(crate) mod time;
mod touch;
mod uring;
pub use self::uring::RingCall;
pub(crate) use self::uring::{Rings, instants, settle as settle_rings};
mod transfer;
mod terminal;

pub use self::execute::Loaded;
pub use self::numbers::FileCall;
use self::attributes::{Extended, Subject};
use self::time::Shape;

/// 名乗るカーネルの版 (uname の release)。システムコールの表の大きさ [`LAST_CALL`] もこの版のもの。
pub const RELEASE: &CStr = c"6.8.0";
/// 名乗るカーネルのビルド (uname の version)。
pub const BUILD: &CStr = c"#1 SMP";
/// 名乗る OS の名前 (uname の sysname)。
pub(crate) const SYSTEM_NAME: &CStr = c"Linux";
/// 機械の名前 (uname の nodename)。
pub(crate) const NODE_NAME: &CStr = c"sake";
/// 領域の名前 (uname の domainname)。
pub(crate) const DOMAIN_NAME: &CStr = c"(none)";
/// 待っているシグナルの数の上限 (RLIMIT_SIGPENDING)。
pub(crate) const SIGNAL_QUEUE: u64 = sake_linux_core::limits::SIGNALS;
/// [`RELEASE`] の最後のシステムコールの番号 (i386 と Arm64 で同じ)。これより大きい番号は ENOSYS。
const LAST_CALL: u32 = 461;
/// 一度に読み書きできる長さの上限 (MAX_RW_COUNT)。
const TRANSFER_LIMIT: u32 = 0x7FFF_F000;
/// uname の欄の長さ (終わりの 0 を含む)。
const UTS_FIELD: usize = 65;

/// ゲストの番地。
type Address = u64;
/// 読み書きするゲストの範囲 (先頭と長さ)。
type Piece = (u64, u64);

/// 中断した呼び出しの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Interruption {
    /// 動作が `SA_RESTART` ならやり直し、他は EINTR。
    Restartable,
    /// この値を答える。
    Answer(u64),
    /// EINTR だが、追う側には、関数が受けなければやり直す答えを見せる。
    Unhandled,
    /// EINTR だが、追う側には、残りの時間を `restart_syscall` で待つ答えを見せる。
    Sleeping,
}

/// システムコールが使うもの。
pub(crate) struct Service<'a, R, H, I, S> {
    /// 実行ファイルの種類。
    pub abi: Abi,
    /// ゲストのメモリ。
    pub memory: ProcessMemory<'a, R>,
    /// ホスト。
    pub host: &'a mut H,
    /// 標準入力。
    pub input: &'a mut I,
    /// ファイル。
    pub disk: &'a mut Disk<S>,
    /// スレッドの番号。
    pub number: u32,
    /// スレッドが自分について持つもの。
    pub thread: &'a mut Thread,
    /// シグナルの設定。
    /// プロセスのシグナルの動作。
    pub process: &'a mut ProcessState,
    pub signals: &'a mut Signals,
    /// 待っていた呼び出しを続けるときの、待った理由。始めての呼び出しは `None`。
    pub resumed: Option<Waits>,
    /// 呼んだプロセスのアドレス空間。
    pub space: ProcessId,
    /// 全てのプロセスの futex の待ちの列。
    pub futexes: &'a mut Futexes,
    /// System V IPC の列と組。
    pub ipc: &'a mut Spaces,
    /// ファイルを映す `MAP_SHARED` の内容。
    pub(crate) pages: &'a mut crate::pagecache::PageCache,
    /// inotify の知らせの列。
    pub notify: &'a mut Notifiers,
    /// 開いている輪。
    pub rings: &'a mut Rings,
    /// 終わっていないプロセスが他にあるか。無ければ、時刻と入力はホストで直に待つ。
    pub others: bool,
    /// 呼んだスレッドが、そのプロセスのただ一つのスレッドか。
    pub(crate) sole: bool,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `request` のシステムコールを処理する。
    ///
    /// # 契約
    /// - 拒む: 実装していない番号と扱わない使い方は `Unsupported`、ホストか kome の失敗なら `End`
    /// - 後: 終わるシステムコールなら終了コード、他はレジスタへ戻す答え @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self.disk, self.host, self.input, self.memory, self.signals, self.thread — 処理の途中で止まる @test(sake-linux::run unknown_calls_stop_with_their_number)
    pub(crate) fn call(&mut self, request: &Request) -> Result<Outcome, End> {
        let number = request.number;
        let Some(call) = numbers::numbered(self.abi, number) else {
            return if number > LAST_CALL { Ok(Outcome::Answer(answer(Err(Errno::NoCall)))) } else { Err(End::Unsupported(Unsupported::Call(number))) };
        };
        let outcome = settle(number, self.perform(call, request));
        self.settle_segments()?;
        self.notify.settle(&mut self.disk.files);
        outcome
    }

    /// clone3(2)。引数は `at` の `size` バイトの `struct clone_args`。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT、他は [`clone::arguments`] の通り
    /// - 後: 欄の頼み @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    fn clone_with(&mut self, at: u64, size: u64) -> Result<Spawn, Failure> {
        let mut text = vec![0; clone::readable(size)?];
        if !self.abi.reaches(at, size) || self.memory.copy_in(at, &mut text)? < text.len() {
            return Err(Errno::BadAddress.into());
        }
        let read = clone::arguments(&text, self.identity().user.number() == 0).map_err(unmade)?;
        self.may_enter(read.cloning.entering)?;
        Ok(spawned(read.cloning, read.stack, read.parent_id_at, read.child_id_at, read.tls))
    }

    /// 呼んだスレッドの識別。
    pub(crate) const fn identity(&self) -> Living {
        self.process.identity(self.thread)
    }

    /// 呼んだプロセスから見た、利用者とグループの番号の対応。
    pub(crate) fn view(&self) -> View {
        self.disk.users.view(self.process.number())
    }

    /// 待つ前に写し終えた長さ。
    fn done(&self) -> u64 {
        self.resumed.map(|waits| waits.done).absent(Absent::Unset, 0)
    }

    /// 呼び出しの終わる時刻。始めての呼び出しなら今から `limit` の後 (無ければ、時計の終わりを越えれば `None`)。
    ///
    /// # 契約
    /// - 後: 続ける呼び出しは、始めに決めた時刻 @test(processes_behave_like_linux)
    fn deadline(&mut self, limit: Option<u64>) -> Option<Instant> {
        match self.resumed {
            Some(waits) => waits.until,
            None => limit.and_then(|nanos| self.host.now().nanos().checked_add(nanos)).map(Instant::from_nanos),
        }
    }

    /// 範囲の全てが利用者の番地に収まることを、写す前に確かめる。
    ///
    /// # 契約
    /// - 拒む: 終わりを越える範囲があれば EFAULT
    /// - 後: `pieces` のどれも利用者の番地に収まる @test(sake-linux::arm64 arm64::programs_end_like_linux)
    fn reach(&self, pieces: &[Piece]) -> Result<(), Errno> {
        if pieces.iter().all(|(start, len)| self.abi.reaches(*start, *len)) { Ok(()) } else { Err(Errno::BadAddress) }
    }

    /// personality(2)。
    ///
    /// # 契約
    /// - 拒む: uname の答えや番地の割り当てを変える旗は扱わない使い方。Arm64 の `PER_LINUX32` は EINVAL
    /// - 後: 呼ぶ前の旗。尋ねる値でなければ、旗は `asked` @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u64, Failure>)]
    fn personality(&mut self, asked: u32) -> Result<u64, Failure> {
        let before = self.thread.persona;
        let thirty_two = match self.abi {
            Abi::I386 | Abi::X64 => ThirtyTwo::Available,
            Abi::Arm64 => ThirtyTwo::Absent,
        };
        match before.asked(asked, thirty_two) {
            persona::Asked::Kept(kept) => self.thread.persona = kept,
            persona::Asked::Refused => return Err(Errno::Invalid.into()),
            persona::Asked::Beyond => return Err(Failure::Unsupported(Case::Personality)),
        }
        Ok(before.value().into())
    }

    /// uname(2)。機械の名前は AT_PLATFORM と同じ (i386 では `setarch i386` と同じく i686)。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: `at` に、65 バイトずつの六つの名前 (OS・機械の名前・版・組み立ての版・CPU・領域) @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<u64, Failure>)]
    fn name(&mut self, at: u64) -> Result<u64, Failure> {
        let mut names = Vec::with_capacity(UTS_FIELD.saturating_mul(6));
        let host = self.disk.host_names(self.number);
        for name in [SYSTEM_NAME.to_bytes(), &host.node, RELEASE.to_bytes(), BUILD.to_bytes(), self.abi.platform().to_bytes(), &host.domain] {
            let end = names.len().saturating_add(UTS_FIELD);
            names.extend_from_slice(name);
            names.resize(end, 0);
        }
        if self.memory.copy_out(at, &names)? < names.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }
}

/// システムコール `number` の結果を、命令へ戻す形にする。
///
/// # 契約
/// - 拒む: 扱わない使い方なら `Unsupported::Use`、ホストか kome の失敗なら `End`
/// - 後: 失敗なら errno の負の数の答え、シグナルを送ったならその終わり、他は `result` @test(sake-linux calls::tests::errors_come_back_as_negative_numbers)
pub(crate) fn settle(number: u32, result: Result<Outcome, Failure>) -> Result<Outcome, End> {
    match result {
        Ok(outcome) => Ok(outcome),
        Err(Failure::Errno(error)) => Ok(Outcome::Answer(answer(Err(error)))),
        Err(Failure::Unsupported(case)) => Err(End::Unsupported(Unsupported::Use { call: number, case })),
        Err(Failure::End(end)) => Err(end),
        Err(Failure::Killed(signal)) => Ok(Outcome::Killed(signal)),
        Err(Failure::Waits(waits)) => Ok(Outcome::Block(waits)),
    }
}

#[cfg(test)]
mod tests;
