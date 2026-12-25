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

use sake_save::Save;
use crate::win::args::{Bool32, Millis, Number};
use kome::{Deadline, ObjectId, ThreadId, WaitMode, WaitOutcome, WaitStart};

use crate::end::{End, or_limit};
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::{WAIT_ABANDONED, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::apc::{Alert, Delivered, listen};
use crate::win::kernel32::mutex::{self, MutexKey};
use crate::win::kernel32::sync::caller;
use crate::win::kernel32::wait::{Waitable, deadline_after, unwaitable, waitable};
use crate::win::{Pending, Reply, state};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "WaitForMultipleObjects", wait_for_multiple_objects),
    api!(Kernel32, "WaitForMultipleObjectsEx", wait_for_multiple_objects_ex),
];

/// 名前 (拒むとき)。
const API: &str = "WaitForMultipleObjects";

/// 一度に待てる対象の数の上限 (MAXIMUM_WAIT_OBJECTS)。
const MOST: u32 = 64;

/// kome の合図で待つ一つの対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Target {
    /// 合図。
    #[save(1)]
    object: ObjectId,
    /// 呼び出しの並びでの位置 (0 から)。
    #[save(2)]
    index: u32,
    /// 合図を取れば持ち主になる mutex。
    #[save(3)]
    mutex: Option<MutexKey>,
}

/// 待ちの中身 (待たせたスレッドの続きは [`Kernel32::many_waits`] に置く)。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct ManyWait {
    /// 合図を待つ対象 (同じ合図は最も前の一つだけ)。
    #[save(1)]
    targets: Vec<Target>,
    /// 「全て」の待ちの、自分が持っている mutex (済めば持った数を重ねる)。
    #[save(2)]
    owned: Vec<MutexKey>,
}

/// 対象の数 `count` が待てる数か。
///
/// # 契約
/// - 後: 1 から 64 なら真 @kani(wait_counts_one_to_sixty_four) @test(sake::guests waitmany::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::sig(fn(count: u32) -> bool[count >= 1 && count <= 64])]
const fn countable(count: u32) -> bool {
    count >= 1 && count <= MOST
}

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
    if !countable(count.0) {
        return ctx.fail(WinError::INVALID_PARAMETER, WAIT_FAILED);
    }
    let thread = ctx.thread();
    let me = caller(ctx, thread)?;
    let len = usize::try_from(count.0).map_err(|_| state("対象の数"))?.saturating_mul(4);
    let bytes = abi::read_vec(ctx.process(), ctx.env(), handles, len).or_unsupported(API, Kernel32Case::UnreadableWaitHandles)?;
    let mut found = Vec::new();
    for (index, word) in (0..count.0).zip(bytes.as_chunks::<4>().0) {
        let handle = u32::from_le_bytes(*word);
        found.push(match waitable(ctx.core(), handle)? {
            Waitable::Object(object) => Target { object, index, mutex: None },
            Waitable::Mutex(key) => Target { object: mutex::signal_of(ctx.dll(), key)?, index, mutex: Some(key) },
            Waitable::Ourselves => return Err(unsupported(API, Kernel32Case::WaitProcess)),
            Waitable::Refused(case) => return Err(unsupported(API, case)),
            Waitable::Failed(handle) => return ctx.fail(unwaitable(handle), WAIT_FAILED),
        });
    }
    if all.0 != 0 && repeated(&found) {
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
    let mut targets: Vec<Target> = Vec::new();
    let mut held = None;
    for target in found {
        if let Some(key) = target.mutex
            && mutex::holds(ctx.dll(), key, me)?
        {
            held = Some((key, target.index));
            break;
        }
        if !contains(&targets, target.object) {
            targets.push(*target);
        }
    }
    let Some((key, index)) = held else {
        return start(ctx, ManyWait { targets, owned: Vec::new() }, WaitMode::Any, me, (deadline, alert));
    };
    if !targets.is_empty() {
        let now = Deadline::At(ctx.now());
        let reply = start(ctx, ManyWait { targets, owned: Vec::new() }, WaitMode::Any, me, (now, Alert::DEAF))?;
        if !matches!(reply, Reply::Return(WAIT_TIMEOUT)) {
            return Ok(reply);
        }
    }
    mutex::hold_again(ctx.dll_mut(), API, key)?;
    Ok(Reply::Return(at(WAIT_OBJECT_0, index)?))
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
    let mut wait = ManyWait::default();
    for target in found {
        match target.mutex {
            Some(key) if mutex::holds(ctx.dll(), key, me)? => wait.owned.push(key),
            Some(_) | None => wait.targets.push(*target),
        }
    }
    if wait.targets.is_empty() {
        return Ok(Reply::Return(settle(ctx, &wait, me, WaitOutcome::AllSignaled)?));
    }
    start(ctx, wait, WaitMode::All, me, limits)
}

/// 同じ合図の対象が二度あるか。
///
/// # 契約
/// - 後: 二度あれば真 @test(sake::guests waitmany::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Target]) -> bool)]
fn repeated(targets: &[Target]) -> bool {
    let mut seen: Vec<Target> = Vec::new();
    for target in targets {
        if contains(&seen, target.object) {
            return true;
        }
        seen.push(*target);
    }
    false
}

/// `targets` に合図 `object` の対象があるか。
///
/// # 契約
/// - 後: 同じ合図の対象があれば真 @test(sake::guests waitmany::the_default_host_matches_windows)
///
/// 篩型で絞らない: 合図はどれでも (比べるだけ)
fn contains(targets: &[Target], object: ObjectId) -> bool {
    targets.iter().any(|target| target.object == object)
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
                    mutex::entered_waiting(ctx.dll_mut(), key)?;
                }
            }
            ctx.dll_mut().many_waits.insert(thread, wait);
            Ok(Reply::Block(Pending::Many))
        }
        Err(_) => ctx.fail(WinError::NO_SYSTEM_RESOURCES, WAIT_FAILED),
    }
}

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
fn settle(ctx: &mut Ctx<'_, '_, Kernel32>, wait: &ManyWait, me: u32, outcome: WaitOutcome) -> Result<u32, End> {
    match outcome {
        WaitOutcome::TimedOut => Ok(WAIT_TIMEOUT),
        WaitOutcome::Signaled { index } => {
            let place = usize::try_from(index).map_err(|_| state("待機の対象の位置"))?;
            let target = *wait.targets.get(place).ok_or(state("待機の対象の位置"))?;
            let base = match target.mutex {
                Some(key) => mutex::took(ctx.dll_mut(), key, me)?,
                None => WAIT_OBJECT_0,
            };
            at(base, target.index)
        }
        WaitOutcome::AllSignaled => {
            let mut value = WAIT_OBJECT_0;
            for target in &wait.targets {
                if let Some(key) = target.mutex
                    && mutex::took(ctx.dll_mut(), key, me)? == WAIT_ABANDONED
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

/// 値 `base` に対象の位置 `index` を足した答え。
///
/// # 契約
/// - 拒む: 溢れる位置は `state` の失敗
/// - 後: `base + index` @kani(wait_values_keep_the_place) @test(sake::guests waitmany::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (溢れれば失敗)
fn at(base: u32, index: u32) -> Result<u32, End> {
    base.checked_add(index).ok_or(state("待機の対象の位置"))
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

#[cfg(kani)]
mod proofs;
