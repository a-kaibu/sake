//! mutex (kernel32 の `CreateMutex*`・`OpenMutex*`・`ReleaseMutex` と、mutex の `WaitForSingleObject`)。作る・開く・閉じる規則は
//! [`crate::win::kernel32::named`] にある。
//!
//! 名前つきの mutex はイベントと共有する名前空間 ([`crate::win::kernel32::objects`]) から引き、同じ名前の `CreateMutexA` と `OpenMutexA` は同じ mutex の別のハンドルを返す。
//! 最後のハンドルを閉じると mutex と名前が消える。名前は大文字と小文字を区別し、開く権利はハンドルの
//! 使い方を変えない (SYNCHRONIZE だけのハンドルでも放せる、guest/namedmutex.golden)。
//!
//! 持ち主 (スレッド ID) と重ねて持った数をホストが持ち、kome の合図 (取ると消える、上限 1) は
//! 持ち主が無いときだけ 1 にする。持ち主が待ち直すと数を重ねて直ぐに戻り、他のスレッドは合図を待つ。
//! 合図を取ったスレッドが持ち主になる。持ったまま終わったスレッドの mutex は捨てられ (持ち主を外して
//! 合図を 1 にする)、次に持つスレッドへ一度だけ WAIT_ABANDONED を返す (guest/mutex.golden)。

use sake_save::Save;
use sake_kernel32_core::wait::mutex::{Mutex, Taken};
use crate::win::cases::Kernel32Case;
use sake_ordered::BTreeMap;

use kome::{ObjectId, SignalOp, ThreadId, WaitOutcome};

use crate::win::api::unsupported;
use crate::win::error::{WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use crate::win::kernel32::sync::caller;
use crate::win::{Env, state};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// mutex を引く鍵 (作った順の番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct MutexKey(u32);

/// プロセスの mutex。名前とハンドルの数は [`Objects`](crate::win::kernel32::objects::Objects) が持つ。
#[derive(Debug, Default, Save)]
pub struct Mutexes {
    /// 鍵から引く mutex。
    #[save(1)]
    pub table: BTreeMap<MutexKey, Mutex<ObjectId>>,
    #[save(2)]
    next: u32,
    /// プロセスと共に終わったスレッドが捨て、まだ合図を 1 にしていないもの。
    #[save(3)]
    orphans: Vec<MutexKey>,
}

impl Mutexes {
    /// 新しい mutex を置く。
    ///
    /// # 契約
    /// - 拒む: 鍵が尽きれば何も置かず `None`
    /// - 後: 前に渡したどの鍵とも違う鍵で `mutex` を引ける @test(sake::guests mutex::the_default_host_matches_windows)
    /// - 変える: self
    pub fn add(&mut self, mutex: Mutex<ObjectId>) -> Option<MutexKey> {
        let key = MutexKey(self.next);
        self.next = self.next.checked_add(1)?;
        self.table.insert(key, mutex);
        Some(key)
    }

    /// 終わったプロセスのスレッドが捨てた mutex の合図を、`holder` の答える、ハンドルを持つ他のプロセスから 1 にする。
    ///
    /// # 契約
    /// - 前: 終わったプロセスのハンドルは数え終え、残る mutex は他のプロセスがハンドルを持つ @caller
    /// - 拒む: ハンドルを持つプロセスが無ければ `state` の失敗、kome の失敗なら `End`
    /// - 後: 捨てられて残っている mutex は、待ちが一つ WAIT_ABANDONED で解ける @test(sake::guests timershare::the_default_host_matches_windows)
    /// - 変える: self, kernel
    /// - 失敗: 変えうる self, kernel — 一部の合図を立てた後で止まる
    pub(in crate::win) fn owner_ended(&mut self, kernel: &mut kome::Kernel, holder: impl Fn(MutexKey) -> Option<kome::ProcessId>) -> Result<(), End> {
        for key in core::mem::take(&mut self.orphans) {
            let Some(mutex) = self.table.get(&key) else { continue };
            let process = holder(key).ok_or(state("mutex のハンドルを持つプロセスが無い"))?;
            kernel.signal(process, mutex.signal(), SignalOp::Add(1))?;
        }
        Ok(())
    }
}

/// 持ち主になったスレッドの待機の値。
#[must_use]
pub const fn taken(taken: Taken) -> u32 {
    match taken {
        Taken::Released => WAIT_OBJECT_0,
        Taken::Abandoned => WAIT_ABANDONED,
    }
}

/// `key` の mutex の合図 (持ち主が無いときだけ 1)。
///
/// # 契約
/// - 拒む: mutex の状態が無ければ `state` の失敗
/// - 後: 合図の資源 @test(sake::guests waitmany::the_default_host_matches_windows)
pub fn signal_of(kernel32: &Kernel32, key: MutexKey) -> Result<ObjectId, End> {
    Ok(kernel32.mutexes.table.get(&key).ok_or(state("mutex のハンドルに状態が無い"))?.signal())
}

/// 持ち主が `key` の mutex をもう一度持つ (`api` は拒むときの名前)。
///
/// # 契約
/// - 前: 呼び出したスレッドが持ち主 ([`holds`]) @caller
/// - 拒む: mutex の状態が無ければ `state` の失敗、2^32 回重ねて持つことは止める
/// - 後: 持った数が一つ増える @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 何も変えない
pub fn hold_again(kernel32: &mut Kernel32, api: &'static str, key: MutexKey) -> Result<(), End> {
    let mutex = kernel32.mutexes.table.get_mut(&key).ok_or(state("mutex のハンドルに状態が無い"))?;
    mutex.hold_again().ok_or(unsupported(api, Kernel32Case::MutexRecursionOverflow))?;
    Ok(())
}

/// 合図を取ったスレッド `me` が `key` の mutex の持ち主になる。
///
/// # 契約
/// - 前: `key` の合図を取った @caller
/// - 拒む: mutex の状態が無ければ `state` の失敗
/// - 後: 持ち主は `me` で、値は捨てられていたか @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waitmany::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (持ち主にするだけ)
pub fn took(kernel32: &mut Kernel32, key: MutexKey, me: u32) -> Result<Taken, End> {
    Ok(kernel32.mutexes.table.get_mut(&key).ok_or(state("待った mutex の状態が無い"))?.take(me))
}

/// 待っていたスレッドの待機が解けた。
///
/// # 契約
/// - 前: `thread` は `key` の mutex を待っていた @caller
/// - 拒む: 中断は状態の誤り
/// - 後: 合図を取れば持ち主になって WAIT_OBJECT_0 か WAIT_ABANDONED、時間切れなら WAIT_TIMEOUT @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (起こすだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ThreadId, MutexKey, WaitOutcome) -> Result<u32, End>)]
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, thread: ThreadId, key: MutexKey, outcome: WaitOutcome) -> Result<u32, End> {
    let me = caller(ctx, thread)?;
    let mutex = ctx.dll_mut().mutexes.table.get_mut(&key).ok_or(state("待った mutex の状態が無い"))?;
    let took = match outcome {
        WaitOutcome::TimedOut => false,
        WaitOutcome::Signaled { .. } | WaitOutcome::AllSignaled => true,
        WaitOutcome::Interrupted => return Err(state("中断を受け付けない待機が中断された")),
    };
    mutex.leave_wait().ok_or(state("mutex を待つスレッドの数"))?;
    Ok(if took { taken(mutex.take(me)) } else { WAIT_TIMEOUT })
}

/// 待ったまま終わったスレッドを、待つスレッドの数から除く。
///
/// # 契約
/// - 拒む: 待つスレッドの数が 0 なら `state` の失敗
/// - 後: `key` の mutex を待つスレッドの数が一つ減る @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 何も変えない
pub(in crate::win) fn left_waiting(kernel32: &mut Kernel32, key: MutexKey) -> Result<(), End> {
    if let Some(mutex) = kernel32.mutexes.table.get_mut(&key) {
        mutex.leave_wait().ok_or(state("mutex を待つスレッドの数"))?;
    }
    Ok(())
}

/// 終わったスレッドが持っていた mutex を捨てる。
///
/// # 契約
/// - 拒む: 合図を変えられなければ止まる
/// - 後: スレッド `id` が持っていた mutex は持ち主が無くなり、捨てられた印が立ち、`alive` なら合図が 1 になる (プロセスごと終わったなら [`Mutexes::owner_ended`] が 1 にする) @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: env, kernel32
/// - 失敗: 変えうる env, kernel32 — 合図を変えられなければ途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表から外すだけ)
pub(in crate::win) fn thread_exited(kernel32: &mut Kernel32, process: kome::ProcessId, env: &mut Env<'_>, id: u32, alive: bool) -> Result<(), End> {
    let Mutexes { table, orphans, .. } = &mut kernel32.mutexes;
    for (key, mutex) in table.iter_mut() {
        if !mutex.abandon(id) {
            continue;
        }
        if alive {
            env.kernel.signal(process, mutex.signal(), SignalOp::Add(1))?;
        } else {
            orphans.push(*key);
        }
    }
    Ok(())
}

/// 最後のハンドルの閉じた mutex の状態を消す。
///
/// # 契約
/// - 前: `key` の最後のハンドルを閉じた @caller
/// - 拒む: 待っているスレッドのある mutex の最後のハンドルを閉じることは止める。状態が無ければ `state` の失敗
/// - 後: `key` の状態は無い @test(sake::guests mutex::the_default_host_matches_windows)
/// - 変える: kernel32
/// - 失敗: 何も変えない
pub(super) fn forget(kernel32: &mut Kernel32, key: MutexKey) -> Result<(), End> {
    let mutex = kernel32.mutexes.table.get(&key).ok_or(state("閉じる mutex の状態が無い"))?;
    if mutex.waited() {
        return Err(unsupported("CloseHandle", Kernel32Case::CloseWaitedMutex));
    }
    kernel32.mutexes.table.remove(&key);
    Ok(())
}

