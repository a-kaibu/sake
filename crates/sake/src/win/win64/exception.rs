//! x64 のコードの例外を、x64 のプログラムの足したベクタ化されたハンドラへ配る。
//!
//! スタックの下へ CONTEXT (0x4D0 バイト) と EXCEPTION_RECORD (152 バイト) と EXCEPTION_POINTERS を置いてハンドラを呼ぶ。
//! EXCEPTION_CONTINUE_EXECUTION を返せば、ハンドラが書き換えた CONTEXT で続ける。どのハンドラも続けない例外は、x64 の
//! 枠のハンドラ (.pdata) へ進むので [`Unsupported::WideException`] で止まる (guest/x64vectored.golden)。

use kome::ThreadId;
use sake_cpu::Flags;
use sake_x64::{Cpu, Reg};

use crate::end::{End, Exception, Unsupported};
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::callback::Arg;
use crate::win::kernel32::seh::vectored::List;
use crate::win::kernel32::seh::wide_record;
use crate::win::{Env, Windows, state};

use super::gate::{Level, near};

/// CONTEXT のバイト数。
const CONTEXT: usize = 0x4D0;
/// EXCEPTION_RECORD のバイト数。
const RECORD: u64 = 152;
/// 例外の配送が書く ContextFlags (CONTEXT_AMD64 の制御・整数・セグメント・浮動小数点・デバッグ・拡張の状態)。
const CONTEXT_FLAGS: u32 = 0x0010_005F;
const CONTEXT_CONTROL: u32 = 0x0010_0001;
const CONTEXT_INTEGER: u32 = 0x0010_0002;
const CONTEXT_FLOATING_POINT: u32 = 0x0010_0008;
/// 欄の位置。
const FLAGS_AT: usize = 0x30;
const MXCSR_AT: usize = 0x34;
const SEGMENTS_AT: usize = 0x38;
const EFLAGS_AT: usize = 0x44;
const INTEGERS_AT: usize = 0x78;
const RIP_AT: usize = 0xF8;
const FLOAT_AT: usize = 0x100;
/// セグメント CS・DS・ES・FS・GS・SS。
const SEGMENTS: [u16; 6] = [0x33, 0x2B, 0x2B, 0x53, 0x2B, 0x2B];
/// ゲストが書ける RFLAGS のビットと、常に立てる割り込みの許し。
const USER_FLAGS: u32 = 0x003F_4DD7;
const INTERRUPTS: u32 = 0x200;
/// MXCSR の、予約でないビット。
const MXCSR_MASK: u32 = 0xFFFF;
/// EXCEPTION_CONTINUE_EXECUTION。
const CONTINUE_EXECUTION: u32 = 0xFFFF_FFFF;

/// `bytes` の `at` バイト目へ `value` を書く (範囲の外は書かない)。
fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    if let Some(slot) = bytes.get_mut(at..).and_then(|rest| rest.get_mut(..value.len())) {
        slot.copy_from_slice(value);
    }
}

/// `bytes` の `at` バイト目からの `N` バイト (範囲の外は 0)。
fn get<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    bytes.get(at..).and_then(|rest| rest.first_chunk()).copied().unwrap_or([0; N])
}

/// 汎用レジスタの CONTEXT の並び (番号の順) の位置と、そのレジスタ。
fn integers() -> impl Iterator<Item = (usize, Reg)> {
    (0u8..16).map(|number| (INTEGERS_AT.saturating_add(usize::from(number).saturating_mul(8)), Reg::from_bits(number)))
}

/// スレッドの状態 `cpu` の CONTEXT。
///
/// # 契約
/// - 後: ContextFlags が CONTEXT_FLAGS、デバッグレジスタが 0、セグメントが 64 ビットの値、汎用レジスタ・RIP・RFLAGS・MXCSR・FXSAVE の像が `cpu` @test(sake::guests x64vectored::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの状態も並べるだけ
fn encode(cpu: &Cpu) -> Vec<u8> {
    let mut out = vec![0u8; CONTEXT];
    put(&mut out, FLAGS_AT, &CONTEXT_FLAGS.to_le_bytes());
    put(&mut out, MXCSR_AT, &cpu.mxcsr.bits().to_le_bytes()[..]);
    for (at, segment) in SEGMENTS.into_iter().enumerate() {
        put(&mut out, SEGMENTS_AT.saturating_add(at.saturating_mul(2)), &segment.to_le_bytes());
    }
    put(&mut out, EFLAGS_AT, &cpu.flags.bits().to_le_bytes());
    for (at, reg) in integers() {
        put(&mut out, at, &cpu.reg(reg).to_le_bytes());
    }
    put(&mut out, RIP_AT, &cpu.rip.to_le_bytes());
    put(&mut out, FLOAT_AT, &sake_x64::context::saved(cpu, false));
    out
}

/// CONTEXT `bytes` の、その ContextFlags の部分を `cpu` へ読み戻す。
///
/// # 契約
/// - 後: 制御の部分 (RIP・RSP・RFLAGS はゲストが書けるビットに割り込みの許しを立てる)、整数の部分 (RSP を除く)、浮動小数点の部分 (FXSAVE の像。MXCSR は CONTEXT の欄の値) を読み戻す @test(sake::guests x64vectored::the_default_host_matches_windows)
/// - 変える: cpu
/// - 失敗: 何も変えないか、読み戻した所まで
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
fn decode(cpu: &mut Cpu, bytes: &[u8]) {
    let flags = u32::from_le_bytes(get(bytes, FLAGS_AT));
    if flags & CONTEXT_FLOATING_POINT == CONTEXT_FLOATING_POINT {
        let mxcsr = u32::from_le_bytes(get(bytes, MXCSR_AT)) & MXCSR_MASK;
        let mut image: [u8; sake_x64::context::FX_BYTES] = get(bytes, FLOAT_AT);
        put(&mut image, 24, &mxcsr.to_le_bytes());
        // 予約のビットは上で落としたので、読み込みは拒まれない。
        if sake_x64::context::restore(cpu, &image, false).is_err() {
            cpu.mxcsr = sake_cpu::sse::Mxcsr::INIT;
        }
    }
    let rsp = |number: Reg| number == Reg::Rsp;
    if flags & CONTEXT_INTEGER == CONTEXT_INTEGER {
        for (at, reg) in integers().filter(|(_, reg)| !rsp(*reg)) {
            cpu.set_reg(reg, u64::from_le_bytes(get(bytes, at)));
        }
    }
    if flags & CONTEXT_CONTROL == CONTEXT_CONTROL {
        for (at, reg) in integers().filter(|(_, reg)| rsp(*reg)) {
            cpu.set_reg(reg, u64::from_le_bytes(get(bytes, at)));
        }
        cpu.rip = u64::from_le_bytes(get(bytes, RIP_AT));
        cpu.flags = Flags::from_bits(u32::from_le_bytes(get(bytes, EFLAGS_AT)) & USER_FLAGS | INTERRUPTS);
    }
}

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
        let context = rsp.wrapping_sub(u64::try_from(CONTEXT).map_err(|_| state("CONTEXT の長さ"))?) & !15;
        let record = context.wrapping_sub(RECORD) & !15;
        let pointers = record.wrapping_sub(16);
        let mut both = record.to_le_bytes().to_vec();
        both.extend(context.to_le_bytes());
        let process = self.core.process;
        for (at, bytes) in [(context, encode(&cpu)), (record, wide_record(exception).to_vec()), (pointers, both)] {
            if abi::write_bytes(process, env, Va::new(near(cpu.rip, at)?), &bytes).or_fault()?.is_err() {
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
