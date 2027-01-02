//! 16 ビットのプログラムの関数 (sake-wow) が、プロセス全体に頼むこと。

use sake_cpu::Reg;
use sake_win16_core::stack::{Arg, Flat};
use sake_win16_core::system::{Caller, Level, Procedure};

use super::Win16;
use crate::end::{End, Exception, Unsupported};
use crate::guest::Va;
use crate::pe::Symbol;
use crate::win::api::Dll;
use crate::win::ctx::Ctx;
use crate::win::env::abi::{self, Guest};
use crate::win::leaf::Requests;
use crate::win::{Env, Frame, GateTarget, Windows, state};

/// 32 ビットのスタックの写しの置き場所。
#[derive(Debug)]
pub struct Entered {
    /// 引数の指す写しの番地 (引数の順)。
    pub scratch: Vec<Va>,
    /// 呼ぶ前の ESP。
    pub esp: u32,
}

/// 32 ビットの関数 `name` を `args` で呼ぶ。スレッドは関数の入口から続き、戻ると [`super::Steps16::resumed`] へ来る。
///
/// # 契約
/// - 拒む: 実装していない関数、スタックへ書けないか、スレッドを続けられなければ `End`
/// - 後: 写しをスタックに置いて、その番地を引数に渡す @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Dll, &str, Vec<Arg>) -> Result<Entered, End>)]
pub fn enter_flat(ctx: &mut Ctx<'_, '_, Win16>, dll: Dll, name: &'static str, args: Vec<Arg>) -> Result<Entered, End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    let entry = match win.guest_entry(dll.name(), &Symbol::Name(name.to_owned()))? {
        Some(at) => at,
        None => match win.core.leaves.find(dll, name) {
            Some(api) => win.gate_address(GateTarget::Api(api)).ok_or(state("32 ビットの関数の入口"))?,
            None => return Err(End::Unsupported(Unsupported::Import { module: dll.name().to_owned(), symbol: name.to_owned() })),
        },
    };
    let ret = win.gate_address(GateTarget::Segmented).ok_or(state("16 ビットへ戻る入口"))?;
    let esp = win.flat_stack(thread)?;
    let Flat { writes, words, scratch, top } = Flat::new(esp, args).ok_or(state("32 ビットのスタックの下"))?;
    for write in writes {
        abi::write_bytes(win.core.process, env, write.at, &write.bytes).or_fault()?.map_err(|_| state("32 ビットのスタックへ書けない"))?;
    }
    win.enter_flat(env, thread, entry, (top, &[&[ret], &words[..]].concat()))?;
    Ok(Entered { scratch, esp })
}

/// スレッドの 32 ビットの ESP を、関数を呼ぶ前の `esp` へ戻す。
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<(), End>)]
pub fn leave_flat(ctx: &mut Ctx<'_, '_, Win16>, esp: u32) -> Result<(), End> {
    let thread = ctx.thread();
    ctx.whole().0.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.set_reg(Reg::Esp, esp);
    Ok(())
}

/// スレッドの 32 ビットの ESP。
pub fn flat_stack(ctx: &Ctx<'_, '_, Win16>) -> Result<u32, End> {
    ctx.view().flat_stack(ctx.thread())
}

/// 16 ビットの手続き `procedure` の、32 ビットの側から呼ぶ入口の番地。
#[flux_rs::spec(fn(&mut Ctx<Win16>, Procedure) -> Result<u32, End>)]
pub fn procedure_address(ctx: &mut Ctx<'_, '_, Win16>, procedure: Procedure) -> Result<u32, End> {
    ctx.whole().0.gate_address(GateTarget::Procedure(procedure)).ok_or(state("手続きの入口"))
}

/// 番地 `addr` が [`procedure_address`] の作った入口なら、その 16 ビットの手続き。
#[must_use]
pub fn procedure_at(ctx: &Ctx<'_, '_, Win16>, addr: u32) -> Option<Procedure> {
    if let Some(GateTarget::Procedure(procedure)) = ctx.view().target_at(addr) { Some(*procedure) } else { None }
}

/// 手続きを呼んだ 32 ビットの関数 `caller` へ `value` を返して、スレッドを続ける。
#[flux_rs::spec(fn(&mut Ctx<Win16>, Caller, u32) -> Result<(), End>)]
pub fn resume(ctx: &mut Ctx<'_, '_, Win16>, Caller { ret, esp }: Caller, value: u32) -> Result<(), End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.resume(env, thread, Frame { ret, esp }, value)
}

/// 例外 `exception` を、スレッドの 32 ビットの形で配る。
#[flux_rs::spec(fn(&mut Ctx<Win16>, Exception) -> Result<(), End>)]
pub fn raise(ctx: &mut Ctx<'_, '_, Win16>, exception: Exception) -> Result<(), End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.raise(env, thread, exception)
}

/// タスクを終了コード `code` で終える。
///
/// # 契約
/// - 拒む: スレッドを終えられなければ `End`
/// - 後: 32 ビットのスレッドの終わりの仕事 (DLL の知らせ) が続く @test(sake::win16 a_task_starts_with_its_registers)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Requests, u32) -> Result<(), End>)]
pub fn end_task(ctx: &mut Ctx<'_, '_, Win16>, mut requests: Requests<'_, '_>, code: u32) -> Result<(), End> {
    let thread = ctx.thread();
    let (win, env): (&mut Windows, &mut Env<'_>) = ctx.whole();
    let reply = requests.end_thread((win, env), thread, code)?;
    win.win16.task(thread)?.levels.push(Level::Leaving);
    let esp = win.flat_stack(thread)?;
    win.reply(env, thread, Frame { ret: 0, esp }, reply)
}
