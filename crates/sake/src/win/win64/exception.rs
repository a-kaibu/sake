//! x64 のコードの例外を配る。
//!
//! スタックの下へ CONTEXT (0x4D0 バイト) と EXCEPTION_RECORD (152 バイト) と EXCEPTION_POINTERS を置いて、ベクタ化された
//! ハンドラを呼ぶ。EXCEPTION_CONTINUE_EXECUTION を返せば、ハンドラが書き換えた CONTEXT で続ける。どのハンドラも続けなければ、
//! ゲストの中の x64 の kernelbase.dll の KiUserExceptionDispatcher へ移り、関数の表 (.pdata) の言語のハンドラへ配る
//! (guest/crt/seh64.c)。

use kome::{ExitCode, ThreadId};
use sake_win64::context::{CONTEXT, Frame, Record, Interrupted, decode, encode, machine_frame};
use sake_x64::{Cpu, Reg};

use crate::end::{Detail, End, Exception, Touch, Unsupported, Violation};
use crate::guest::Va;
use crate::pe::Export;
use crate::win::abi::{self, Guest};
use crate::win::callback::Arg;
use crate::win::error::STATUS_ACCESS_VIOLATION;
use crate::win::kernel32::seh::vectored::List;
use crate::win::kernel32::seh::wide_record;
use crate::win::{Env, Windows, state};

use super::gate::{Level, near};

/// EXCEPTION_CONTINUE_EXECUTION。
const CONTINUE_EXECUTION: u32 = 0xFFFF_FFFF;

/// x64 の記録 `record` の例外。
///
/// # 契約
/// - 後: 番号と番地の下の 32 ビット。アクセス違反の二つの引数は触れ方とアドレス @test(a_record_names_its_exception)
///
/// 篩型で絞らない: どの記録も
pub(super) const fn named(record: &Record) -> Exception {
    let [access, addr, ..] = record.information;
    let touch = match access {
        0 => Some(Touch::Read),
        1 => Some(Touch::Write),
        8 => Some(Touch::Execute),
        _ => None,
    };
    let detail = match touch {
        Some(access) if record.code == STATUS_ACCESS_VIOLATION && record.count >= 2 => Detail::Access(Violation { addr: crate::win::calls::return_words_64(addr).0, access }),
        _ => Detail::Plain,
    };
    Exception { code: record.code, eip: crate::win::calls::return_words_64(record.address).0, detail }
}

impl Windows {
    /// x64 のコードで起きた例外 `exception` を配る。
    ///
    /// # 契約
    /// - 拒む: スレッドを続けられないか、プロセスを終えられなければ `End`
    /// - 後: 止まった状態の CONTEXT と記録で [`Windows::present_wide`] @test(sake::guests x64seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env — スタックへ書いた後で止まる
    pub(in crate::win) fn dispatch_wide(&mut self, env: &mut Env<'_>, thread: ThreadId, exception: Exception) -> Result<(), End> {
        self.present_wide(env, thread, wide_record(exception), exception)
    }

    /// 今の状態の CONTEXT と記録 `record` (例外は `exception`) をスタックの下に置いて、ハンドラへ配る。
    ///
    /// # 契約
    /// - 拒む: スレッドを続けられないか、プロセスを終えられなければ `End`
    /// - 後: ベクタ化されたハンドラがあれば先頭を呼び、無ければ言語のハンドラの配送へ移る。置けなければ (スタックが尽きた) プロセスを例外の番号で終える @test(sake::guests x64vectored::the_default_host_matches_windows) @test(sake::guests x64seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env — スタックへ書いた後で止まる
    pub(super) fn present_wide(&mut self, env: &mut Env<'_>, thread: ThreadId, record: [u8; 152], exception: Exception) -> Result<(), End> {
        let cpu = self.task_wide(thread)?.cpu;
        let frame = Frame::below(cpu.reg(Reg::Rsp));
        let pointers = frame.pointers;
        let process = self.core.process;
        let (context, contents) = (encode(&cpu), frame.contents());
        for (at, bytes) in [(frame.context, &context[..]), (frame.record, &record[..]), (pointers, &contents[..])] {
            if abi::write_bytes(process, env, Va::new(near(cpu.rip, at)?), bytes).or_fault()?.is_err() {
                return self.end_wide(env, exception);
            }
        }
        self.task_wide(thread)?.cpu.set_reg(Reg::Rsp, pointers);
        match self.own.kernel32.vectored.following(List::Exceptions, None) {
            Some(handler) => self.call_wide_handler(env, thread, handler, (pointers, exception)),
            None => self.enter_dispatcher(env, thread, (pointers, exception)),
        }
    }

    /// 例外を覚えて、プロセスを例外の番号で終える。
    ///
    /// # 契約
    /// - 拒む: プロセスを終えられなければ `End`
    /// - 後: 例外を覚え、プロセスをその番号で終える @test(sake::win64 an_exception_in_x64_code_ends_the_process)
    /// - 変える: env, self.core
    /// - 失敗: 変えうる self.core — 例外を覚えた後でプロセスを終えられずに止まる
    pub(super) fn end_wide(&mut self, env: &mut Env<'_>, exception: Exception) -> Result<(), End> {
        self.core.exception = Some(exception);
        env.kernel.exit_process(self.core.process, ExitCode::new(u64::from(exception.code)))?;
        Ok(())
    }

    /// `pointers` の EXCEPTION_POINTERS の例外を、ゲストの KiUserExceptionDispatcher へ配る。
    ///
    /// # 契約
    /// - 拒む: 置いた kernelbase.dll に入口が無いか、スレッドを続けられなければ `End`
    /// - 後: CONTEXT の RIP と RSP の機械の枠を積み、記録と CONTEXT を引数に入口へ移る。読めないか積めなければプロセスを例外の番号で終える @test(sake::guests x64seh::the_default_host_matches_windows) @test(sake::win64 an_exception_in_x64_code_ends_the_process)
    /// - 変える: env, self
    /// - 失敗: 変えうる env — スタックへ書いた後で止まる
    fn enter_dispatcher(&mut self, env: &mut Env<'_>, thread: ThreadId, (pointers, exception): (u64, Exception)) -> Result<(), End> {
        let (base, exports) = self.win64.userland.as_ref().ok_or(state("x64 の kernelbase.dll が無い"))?;
        let Some(&Export::Code(rva)) = exports.by_name("KiUserExceptionDispatcher") else { return Err(state("例外の配送の入口が無い")) };
        let dispatcher = u64::from(base.wrapping_add(rva));
        let process = self.core.process;
        let rip = self.task_wide(thread)?.cpu.rip;
        let Ok([record, context]) = abi::read_value::<[u64; 2]>(process, env, Va::new(near(rip, pointers)?)).or_fault()? else { return self.end_wide(env, exception) };
        let Ok(bytes) = abi::read_vec(process, env, Va::new(near(rip, context)?), CONTEXT).or_fault()? else { return self.end_wide(env, exception) };
        let mut at_fault = self.task_wide(thread)?.cpu;
        decode(&mut at_fault, &bytes);
        let (top, frame) = machine_frame(pointers, Interrupted { rip: at_fault.rip, flags: at_fault.flags.bits(), rsp: at_fault.reg(Reg::Rsp) });
        if abi::write_bytes(process, env, Va::new(near(rip, top.wrapping_add(32))?), &frame).or_fault()?.is_err() {
            return self.end_wide(env, exception);
        }
        let cpu = &mut self.task_wide(thread)?.cpu;
        for (reg, value) in [(Reg::Rsp, top), (Reg::Rcx, record), (Reg::Rdx, context)] {
            cpu.set_reg(reg, value);
        }
        cpu.rip = dispatcher;
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// 番号 `number` のハンドラ `handler` を、`pointers` の EXCEPTION_POINTERS を渡して呼ぶ。
    ///
    /// # 契約
    /// - 拒む: スタックへ書けなければ `Unsupported::WideException`、スレッドを続けられなければ `End`
    /// - 後: ハンドラが戻る所を [`Level::Vectored`] に覚えて呼ぶ @test(sake::guests x64vectored::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env — スタックへ書いた後で止まる
    fn call_wide_handler(&mut self, env: &mut Env<'_>, thread: ThreadId, (number, handler): (u32, u32), (pointers, exception): (u64, Exception)) -> Result<(), End> {
        self.task_wide(thread)?.cpu.set_reg(Reg::Rsp, pointers);
        if self.enter_wide(env, thread, handler, &[Arg::Pointer(pointers)])?.is_err() {
            return Err(End::Unsupported(Unsupported::WideException(exception)));
        }
        if let Some(level) = self.task_wide(thread)?.levels.last_mut() {
            *level = Level::Vectored { number, pointers, exception };
        }
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// x64 のコードが手続きの戻り先の入口に来た。ベクタ化されたハンドラの中なら、その答えに従う。
    ///
    /// # 契約
    /// - 拒む: CONTEXT を読めなければ `Unsupported::WideException`
    /// - 後: ハンドラの中でなければ偽で、何も変えない。中なら真で、EXCEPTION_CONTINUE_EXECUTION なら CONTEXT で続け、他は次のハンドラを呼び、最後なら言語のハンドラの配送へ移る @test(sake::guests x64vectored::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 段を降りた後で止まる
    pub(super) fn handler_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, cpu: &Cpu) -> Result<bool, End> {
        let task = self.task_wide(thread)?;
        let Some(&Level::Vectored { number, pointers, exception }) = task.levels.last() else { return Ok(false) };
        task.levels.pop();
        let unhandled = End::Unsupported(Unsupported::WideException(exception));
        let (answer, _) = crate::win::calls::return_words_64(cpu.reg(Reg::Rax));
        if answer != CONTINUE_EXECUTION {
            match self.own.kernel32.vectored.following(List::Exceptions, Some(number)) {
                Some(next) => self.call_wide_handler(env, thread, next, (pointers, exception))?,
                None => self.enter_dispatcher(env, thread, (pointers, exception))?,
            }
            return Ok(true);
        }
        let process = self.core.process;
        let at = near(cpu.rip, pointers.wrapping_add(8))?;
        let Ok(context) = abi::read_value::<u64>(process, env, Va::new(at)).or_fault()? else { return Err(unhandled) };
        let Ok(bytes) = abi::read_vec(process, env, Va::new(near(cpu.rip, context)?), CONTEXT).or_fault()? else { return Err(unhandled) };
        decode(&mut self.task_wide(thread)?.cpu, &bytes);
        env.kernel.continue_thread(thread)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use sake_win64::context::{PARAMETERS, Record};

    use super::named;
    use crate::end::{Detail, Touch, Violation};

    #[test]
    fn a_record_names_its_exception() {
        let mut information = [0; PARAMETERS];
        information[..2].copy_from_slice(&[1, 0x1_0000_0010]);
        for (code, count, detail) in [(0xC000_0005, 2, Detail::Access(Violation { addr: 0x10, access: Touch::Write })), (0xC000_0005, 1, Detail::Plain), (0xE06D_7363, 2, Detail::Plain)] {
            let exception = named(&Record { code, flags: 0, address: 0x40_1000, count, information });
            assert_eq!((exception.code, exception.eip, exception.detail), (code, 0x40_1000, detail));
        }
    }
}
