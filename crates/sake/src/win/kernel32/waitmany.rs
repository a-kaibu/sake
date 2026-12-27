//! 複数の対象の待ち (kernel32 の WaitForMultipleObjects・WaitForMultipleObjectsEx)。
//!
//! Windows 実機 (guest/waitmany.golden) で測った規則:
//! - 数は 1 から 64。0 と 65 は、待ち方に依らず ERROR_INVALID_PARAMETER で WAIT_FAILED (count.*)。
//! - ハンドルは前から順に確かめ、最初の待てないハンドルの誤りで WAIT_FAILED (シグナルの対象が前にあっても、closed.any・null.any)。
//! - 「どれか」は、シグナルの最も前の対象の位置を返し、その対象だけを取る (any.both)。同じ対象は二度あってもよい (twice.any)。
//! - 「全て」は、全てが同時にシグナルのときだけ全てを取る。揃わなければどれも取らない (all.one.0)。同じ対象が二度あれば
//!   ERROR_INVALID_PARAMETER (twice.all)。
//! - mutex は自分が持っていればシグナルで、取るたびに持った数が増える。捨てられた mutex を取れば、「どれか」は
//!   WAIT_ABANDONED + 位置 (abandoned.any)、「全て」は WAIT_ABANDONED (abandoned.all)。
//! - 済んだ待ちと期限切れは最後のエラーを変えない。

use sake_kernel32_core::wait::{many, mutex::Taken};
use kome::{ObjectId, ThreadId, WaitOutcome};

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::error::{WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::mutex::{self, MutexKey};
use crate::win::kernel32::sync::caller;
use crate::win::state;

/// 名前 (拒むとき)。
pub const API: &str = "WaitForMultipleObjects";

/// 待ちの中身 (待たせたスレッドの続きは [`Kernel32::many_waits`] に置く)。
pub type ManyWait = many::Wait<ObjectId, MutexKey>;

/// 済んだ待ちの答えを決め、取った mutex の持ち主になる。
///
/// # 契約
/// - 前: `outcome` は `wait` の対象の待ちの結果 @caller
/// - 拒む: 中断と、対象の無い位置は状態の誤り。2^32 回重ねて持つ mutex は止める
/// - 後: 取った mutex の持ち主は `me` で、「全て」は自分が持っていた mutex の数を重ねる。値は WAIT_OBJECT_0 か WAIT_ABANDONED (「どれか」は対象の位置を足す)、期限切れは WAIT_TIMEOUT @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一部の mutex を取った後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (持ち主にするだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &ManyWait, u32, WaitOutcome) -> Result<u32, End>)]
pub fn settle(ctx: &mut Ctx<'_, '_, Kernel32>, wait: &ManyWait, me: u32, outcome: WaitOutcome) -> Result<u32, End> {
    match outcome {
        WaitOutcome::TimedOut => Ok(WAIT_TIMEOUT),
        WaitOutcome::Signaled { index } => {
            let place = usize::try_from(index).map_err(|_| state("待機の対象の位置"))?;
            let target = *wait.targets.get(place).ok_or(state("待機の対象の位置"))?;
            let taken = match target.mutex {
                Some(key) => mutex::took(ctx.dll_mut(), key, me)?,
                None => Taken::Released,
            };
            at(taken, target.index)
        }
        WaitOutcome::AllSignaled => {
            let mut value = WAIT_OBJECT_0;
            for target in &wait.targets {
                if let Some(key) = target.mutex
                    && mutex::took(ctx.dll_mut(), key, me)? == Taken::Abandoned
                {
                    value = WAIT_ABANDONED;
                }
            }
            for key in &wait.owned {
                mutex::hold_again(ctx.dll_mut(), API, *key)?;
            }
            Ok(value)
        }
        WaitOutcome::Interrupted => Err(state("中断を受け付けない待機が中断された")),
    }
}

/// 取った対象の位置 `index` の答え。
///
/// # 契約
/// - 拒む: 溢れる位置は `state` の失敗
/// - 後: WAIT_OBJECT_0 か WAIT_ABANDONED に位置を足した値 @test(sake::guests waitmany::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (溢れれば失敗)
pub fn at(taken: Taken, index: u32) -> Result<u32, End> {
    many::placed(taken, index).ok_or(state("待機の対象の位置"))
}

/// 待っていたスレッドの待機が解けた。
///
/// # 契約
/// - 前: `thread` は [`Pending::Many`] で待っていた @caller
/// - 拒む: 続きの無いスレッドと [`settle`] の拒むもの
/// - 後: mutex を待つ数を減らした [`settle`] の答え @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`settle`] の失敗
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, WaitOutcome) -> Result<u32, End>)]
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, outcome: WaitOutcome) -> Result<u32, End> {
    let me = caller(ctx, thread)?;
    let wait = forget(ctx.dll_mut(), thread)?.ok_or(state("複数の対象の待ちの続きが無い"))?;
    settle(ctx, &wait, me, outcome)
}

/// 待ちの続きを忘れ、mutex を待つスレッドの数から除く (待ちが解けたか、待ったまま終わった)。
///
/// # 契約
/// - 拒む: 待つスレッドの数が 0 なら `state` の失敗
/// - 後: `thread` の続きを返して表から消え、その mutex を待つ数が一つずつ減る。続きが無ければ `None` @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 変えうる kernel32 — 数を減らす途中で止まる
pub(in crate::win) fn forget(kernel32: &mut Kernel32, thread: ThreadId) -> Result<Option<ManyWait>, End> {
    let Some(wait) = kernel32.many_waits.remove(&thread) else { return Ok(None) };
    for target in &wait.targets {
        if let Some(key) = target.mutex {
            mutex::left_waiting(kernel32, key)?;
        }
    }
    Ok(Some(wait))
}
