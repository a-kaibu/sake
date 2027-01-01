//! `SwitchToFiber`: 今のファイバーを眠らせ、次のファイバーを眠った所か始める関数から続ける。

use sake_cpu::{Reg, Regs};
use sake_mem::guest::Va;
use sake_winapi::exception::{Exception, Touch, Violation, violation};
use sake_winapi::step::Halt;

use super::{Asleep, Begin, Fibered, Floats, Place, Stack, Standing, TEB_FIBER, guest};
use crate::boundary::GATE_FIRST;
use crate::cases::Kernel32Case;
use crate::exception::thread::{Back, NO_HANDLER, broken, surely};
use crate::memory::regions::At;
use crate::thread::fls::Turn;

/// 切り替えが今のファイバーの記録に最初に書く欄の位置。ファイバーでないスレッドは、スレッド環境の欄の値にこれを足した番地への
/// 書き込みで違反する。
const SAVED_FIRST: u32 = 0xB8;

/// 切り替えを頼んだスレッドの続け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switched {
    /// スレッドの状態は次のファイバーのもの。そのまま続ける。
    Run,
    /// 今のファイバーへの切り替え。何も変えずに呼び出し元へ戻る。
    Stay,
    /// ファイバーでないスレッド。この例外を起こす。
    Raise(Exception),
}

/// スレッド環境の、ファイバーごとに替わる欄: 例外の登録の連なりの先頭と、スタックの上の端と下の端。
type Edges = [u32; 3];

/// 呼んだスレッドを、今のファイバーから記録 `target` のファイバーへ切り替える。`back` は SwitchToFiber から戻る所。
///
/// # 契約
/// - 拒む: 知らない番地と、他のスレッドの上で動いているか終わったファイバーは扱わない
/// - 後: 今のファイバーは `back` へ戻る所で眠り、`target` は眠った所か始める関数から続く。ファイバーでないスレッドは、記録の欄への書き込みの違反 @test(any_switches_give_every_fiber_back_its_own_state) @test(sake::guests fiber::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの、スレッドの状態が無いか、スレッド環境かスタックに触れられない内部の障害。
pub fn switch<S: Fibered>(state: &mut S, back: Back, target: Va) -> Result<Switched, Halt> {
    let (thread, target) = (state.thread(), target.get());
    let environment = state.environment()?;
    let [chain, top, limit]: Edges = surely(guest(state).words(environment), "スレッド環境を読めない")?;
    let Some(from) = state.fibers().current(thread) else {
        let [shown] = surely(guest(state).words(environment.wrapping_add(TEB_FIBER)), "スレッド環境を読めない")?;
        return Ok(Switched::Raise(violation(back.ret, Violation { addr: shown.wrapping_add(SAVED_FIRST), access: Touch::Write })));
    };
    match state.fibers().standing(thread, target) {
        None => return Err(Halt::Refused(Kernel32Case::FiberUnknown.into())),
        Some(Standing::Elsewhere | Standing::Ended) => return Err(Halt::Refused(Kernel32Case::FiberElsewhere.into())),
        Some(Standing::Current) => return Ok(Switched::Stay),
        Some(Standing::Ready) => {}
    }
    let running = state.running()?;
    let mut regs = running.cpu.regs;
    regs.eip = back.ret;
    regs.set_reg(Reg::Esp, back.esp);
    let stack = Stack { allocation: *running.stack, top, limit };
    let left = Asleep { regs, chain, stack, callbacks: core::mem::take(running.callbacks) };
    let now = Floats::of(running.cpu);
    let turn = Turn { from, to: target };
    let (place, kept) = state.fibers().turn(thread, turn, (left, now)).ok_or(broken("今か次のファイバーが無い"))?;
    let next = match place {
        Place::Fresh(begin) => first_run(state, begin)?,
        Place::Asleep(asleep) => *asleep,
        Place::Running | Place::Ended => return Err(broken("次のファイバーが眠っていない")),
    };
    state.fls().switch(thread, turn);
    show(state, environment, [next.chain, next.stack.top, next.stack.limit], target)?;
    enter(state, next, kept)?;
    Ok(Switched::Run)
}

/// スレッド環境 `environment` に、次に動くファイバー `record` の欄を書く。
fn show<S: Fibered>(state: &mut S, environment: Va, edges: Edges, record: u32) -> Result<(), Halt> {
    let mut guest = guest(state);
    surely(guest.write_words(environment, &edges), "スレッド環境へ書けない")?;
    surely(guest.write_words(environment.wrapping_add(TEB_FIBER), &[record]), "スレッド環境へ書けない")
}

/// 呼んだスレッドの状態を、次に動くファイバー `next` のものにする。セグメントの基底はスレッドのもので、制御の値は `kept` が
/// 無ければ前のファイバーのまま。
fn enter<S: Fibered>(state: &mut S, next: Asleep<S::Saved>, kept: Option<Floats>) -> Result<(), Halt> {
    let running = state.running()?;
    let (fs_base, gs_base) = (running.cpu.fs_base, running.cpu.gs_base);
    running.cpu.regs = next.regs;
    (running.cpu.fs_base, running.cpu.gs_base) = (fs_base, gs_base);
    if let Some(Floats { x87, sse }) = kept {
        running.cpu.fpu.set_control(x87);
        running.cpu.sse.set_mxcsr_bits(sse);
    }
    *running.stack = next.stack.allocation;
    *running.callbacks = next.callbacks;
    Ok(())
}

/// 一度も動いていないファイバーのスタックに始めの形 (戻り先のスレッドの終わりの入口・引数・例外の登録の底) を置き、始める関数の
/// 先頭で眠っている形にする。
fn first_run<S: Fibered>(state: &mut S, Begin { start, parameter, stack }: Begin) -> Result<Asleep<S::Saved>, Halt> {
    let esp = At { base: stack.top, offset: 16 }.back();
    let bottom = state.bottom();
    surely(guest(state).write_words(Va::new(esp), &[GATE_FIRST, parameter, NO_HANDLER, bottom]), "ファイバーのスタックへ書けない")?;
    let mut regs = Regs::new(start);
    regs.set_reg(Reg::Esp, esp);
    Ok(Asleep { regs, chain: esp.wrapping_add(8), stack, callbacks: Vec::new() })
}
