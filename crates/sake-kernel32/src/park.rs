//! 番地ごとの、待つスレッドの列。
//!
//! 細い読み書きの錠 (SRWLOCK)・条件変数・一度だけの初期化 (INIT_ONCE)・番地の値の待ち (WaitOnAddress) が待つ・起こすときに、
//! sake の kernelbase.dll (guest/crt/kernelbase.c) が呼ぶ口 (モジュール sake の `ParkEnter`・`ParkMatching`・`ParkWait`・`ParkWake`)。
//!
//! 錠や変数の状態はゲストの 4 バイトの語だけが持ち、規則も全てゲストの C にある。互換層が持つのは、並んだ順のスレッドの
//! 列と、スレッドごとの一つの起こす合図だけ。列に加わる (`ParkEnter`) のと眠る (`ParkWait`) のを分けるのは、条件変数が
//! 列に加わってから錠を手放し、その後で眠るため。間に起こされれば、合図が残っていて眠らずに戻る。

use kome::{Interruptible, WaitMode, WaitStart};
use sake_cpu::exec::Access;
use sake_kernel32_core::wait::line::Wake;

use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{FALSE, TRUE};
use sake::win::args::{Bool32, DataLength, Millis, Number};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::park::{clear_mark, signal_of, wake, woken};
use sake::win::kernel32::wait::deadline_after;
use sake::win::{Pending, Reply, access_violation, state};

/// `word` の語が `expected` なら `desired` にし、変えたかを答える。
///
/// # 契約
/// - 拒む: 触れられなければアクセス違反の返事
/// - 後: 語が `expected` なら `desired` を書いて真、他は何も変えずに偽 @test(sake::guests srwlock::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れられない理由を覚える
///
/// 篩型で絞らない: 番地と語はゲストが決める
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後で語に触れられずに止まる
/// - 順序: 合図を作り、語を変えてから列に加える
///
/// 篩型で絞らない: 番地と語はゲストが決める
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作った後で値に触れられずに止まる
///
/// 篩型で絞らない: 番地はゲストが決め、大きさは中で確かめる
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始めた後で資源が足りないと分かる
///
/// 篩型で絞らない: 番地と時間はゲストが決める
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列から外した後で止まる
/// - 順序: 列から外し、語の印を消してから合図を送る
///
/// 篩型で絞らない: 番地と印はゲストが決める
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
