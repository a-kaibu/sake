//! 64 ビットの CPU の統括 ([`sake_wasm::wide::dispatch`]) を wasmi で動かし、参照実行器の `run` と照合する道具。メモリは [`super::wide_ram`]。

use core::fmt::Debug;

use sake_guestmem::region::VecRegion;
use sake_harness::Rng;
use sake_harness::wide::{CODE, Guest};
use sake_isa::{Addr64, Bus, Gate};
use sake_wasm::dispatch::Limits;
use sake_wasm::wide::dispatch::{Arch, Engine, Profile, WideTranslator};
use sake_wasmi::wide::Wasmi;
use sake_wasmi::{Block, WasmiRegion};

use super::wide_ram::{PAGES, Paged};

/// 参照実行器の `run` と照合できる CPU。
pub(super) trait Subject: Arch<Word = u64, Cpu: Guest, Exit: Debug + PartialEq> {
    /// 命令の領域の先頭から始める、無作為な状態。ブロックが参照実行器へ任せるだけの違いを、ここで足せる。
    fn entry(rng: &mut Rng) -> Self::Cpu {
        <Self::Cpu as Guest>::entry(rng)
    }
    /// 参照実行器で、境界 `gate` か実行量 `budget` か止まる命令まで動かし、止まった理由と完了した命令の数を返す。
    fn run<B: Bus<Addr64>>(cpu: &mut Self::Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64) -> (Self::Exit, u64);
}

/// [`Pair::run`] の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ran<X> {
    pub(super) exit: X,
    pub(super) steps: u64,
}

/// 翻訳する前に参照実行器で走らせる回数。
pub(super) const COLD: u32 = Profile::OPTIMIZING.translate_after;
pub(super) type Jit<I, E = Wasmi<I>> = WideTranslator<I, E, Block>;

/// 冷たい入口を `translate_after` 回数え、上限が `limits` の統括。
pub(super) fn jit<I: Subject>(translate_after: u32, limits: Limits) -> Jit<I> {
    let profile = Profile { translate_after, batch_after: translate_after.strict_sub(translate_after / 4), ..Profile::OPTIMIZING };
    WideTranslator::new(Wasmi::new().unwrap(), profile, limits)
}

/// 参照実行器と統括の、同じ内容のメモリと CPU の組。
pub(super) struct Pair<I: Subject, E: Engine<I, Module = Block, Region = WasmiRegion, Error: Debug> = Wasmi<I>> {
    pub(super) jit: Jit<I, E>,
    pub(super) reference: Paged<VecRegion>,
    pub(super) actual: Paged<WasmiRegion>,
    pub(super) cpu: I::Cpu,
}

impl<I: Subject, E: Engine<I, Module = Block, Region = WasmiRegion, Error: Debug>> Pair<I, E> {
    pub(super) fn new(mut jit: Jit<I, E>, bytes: &[u8], cpu: I::Cpu, rewrite: bool, fast: bool) -> Pair<I, E> {
        let region = jit.engine_mut().region();
        Pair { jit, reference: Paged::new(VecRegion::default(), bytes, rewrite, false), actual: Paged::new(region, bytes, rewrite, fast), cpu }
    }

    /// `budget` 個まで実行し、ループが一つの module になって、呼び出しがほぼ一度で済んだことを確かめる。
    pub(super) fn stays_in_one_module(&mut self, name: &str, budget: u64) -> Ran<I::Exit> {
        let ran = self.run(name, None, budget);
        let stats = self.jit.stats();
        assert!(self.jit.blocks() == 1 && stats.translated == 1 && stats.calls < 5, "{name}: {} {stats:?}", self.jit.blocks());
        ran
    }

    /// 両方で最大 `budget` 個実行し、止まった理由・命令の数・CPU・メモリが同じことを確かめる。
    pub(super) fn run(&mut self, name: &str, gate: Option<Gate<Addr64>>, budget: u64) -> Ran<I::Exit> {
        let mut expected = self.cpu;
        let (exit, steps) = I::run(&mut expected, &mut self.reference, gate, budget);
        let ran = Ran { exit, steps };
        let mut got = self.cpu;
        let before = self.jit.stats();
        let result = self.jit.run(&mut got, &mut self.actual, gate, budget).unwrap();
        assert_eq!((result.exit, result.steps), (ran.exit, ran.steps), "{name}: 止まり方。入口 {}", self.cpu.shown());
        assert_eq!(got, expected, "{name}: 状態 ({ran:?})。入口 {}", self.cpu.shown());
        assert!(self.actual.contents() == self.reference.contents(), "{name}: メモリ ({ran:?})");
        let after = self.jit.stats();
        assert_eq!(after.compiled.strict_add(after.interpreted).strict_sub(before.compiled).strict_sub(before.interpreted), ran.steps, "{name}: 全ての命令を一度ずつ数える");
        self.cpu = expected;
        ran
    }

    /// ホストが両方のメモリへ書く。
    pub(super) fn write(&mut self, addr: u64, data: &[u8]) {
        self.reference.store(Addr64::new(addr), data).unwrap();
        self.actual.store(Addr64::new(addr), data).unwrap();
    }
}

/// `code` を CODE に置き、残りの命令の頁を完了しない命令、データを `rng` の値で埋めたメモリの内容。
pub(super) fn memory<I: Subject>(rng: &mut Rng, code: &[u8]) -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..PAGES * 0x1000).map(|at| if at < 0x1000 { I::Cpu::BLANK } else { rng.byte() }).collect();
    bytes[..code.len()].copy_from_slice(code);
    bytes
}

/// 3000 個の種の無作為なプログラム `blocks` は、冷たい入口から翻訳した後まで、どの実行量・境界でも、表が有っても無くても、命令の頁へ
/// 書けても、参照実行器の `run` と同じに動く。境界は `unit` バイトの倍数の位置に置く。
pub(super) fn runs_match<I: Subject>(blocks: impl Fn(&mut Rng) -> Vec<u8>, unit: u64) {
    let (mut translated, mut linked, mut long) = (0u64, 0u64, 0u64);
    for seed in 0..3000u64 {
        let mut rng = Rng::new(seed);
        let code = blocks(&mut rng);
        let bytes = memory::<I>(&mut rng, &code);
        let cpu = I::entry(&mut rng);
        let (rewrite, fast) = (rng.chance(), rng.chance());
        let first = CODE.strict_add(rng.below(u64::try_from(code.len()).unwrap()).strict_div(unit).strict_mul(unit));
        let gate = (rng.below(3) == 0).then(|| Gate { first: Addr64::new(first), last: Addr64::new(first.strict_add(3)) });
        let after = [0, 1, 3][usize::try_from(rng.below(3)).unwrap()];
        let mut pair = Pair::<I>::new(jit(after, Limits::DEFAULT), &bytes, cpu, rewrite, fast);
        for round in 0..6 {
            // 止まったら、別の入口の状態で同じメモリの上を走らせる。
            let budget = rng.below(80).strict_add(1);
            let ran = pair.run(&format!("種 {seed} の {round} 回目 (実行量 {budget}, 数え {after}, 書き換え {rewrite}, 表 {fast})"), gate, budget);
            long = long.strict_add(u64::from(ran.steps > 30));
            if ran.exit != I::BUDGET {
                pair.cpu = I::entry(&mut rng);
            }
        }
        let stats = pair.jit.stats();
        translated = translated.strict_add(u64::from(stats.compiled > 0));
        linked = linked.strict_add(stats.links);
    }
    assert!(translated > 2000 && linked > 4000 && long > 1500, "偏っている: {translated} {linked} {long}");
}
