//! スレッドのレジスタを読む関数 (kernel32 の `GetThreadContext`・32 ビットの `RtlCaptureContext`)。
//!
//! Windows 実機 (808、guest/suspend.golden) で測った規則: 旗の部分だけを書き、旗に CONTEXT_i386 (0x10000) を足す (足りない旗でも
//! 読める)。まだ動いていないスレッドは、EIP がシステムの中、EAX が開始関数、EBX が引数、他の汎用レジスタが 0。API の中のスレッドは EIP が
//! システムの中で、ESP が呼んだ所のすぐ下。拡張の部分は XMM7 までを書く。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_cpu::{Cpu, Reg};
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::running::{Aimed, Running, aimed};
use super::{lost, refused};
use crate::cases::Kernel32Case;
use crate::counts::BitAt;
use crate::exception::context::{CONTEXT_I386, encode, part};
use crate::thread::access::CURRENT_THREAD;

/// ContextFlags の CONTEXT_XSTATE の部分 (この大きさの CONTEXT には欄が無い)。
const XSTATE: u32 = 0x40;
/// CONTEXT を読む権利 (THREAD_GET_CONTEXT)。
const GET_CONTEXT: u32 = 0x8;

/// RtlCaptureContext が書く ContextFlags (CONTEXT_i386 に制御・整数・セグメント、guest/rtlcapture.golden)。
const CAPTURED_FLAGS: u32 = 0x0001_0007;
/// RtlCaptureContext が書く欄の範囲: ContextFlags、四つの区画のレジスタの下の 16 ビット、Edi から SegCs の下の 16 ビットまで、
/// EFlags から SegSs の下の 16 ビットまで (guest/rtlcapture.golden)。
const CAPTURED: [(usize, usize); 7] = [(0, 4), (0x8C, 0x8E), (0x90, 0x92), (0x94, 0x96), (0x98, 0x9A), (0x9C, 0xBE), (0xC0, 0xCA)];

/// レジスタを読む関数の触る所。
pub trait Registers: Running {
    /// 呼んだプロセスのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 止まっているスレッド `thread` の、デバッガから見えるレジスタ。
    ///
    /// # Errors
    /// スレッドの状態が無い内部の障害。
    fn seen(&self, thread: ThreadId) -> Result<Cpu, Halt>;
}

/// `GetThreadContext(スレッド, CONTEXT)`。
///
/// # 契約
/// - 拒む: 旗を読めないか書けない CONTEXT、[`part`] の測っていない旗、止まっていない他のスレッド (測っていない)、[`aimed`] の拒むものは扱わない使い方
/// - 後: 旗の部分の欄と、CONTEXT_i386 を足した旗を書いて TRUE で、最後のエラーを変えない。CONTEXT_XSTATE の旗は ERROR_INVALID_PARAMETER、終わったスレッドは ERROR_GEN_FAILURE、THREAD_GET_CONTEXT の無いハンドルは ERROR_ACCESS_DENIED、スレッドでないハンドルは ERROR_INVALID_HANDLE で FALSE (何も書かない) @test(only_the_asked_parts_are_written) @test(sake::guests suspend::the_default_host_matches_windows) @test(sake::guests procthr::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn get_thread_context(state: &mut dyn Registers, (handle, context): (Handle, Va)) -> Result<Answer, Halt> {
    let current = state.current();
    let thread = match aimed(state, current, handle, GET_CONTEXT)? {
        Aimed::Live(thread) => thread,
        Aimed::Exited => return Ok(Answer::fail(WinError::GEN_FAILURE, 0)),
        Aimed::Forbidden => return Ok(Answer::fail(WinError::ACCESS_DENIED, 0)),
        Aimed::NotThread => return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
    };
    if handle != CURRENT_THREAD && thread != current && state.suspend_count(thread)? == 0 {
        return Err(refused(Kernel32Case::ContextOfRunningThread));
    }
    let flags = u32::from_le_bytes(refuse_fault(state.guest().read(context), Kernel32Case::UnreadablePlace)?);
    if flags & XSTATE != 0 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let seen = state.seen(thread)?;
    let whole = encode(&seen, seen.eip);
    let mut pieces = vec![(0, (flags | CONTEXT_I386).to_le_bytes().to_vec())];
    for bit in 0..32 {
        let asked = BitAt(bit).mask();
        if flags & asked == 0 || asked == CONTEXT_I386 {
            continue;
        }
        let (from, to) = part(asked).ok_or(refused(Kernel32Case::ContextPartUnmeasured))?;
        let fields = whole.get(from..to).ok_or(lost("CONTEXT の部分の範囲"))?;
        pieces.push((u32::try_from(from).map_err(|_| lost("CONTEXT の部分の位置"))?, fields.to_vec()));
    }
    for (at, bytes) in pieces {
        refuse_fault(state.guest().write(Va::new(context.get().wrapping_add(at)), &bytes), Kernel32Case::UnwritablePlace)?;
    }
    Ok(Answer::new(1))
}

/// 32 ビットの `RtlCaptureContext(CONTEXT)`。呼んだ関数を呼んだ所の状態を書く: Ebp は今の EBP の指す語、Eip はその次の語、
/// Esp はその二語の後ろで、他のレジスタは今のまま。EBP の指す先を読めなければ、その番地の access violation。
///
/// # 契約
/// - 拒む: 書けない CONTEXT は扱わない使い方
/// - 後: [`CAPTURED`] の欄だけを書き、EAX は書いた Esp @test(the_callers_frame_is_captured) @test(sake::guests rtlcapture::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn capture_context(state: &mut dyn Registers, (context,): (Va,)) -> Result<Answer, Halt> {
    let current = state.current();
    let mut cpu = state.seen(current)?;
    let frame = cpu.reg(Reg::Ebp);
    let [ebp, eip] = state.guest().words(Va::new(frame))?;
    cpu.set_reg(Reg::Ebp, ebp);
    cpu.set_reg(Reg::Esp, frame.wrapping_add(8));
    let mut whole = encode(&cpu, eip);
    whole[..4].copy_from_slice(&CAPTURED_FLAGS.to_le_bytes());
    for (from, to) in CAPTURED {
        let fields = whole.get(from..to).ok_or(lost("CONTEXT の部分の範囲"))?;
        let at = u32::try_from(from).map_err(|_| lost("CONTEXT の部分の位置"))?;
        refuse_fault(state.guest().write(Va::new(context.get().wrapping_add(at)), fields), Kernel32Case::UnwritablePlace)?;
    }
    // EAX は書いた Esp の値になって戻る (guest/rtlcapture.golden)。
    Ok(Answer::new(frame.wrapping_add(8)))
}
