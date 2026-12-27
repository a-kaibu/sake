//! 番地ごとの、待つスレッドの列のうち、待ちが解けたときと、列の他で待つスレッドも使う部分。列に加わる・眠る・起こす口は `sake_kernel32::park`。

use kome::{ObjectId, ProcessId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitOutcome};

use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::api::{FALSE, TRUE};
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::env::abi;
use crate::win::kernel32::Kernel32;
use crate::win::{Reply, access_violation, state};

/// 番地ごとの列と、スレッドごとの起こす合図。
pub type Parking = sake_kernel32_core::wait::parking::Parking<ThreadId, ObjectId>;

/// 合図で待つプロセス `process` のスレッド `thread` を起こす ([`signal_of`] で作った合図で待っている)。
///
/// # 契約
/// - 拒む: 合図を作っていないスレッドか、合図を送れなければ `End`
/// - 後: 合図の数を 1 にする @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 何も変えない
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 合図を作る途中で資源が足りないと分かる
///
/// 篩型で絞らない: スレッドはどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 触れられない理由を覚える
///
/// 篩型で絞らない: 番地と印はゲストが決める
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> Result<Result<(), Reply>, End>)]
pub fn clear_mark(ctx: &mut Ctx<'_, '_, Kernel32>, address: Va, mark: u32) -> Result<Result<(), Reply>, End> {
    if mark == 0 || ctx.dll().parking.lines.any_at(address.get()) {
        return Ok(Ok(()));
    }
    let at = ctx.at();
    let process = ctx.process();
    let cleared = abi::batch(process, ctx.env(), |memory| {
        let old = memory.read_u32(address)?;
        memory.write_u32(address, old & !mark)
    })?;
    Ok(cleared.map_err(|fault| Reply::Raise(access_violation(at.eip, fault))))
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

