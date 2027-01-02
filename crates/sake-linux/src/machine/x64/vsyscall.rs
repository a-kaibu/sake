//! 古い静的な実行ファイルが呼ぶ、決まった番地の呼び出し (vsyscall)。Linux の `vsyscall=xonly` と同じく、ページは読めず、3 つの入口への
//! 呼び出しだけをカーネルの呼び出しに替えて、呼んだ所へ戻る。

use sake_guestmem::region::Region;
use sake_x64::{Cpu, Reg};

use super::exception::{Exception, FROM_KERNEL};
use crate::calls::Request;
use crate::end::{End, Signal, state};
use crate::machine::Stop;
use crate::mman::ProcessMemory;

/// ページの先頭。
pub(crate) const PAGE: u64 = 0xFFFF_FFFF_FF60_0000;
/// ページの長さ。
pub(crate) const LEN: u64 = 0x1000;

/// gettimeofday・time・getcpu の番号。
const TIME_OF_DAY: u32 = 96;
const SECONDS: u32 = 201;
const CURRENT_PROCESSOR: u32 = 309;

/// 番地の検査に落ちたときに RAX に残る -ENOSYS。
const REFUSED: u64 = 38_u64.wrapping_neg();

/// `cpu.rip` (ページの中) への呼び出しを、カーネルの呼び出しか失敗にする。`task_end` は利用者の番地の終わり。
///
/// # 契約
/// - 拒む: 入口でない番地は SIGSEGV。渡した番地が利用者の番地の外ならその番地の SIGSEGV (SEGV_MAPERR)、書けないか戻り先を読めなければ
///   カーネルの SIGSEGV (RAX は -ENOSYS)
/// - 後: RSP が戻り先を取り出した後で、RIP が戻り先の呼び出しの頼み @test(sake-linux::native x86_64_handlers_run_like_linux)
pub(super) fn enter<R: Region>(cpu: &mut Cpu, memory: &mut ProcessMemory<'_, R>, exception: &mut Exception, task_end: u64) -> Result<Stop, End> {
    let number = match cpu.rip.wrapping_sub(PAGE) {
        0 => TIME_OF_DAY,
        0x400 => SECONDS,
        0x800 => CURRENT_PROCESSOR,
        _ => return Ok(refused(exception)),
    };
    let [first, second] = [cpu.reg(Reg::Rdi), cpu.reg(Reg::Rsi)];
    let written: [(u64, usize); 2] = match number {
        TIME_OF_DAY => [(first, 16), (second, 8)],
        SECONDS => [(first, 8), (0, 0)],
        _ => [(first, 4), (second, 4)],
    };
    for (at, len) in written {
        if at == 0 {
            continue;
        }
        if at >= task_end {
            *exception = Exception { trap: 14, error: 6, address: at, code: 1, at, faulting: true };
            return Ok(Stop::Failed(Signal::SEGMENTATION));
        }
        // (書けるかは、読んだ内容をそのまま書いて確かめる)
        let mut held = [0; 16];
        let part = held.get_mut(..len).ok_or_else(|| state("vsyscall の書き先の長さ"))?;
        if memory.copy_in(at, part)? < len || memory.copy_out(at, part)? < len {
            cpu.set_reg(Reg::Rax, REFUSED);
            return Ok(refused(exception));
        }
    }
    let entry = cpu.rip;
    let mut back = [0; 8];
    let stack = cpu.reg(Reg::Rsp);
    if memory.copy_in(stack, &mut back)? < back.len() {
        return Ok(refused(exception));
    }
    cpu.rip = u64::from_le_bytes(back);
    cpu.set_reg(Reg::Rsp, stack.wrapping_add(8));
    Ok(Stop::Call(Request { number, arguments: [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9].map(|reg| cpu.reg(reg)), pointer: cpu.reg(Reg::Rsp), counter: entry }))
}

/// カーネルが送る SIGSEGV (番号と番地の記録は前の例外のまま)。
const fn refused(exception: &mut Exception) -> Stop {
    *exception = Exception { code: FROM_KERNEL, at: 0, faulting: false, ..*exception };
    Stop::Failed(Signal::SEGMENTATION)
}
