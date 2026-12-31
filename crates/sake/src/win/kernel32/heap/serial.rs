//! ヒープの錠 (HeapLock・HeapUnlock) と、ヒープを歩く HeapWalk。
//!
//! 錠は HeapLock を呼んだスレッドだけが持ち、重ねて入れる (guest/heaplock.golden の depth.*)。持つ間、他のスレッドの
//! HeapAlloc・HeapReAlloc・HeapFree・HeapValidate・HeapCompact・HeapLock と Local・Global の確保と解放は、空くまで待ってから
//! 初めからやり直す。HeapSize・HeapWalk と HEAP_NO_SERIALIZE の呼び出し、HEAP_NO_SERIALIZE で作ったヒープは待たない。

use core::fmt::Debug;

use sake_kernel32_core::memory::heaps::entry::HeapTurn;
use sake_kernel32_core::memory::heaps::{HEAP_NO_SERIALIZE, Target};
use sake_save::Save;

use crate::win::args::{Flags, HeapHandle};
use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::step::{Arrived, Carried, Carry, Keep};
use crate::win::{Env, Pending, Reply, Windows, state};

/// ヒープ `heap` の呼び出し (旗 `flags`) が、他のスレッドの持つ錠を待つなら、スレッドを止める答え。
///
/// # 契約
/// - 拒む: 合図を作れなければ `Limit`、kome の失敗は `End`
/// - 後: HEAP_NO_SERIALIZE の呼び出しかそれで作ったヒープ、または錠を他のスレッドが持たなければ `None`。他はスレッドを止める答え @test(sake::guests heaplock::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 合図を作った後で止まる
pub fn serialized(ctx: &mut Ctx<'_, '_, Kernel32>, HeapHandle(heap): HeapHandle, Flags(flags): Flags) -> Result<Option<Reply>, End> {
    if flags & HEAP_NO_SERIALIZE != 0 || ctx.dll().heaps.made.get(&heap).is_some_and(|made| made.unserialized) {
        return Ok(None);
    }
    let thread = ctx.thread();
    let process = ctx.process();
    let (win, env) = ctx.whole();
    let Some(lock) = win.own.kernel32.heap_locks.get_mut(&heap).filter(|lock| lock.held_by_other(thread)) else { return Ok(None) };
    lock.block(env, process, thread)?;
    Ok(Some(Reply::Block(Pending::Heap { heap })))
}

impl Carry<Kernel32> for HeapTurn {
    /// # 契約
    /// - 後: [`serialized`] が止めないなら順番は来ている。止めるならスレッドは起こされた後に呼び出しを初めからやり直すので、続きは積まない @test(sake::guests heaplock::the_default_host_matches_windows)
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Kernel32>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let Self(Target { heap, flags }) = self;
        Ok(match serialized(ctx, HeapHandle(heap), Flags(flags))? {
            None => Carried::Now((), keep),
            Some(reply) => Carried::Later(reply),
        })
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("ヒープの順番を待つ呼び出しに続きは無い"))
    }
}

impl Windows {
    /// ヒープ `heap` の錠を待っていたスレッドが起こされた。待つ数から外し、空いたままなら次の一つも起こす (起こした呼び出しは
    /// 錠を持たないこともある)。
    ///
    /// # 契約
    /// - 拒む: そのヒープの錠を待つスレッドが無ければ内部の不変条件の違反、合図を送れなければ `End`
    /// - 後: 待つ数を一つ減らし、空いていて待つスレッドがあれば合図を一つ送る @test(sake::guests heaplock::the_default_host_matches_windows)
    pub(in crate::win) fn heap_waited(&mut self, env: &mut Env<'_>, heap: u32) -> Result<(), End> {
        let lock = self.own.kernel32.heap_locks.get_mut(&heap).ok_or(state("待たれていたヒープの錠が無い"))?;
        lock.waited()?;
        lock.pass(env, self.core.process)
    }
}

