//! `NSIndexSet` とロックのメソッドと、データと誤りへの振り分け。番号の集合とロックの状態の判断は sake-mac-core の `foundation`。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::foundation::indexes::{Indexes, Run};
use sake_mac_core::foundation::library::Added;
use sake_mac_core::foundation::lock::{Lock, Request};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::blobs::Buffer;
use super::faults::Fault;
use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// オブジェクトの番地ごとの中身。
#[derive(Clone, Default)]
pub(super) struct Held {
    indexes: BTreeMap<u64, Indexes>,
    locks: BTreeMap<u64, Lock>,
    /// `NSData` の中身の番地と長さ。
    pub(super) data: BTreeMap<u64, Buffer>,
    pub(super) errors: BTreeMap<u64, Fault>,
    /// `NSCreateZone` で作って、まだ返していないゾーン。
    pub(super) zones: BTreeSet<u64>,
    /// `NSDefaultMallocZone` のゾーン。
    pub(super) default_zone: Option<u64>,
}

impl Held {
    /// 返すオブジェクトの中身を忘れて、持っていたバイトの番地と、手放すオブジェクトを返す。
    pub(super) fn forget(&mut self, at: u64) -> (Option<u64>, Vec<u64>) {
        self.indexes.remove(&at);
        self.locks.remove(&at);
        let buffer = self.data.remove(&at).map(|data| data.at);
        (buffer, self.errors.remove(&at).map(Fault::held).into_iter().flatten().collect())
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `method` を行い、答えを RAX に置く。
    ///
    /// # 契約
    /// - 拒む: 番号の集合でない受け手、`NSNotFound` 以上の番号、待ち続けるロックの呼び方は `Unsupported` @test(sake-mac::messaging waiting_for_a_held_lock_stops)
    /// - 後: macOS と同じ答え @test(sake-mac::messaging data_locks_and_indexes_answer_as_recorded)
    pub(super) fn added_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Added) -> Result<(), Stop> {
        let (receiver, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let answer = match method {
            Added::IndexSet => self.index_set(messaging, receiver, (0, 0))?,
            Added::IndexSetWithIndex => self.index_set(messaging, receiver, (value, 1))?,
            Added::IndexSetWithRange => self.index_set(messaging, receiver, (value, cpu.reg(Reg::R10)))?,
            // (同じ集合は同じ `hash`。値そのものは当てにできないので、番号の数にする)
            Added::Count | Added::IndexHash => indexes(messaging, receiver)?.count(),
            Added::FirstIndex => indexes(messaging, receiver)?.first(),
            Added::LastIndex => indexes(messaging, receiver)?.last(),
            Added::ContainsIndex => u64::from(indexes(messaging, receiver)?.contains(value)),
            Added::IndexGreaterThan => indexes(messaging, receiver)?.greater_than(value),
            Added::IndexLessThan => indexes(messaging, receiver)?.less_than(value),
            Added::SameIndexes => u64::from(messaging.held.indexes.get(&value) == Some(&indexes(messaging, receiver)?)),
            Added::InitWithCondition => {
                messaging.held.locks.insert(receiver, Lock::with(value.cast_signed()));
                receiver
            }
            Added::Lock => locked(messaging, receiver, Request::Lock)?,
            Added::TryLock => locked(messaging, receiver, Request::TryLock)?,
            Added::Unlock => locked(messaging, receiver, Request::Unlock)?,
            Added::Condition => locked(messaging, receiver, Request::Condition)?,
            Added::LockWhen => locked(messaging, receiver, Request::LockWhen(value.cast_signed()))?,
            Added::TryLockWhen => locked(messaging, receiver, Request::TryLockWhen(value.cast_signed()))?,
            Added::UnlockWith => locked(messaging, receiver, Request::UnlockWith(value.cast_signed()))?,
            Added::Data | Added::DataWithBytes | Added::DataWithFile | Added::DataWithPath | Added::InitData | Added::Length | Added::Bytes | Added::GetBytes | Added::SameData | Added::DataHash | Added::WriteToFile | Added::Encode | Added::DecodeData | Added::DecodeBytes => self.blob_call(messaging, cpu, method)?,
            Added::Error | Added::Domain | Added::Code | Added::UserInfo | Added::Description | Added::SameError | Added::ErrorHash => self.fault_call(messaging, cpu, method)?,
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `isa` のクラスの、`first` から `count` 個の番号の集合。
    fn index_set(&mut self, messaging: &mut Messaging, isa: u64, (first, count): (u64, u64)) -> Result<u64, Stop> {
        let set = Indexes::new(Run { first, count }).ok_or_else(|| unhandled(end::Messaging::Argument))?;
        let at = self.autoreleased(messaging, isa, &[])?;
        messaging.held.indexes.insert(at, set);
        Ok(at)
    }
}

/// `at` の番号の集合。
fn indexes(messaging: &Messaging, at: u64) -> Result<Indexes, Stop> {
    messaging.held.indexes.get(&at).copied().ok_or_else(|| unhandled(end::Messaging::Receiver))
}

/// `at` のロックへの `request`。まだ送っていなければ、条件 0 の持たれていないロック。
fn locked(messaging: &mut Messaging, at: u64, request: Request) -> Result<u64, Stop> {
    let mut lock = messaging.held.locks.get(&at).copied().absent(Absent::NotFound, Lock::default());
    let answer = lock.answer(request).ok_or_else(|| unhandled(end::Messaging::Argument))?;
    messaging.held.locks.insert(at, lock);
    Ok(answer.cast_unsigned())
}
