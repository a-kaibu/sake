//! スレッドの関数。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_geom::Span;
use sake_guestmem::region::Region;
use sake_mac_core::locals::{Variables, asked};
use sake_mac_core::thread::{Destructor, Specific};
use sake_mac_core::threads::{GUARD, Id, Joined, Refused, STACK, Stack};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::super::{Service, Stop};
use super::{Done, sorting};
use crate::end::Case;
use crate::mman;

/// 資源の足りない errno (EAGAIN)。
const AGAIN: u64 = 35;
/// mmap の読み書きの権限と、名前の無い自分だけの対応。
const READ_WRITE: u32 = 3;
const PRIVATE_ANONYMOUS: u32 = 0x1002;

/// 一つのスレッドだけの libSystem の状態。
#[derive(Clone, Debug, Default)]
pub struct Local {
    /// そのスレッドの `pthread_t`。
    pub(super) id: Id,
    /// 鍵の値と後始末の進み。
    pub(super) specific: Specific,
    /// スレッドごとの変数。
    pub(super) variables: Variables,
    /// 途中の `qsort`。比較関数の中の `qsort` は後ろに積む。
    pub(super) sorts: Vec<sorting::Sorting>,
    /// 途中の `hash_search`。置き換えの関数の中の呼び出しは後ろに積む。
    pub(super) searches: Vec<super::strhash::Found>,
    /// 途中の `_Unwind_*`。後始末の中の呼び出しは後ろに積む。
    pub(super) unwinds: Vec<super::unwinding::Unwinding>,
    /// 途中の `nanosleep` が起きる時刻。
    pub(super) sleeping: Option<u64>,
    /// 途中の `pthread_cond_timedwait`。
    pub(super) waking: Option<super::conditions::Waking>,
}

impl Local {
    /// `nanosleep` の途中か。
    pub(crate) const fn sleeps(&self) -> bool {
        self.sleeping.is_some()
    }
}

/// 作るスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spawned {
    /// `pthread_t`。
    pub id: Id,
    /// 始まりの番地。
    pub entry: u64,
    /// スタックの上端。
    pub top: u64,
    /// 始めの関数。
    pub start: u64,
    /// その引数。
    pub argument: u64,
}

impl Local {
    /// スレッド `id` の始まりの状態。
    pub(crate) fn of(id: Id) -> Local {
        Local { id, ..Local::default() }
    }
}

/// `pthread_join` が受けないときの戻り値 (errno は変えない)。
const fn number(refused: Refused) -> u64 {
    match refused {
        Refused::NoThread => 3,
        Refused::Itself => 11,
        Refused::Taken | Refused::Detached => 22,
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 次に呼ぶ後始末の関数。無ければ 0。
    pub(super) fn destructor(&mut self) -> Done {
        match self.libc.local.specific.next_destructor(&self.libc.keys) {
            Some(Destructor { at, value }) => Done::Destroy { at, value },
            None => Done::Value(0),
        }
    }

    /// `descriptor` (`{thunk, key, offset}`) の変数の、今のスレッドでの番地。最初に使うときに、始まりの値の写しを作る。
    /// 変数の無いと言うファイルの記述子は、呼ぶと `abort` する。
    pub(super) fn thread_variable(&mut self, descriptor: u64) -> Result<Done, Stop> {
        let offset = self.word(descriptor.wrapping_add(16))?;
        if let Some(at) = self.libc.local.variables.address(offset) {
            return Ok(Done::Value(at));
        }
        let Some(template) = self.libc.template else { return Ok(Done::Abort) };
        let length = usize::try_from(template.len).map_err(|_| Stop::Unmeasured(Case::Heap))?;
        let raw = self.allocate(asked(&template))?;
        if raw == 0 {
            return Err(Stop::Unmeasured(Case::Heap));
        }
        let at = self.libc.local.variables.place(raw, &template).ok_or(Stop::Unmeasured(Case::Heap))?;
        let initial = self.take(template.start, length)?;
        if initial.len() < length || self.memory.copy_out(self.files, at, &initial)? < initial.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(Done::Value(at.wrapping_add(offset)))
    }

    /// 今のスレッドが終わるときに次に呼ぶ `_tlv_atexit` の関数。無ければ 0。
    pub(super) fn next_variable_function(&mut self) -> Done {
        match self.libc.local.variables.next_function() {
            Some(Destructor { at, value }) => Done::Destroy { at, value },
            None => Done::Value(0),
        }
    }

    /// `NSLog` の行に書く今のスレッドの番号。最初のスレッドはプロセスの番号と同じ。他は、スタックの上端の頁の番号。
    pub(in crate::calls) fn thread_number(&self, process: u32) -> u64 {
        let id = self.libc.local.id.0;
        if self.libc.threads.created(self.libc.local.id) { id / 4096 } else { u64::from(process) }
    }

    /// 今のスレッドが `value` を返して終わる。
    pub(super) fn thread_over(&mut self, value: u64) -> Result<Done, Stop> {
        if let Some(raw) = self.libc.local.variables.release() {
            self.libc.heap.release(raw);
        }
        // (切り離したスレッドは、もうゲストの命令を実行しないので、スタックをここで返す)
        if let Some(stack) = self.libc.threads.finish(self.libc.local.id, value) {
            self.unmap_stack(stack)?;
        }
        Ok(Done::Over)
    }

    /// `pthread_create(thread, attributes, start, argument)`。
    pub(super) fn create_thread(&mut self, cpu: &Cpu, thread: u64, attributes: u64) -> Result<Done, Stop> {
        // (libSystem は、四つめの引数を R10 に、作るスレッドの始まりの番地を R8 に置く)
        let [start, argument, entry] = [Reg::Rdx, Reg::R10, Reg::R8].map(|reg| cpu.reg(reg));
        let size = if attributes == 0 { STACK } else { self.stack_asked(attributes)? };
        let request = mman::Request { at: 0, size: GUARD.saturating_add(size), protection: READ_WRITE, flags: PRIVATE_ANONYMOUS, fd: -1, offset: 0 };
        let bottom = match self.memory.map(self.files, request) {
            Ok(bottom) => bottom,
            Err(mman::Failure::NoMemory) => return Ok(Done::Value(AGAIN)),
            Err(other) => return Err(other.into()),
        };
        self.memory.unmap(Span { start: bottom, len: GUARD })?;
        let stack = bottom.wrapping_add(GUARD);
        let top = stack.wrapping_add(size);
        let id = Id(top);
        self.store(thread, &id.0.to_le_bytes())?;
        self.libc.threads.add(id, Stack { base: stack, size });
        Ok(Done::Spawn(Spawned { id, entry, top, start, argument }))
    }

    /// `pthread_join(thread, value)`。
    pub(super) fn join_thread(&mut self, thread: u64, at: u64) -> Result<Done, Stop> {
        Ok(match self.libc.threads.join(self.libc.local.id, Id(thread)) {
            Ok(Joined::Over { value, stack }) => {
                self.unmap_stack(stack)?;
                if at != 0 {
                    self.store(at, &value.to_le_bytes())?;
                }
                Done::Value(0)
            }
            Ok(Joined::Running) => Done::Blocked,
            // (切り離したスレッドを待つ形は確かめていない)
            Err(Refused::Detached) => return Err(Stop::Unmeasured(Case::Address)),
            Err(refused) => Done::Value(number(refused)),
        })
    }
}
