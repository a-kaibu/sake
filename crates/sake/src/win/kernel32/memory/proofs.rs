//! FlushInstructionCache の答え (`flush_answer`) の性質。Windows 実機との照合は guest/flushic.c の縦断試験。

use super::flush_answer;

/// どのプロセスのハンドルと範囲でも TRUE。
#[kani::proof]
#[kani::unwind(1)]
fn flush_instruction_cache_true() {
    let (process, base, size): (u32, u32, u32) = kani::any();
    assert_eq!(flush_answer(process, base, size), 1);
}
