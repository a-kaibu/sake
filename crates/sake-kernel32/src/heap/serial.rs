//! ヒープの錠 (HeapLock・HeapUnlock) と、ヒープを歩く HeapWalk。
//!
//! 錠は HeapLock を呼んだスレッドだけが持ち、重ねて入れる (guest/heaplock.golden の depth.*)。持つ間、他のスレッドの
//! HeapAlloc・HeapReAlloc・HeapFree・HeapValidate・HeapCompact・HeapLock と Local・Global の確保と解放は、空くまで待ってから
//! 初めからやり直す。HeapSize・HeapWalk と HEAP_NO_SERIALIZE の呼び出し、HEAP_NO_SERIALIZE で作ったヒープは待たない。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::{Flags, HeapHandle};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::heap::serial::serialized;
use sake_kernel32_core::memory::heaps::PROCESS_HEAP;

/// プロセスのヒープの錠を他のスレッドが持つなら、待つ答え。Local と Global のメモリが使う。
///
/// # Errors
/// kome の失敗。
pub fn serialized_process(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Option<Reply>, End> {
    serialized(ctx, HeapHandle(PROCESS_HEAP), Flags(0))
}
