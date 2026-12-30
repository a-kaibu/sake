//! 呼んだスレッドの浮動小数点の環境と、計算で起きた例外の旗。

use sake_float::{Floats, Raised};

use crate::end::End;
use crate::win::ctx::{Ctx, DllState};
use crate::win::state;
use crate::win::step::Guest;

/// 呼んだスレッドの CPU の状態。
pub fn cpu<'a, D: DllState>(ctx: &'a mut Ctx<'_, '_, D>) -> Result<&'a mut sake_cpu::Cpu, End> {
    let thread = ctx.thread();
    let (_, core, _) = ctx.parts();
    Ok(&mut core.threads.get_mut(&thread).ok_or(state("計算の関数を呼んだスレッドの状態が無い"))?.cpu)
}

/// DLL の状態とゲストのメモリと、呼んだスレッドの CPU の状態 (スレッドの状態が無ければ `None`) を同時に貸す。
pub fn with_memory<'a, D: DllState>(ctx: &'a mut Ctx<'_, '_, D>) -> (&'a mut D, Guest<'a>, Option<&'a mut sake_cpu::Cpu>) {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (dll, core, env) = ctx.parts();
    (dll, Guest::new(env, process), core.threads.get_mut(&thread).map(|thread| &mut thread.cpu))
}

/// 呼んだスレッドの計算の環境 (MXCSR の丸め方と x87 の制御語)。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`。どちらかの例外を隠していなければ `None`
/// - 後: スレッドの丸め方と精度の、例外の起きていない環境 @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn environment<D: DllState>(ctx: &mut Ctx<'_, '_, D>) -> Result<Option<Floats>, End> {
    Ok(Floats::of(cpu(ctx)?))
}

/// 計算で起きた例外の旗を、呼んだスレッドの MXCSR と x87 の状態語に足す。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: 起きた例外の旗が立ち、立っていた旗はそのまま。空の登録を降ろした回数だけ、積み重ねの頭が進む @test(sake::guests dxmath::the_default_host_matches_windows)
pub fn settle<D: DllState>(ctx: &mut Ctx<'_, '_, D>, raised: Raised) -> Result<(), End> {
    raised.settle(cpu(ctx)?);
    Ok(())
}
