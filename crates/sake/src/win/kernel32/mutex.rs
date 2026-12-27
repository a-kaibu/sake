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
use sake_kernel32_core::wait::mutex::Mutex;
use sake_ordered::BTreeMap;

use kome::{ObjectId, SignalOp};

use crate::win::{Env, state};
use crate::end::End;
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

/// 待ったまま終わったスレッドを、待つスレッドの数から除く。
///
/// # 契約
/// - 拒む: 待つスレッドの数が 0 なら `state` の失敗
/// - 後: `key` の mutex を待つスレッドの数が一つ減る @test(sake::guests mutex::the_default_host_matches_windows)
pub fn left_waiting(kernel32: &mut Kernel32, key: MutexKey) -> Result<(), End> {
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

