//! 呼んだスレッドの浮動小数点の環境と、計算で起きた例外の旗。

use sake_cpu::f80::Exceptions;
use sake_cpu::sse::Mxcsr;

use crate::end::End;
use crate::win::ctx::{Ctx, DllState};
use crate::win::state;

use super::{Floats, Raised};

/// 呼んだスレッドの CPU の状態。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 呼んだスレッドの x86 の状態
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(in crate::win) fn cpu<'a, D: DllState>(ctx: &'a mut Ctx<'_, '_, D>) -> Result<&'a mut sake_cpu::Cpu, End> {
    let thread = ctx.thread();
    let (_, core, _) = ctx.parts();
    Ok(&mut core.threads.get_mut(&thread).ok_or(state("計算の関数を呼んだスレッドの状態が無い"))?.cpu)
}

/// 呼んだスレッドの計算の環境 (MXCSR の丸め方と x87 の制御語)。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`。どちらかの例外を隠していなければ `None`
/// - 後: スレッドの丸め方と精度の、例外の起きていない環境 @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(in crate::win) fn environment<D: DllState>(ctx: &mut Ctx<'_, '_, D>) -> Result<Option<Floats>, End> {
    let cpu = cpu(ctx)?;
    let mxcsr = Mxcsr::from_bits(cpu.sse.mxcsr_bits());
    let every = Exceptions::from_bits(u16::MAX);
    let masked = mxcsr.masked() == every && Exceptions::from_bits(cpu.fpu.control()) == every;
    Ok(masked.then(|| Floats::new(mxcsr.mode(), cpu.fpu.control())))
}

/// 計算で起きた例外の旗を、呼んだスレッドの MXCSR と x87 の状態語に足す。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 起きた例外の旗が立ち、立っていた旗はそのまま。空の登録を降ろした回数だけ、積み重ねの頭が進む @test(sake::guests dxmath::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
pub(in crate::win) fn settle<D: DllState>(ctx: &mut Ctx<'_, '_, D>, raised: Raised) -> Result<(), End> {
    let cpu = cpu(ctx)?;
    let (sse, x87) = raised.registers();
    let mut mxcsr = Mxcsr::from_bits(cpu.sse.mxcsr_bits());
    mxcsr.raise_flags(sse);
    cpu.sse.set_mxcsr_bits(mxcsr.bits());
    cpu.fpu.set_status_bits(x87, x87);
    for _ in 0..raised.popped() {
        cpu.fpu.pop();
    }
    Ok(())
}
