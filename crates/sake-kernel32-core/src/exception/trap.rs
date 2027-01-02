//! 実行器の停止 (CPU の例外) の、Windows の例外の番号と中身。

use sake_cpu::alu::DivideError;
use sake_cpu::f80::Exceptions;
use sake_cpu::fpu::FloatPending;
use sake_cpu::inst::Trap;
use sake_winapi::error::{
    STATUS_ACCESS_VIOLATION, STATUS_BREAKPOINT, STATUS_FLOAT_DIVIDE_BY_ZERO, STATUS_FLOAT_INEXACT_RESULT, STATUS_FLOAT_INVALID_OPERATION, STATUS_FLOAT_MULTIPLE_FAULTS,
    STATUS_FLOAT_MULTIPLE_TRAPS, STATUS_FLOAT_OVERFLOW, STATUS_FLOAT_STACK_CHECK, STATUS_FLOAT_UNDERFLOW, STATUS_ILLEGAL_INSTRUCTION, STATUS_INTEGER_DIVIDE_BY_ZERO,
    STATUS_INTEGER_OVERFLOW, STATUS_PRIVILEGED_INSTRUCTION, STATUS_SINGLE_STEP,
};
use sake_winapi::exception::{Detail, Exception, Touch, Violation};

/// Windows の例外にしない停止。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Untold {
    /// 割り込みの番号。
    Interrupt(u8),
    /// 長すぎる命令。
    TooLong,
}

/// 待っていた隠していない x87 の例外 (#MF) の例外の番号。Windows は一つの番号だけを選ぶ: 無効な演算
/// (SF も立っていればスタックの誤り)、0 での割り算、非正規化数の相手 (無効な演算と同じ番号)、上位桁あふれ、
/// 下位桁あふれ、不正確の順 (guest/mf*.c を Windows 実機で動かした終了コード)。
///
/// # 契約
/// - 後: 待つ例外のうち上の順で最初のものの STATUS_FLOAT_* (無効な演算で SF なら STATUS_FLOAT_STACK_CHECK、非正規化数の相手は STATUS_FLOAT_INVALID_OPERATION)。待つ例外が無ければ不正確と同じ @kani(trap_numbers) @test(sake::guests x87::the_default_host_matches_windows)
const fn float_status(pending: FloatPending) -> u32 {
    let unmasked = pending.unmasked;
    if unmasked.contains(Exceptions::INVALID) && pending.stack_fault {
        return STATUS_FLOAT_STACK_CHECK;
    }
    if unmasked.contains(Exceptions::INVALID) {
        return STATUS_FLOAT_INVALID_OPERATION;
    }
    if unmasked.contains(Exceptions::ZERO_DIVIDE) {
        return STATUS_FLOAT_DIVIDE_BY_ZERO;
    }
    if unmasked.contains(Exceptions::DENORMAL) {
        return STATUS_FLOAT_INVALID_OPERATION;
    }
    if unmasked.contains(Exceptions::OVERFLOW) {
        return STATUS_FLOAT_OVERFLOW;
    }
    if unmasked.contains(Exceptions::UNDERFLOW) {
        return STATUS_FLOAT_UNDERFLOW;
    }
    STATUS_FLOAT_INEXACT_RESULT
}

/// SSE の例外 (#XM) の番号: 隠していない例外が計算の前に見つかるもの (無効な演算・非正規化数の相手・0 での
/// 割り算) なら STATUS_FLOAT_MULTIPLE_TRAPS、計算の後で見つかるもの (上位桁あふれ・下位桁あふれ・不正確)
/// なら STATUS_FLOAT_MULTIPLE_FAULTS (guest/sse.c を Windows 実機で動かした例外の番号)。
///
/// # 契約
/// - 後: `unmasked` に無効な演算・非正規化数の相手・0 での割り算があれば STATUS_FLOAT_MULTIPLE_TRAPS、無ければ STATUS_FLOAT_MULTIPLE_FAULTS @kani(trap_numbers) @test(sake::guests sse::the_default_host_matches_windows)
const fn simd_status(unmasked: Exceptions) -> u32 {
    let before = Exceptions::INVALID.with(Exceptions::DENORMAL).with(Exceptions::ZERO_DIVIDE);
    if unmasked.bits() & before.bits() == 0 { STATUS_FLOAT_MULTIPLE_FAULTS } else { STATUS_FLOAT_MULTIPLE_TRAPS }
}

/// 実行器が止まったときの CPU。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// 止まった番地。
    pub eip: u32,
    /// 止まった訳。
    pub trap: Trap,
    /// 止まった後の MXCSR。
    pub mxcsr: u32,
}

impl Stopped {
    /// 実行器の停止を、ゲストの中の例外にする。Windows の例外にしないものは [`Untold`]。
    ///
    /// # 契約
    /// - 後: 実行器の停止の Windows の例外 (0 除算、桁あふれ、不正な命令、特権命令、ブレークポイント、単一ステップ、x87 の例外、SSE の例外は `mxcsr` を載せて、#GP はアドレス 0xFFFFFFFF の読みのアクセス違反)。ブレークポイントのアドレスは命令の後から 1 を引いた所 (Windows の KiTrap03、guest/seh.golden の break)。割り込みと長すぎる命令は `Err` @kani(trap_numbers) @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sse::the_default_host_matches_windows)
    pub fn exception(self) -> Result<Exception, Untold> {
        let Stopped { eip, trap, mxcsr } = self;
        let plain = |code| Ok(Exception { code, eip, detail: Detail::Plain });
        match trap {
            Trap::DivideError(DivideError::ByZero) => plain(STATUS_INTEGER_DIVIDE_BY_ZERO),
            Trap::DivideError(DivideError::Overflow) | Trap::Overflow => plain(STATUS_INTEGER_OVERFLOW),
            Trap::InvalidOpcode => plain(STATUS_ILLEGAL_INSTRUCTION),
            Trap::Privileged => plain(STATUS_PRIVILEGED_INSTRUCTION),
            Trap::Breakpoint => Ok(Exception { code: STATUS_BREAKPOINT, eip: eip.wrapping_sub(1), detail: Detail::Plain }),
            Trap::SingleStep | Trap::Int1 => plain(STATUS_SINGLE_STEP),
            Trap::FloatError(pending) => plain(float_status(pending)),
            Trap::SimdError(unmasked) => Ok(Exception { code: simd_status(unmasked), eip, detail: Detail::Simd { mxcsr } }),
            Trap::Protection => Ok(Exception { code: STATUS_ACCESS_VIOLATION, eip, detail: Detail::Access(Violation { addr: u32::MAX, access: Touch::Read }) }),
            Trap::Interrupt(vector) => Err(Untold::Interrupt(vector)),
            Trap::TooLong => Err(Untold::TooLong),
        }
    }
}
