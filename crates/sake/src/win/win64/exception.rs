//! x64 のコードの例外を、x64 のプログラムの足したベクタ化されたハンドラへ配る。
//!
//! スタックの下へ CONTEXT (0x4D0 バイト) と EXCEPTION_RECORD (152 バイト) と EXCEPTION_POINTERS を置いてハンドラを呼ぶ。
//! EXCEPTION_CONTINUE_EXECUTION を返せば、ハンドラが書き換えた CONTEXT で続ける。どのハンドラも続けない例外は、x64 の
//! 枠のハンドラ (.pdata) へ進むので [`Unsupported::WideException`] で止まる (guest/x64vectored.golden)。

use kome::ThreadId;
use sake_win64::context::{CONTEXT, Frame, decode, encode};
use sake_x64::{Cpu, Reg};

use crate::end::{End, Exception, Unsupported};
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::callback::Arg;
use crate::win::kernel32::seh::vectored::List;
use crate::win::kernel32::seh::wide_record;
use crate::win::{Env, Windows, state};

use super::gate::{Level, near};

/// EXCEPTION_CONTINUE_EXECUTION。
const CONTINUE_EXECUTION: u32 = 0xFFFF_FFFF;

impl Windows {
    /// x64 のコードで起きた例外 `exception` を配るベクタ化されたハンドラがあるか。
    ///
    /// # 契約
    /// - 後: x64 のコードの中で、例外のハンドラが一つでも足してあれば真 @test(sake::guests x64vectored::the_default_host_matches_windows) @test(sake::win64 an_exception_in_x64_code_is_named)
    pub(in crate::win) fn wide_watched(&mut self, thread: ThreadId) -> bool {
        self.inside_wide(thread) && self.own.kernel32.vectored.following(List::Exceptions, None).is_some()
    }

    /// x64 のコードの例外 `exception` を、先頭のベクタ化されたハンドラから配る。
    ///
    /// # 契約
    /// - 前: [`Windows::wide_watched`] が真 @caller
    /// - 拒む: 状態を置けないか、スレッドを続けられなければ `End`
    /// - 後: スタックの下に CONTEXT・EXCEPTION_RECORD・EXCEPTION_POINTERS を置いて先頭のハンドラを呼ぶ。置けなければ `Unsupported::WideException` @test(sake::guests x64vectored::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env — スタックへ書いた後で止まる
    pub(in crate::win) fn dispatch_wide(&mut self, env: &mut Env<'_>, thread: ThreadId, exception: Exception) -> Result<(), End> {
        let unhandled = End::Unsupported(Unsupported::WideException(exception));
        let cpu = self.task_wide(thread)?.cpu;
        let rsp = cpu.reg(Reg::Rsp);
        let frame = Frame::below(rsp);
        let pointers = frame.pointers;
        let process = self.core.process;
        let (context, record, contents) = (encode(&cpu), wide_record(exception), frame.contents());
        for (at, bytes) in [(frame.context, &context[..]), (frame.record, &record[..]), (pointers, &contents[..])] {
            if abi::write_bytes(process, env, Va::new(near(cpu.rip, at)?), bytes).or_fault()?.is_err() {
                return Err(unhandled);
            }
        }
        self.task_wide(thread)?.cpu.set_reg(Reg::Rsp, pointers);
        let (number, handler) = self.own.kernel32.vectored.following(List::Exceptions, None).ok_or(state("ベクタ化されたハンドラが無い"))?;
        self.call_wide_handler(env, thread, (number, handler), (pointers, exception))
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
    /// - 拒む: 続けないと答えた最後のハンドラか、CONTEXT を読めなければ `Unsupported::WideException`
    /// - 後: ハンドラの中でなければ偽で、何も変えない。中なら真で、EXCEPTION_CONTINUE_EXECUTION なら CONTEXT で続け、他は次のハンドラを呼ぶ @test(sake::guests x64vectored::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 段を降りた後で止まる
    pub(super) fn handler_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, cpu: &Cpu) -> Result<bool, End> {
        let task = self.task_wide(thread)?;
        let Some(&Level::Vectored { number, pointers, exception }) = task.levels.last() else { return Ok(false) };
        task.levels.pop();
        let unhandled = End::Unsupported(Unsupported::WideException(exception));
        let (answer, _) = crate::win::calls::return_words_64(cpu.reg(Reg::Rax));
        if answer != CONTINUE_EXECUTION {
            let Some(next) = self.own.kernel32.vectored.following(List::Exceptions, Some(number)) else { return Err(unhandled) };
            self.call_wide_handler(env, thread, next, (pointers, exception))?;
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
