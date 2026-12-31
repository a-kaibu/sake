//! Linux のシステムコールの意味。番号と引数をどのレジスタで受け、答えをどこへ戻すかは [`crate::machine`]、番号の表は
//! [`numbers`] が持つ。番地と長さは 64 ビットで受け、構造体の中の `long` の幅は [`Abi`] で決まる。

pub(crate) use self::signal::smallest_stack;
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
use sake_linux_core::clone::{self, Cloning, Refused};
pub use sake_linux_core::clone::Kind;
use sake_linux_core::waiting::{self, Wanting};
pub use sake_linux_core::clone::Sharing;
use crate::abi::Abi;
pub use self::runtime::Futexes;
use crate::disk::Disk;
use crate::end::{Case, End, Signal, Unsupported};
use crate::errno::Errno;
pub use crate::groups::Wanted;
use crate::input::Input;
use crate::mman::{FileMap, Failure, ProcessMemory, Waits};
use crate::signals::Signals;
use crate::stack::Identity;
use crate::thread::{ProcessState, Thread};

mod call;
mod values;
mod outcome;
mod perform;
mod process;
pub use self::call::{Call, Request, SchedulerCall};
pub use self::outcome::{Outcome, ToldRead, JobCall, Sending, Await, Information};
pub use self::process::Spawn;
use self::process::{kill, thread_kill, spawned, unmade, await_child};
use self::values::{answer, narrow, transfer, widen};
pub(crate) use self::values::sent_from;
mod attributes;
mod control;
mod copy;
mod epoll;
mod execute;
mod files;
mod listing;
mod netlink;
mod opening;
pub mod numbers;
mod poll;
mod privileged;
mod runtime;
pub(crate) use runtime::shared_key;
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
mod transfer;
mod terminal;

pub use self::execute::Loaded;
pub use self::numbers::FileCall;
use self::attributes::{Extended, Subject};
use self::time::Shape;
use sake_linux_core::time::SECOND;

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
pub(crate) const SIGNAL_QUEUE: u64 = 16_384;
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
    /// 終わっていないプロセスが他にあるか。無ければ、時刻と入力はホストで直に待つ。
    pub others: bool,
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
        settle(number, self.perform(call, request))
    }

    /// 待っていた `request` を、シグナルが中断する。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 眠りは残りの時間を書き、poll は起きたことを空にして EINTR。写し終えた分がある呼び出しはその長さ。他はやり直せる @test(handlers_run_like_linux)
    pub(crate) fn interrupted(&mut self, request: &Request) -> Result<Interruption, End> {
        let [first, second, third, fourth, ..] = request.arguments;
        let interrupted = Interruption::Answer(answer(Err(Errno::Interrupted)));
        let waits = self.resumed.absent(Absent::Unset, Waits { case: Case::EndlessSignal, done: 0, until: None, input: false, opened: None, queued: 0 });
        let left = waits.until.map(|until| until.nanos().saturating_sub(self.host.now().nanos())).absent(Absent::Omitted, 0);
        let pair = [left / SECOND, left % SECOND];
        let rest = if waits.done > 0 { Interruption::Answer(waits.done) } else { Interruption::Restartable };
        // (相手を待っていた `open` は、記述子を閉じて、何も開かなかったことにする)
        if let Some(fd) = waits.opened {
            self.disk.files.close(fd).map_err(crate::run::broken)?;
        }
        let Some(call) = numbers::numbered(self.abi, request.number) else { return Ok(rest) };
        // (待ちの列から抜ける。期限を付けた待ちは、やり直さない)
        if matches!(call, Call::Futex(_)) {
            self.futexes.waiters.leave(self.number);
            return Ok(if waits.until.is_some() { interrupted } else { rest });
        }
        // (残りの時間は、長さで待つ呼び出しだけが書く。書けない番地でも、答えは同じ)
        if matches!(call, Call::Sleep) {
            self.remaining(second, self.abi.encode(&pair))?;
        } else if matches!(call, Call::SleepClock | Call::SleepClock64) {
            if low32(second) & sleep::UNTIL == 0 {
                let wide = matches!(call, Call::SleepClock64);
                let bytes = if wide { Abi::Arm64.encode(&pair) } else { self.abi.encode(&pair) };
                self.remaining(fourth, bytes)?;
            }
        } else if matches!(call, Call::Poll | Call::PollFor) {
            self.forget_events(first, low32(second))?;
            if matches!(call, Call::PollFor) && waits.until.is_some() {
                self.memory.copy_out(third, &Abi::Arm64.encode(&pair))?;
            }
        } else if !matches!(call, Call::SignalSuspend | Call::OldSignalSuspend | Call::Pause | Call::EpollWait | Call::EpollPwait) {
            return Ok(rest);
        }
        Ok(interrupted)
    }

    /// 残りの時間の並び `bytes` を `at` へ書く (`at` が 0 なら書かない)。
    fn remaining(&mut self, at: u64, bytes: Vec<u8>) -> Result<(), End> {
        if at != 0 {
            self.memory.copy_out(at, &bytes)?;
        }
        Ok(())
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
        let read = clone::arguments(&text, self.identity().user == 0).map_err(unmade)?;
        Ok(spawned(read.cloning, read.stack, read.parent_id_at, read.child_id_at, read.tls))
    }

    /// 呼んだスレッドの識別。
    pub(crate) const fn identity(&self) -> Identity {
        self.process.identity(self.thread)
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
    /// - 拒む: uname の答えや番地の割り当てを変える旗は扱わない使い方
    /// - 後: 呼ぶ前の旗。尋ねる値でなければ、旗は `asked` @test(processes_behave_like_linux)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u64, Failure>)]
    fn personality(&mut self, asked: u32) -> Result<u64, Failure> {
        let before = self.thread.persona;
        self.thread.persona = before.asked(asked).ok_or(Failure::Unsupported(Case::Personality))?;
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
        for name in [SYSTEM_NAME, NODE_NAME, RELEASE, BUILD, self.abi.platform(), DOMAIN_NAME] {
            let end = names.len().saturating_add(UTS_FIELD);
            names.extend_from_slice(name.to_bytes());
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
