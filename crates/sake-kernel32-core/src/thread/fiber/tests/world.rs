//! ファイバーの関数を受ける模型のプロセス: スレッドごとの環境とスタック、ヒープ、取ったスタックの一覧。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId, ThreadId};
use proptest::prelude::*;
use sake_cpu::{Cpu, Reg, Regs};
use sake_mem::guest::{PageLen, Va};
use sake_ordered::BTreeMap;
use sake_pe::StackSizes;
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::exception::thread::broken;
use crate::thread::fiber::{Fibered, Fibers, Floats, NOT_A_FIBER, Running, TEB_FIBER};
use crate::thread::fls::{Fls, Index};

/// スレッドの環境を並べる所と間隔。
const ENVIRONMENTS: u32 = 0x100;
const SPACING: u32 = 0x40;
/// 初めのスタックを置く番地。
const STACKS: u32 = 0x100_0000;
/// 例外の登録の底のハンドラ。
pub(super) const BOTTOM: u32 = 0x9000_0030;
/// 後始末の関数。
pub(super) const CLEANUP: u32 = 0x40_0000;

/// 模型のスレッド。
pub(super) struct Thread {
    id: ThreadId,
    pub(super) cpu: Cpu,
    stack: Va,
    pub(super) callbacks: Vec<u32>,
}

/// 模型のプロセス。
pub(super) struct World {
    pub(super) heap: SoleHeap,
    pub(super) threads: Vec<Thread>,
    /// 関数を呼ぶスレッド。
    pub(super) caller: usize,
    pub(super) fibers: Fibers<u32>,
    pub(super) fls: Fls<ThreadId>,
    pub(super) slot: Index,
    /// 取って放していないスタック。
    pub(super) stacks: BTreeMap<u32, u32>,
    /// あと何回スタックを取れるか。
    pub(super) room: u32,
    born: u32,
}

/// 切り替えの前後で比べる、ファイバーごとのもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Held {
    pub(super) regs: Regs,
    /// 例外の登録の先頭と、スタックの上の端と下の端。
    pub(super) edges: [u32; 3],
    pub(super) stack: Va,
    pub(super) callbacks: Vec<u32>,
    pub(super) value: Option<u64>,
}

sake_winapi::forward_memory!(World, heap);

impl World {
    /// `threads` 個のスレッドが、それぞれのスタックで動いているプロセス。
    pub(super) fn new(threads: u32) -> Result<Self, TestCaseError> {
        let mut fls = Fls::default();
        let slot = fls.alloc(CLEANUP).map_err(|full| TestCaseError::fail(format!("{full:?}")))?;
        let mut world = World {
            heap: SoleHeap::new(), threads: Vec::new(), caller: 0, fibers: Fibers::default(), fls, slot, stacks: BTreeMap::new(), room: u32::MAX, born: 0,
        };
        for _ in 0..threads {
            let thread = world.begin()?;
            world.threads.push(thread);
            world.caller = world.threads.len().saturating_sub(1);
            world.show()?;
        }
        Ok(world)
    }

    /// 新しいスレッド。
    fn begin(&mut self) -> Result<Thread, TestCaseError> {
        let len = PageLen::granules(0x1_0000).ok_or_else(|| TestCaseError::fail("大きさ"))?;
        let stack = self.reserve(len)?.ok_or_else(|| TestCaseError::fail("スタックが無い"))?;
        self.born = self.born.saturating_add(1);
        // セグメントの基底はスレッドのもので、切り替えで替わらない。
        let mut cpu = Cpu::new(0);
        (cpu.fs_base, cpu.gs_base) = (self.born, self.born);
        Ok(Thread { id: ThreadId::saved(self.born, NonZeroU32::MIN, InstanceId::new(1)), cpu, stack, callbacks: Vec::new() })
    }

    /// 今のスレッドの環境に、始めの欄を書く。
    fn show(&mut self) -> Result<(), TestCaseError> {
        let stack = self.now()?.stack.get();
        let at = self.environment()?;
        Ok(Guest::sole(self).write_words(at, &[u32::MAX, stack.saturating_add(0x1_0000), stack, 0, NOT_A_FIBER])?)
    }

    /// 今のスレッドが終わり、同じ環境の所で新しいスレッドが始まる。
    pub(super) fn exit(&mut self) -> Result<(), TestCaseError> {
        let (id, stack) = (self.now()?.id, self.now()?.stack);
        self.fls.forget(id);
        self.fibers.thread_exited(id);
        self.unmap(stack)?;
        let next = self.begin()?;
        *self.now()? = next;
        self.show()
    }

    /// 今のスレッド。
    pub(super) fn now(&mut self) -> Result<&mut Thread, TestCaseError> {
        self.threads.get_mut(self.caller).ok_or_else(|| TestCaseError::fail("スレッドが無い"))
    }

    /// 今のスレッドの環境の、今のファイバーの欄。
    pub(super) fn shown(&mut self) -> Result<u32, TestCaseError> {
        let at = self.environment()?.wrapping_add(TEB_FIBER);
        let [shown] = Guest::sole(self).words(at)?;
        Ok(shown)
    }

    /// 今のスレッドの、ファイバーごとのもの。
    pub(super) fn held(&mut self) -> Result<Held, TestCaseError> {
        let at = self.environment()?;
        let edges = Guest::sole(self).words(at)?;
        let (id, slot) = (self.now()?.id, self.slot);
        let value = self.fls.get(id, slot);
        let now = self.now()?;
        Ok(Held { regs: now.cpu.regs, edges, stack: now.stack, callbacks: now.callbacks.clone(), value })
    }

    /// 今のスレッドの制御の値。
    pub(super) fn floats(&mut self) -> Result<Floats, TestCaseError> {
        Ok(Floats::of(&self.now()?.cpu))
    }

    /// 今のスレッドで少し実行する: `value` を、ファイバーごとの全てのものに残す。
    pub(super) fn work(&mut self, value: u16) -> Result<(), TestCaseError> {
        let at = self.environment()?;
        Guest::sole(self).write_words(at, &[u32::from(value)])?;
        let (id, slot) = (self.now()?.id, self.slot);
        self.fls.set(id, slot, u64::from(value).saturating_add(1));
        let now = self.now()?;
        now.cpu.set_reg(Reg::Eax, u32::from(value));
        now.cpu.fpu.set_control(value);
        now.cpu.sse.set_mxcsr_bits(value);
        now.callbacks.push(u32::from(value));
        Ok(())
    }
}

impl Blocks for World {
    fn process(&self) -> ProcessId {
        self.heap.process()
    }

    fn take(&mut self, size: u32, zeroed: bool) -> Result<Option<u32>, Halt> {
        self.heap.take(size, zeroed)
    }

    fn give(&mut self, start: u32) -> Result<bool, Halt> {
        self.heap.give(start)
    }

    fn size(&mut self, start: u32) -> Result<Option<u32>, Halt> {
        self.heap.size(start)
    }

    fn keep_error(&mut self, error: WinError) -> Result<(), Halt> {
        self.heap.keep_error(error)
    }
}

impl Fibered for World {
    type Saved = u32;

    fn thread(&self) -> ThreadId {
        self.threads.get(self.caller).map_or(ThreadId::saved(0, NonZeroU32::MIN, InstanceId::new(1)), |thread| thread.id)
    }

    fn environment(&self) -> Result<Va, Halt> {
        let index = u32::try_from(self.caller).map_err(|_| broken("スレッドの番号"))?;
        Ok(Va::new(ENVIRONMENTS.saturating_add(index.saturating_mul(SPACING))))
    }

    fn running(&mut self) -> Result<Running<'_, u32>, Halt> {
        let thread = self.threads.get_mut(self.caller).ok_or(broken("スレッドが無い"))?;
        Ok(Running { cpu: &mut thread.cpu, stack: &mut thread.stack, callbacks: &mut thread.callbacks })
    }

    fn fibers(&mut self) -> &mut Fibers<u32> {
        &mut self.fibers
    }

    fn fls(&mut self) -> &mut Fls<ThreadId> {
        &mut self.fls
    }

    fn stack_sizes(&self) -> StackSizes {
        StackSizes { reserve: 0x1_0000, commit: 0x1000 }
    }

    fn bottom(&self) -> u32 {
        BOTTOM
    }

    fn reserve(&mut self, len: PageLen) -> Result<Option<Va>, Halt> {
        let Some(room) = self.room.checked_sub(1) else { return Ok(None) };
        self.room = room;
        let base = self.stacks.last_key_value().map_or(STACKS, |(base, len)| base.saturating_add(*len));
        self.stacks.insert(base, len.get());
        // 読み書きできるのは、始めの形を置く上の端だけ。
        let top = base.saturating_add(len.get());
        self.heap.memory.extend((top.saturating_sub(16)..top).map(|at| (at, 0xCC)));
        Ok(Some(Va::new(base)))
    }

    fn unmap(&mut self, allocation: Va) -> Result<(), Halt> {
        self.stacks.remove(&allocation.get()).map(drop).ok_or(broken("取っていないスタック"))
    }
}
