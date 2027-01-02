//! 開いている輪の全てと、分け合うメモリへの窓。

use super::draining::Held;
use sake_linux_core::uring::Draining;
use sake_guestmem::region::Region;
use sake_files::Files;
use sake_files::store::Store;
use sake_linux_core::uring::{Buffer, Groups, Pool, Operation, Part, Polls, Registered, Ring, Shared, Timers};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::{BTreeMap, BTreeSet};
use std::collections::VecDeque;
use sake_process::abort::Abort;
use sake_process::space::{Object, Pinned, Space, Spaces};

use super::buffers::Fixed;
use super::chain::{Chain, Step};
use crate::calls::Failure;
use crate::end::End;

/// 一つの輪の OS の側の様子。
#[derive(Debug)]
pub(super) struct Instance {
    pub(super) ring: Ring,
    /// `IORING_SETUP_*`。
    pub(super) flags: u32,
    /// 作ったスレッドの番号。
    pub(super) submitter: u32,
    /// 待っている時間切れ。
    pub(super) timers: Timers,
    /// 使えるのを待っている要求。
    pub(super) polls: Polls,
    /// 何度も答える待ちの、直前に使った番号。
    pub(super) watch_number: i32,
    /// 受け付けたときの様子をまだ調べていない待ちの番号。
    pub(super) unchecked: BTreeSet<i32>,
    /// この輪を待つものに知らせ終えた答えの数。
    pub(super) stirred: u32,
    /// 答えを待っている `enter`。鍵はスレッドの番号。
    pub(super) waiters: BTreeMap<u32, Waiter>,
    /// 答えを置くたびに知らせる eventfd の開いたもの。
    pub(super) eventfd: Option<u64>,
    /// 登録した記述子の表。
    pub(super) files: Option<Registered>,
    /// 登録したバッファの表。
    pub(super) buffers: Option<Vec<Option<Fixed>>>,
    /// 登録を解いたが、待つ要求が指しているかもしれないバッファ。
    pub(super) retired: Vec<Fixed>,
    /// 作ったときに固定の量の上限を越えられた (`CAP_IPC_LOCK`)。
    pub(super) unlimited: bool,
    /// 受け取り用のバッファの組。
    pub(super) groups: Groups,
    /// 輪の組の固定したページ。鍵は組。
    pub(super) mapped: BTreeMap<u16, Pinned>,
    /// `IOU_PBUF_RING_MMAP` の輪の置き場所。
    pub(super) pool: Pool,
    /// 待っている要求の後ろに残る鎖。
    pub(super) chains: BTreeMap<u64, Chain>,
    /// 鎖の次にすること。古い順に行う。
    pub(super) ready: VecDeque<Step>,
    /// 直前に使った鎖の番号。
    pub(super) chain_number: u64,
    /// `IOSQE_IO_DRAIN` の様子。
    pub(super) draining: Draining,
    /// `IOSQE_IO_DRAIN` で並んだ鎖。古い順に始める。
    pub(super) held: VecDeque<Held>,
    /// 時間切れ以外で、要求を終えるために task_work を持たせるスレッド。
    pub(super) woken: Vec<u32>,
}

/// 答えを待っている `enter`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Waiter {
    /// 待ち始めたときの、終わった時間切れの数。
    pub(super) ended: u32,
    /// 待つのをやめる、起きてからの時刻。
    pub(super) deadline: Option<u64>,
}

/// 開いている輪の全て。全てのプロセスで分け合う。
#[derive(Debug, Default)]
pub(crate) struct Rings(BTreeMap<u64, Instance>, u64, BTreeSet<u32>);

impl Rings {
    /// 新しい固定の番号。
    pub(super) const fn number_pin(&mut self) -> u64 {
        self.1 = self.1.saturating_add(1);
        self.1
    }

    /// スレッド `threads` の要求の答えを置いた (Linux ではそのスレッドの task_work)。待っているそのスレッドは起こされる。
    pub(crate) fn note(&mut self, threads: Vec<u32>) {
        self.2.extend(threads);
    }

    /// `thread` が前に尋ねた後で起こされたか。
    ///
    /// # 契約
    /// - 後: 次に起こされるまで偽 @test(uring::rings_are_waited_on_like_linux)
    pub(crate) fn take_notified(&mut self, thread: u32) -> bool {
        self.2.remove(&thread)
    }

    /// 番号 `id` の固定したページ。
    pub(super) fn pinned(&self, id: u64) -> Option<&Pinned> {
        self.0.values().flat_map(|instance| instance.buffers.iter().flatten().flatten().chain(&instance.retired)).find(|fixed| fixed.id == id).map(|fixed| &fixed.pinned)
    }

    /// 全ての輪が固定しているバイト数。
    pub(super) fn pinned_bytes(&self) -> u64 {
        self.0.values().flat_map(|instance| instance.buffers.iter().flatten().flatten().chain(&instance.retired)).fold(0, |sum, fixed| sum.saturating_add(fixed.pinned.length()))
    }

    /// 登録を解いて、どの待つ要求も指していない固定を取り出す。
    pub(super) fn unused(&mut self) -> Vec<Pinned> {
        let mut unused = Vec::new();
        for instance in self.0.values_mut() {
            let mut kept = Vec::new();
            for fixed in std::mem::take(&mut instance.retired) {
                let uses = |operation: &Operation| matches!(operation, Operation::Transfer { buffer: Buffer::Pinned { pin: Some(pin), .. }, .. } if *pin == fixed.id);
                let used = instance.polls.newest_first().filter_map(|poll| poll.then.as_ref()).map(|then| &then.operation).chain(instance.chained()).any(uses);
                if used {
                    kept.push(fixed);
                } else {
                    unused.push(fixed.pinned);
                }
            }
            instance.retired = kept;
        }
        unused
    }

    pub(super) fn insert(&mut self, number: u64, instance: Instance) {
        self.0.insert(number, instance);
    }

    pub(super) fn get_mut(&mut self, number: u64) -> Option<&mut Instance> {
        self.0.get_mut(&number)
    }

    /// 形。
    pub(super) fn get(&self, number: u64) -> Option<&Instance> {
        self.0.get(&number)
    }

    /// 番号と輪の組。
    pub(super) fn instances(&self) -> impl Iterator<Item = (u64, &Instance)> {
        self.0.iter().map(|(&number, instance)| (number, instance))
    }

    /// 番号と輪の組 (変えられる)。
    pub(super) fn instances_mut(&mut self) -> impl Iterator<Item = (u64, &mut Instance)> {
        self.0.iter_mut().map(|(&number, instance)| (number, instance))
    }

    /// スレッド `thread` が答えを待っている輪の番号。
    pub(super) fn awaited_by(&self, thread: u32) -> Option<u64> {
        self.instances().find(|(_, instance)| instance.waiters.contains_key(&thread)).map(|(number, _)| number)
    }

    /// 使えるようになったら行う要求を出したスレッド。
    pub(crate) fn submitters(&self) -> BTreeSet<u32> {
        let mut threads = BTreeSet::new();
        for (_, instance) in self.instances() {
            for poll in instance.polls.newest_first() {
                if !poll.orphaned && poll.then.is_some() {
                    threads.insert(poll.thread);
                }
            }
            for step in &instance.ready {
                if let Step::Run { thread, .. } = step {
                    threads.insert(*thread);
                }
            }
        }
        threads
    }

    /// 出したスレッドが `alive` でない要求に印を付ける (起こされると取り消される)。そのスレッドの鎖の残りは取り消して、
    /// 答えを置く。置けば `true`。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 残る段のスレッドは全て `alive` @test(uring::rings_talk_over_sockets_like_linux)
    pub(crate) fn leave_orphans<R: Region>(&mut self, space: &mut Space<'_, R>, alive: impl Fn(u32) -> bool) -> Result<bool, End> {
        let mut left = false;
        for (number, instance) in self.instances_mut() {
            instance.polls.orphan(&alive);
            left |= instance.abandon(&alive);
            instance.flush_posts(&mut Window { space: &mut *space, number })?;
        }
        Ok(left)
    }

    /// 新しい答えのある輪の eventfd に知らせる。知らせたものがあれば `true`。
    ///
    /// # 契約
    /// - 拒む: kome の失敗は `Abort`、数が上限の口は扱わない使い方
    /// - 後: 新しい答えは全て知らせた @test(uring::rings_signal_event_counters_like_linux)
    pub(crate) fn announce<R: Region, S: Store>(&mut self, (space, files): (&mut Space<'_, R>, &mut Files<S>)) -> Result<bool, Failure> {
        let mut told = false;
        for (number, instance) in self.instances_mut() {
            let Some(eventfd) = instance.eventfd else { continue };
            if instance.ring.announce(&mut Window { space: &mut *space, number })? {
                files.signal_counter(eventfd).map_err(crate::calls::files::failure)?;
                told = true;
            }
        }
        Ok(told)
    }

    /// 開いている輪が無いか。
    pub(crate) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// どの記述子も指さず、どの番地にも置いていない輪を捨てて、内容を手放す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 残る輪は `open` か `mapped` にある @test(uring::rings_behave_like_linux)
    pub(crate) fn release<R: Region, S: Store>(&mut self, (spaces, files): (&mut Spaces<R>, &mut Files<S>), mapped: &BTreeSet<u64>) -> Result<(), End> {
        let open = files.rings();
        let mut gone = Vec::new();
        for number in self.0.keys() {
            if !open.contains(number) && !mapped.contains(number) && self.0.get(number).is_some_and(|instance| instance.waiters.is_empty()) {
                gone.push(*number);
            }
        }
        for number in gone {
            // (待っていた要求は取り消し、持っていた開いたものを放す)
            let Some(instance) = self.0.remove(&number) else { continue };
            for poll in instance.polls.newest_first() {
                if poll.held {
                    files.unhold(poll.description).map_err(crate::run::broken)?;
                }
            }
            let fixed = instance.buffers.into_iter().flatten().flatten().chain(instance.retired).map(|fixed| fixed.pinned);
            let grouped = instance.mapped.keys().copied().collect::<Vec<u16>>();
            let mut mapped_pages = instance.mapped;
            for pinned in fixed.chain(grouped.iter().filter_map(|group| mapped_pages.remove(group))) {
                spaces.unpin(pinned).map_err(End::from)?;
            }
            let registered = instance.files.map(|table| table.held()).absent(Absent::Omitted, Vec::new());
            for held in instance.eventfd.into_iter().chain(registered) {
                files.unhold(held).map_err(crate::run::broken)?;
            }
            for part in [Part::Rings.index(), Part::Entries.index()].into_iter().chain(instance.pool.parts()) {
                spaces.discard_sparse(Object::Queue { number, part })?;
            }
        }
        Ok(())
    }
}

/// 輪 `number` の分け合うメモリを、番地を通さずに読み書きする窓。
pub(super) struct Window<'w, 'a, R> {
    pub(super) space: &'w mut Space<'a, R>,
    pub(super) number: u64,
}

impl<R: Region> Shared for Window<'_, '_, R> {
    type Failure = Abort;

    fn read(&mut self, part: Part, at: u64, out: &mut [u8]) -> Result<(), Abort> {
        self.space.read_sparse(Object::Queue { number: self.number, part: part.index() }, at, out)
    }

    fn write(&mut self, part: Part, at: u64, data: &[u8]) -> Result<(), Abort> {
        self.space.write_sparse(Object::Queue { number: self.number, part: part.index() }, at, data)
    }
}
