//! 番地ごとの、待つスレッドの列。
//!
//! 細い読み書きの錠 (SRWLOCK)・条件変数・一度だけの初期化 (INIT_ONCE)・番地の値の待ち (WaitOnAddress) が待つ・起こすときに、
//! sake の kernelbase.dll (guest/crt/kernelbase.c) が呼ぶ口 (モジュール sake の `ParkEnter`・`ParkMatching`・`ParkWait`・`ParkWake`)。
//!
//! 錠や変数の状態はゲストの 4 バイトの語だけが持ち、規則も全てゲストの C にある。互換層が持つのは、並んだ順のスレッドの
//! 列と、スレッドごとの一つの起こす合図だけ。列に加わる (`ParkEnter`) のと眠る (`ParkWait`) のを分けるのは、条件変数が
//! 列に加わってから錠を手放し、その後で眠るため。間に起こされれば、合図が残っていて眠らずに戻る。

use sake_kernel32_core::thread::frames::Clear;
use kome::{ObjectId, ProcessId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitOutcome, Interruptible, WaitMode, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::api::{FALSE, TRUE};
use sake::win::ctx::Ctx;
use sake::win::env::{Env, abi};
use sake::win::kernel32::Kernel32;
use sake::win::{Reply, access_violation, state, Pending};
use sake::win::kernel32::park::Parking;
use sake_cpu::exec::Access;
use sake_kernel32_core::wait::line::Wake;
use sake::win::abi::Guest;
use sake::win::args::{Bool32, DataLength, Millis, Number};
use sake::win::kernel32::wait::deadline_after;

/// `word` の語が `expected` なら `desired` にし、変えたかを答える。
///
/// # 契約
/// - 拒む: 触れられなければアクセス違反の返事
/// - 後: 語が `expected` なら `desired` を書いて真、他は何も変えずに偽 @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 触れられない理由を覚える
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, (Number, Number)) -> Result<Result<bool, Reply>, End>)]
fn exchange_word(ctx: &mut Ctx<'_, '_, Kernel32>, word: Va, (expected, desired): (Number, Number)) -> Result<Result<bool, Reply>, End> {
    let at = ctx.at();
    let process = ctx.process();
    let swapped = abi::batch(process, ctx.env(), |memory| {
        if memory.read_u32(word)? != expected.0 {
            return Ok(false);
        }
        memory.write_u32(word, desired.0)?;
        Ok(true)
    })?;
    Ok(swapped.map_err(|fault| Reply::Raise(access_violation(at.eip, fault))))
}

/// `ParkEnter(address, expected, desired, exclusive)`: 語が `expected` のままなら `desired` にして、呼んだスレッドを列に加える。
///
/// # 契約
/// - 拒む: 起こす合図を作れなければ `End`
/// - 後: 語が `expected` なら `desired` を書き、呼んだスレッドを列の終わりに加えて TRUE。他は何も変えずに FALSE。触れられなければ access violation @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を作った後で語に触れられずに止まる
/// - 順序: 合図を作り、語を変えてから列に加える
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Number, Bool32)) -> Result<Reply, End>)]
pub(crate) fn park_enter(ctx: &mut Ctx<'_, '_, Kernel32>, (address, expected, desired, exclusive): (Va, Number, Number, Bool32)) -> Result<Reply, End> {
    let thread = ctx.thread();
    signal_of(ctx, thread)?;
    match exchange_word(ctx, address, (expected, desired))? {
        Ok(true) => {}
        Ok(false) => return Ok(Reply::Return(FALSE)),
        Err(reply) => return Ok(reply),
    }
    ctx.dll_mut().parking.lines.join(address.get(), thread, exclusive.0 != 0);
    Ok(Reply::Return(TRUE))
}

/// `ParkMatching(address, compare, size)`: `address` からの `size` バイトが `compare` と同じなら、呼んだスレッドを列に加える。
///
/// # 契約
/// - 拒む: 起こす合図を作れなければ `End`。`size` が 8 を越えれば内部の不変条件の違反
/// - 後: 同じなら呼んだスレッドを列の終わりに加えて TRUE、違えば FALSE。ゲストのメモリは変えず、触れられなければ (8 バイトは `address` に書けなくても) access violation @test(sake::guests waitaddr::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を作った後で値に触れられずに止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, DataLength)) -> Result<Reply, End>)]
pub(crate) fn park_matching(ctx: &mut Ctx<'_, '_, Kernel32>, (address, compare, size): (Va, Va, DataLength)) -> Result<Reply, End> {
    let thread = ctx.thread();
    signal_of(ctx, thread)?;
    let at = ctx.at();
    let process = ctx.process();
    let mut seen = [0; 8];
    let mut expected = [0; 8];
    let size = sake::guest::host_len(size.0);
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
    ctx.dll_mut().parking.lines.join(address.get(), thread, false);
    Ok(Reply::Return(TRUE))
}

/// `ParkWait(address, milliseconds, mark)`: 列に加わったスレッドが、起こされるか時間切れになるまで待つ。
///
/// # 契約
/// - 拒む: 待ちを始められなければ `End`
/// - 後: 起こす合図が来ていれば受け取って TRUE、来ていなければ `milliseconds` (INFINITE なら無し) まで待つ。時間切れの答えは [`woken`] @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 待ちを始めた後で資源が足りないと分かる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Millis, Number)) -> Result<Reply, End>)]
pub(crate) fn park_wait(ctx: &mut Ctx<'_, '_, Kernel32>, (address, millis, mark): (Va, Millis, Number)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis.0);
    let signal = signal_of(ctx, thread)?;
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::Park { address: address.get(), mark: mark.0 })),
        Ok(WaitStart::Done(outcome)) => woken(ctx, thread, (address, mark.0), outcome),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// `ParkWake(address, how, mark)`: 列の先頭から `how` の数だけ起こす。
///
/// # 契約
/// - 拒む: 知らない `how`、合図の無いスレッドが並んでいる、または合図を送れなければ `End`
/// - 後: [`Lines::take`] の取り出すスレッドを列から外し、並んだ順に合図を送る。列が空になれば語の `mark` のビットを 0 にして 0 @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列から外した後で止まる
/// - 順序: 列から外し、語の印を消してから合図を送る
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Number, Number)) -> Result<Reply, End>)]
pub(crate) fn park_wake(ctx: &mut Ctx<'_, '_, Kernel32>, (address, how, mark): (Va, Number, Number)) -> Result<Reply, End> {
    let how = Wake::named(how.0).ok_or(state("列から起こす数の種類"))?;
    let taken = ctx.dll_mut().parking.lines.take(address.get(), how);
    if let Err(reply) = clear_mark(ctx, address, mark.0)? {
        return Ok(reply);
    }
    let process = ctx.process();
    for thread in taken {
        let (dll, _, env) = ctx.parts();
        wake(&dll.parking, env, (process, thread))?;
    }
    Ok(Reply::Return(0))
}

/// 合図で待つプロセス `process` のスレッド `thread` を起こす ([`signal_of`] で作った合図で待っている)。
///
/// # 契約
/// - 拒む: 合図を作っていないスレッドか、合図を送れなければ `End`
/// - 後: 合図の数を 1 にする @test(sake::guests overlap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Parking, &mut Env, (ProcessId, ThreadId)) -> Result<(), End>)]
pub fn wake(parking: &Parking, env: &mut Env<'_>, (process, thread): (ProcessId, ThreadId)) -> Result<(), End> {
    let signal = parking.signal(thread).ok_or(state("並んだスレッドの起こす合図が無い"))?;
    env.kernel.signal(process, signal, SignalOp::Set(1))?;
    Ok(())
}

/// スレッド `thread` の起こす合図。無ければ作る。
///
/// # 契約
/// - 拒む: 合図を作れなければ `End`
/// - 後: 前に作った合図。無ければ数 0・受け取ると減る合図を作って覚えたもの @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を作る途中で資源が足りないと分かる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId) -> Result<ObjectId, End>)]
pub fn signal_of(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId) -> Result<ObjectId, End> {
    if let Some(signal) = ctx.dll().parking.signal(thread) {
        return Ok(signal);
    }
    let process = ctx.process();
    let made = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)))?;
    let signal = made.map_err(End::Limit)?;
    ctx.dll_mut().parking.remember(thread, signal);
    Ok(signal)
}

/// 列が空になった `address` の語の、`mark` のビットを 0 にする (`mark` が 0 なら語に触れない)。
///
/// # 契約
/// - 拒む: 触れられなければアクセス違反の返事
/// - 後: 列が空で `mark` が 0 でなければ、語の `mark` のビットを 0 にする。他は何も変えない @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 触れられない理由を覚える
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> Result<Result<(), Reply>, End>)]
pub fn clear_mark(ctx: &mut Ctx<'_, '_, Kernel32>, address: Va, mark: u32) -> Result<Result<(), Reply>, End> {
    if mark == 0 || ctx.dll().parking.lines.any_at(address.get()) {
        return Ok(Ok(()));
    }
    let at = ctx.at();
    let process = ctx.process();
    let cleared = abi::batch(process, ctx.env(), |memory| {
        let old = memory.read_u32(address)?;
        memory.write_u32(address, Clear { flags: old, mask: mark }.apply())
    })?;
    Ok(cleared.map_err(|fault| Reply::Raise(access_violation(at.eip, fault))))
}

/// 列の待ちが解けた。
///
/// # 契約
/// - 拒む: 合図か時間切れの他で解けた、または時間切れのスレッドが列に無ければ内部の不変条件の違反
/// - 後: 合図なら TRUE (起こした側が列から外してある)。時間切れなら列から外れ、列が空なら語の `mark` のビットを 0 にして FALSE @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列から外した後で語に触れられずに止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, (Va, u32), WaitOutcome) -> Result<Reply, End>)]
pub fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, (address, mark): (Va, u32), outcome: WaitOutcome) -> Result<Reply, End> {
    match outcome {
        WaitOutcome::Signaled { .. } => Ok(Reply::Return(TRUE)),
        WaitOutcome::TimedOut => {
            if !ctx.dll_mut().parking.lines.leave(address.get(), thread) {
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
