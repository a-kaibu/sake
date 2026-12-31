//! 参照実行器の繰り返し。

use sake_isa::{Addr64, Bus, Gate};

use super::{Exit, Inst, Ran, completed, fetch_decode, fetch_with, step_inst};
use crate::decoded::Decoded;
use crate::state::Cpu;

/// 止まる理由が生じるまで、最大 `budget` 個の命令を実行する。
///
/// `gate` があれば、RIP がその範囲に入った時点で、その命令を読まずに止まる。
///
/// # 契約
/// - 後: 境界 `gate` に入るか (その命令を読まずに)、`budget` 個の命令を完了するか、命令が止まるまで実行し、止まった理由と完了した命令の数 @test(sake-x64::exec contract::running_stops_at_the_gate_and_the_budget)
#[flux_rs::spec(fn(&mut Cpu, &mut B, Option<Gate<Addr64>>, u64) -> Ran)]
pub fn run<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64) -> Ran {
    drive(cpu, bus, gate, budget, fetch_decode)
}

/// [`run`] を、解読した命令を `decoded` に覚えながら行う。覚えは命令のバイトを読み直して比べるので、どの
/// アドレス空間の実行にも同じものを渡せる。
///
/// # 契約
/// - 後: [`run`] と同じ止まり方・命令の数・状態 @test(sake-x64::exec contract::remembering_runs_as_without)
#[flux_rs::spec(fn(&mut Cpu, &mut B, Option<Gate<Addr64>>, u64, &mut Decoded) -> Ran)]
pub fn run_remembering<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64, decoded: &mut Decoded) -> Ran {
    drive(cpu, bus, gate, budget, |bus, rip| fetch_with(bus, rip, |bytes, len| decoded.decode(bytes, len, rip)))
}

/// 命令を `fetch` で読みながら実行する。
fn drive<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64, mut fetch: impl FnMut(&mut B, u64) -> Result<Inst, Exit>) -> Ran {
    let mut steps = 0u64;
    loop {
        let at = Addr64::new(cpu.rip);
        if gate.is_some_and(|gate| gate.contains(at)) {
            return Ran { exit: Exit::Gate(at), steps };
        }
        if steps >= budget {
            return Ran { exit: Exit::Budget, steps };
        }
        match fetch(bus, cpu.rip).and_then(|inst| step_inst(cpu, bus, inst)) {
            Ok(_) => steps = steps.saturating_add(1),
            Err(exit) => return Ran { exit, steps: steps.saturating_add(completed(exit)) },
        }
    }
}
