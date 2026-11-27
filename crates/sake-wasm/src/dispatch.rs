//! 実行の統括: ブロックを翻訳して Wasm の実行器で動かし、参照実行器の [`sake_cpu::exec::run`]
//! と同じ止まり方・同じ状態・同じ実行量で返す。
//!
//! 翻訳できない命令 (読めない・解読できない) と、TF が立っているときの命令は、参照実行器の
//! [`step`] が一つずつ実行する。どちらも止まる理由と状態は参照実行器そのものである。

use std::collections::BTreeMap;

use sake_cpu::exec::{Bus, Exit, Gate, MemFault, Ran, completed, step};
use sake_cpu::Cpu;

use crate::abi::{Code, trap_from};
use crate::emit::TargetProfile;
use crate::translate::{Block, translate};

/// Wasm の実行器 (試験では Wasm の解釈器、製品ではホストの JavaScript の実行環境)。
pub trait Engine<B: Bus> {
    /// 読み込んだ module。
    type Module;
    /// 実行器の失敗。
    type Error;
    /// module を読み込む。
    fn instantiate(&mut self, wasm: &[u8]) -> Result<Self::Module, Self::Error>;
    /// `run(budget)` を呼ぶ。状態の記憶は [`crate::abi::encode`] で作り、返った後に
    /// [`crate::abi::decode`] で `cpu` へ戻す。メモリの import は `bus` で答え、最後に失敗した
    /// アクセスを返す。
    fn call(&mut self, module: &Self::Module, cpu: &mut Cpu, bus: &mut B, budget: u64) -> Result<Called, Self::Error>;
}

/// `run` の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Called {
    /// 理由の番号。
    pub code: i32,
    /// 実行した命令の数。
    pub steps: u64,
    /// トラップの種類と値。
    pub trap: (i32, i32),
    /// 最後に失敗したメモリのアクセス。
    pub fault: Option<MemFault>,
}

/// 統括の失敗 (生成したコードか実行器の誤り)。
#[derive(Debug, PartialEq, Eq)]
pub enum Broken<E> {
    /// 実行器が失敗した。
    Engine(E),
    /// 知らない理由の番号。
    Code(i32),
    /// 知らないトラップ。
    Trap(i32, i32),
    /// Fault で返ったのに、失敗したアクセスが無い。
    NoFault,
    /// 実行量より多く実行した。
    Overrun,
}

/// 実行した命令の内訳。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// 翻訳したコードが実行した命令の数。
    pub compiled: u64,
    /// 参照実行器が実行した命令の数 (翻訳できない命令と、TF が立っているとき)。
    pub interpreted: u64,
    /// 翻訳したブロックの数。
    pub translated: u64,
}

/// 翻訳したブロックの置き場と、実行器。
pub struct Translator<E, M> {
    engine: E,
    profile: TargetProfile,
    blocks: BTreeMap<u32, (Block, M)>,
    stats: Stats,
}

impl<E, M> Translator<E, M> {
    /// `engine` で動かす。
    pub const fn new(engine: E, profile: TargetProfile) -> Translator<E, M> {
        Translator { engine, profile, blocks: BTreeMap::new(), stats: Stats { compiled: 0, interpreted: 0, translated: 0 } }
    }

    /// 実行した命令の内訳。
    #[must_use]
    pub const fn stats(&self) -> Stats {
        self.stats
    }

    /// 翻訳したブロックの数。
    #[must_use]
    pub fn blocks(&self) -> usize {
        self.blocks.len()
    }

    /// 翻訳したブロック。
    pub fn block(&self, start: u32) -> Option<&Block> {
        self.blocks.get(&start).map(|(block, _)| block)
    }
}

/// 参照実行器で一つ実行する。止まったなら、その結果。
fn interpret<B: Bus>(cpu: &mut Cpu, bus: &mut B, steps: &mut u64, stats: &mut Stats) -> Option<Ran> {
    let (done, stopped) = match step(cpu, bus) {
        Ok(_) => (1, None),
        Err(exit) => (completed(exit), Some(exit)),
    };
    *steps = steps.saturating_add(done);
    stats.interpreted = stats.interpreted.saturating_add(done);
    stopped.map(|exit| Ran { exit, steps: *steps })
}

impl<E, M> Translator<E, M> {
    /// [`sake_cpu::exec::run`] と同じ契約で、最大 `budget` 個の命令を実行する。
    pub fn run<B: Bus>(&mut self, cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64) -> Result<Ran, Broken<E::Error>>
    where
        E: Engine<B, Module = M>,
    {
        let mut steps = 0u64;
        loop {
            if gate.is_some_and(|gate| gate.contains(cpu.eip)) {
                return Ok(Ran { exit: Exit::Gate(cpu.eip), steps });
            }
            if steps >= budget {
                return Ok(Ran { exit: Exit::Budget, steps });
            }
            let eip = cpu.eip;
            if !self.blocks.contains_key(&eip) {
                match translate(bus, eip, gate, self.profile) {
                    Some(block) => {
                        let module = self.engine.instantiate(&block.wasm).map_err(Broken::Engine)?;
                        self.stats.translated = self.stats.translated.saturating_add(1);
                        self.blocks.insert(eip, (block, module));
                    }
                    None => {
                        if let Some(ran) = interpret(cpu, bus, &mut steps, &mut self.stats) {
                            return Ok(ran);
                        }
                        continue;
                    }
                }
            }
            let Some((_, module)) = self.blocks.get(&eip) else { continue };
            let left = budget.saturating_sub(steps);
            let called = self.engine.call(module, cpu, bus, left).map_err(Broken::Engine)?;
            if called.steps > left {
                return Err(Broken::Overrun);
            }
            steps = steps.saturating_add(called.steps);
            self.stats.compiled = self.stats.compiled.saturating_add(called.steps);
            match Code::from_number(called.code).ok_or(Broken::Code(called.code))? {
                Code::Budget | Code::Next => {}
                Code::Fault => return Ok(Ran { exit: Exit::Fault(called.fault.ok_or(Broken::NoFault)?), steps }),
                Code::Trap => {
                    let (kind, value) = called.trap;
                    let trap = trap_from(kind, value).ok_or(Broken::Trap(kind, value))?;
                    return Ok(Ran { exit: Exit::Trap(trap), steps });
                }
                Code::Interpret => {
                    if let Some(ran) = interpret(cpu, bus, &mut steps, &mut self.stats) {
                        return Ok(ran);
                    }
                }
            }
        }
    }
}
