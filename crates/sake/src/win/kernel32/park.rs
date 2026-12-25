//! 番地ごとの、待つスレッドの列: 細い読み書きの錠 (SRWLOCK)・条件変数・一度だけの初期化 (INIT_ONCE)・番地の値の待ち (WaitOnAddress) が待つ・起こすときに、
//! sake の kernelbase.dll (guest/crt/kernelbase.c) が呼ぶ口 (モジュール sake の `ParkEnter`・`ParkMatching`・`ParkWait`・`ParkWake`)。
//!
//! 錠や変数の状態はゲストの 4 バイトの語だけが持ち、規則も全てゲストの C にある。互換層が持つのは、並んだ順のスレッドの
//! 列と、スレッドごとの一つの起こす合図だけ。列に加わる (`ParkEnter`) のと眠る (`ParkWait`) のを分けるのは、条件変数が
//! 列に加わってから錠を手放し、その後で眠るため。間に起こされれば、合図が残っていて眠らずに戻る。

use sake_save::Save;
use crate::win::args::{Bool32, DataLength, Millis, Number};
use sake_ordered::BTreeMap;
use std::collections::VecDeque;

use kome::{Interruptible, ObjectId, ProcessId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitOutcome, WaitStart};
use sake_cpu::exec::Access;

use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::api::{FALSE, TRUE};
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::env::abi::{self, Guest};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::wait::deadline_after;
use crate::win::{Pending, Reply, access_violation, state};

/// `ParkWake` の起こす数 (guest/crt/kernelbase.c の PARK_*)。
const PARK_ONE: u32 = 0;
const PARK_ALL: u32 = 1;
const PARK_LOCK: u32 = 2;

/// 列に並ぶ一つのスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Parked {
    /// 並んだスレッド。
    #[save(1)]
    thread: ThreadId,
    /// 錠を排他で取ろうとしているか (錠の他は偽)。
    #[save(2)]
    exclusive: bool,
}

/// 番地ごとの列と、スレッドごとの起こす合図。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Parking {
    /// 語の番地から、並んだ順のスレッドの列へ (空の列は置かない)。
    #[save(1)]
    queues: BTreeMap<u32, VecDeque<Parked>>,
    /// 一度でも並んだスレッドの起こす合図 (スレッドは一度に一つの列にだけ並ぶ)。
    #[save(2)]
    signals: BTreeMap<ThreadId, ObjectId>,
}

/// 列の先頭から起こすスレッドの数を決める: `leading_shared` は先頭から続く共有のスレッドの数、`len` は列の長さ。
///
/// # 契約
/// - 拒む: 知らない `how` は `None`
/// - 後: PARK_ONE は一つ、PARK_ALL は全て、PARK_LOCK は先頭が排他なら一つで共有なら続く共有の全て。列の長さを越えない @kani(park_wake_counts)
///
/// 篩型で絞らない: 数はどの値でも (小さい方を選ぶだけ)
const fn woken_count(how: u32, leading_shared: usize, len: usize) -> Option<usize> {
    let wanted = match how {
        PARK_ONE => 1,
        PARK_ALL => len,
        PARK_LOCK if leading_shared == 0 => 1,
        PARK_LOCK => leading_shared,
        _ => return None,
    };
    Some(if wanted < len { wanted } else { len })
}

impl Parking {
    /// 一度でも並んだスレッド `thread` の起こす合図。
    ///
    /// # 契約
    /// - 拒む: 作っていなければ `None`
    /// - 後: [`signal_of`] の作った合図 @test(sake::guests iocp::the_default_host_matches_windows)
    pub(super) fn signal(&self, thread: ThreadId) -> Option<ObjectId> {
        self.signals.get(&thread).copied()
    }

    /// `address` の列の先頭から `how` の数だけ取り出す。
    ///
    /// # 契約
    /// - 拒む: 知らない `how` なら内部の不変条件の違反で何も変えない
    /// - 後: [`woken_count`] の数のスレッドを並んだ順に取り出し、列が空になれば消す。列が無ければ空 @test(waking_takes_threads_in_line)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はゲストが決める
    #[flux_rs::spec(fn(&mut Parking, u32, u32) -> Result<Vec<Parked>, End>)]
    fn take(&mut self, address: u32, how: u32) -> Result<Vec<Parked>, End> {
        let Some(queue) = self.queues.get_mut(&address) else { return Ok(Vec::new()) };
        let shared = queue.iter().take_while(|parked| !parked.exclusive).count();
        let count = woken_count(how, shared, queue.len()).ok_or(state("列から起こす数の種類"))?;
        let taken = queue.drain(..count).collect();
        if queue.is_empty() {
            self.queues.remove(&address);
        }
        Ok(taken)
    }

    /// `thread` を `address` の列から外す (時間切れ)。
    ///
    /// # 契約
    /// - 拒む: 列に並んでいなければ偽で何も変えない
    /// - 後: 列から外し、列が空になれば消して真 @test(a_thread_that_gives_up_leaves_the_line)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はゲストが決める
    #[flux_rs::spec(fn(&mut Parking, u32, ThreadId) -> bool)]
    fn leave(&mut self, address: u32, thread: ThreadId) -> bool {
        let Some(queue) = self.queues.get_mut(&address) else { return false };
        let before = queue.len();
        queue.retain(|parked| parked.thread != thread);
        let left = queue.len() != before;
        if queue.is_empty() {
            self.queues.remove(&address);
        }
        left
    }

    /// 列の他で待つスレッド `thread` の起こす合図を送る ([`signal_of`] で作った合図で待っている)。
    ///
    /// # 契約
    /// - 拒む: 合図を作っていないスレッドか、合図を送れなければ `End`
    /// - 後: 合図の数を 1 にする @test(sake::guests overlap::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&Parking, &mut Env, ProcessId, ThreadId) -> Result<(), End>)]
    pub(super) fn wake(&self, env: &mut Env<'_>, process: ProcessId, thread: ThreadId) -> Result<(), End> {
        let signal = self.signals.get(&thread).copied().ok_or(state("並んだスレッドの起こす合図が無い"))?;
        env.kernel.signal(process, signal, SignalOp::Set(1))?;
        Ok(())
    }

    /// 終わったスレッドを全ての列から外し、その起こす合図を渡す。
    ///
    /// # 契約
    /// - 拒む: 合図を覚えていなければ `None`
    /// - 後: `thread` はどの列にも並ばず、合図を覚えていれば表から消して返す @test(an_ended_thread_leaves_every_line)
    /// - 変える: self
    ///
    /// 篩型で絞らない: スレッドはどの値でも (表から消すだけ)
    #[flux_rs::spec(fn(&mut Parking, ThreadId) -> Option<ObjectId>)]
    pub(in crate::win) fn forget(&mut self, thread: ThreadId) -> Option<ObjectId> {
        self.queues.retain(|_, queue| {
            queue.retain(|parked| parked.thread != thread);
            !queue.is_empty()
        });
        self.signals.remove(&thread)
    }
}

/// スレッド `thread` の起こす合図。無ければ作る。
///
/// # 契約
/// - 拒む: 合図を作れなければ `End`
/// - 後: 前に作った合図。無ければ数 0・受け取ると減る合図を作って覚えたもの @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作る途中で資源が足りないと分かる
///
/// 篩型で絞らない: スレッドはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId) -> Result<ObjectId, End>)]
pub(super) fn signal_of(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<ObjectId, End> {
    if let Some(&signal) = ctx.dll().parking.signals.get(&thread) {
        return Ok(signal);
    }
    let process = ctx.process();
    let made = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)))?;
    let signal = made.map_err(End::Limit)?;
    ctx.dll_mut().parking.signals.insert(thread, signal);
    Ok(signal)
}

/// `address` の語が `expected` なら `desired` にし、変えたかを答える。
///
/// # 契約
/// - 拒む: 触れられなければアクセス違反の返事
/// - 後: 語が `expected` なら `desired` を書いて真、他は何も変えずに偽 @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れられない理由を覚える
///
/// 篩型で絞らない: 番地と語はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32, u32) -> Result<Result<bool, Reply>, End>)]
fn exchange_word(ctx: &mut Ctx<'_, '_, Kernel32>, address: u32, expected: u32, desired: u32) -> Result<Result<bool, Reply>, End> {
    let at = ctx.at();
    let process = ctx.process();
    let word = Va::new(address);
    let swapped = abi::batch(process, ctx.env(), |memory| {
        if memory.read_u32(word)? != expected {
            return Ok(false);
        }
        memory.write_u32(word, desired)?;
        Ok(true)
    })?;
    Ok(swapped.map_err(|fault| Reply::Raise(access_violation(at.eip, fault))))
}

/// 列が空になった `address` の語の、`mark` のビットを 0 にする (`mark` が 0 なら語に触れない)。
///
/// # 契約
/// - 拒む: 触れられなければアクセス違反の返事
/// - 後: 列が空で `mark` が 0 でなければ、語の `mark` のビットを 0 にする。他は何も変えない @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れられない理由を覚える
///
/// 篩型で絞らない: 番地と印はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32, u32) -> Result<Result<(), Reply>, End>)]
fn clear_mark(ctx: &mut Ctx<'_, '_, Kernel32>, address: u32, mark: u32) -> Result<Result<(), Reply>, End> {
    if mark == 0 || ctx.dll().parking.queues.contains_key(&address) {
        return Ok(Ok(()));
    }
    let at = ctx.at();
    let process = ctx.process();
    let word = Va::new(address);
    let cleared = abi::batch(process, ctx.env(), |memory| {
        let old = memory.read_u32(word)?;
        memory.write_u32(word, old & !mark)
    })?;
    Ok(cleared.map_err(|fault| Reply::Raise(access_violation(at.eip, fault))))
}

/// `ParkEnter(address, expected, desired, exclusive)`: 語が `expected` のままなら `desired` にして、呼んだスレッドを列に加える。
///
/// # 契約
/// - 拒む: 起こす合図を作れなければ `End`
/// - 後: 語が `expected` なら `desired` を書き、呼んだスレッドを列の終わりに加えて TRUE。他は何も変えずに FALSE。触れられなければ access violation @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後で語に触れられずに止まる
/// - 順序: 合図を作り、語を変えてから列に加える
///
/// 篩型で絞らない: 番地と語はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Number, Bool32)) -> Result<Reply, End>)]
pub(in crate::win) fn park_enter(ctx: &mut Ctx<'_, '_, Kernel32>, (address, expected, desired, exclusive): (Va, Number, Number, Bool32)) -> Result<Reply, End> {
    let thread = ctx.thread();
    signal_of(ctx, thread)?;
    match exchange_word(ctx, address.get(), expected.0, desired.0)? {
        Ok(true) => {}
        Ok(false) => return Ok(Reply::Return(FALSE)),
        Err(reply) => return Ok(reply),
    }
    ctx.dll_mut().parking.queues.entry(address.get()).or_default().push_back(Parked { thread, exclusive: exclusive.0 != 0 });
    Ok(Reply::Return(TRUE))
}

/// `ParkMatching(address, compare, size)`: `address` からの `size` バイトが `compare` と同じなら、呼んだスレッドを列に加える。
///
/// # 契約
/// - 拒む: 起こす合図を作れなければ `End`。`size` が 8 を越えれば内部の不変条件の違反
/// - 後: 同じなら呼んだスレッドを列の終わりに加えて TRUE、違えば FALSE。ゲストのメモリは変えず、触れられなければ (8 バイトは `address` に書けなくても) access violation @test(sake::guests waitaddr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後で値に触れられずに止まる
///
/// 篩型で絞らない: 番地はゲストが決め、大きさは中で確かめる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::win) fn park_matching(ctx: &mut Ctx<'_, '_, Kernel32>, (address, compare, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    let thread = ctx.thread();
    signal_of(ctx, thread)?;
    let at = ctx.at();
    let process = ctx.process();
    let mut seen = [0; 8];
    let mut expected = [0; 8];
    let size = crate::guest::host_len(size.0);
    let (Some(seen), Some(expected)) = (seen.get_mut(..size), expected.get_mut(..size)) else {
        return Err(state("番地の値の大きさ"));
    };
    // Windows は 8 バイトの値を LOCK CMPXCHG8B で読むので、書けない番地では書く例外になる (guest/waitaddr.golden の fixed.size8)。
    if size == 8
        && let Err(reply) = abi::probe(process, ctx.env(), address, size, Access::Write).or_raise(at)?
    {
        return Ok(reply);
    }
    let read = abi::batch(process, ctx.env(), |memory| {
        memory.read(address, seen)?;
        memory.read(compare, expected)
    })?;
    if let Err(fault) = read {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    if seen != expected {
        return Ok(Reply::Return(FALSE));
    }
    ctx.dll_mut().parking.queues.entry(address.get()).or_default().push_back(Parked { thread, exclusive: false });
    Ok(Reply::Return(TRUE))
}

/// `ParkWait(address, milliseconds, mark)`: 列に加わったスレッドが、起こされるか時間切れになるまで待つ。
///
/// # 契約
/// - 拒む: 待ちを始められなければ `End`
/// - 後: 起こす合図が来ていれば受け取って TRUE、来ていなければ `milliseconds` (INFINITE なら無し) まで待つ。時間切れの答えは [`woken`] @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始めた後で資源が足りないと分かる
///
/// 篩型で絞らない: 番地と時間はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Millis, Number)) -> Result<Reply, End>)]
pub(in crate::win) fn park_wait(ctx: &mut Ctx<'_, '_, Kernel32>, (address, millis, mark): (Va, Millis, Number)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis.0);
    let signal = signal_of(ctx, thread)?;
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Park { address: address.get(), mark: mark.0 })),
        Ok(WaitStart::Done(outcome)) => woken(ctx, thread, address.get(), mark.0, outcome),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 列の待ちが解けた。
///
/// # 契約
/// - 拒む: 合図か時間切れの他で解けた、または時間切れのスレッドが列に無ければ内部の不変条件の違反
/// - 後: 合図なら TRUE (起こした側が列から外してある)。時間切れなら列から外れ、列が空なら語の `mark` のビットを 0 にして FALSE @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列から外した後で語に触れられずに止まる
///
/// 篩型で絞らない: 番地と印はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, u32, u32, WaitOutcome) -> Result<Reply, End>)]
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, address: u32, mark: u32, outcome: WaitOutcome) -> Result<Reply, End> {
    match outcome {
        WaitOutcome::Signaled { .. } => Ok(Reply::Return(TRUE)),
        WaitOutcome::TimedOut => {
            if !ctx.dll_mut().parking.leave(address, thread) {
                return Err(state("時間切れのスレッドが列に無い"));
            }
            Ok(match clear_mark(ctx, address, mark)? {
                Ok(()) => Reply::Return(FALSE),
                Err(reply) => reply,
            })
        }
        WaitOutcome::AllSignaled | WaitOutcome::Interrupted => Err(state("列の待ちが合図と時間切れの他で解けた")),
    }
}

/// `ParkWake(address, how, mark)`: 列の先頭から `how` の数だけ起こす。
///
/// # 契約
/// - 拒む: 知らない `how`、合図の無いスレッドが並んでいる、または合図を送れなければ `End`
/// - 後: [`woken_count`] の数のスレッドを列から外し、並んだ順に合図を送る。列が空になれば語の `mark` のビットを 0 にして 0 @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列から外した後で止まる
/// - 順序: 列から外し、語の印を消してから合図を送る
///
/// 篩型で絞らない: 番地と印はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Number)) -> Result<Reply, End>)]
pub(in crate::win) fn park_wake(ctx: &mut Ctx<'_, '_, Kernel32>, (address, how, mark): (Va, Number, Number)) -> Result<Reply, End> {
    let taken = ctx.dll_mut().parking.take(address.get(), how.0)?;
    if let Err(reply) = clear_mark(ctx, address.get(), mark.0)? {
        return Ok(reply);
    }
    let process = ctx.process();
    for parked in taken {
        let (dll, _, env) = ctx.parts();
        dll.parking.wake(env, process, parked.thread)?;
    }
    Ok(Reply::Return(0))
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
