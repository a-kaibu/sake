//! 止まった理由を、OS の例外と報告にする。

use super::*;

/// 終えた実行: 結果と、渡していない出力と、ホスト。
#[derive(Debug)]
pub(crate) struct Stopped<H> {
    pub(crate) outcome: Outcome,
    pub(crate) outputs: Vec<Output>,
    pub(crate) host: H,
}

/// 互換層を作る前に `end` で終えた結果 (命令 0、ホストの今の時刻)。
pub(super) fn early<H: Host>(mut host: H, end: End) -> Stopped<H> {
    let outcome = Outcome { end, steps: 0, time: host.now(), peak_guest_bytes: 0 };
    Stopped { outcome, outputs: Vec::new(), host }
}

/// 待っていた隠していない x87 の例外 (#MF) の例外の番号。Windows は一つの番号だけを選ぶ: 無効な演算
/// (SF も立っていればスタックの誤り)、0 での割り算、非正規化数の相手 (無効な演算と同じ番号)、上位桁あふれ、
/// 下位桁あふれ、不正確の順 (guest/mf*.c を Windows 実機で動かした終了コード)。
///
/// # 契約
/// - 後: 待つ例外のうち上の順で最初のものの STATUS_FLOAT_* (無効な演算で SF なら STATUS_FLOAT_STACK_CHECK、非正規化数の相手は STATUS_FLOAT_INVALID_OPERATION)。待つ例外が無ければ不正確と同じ @test(sake::guests x87::the_default_host_matches_windows)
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
/// - 後: `unmasked` に無効な演算・非正規化数の相手・0 での割り算があれば STATUS_FLOAT_MULTIPLE_TRAPS、無ければ STATUS_FLOAT_MULTIPLE_FAULTS @test(sake::guests sse::the_default_host_matches_windows)
const fn simd_status(unmasked: Exceptions) -> u32 {
    let before = Exceptions::INVALID.with(Exceptions::DENORMAL).with(Exceptions::ZERO_DIVIDE);
    if unmasked.bits() & before.bits() == 0 { STATUS_FLOAT_MULTIPLE_FAULTS } else { STATUS_FLOAT_MULTIPLE_TRAPS }
}

/// 実行器の停止を、ゲストの中の例外にする。`mxcsr` は停止した後の MXCSR。対応範囲に無いものは `Err`。
///
/// # 契約
/// - 拒む: 割り込みと長すぎる命令は `Unsupported`
/// - 後: 実行器の停止の Windows の例外 (0 除算、桁あふれ、不正な命令、特権命令、ブレークポイント、単一ステップ、x87 の例外、SSE の例外は `mxcsr` を載せて、#GP はアドレス 0xFFFFFFFF の読みのアクセス違反)。ブレークポイントのアドレスは命令の後から 1 を引いた所 (Windows の KiTrap03、guest/seh.golden の break) @test(sake::guests seh::the_default_host_matches_windows) @test(sake::guests sse::the_default_host_matches_windows)
pub(crate) fn exception(eip: u32, trap: Trap, mxcsr: u32) -> Result<Exception, End> {
    let plain = |code| Ok(Exception { code, eip, detail: Detail::Plain });
    match trap {
        Trap::DivideError(sake_cpu::alu::DivideError::ByZero) => plain(STATUS_INTEGER_DIVIDE_BY_ZERO),
        Trap::DivideError(sake_cpu::alu::DivideError::Overflow) | Trap::Overflow => plain(STATUS_INTEGER_OVERFLOW),
        Trap::InvalidOpcode => plain(STATUS_ILLEGAL_INSTRUCTION),
        Trap::Privileged => plain(STATUS_PRIVILEGED_INSTRUCTION),
        Trap::Breakpoint => Ok(Exception { code: STATUS_BREAKPOINT, eip: eip.wrapping_sub(1), detail: Detail::Plain }),
        Trap::SingleStep | Trap::Int1 => plain(STATUS_SINGLE_STEP),
        Trap::FloatError(pending) => plain(float_status(pending)),
        Trap::SimdError(unmasked) => Ok(Exception { code: simd_status(unmasked), eip, detail: Detail::Simd { mxcsr } }),
        Trap::Protection => Ok(Exception { code: STATUS_ACCESS_VIOLATION, eip, detail: Detail::Access(Violation { addr: u32::MAX, access: Touch::Read }) }),
        Trap::Interrupt(vector) => Err(End::Unsupported(Unsupported::Interrupt(vector))),
        Trap::TooLong => Err(End::Unsupported(Unsupported::Instruction { eip, bytes: Vec::new() })),
    }
}
