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

use sake_kernel32_core::wait::many;
use sake_kernel32_core::wait::mutex::Taken;
use sake::win::args::{Bool32, Millis, Number};
use kome::{Deadline, ObjectId, WaitMode, WaitOutcome, WaitStart};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::{Pending, Reply, abi, state};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::{WAIT_FAILED, WAIT_TIMEOUT, WinError};
use sake::win::kernel32::{Kernel32, mutex};
use crate::apc::{Alert, listen};
use sake::win::kernel32::apc::Delivered;
use sake::win::kernel32::mutex::MutexKey;
use sake::win::kernel32::sync::caller;
use sake::win::kernel32::wait::{Waitable, deadline_after, waitable};
use crate::wait::unwaitable;
use sake::win::kernel32::waitmany::{API, ManyWait, at, settle};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "WaitForMultipleObjects", wait_for_multiple_objects),
    api!(Kernel32, "WaitForMultipleObjectsEx", wait_for_multiple_objects_ex),
];

/// kome の合図で待つ一つの対象。
type Target = many::Target<ObjectId, MutexKey>;

/// `WaitForMultipleObjects(nCount, lpHandles, bWaitAll, dwMilliseconds)`。
///
/// # 契約
/// - 拒む: [`wait_for_multiple_objects_ex`] の拒むもの
/// - 後: 警告可能でない [`wait_for_multiple_objects_ex`] の答え @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`wait_for_multiple_objects_ex`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, Va, Bool32, Millis)) -> Result<Reply, End>)]
fn wait_for_multiple_objects(ctx: &mut Ctx<'_, '_, Kernel32>, (count, handles, all, millis): (Number, Va, Bool32, Millis)) -> Result<Reply, End> {
    wait_for_multiple_objects_ex(ctx, (count, handles, all, millis, Bool32(FALSE)))
}

/// `WaitForMultipleObjectsEx(nCount, lpHandles, bWaitAll, dwMilliseconds, bAlertable)`。
///
/// # 契約
/// - 拒む: 読めないハンドルの並び、ファイルとコンソールとプロセスとレジストリのキーのハンドル、2^32 回重ねて持つ mutex は止める
/// - 後: 数とハンドルと「全て」の重なる対象の誤りは WAIT_FAILED (積まれた手続きは残る)。警告可能で積まれた手続きがあれば、対象を取らずにそれを呼んで WAIT_IO_COMPLETION。他は「どれか」([`any`]) か「全て」([`every`]) の答え @test(sake::guests apcwait::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを登録できなければ ERROR_NO_SYSTEM_RESOURCES と WAIT_FAILED
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, Va, Bool32, Millis, Bool32)) -> Result<Reply, End>)]
fn wait_for_multiple_objects_ex(ctx: &mut Ctx<'_, '_, Kernel32>, (count, handles, all, millis, alertable): (Number, Va, Bool32, Millis, Bool32)) -> Result<Reply, End> {
    if !many::countable(count.0) {
        return ctx.fail(WinError::INVALID_PARAMETER, WAIT_FAILED);
    }
    let thread = ctx.thread();
    let me = caller(ctx, thread)?;
    let len = usize::try_from(count.0).map_err(|_| state("対象の数"))?.saturating_mul(4);
    let bytes = abi::read_vec(ctx.process(), ctx.env(), handles, len).or_unsupported(API, Kernel32Case::UnreadableWaitHandles)?;
    let mut found = Vec::new();
    for (index, word) in (0..count.0).zip(bytes.as_chunks::<4>().0) {
        let handle = u32::from_le_bytes(*word);
        found.push(match waitable(ctx, handle)? {
            Waitable::Object(object) => Target { object, index, mutex: None },
            Waitable::Mutex(key) => Target { object: mutex::signal_of(ctx.dll(), key)?, index, mutex: Some(key) },
            Waitable::Ourselves => return Err(unsupported(API, Kernel32Case::WaitProcess)),
            Waitable::Refused(case) => return Err(unsupported(API, case)),
            Waitable::Failed(handle) => return ctx.fail(unwaitable(handle), WAIT_FAILED),
        });
    }
    if all.0 != 0 && many::repeated(&found) {
        return ctx.fail(WinError::INVALID_PARAMETER, WAIT_FAILED);
    }
    let alert = match listen(ctx, alertable, Delivered::Waited) {
        Ok(alert) => alert,
        Err(reply) => return Ok(reply),
    };
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis.0);
    if all.0 == 0 { any(ctx, &found, me, (deadline, alert)) } else { every(ctx, &found, me, (deadline, alert)) }
}

/// 「どれか」の待ち。自分が持っている mutex はいつもシグナルなので、その手前の対象だけを今の時刻で確かめる。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: シグナルの最も前の対象を取った答え、期限切れ、または待たせる @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] の失敗
///
/// 篩型で絞らない: 番号はどの値でも (持ち主と比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &[Target], u32, (Deadline, Alert)) -> Result<Reply, End>)]
fn any(ctx: &mut Ctx<'_, '_, Kernel32>, found: &[Target], me: u32, (deadline, alert): (Deadline, Alert)) -> Result<Reply, End> {
    let many::Any { waiting, held } = many::any(found, |key| crate::mutex::holds(ctx.dll(), key, me))?;
    let Some((key, index)) = held else {
        return start(ctx, waiting, WaitMode::Any, me, (deadline, alert));
    };
    if !waiting.targets.is_empty() {
        let now = Deadline::At(ctx.now());
        let reply = start(ctx, waiting, WaitMode::Any, me, (now, Alert::DEAF))?;
        if !matches!(reply, Reply::Return(WAIT_TIMEOUT)) {
            return Ok(reply);
        }
    }
    mutex::hold_again(ctx.dll_mut(), API, key)?;
    Ok(Reply::Return(at(Taken::Released, index)?))
}

/// 「全て」の待ち。自分が持っている mutex はいつもシグナルなので、残りが揃ってから持った数を重ねる。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 前: 同じ対象は二度無い @caller
/// - 後: 全ての対象を同時に取った答え、期限切れ、または待たせる @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`start`] の失敗
///
/// 篩型で絞らない: 番号はどの値でも (持ち主と比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &[Target], u32, (Deadline, Alert)) -> Result<Reply, End>)]
fn every(ctx: &mut Ctx<'_, '_, Kernel32>, found: &[Target], me: u32, limits: (Deadline, Alert)) -> Result<Reply, End> {
    let wait = many::every(found, |key| crate::mutex::holds(ctx.dll(), key, me))?;
    if wait.targets.is_empty() {
        return Ok(Reply::Return(settle(ctx, &wait, me, WaitOutcome::AllSignaled)?));
    }
    start(ctx, wait, WaitMode::All, me, limits)
}

/// 対象の合図を待ち始める。
///
/// # 契約
/// - 前: `wait` の対象は一つ以上で、同じ合図は無い @caller
/// - 拒む: 対象の mutex の状態が無ければ `state` の失敗
/// - 後: 済めば [`settle`] の答え。まだなら続きを覚えて待たせる @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待機を登録できなければ ERROR_NO_SYSTEM_RESOURCES と WAIT_FAILED
///
/// 篩型で絞らない: 番号はどの値でも (持ち主にするだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ManyWait, WaitMode, u32, (Deadline, Alert)) -> Result<Reply, End>)]
fn start(ctx: &mut Ctx<'_, '_, Kernel32>, wait: ManyWait, mode: WaitMode, me: u32, (deadline, alert): (Deadline, Alert)) -> Result<Reply, End> {
    let thread = ctx.thread();
    let objects: Vec<ObjectId> = wait.targets.iter().map(|target| target.object).collect();
    match or_limit(ctx.env().kernel.wait(thread, &objects, mode, deadline, alert.interruptible()))? {
        Ok(WaitStart::Done(outcome)) => Ok(Reply::Return(settle(ctx, &wait, me, outcome)?)),
        Ok(WaitStart::Blocked) => {
            for target in &wait.targets {
                if let Some(key) = target.mutex {
                    crate::mutex::entered_waiting(ctx.dll_mut(), key)?;
                }
            }
            ctx.dll_mut().many_waits.insert(thread, wait);
            Ok(Reply::Block(Pending::Many))
        }
        Err(_) => ctx.fail(WinError::NO_SYSTEM_RESOURCES, WAIT_FAILED),
    }
}
