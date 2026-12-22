//! 64 ビットの CPU のブロックの実行: 参照実行器を、完了する命令の数だけ動かしたのと同じ状態で止まる。CPU ごとに違う所は [`Guest`]。

use sake_isa::{Addr64, Bus};

use crate::ir::vector::Datum;
use crate::ir::{Block, Value, Vector};
use crate::isa::{Isa, LazyFlags};

use super::{BROKEN, Machine, Refused};

/// 実行の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran<C> {
    /// 完了した命令の数。
    pub steps: usize,
    /// 止まったときの状態。
    pub cpu: C,
    /// 次の命令が完了しなかったので、その前で止まった。理由は、参照実行器でその命令を実行すると分かる。
    pub left: bool,
    /// 最後に完了した命令がブロックの命令のバイトを書き換えたので、そこで止まった。
    pub rewritten: bool,
}

/// 作用の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    /// 読んだ一語 (値を返さず、何も書かない作用なら 0)。
    Word(u64),
    /// 読んだ 128 ビットの値。
    Vector(u128),
    /// 番地から、このバイト数を書いた。
    Wrote(u64, u64),
    /// 命令が完了しない。
    Left,
}

/// 計算してある値。
pub trait Values {
    /// 一語の値。
    ///
    /// # 契約
    /// - 拒む: 一語の値の番号でなければ `Broken`
    /// - 後: 値 @test(x64_blocks_and_their_rewrites_match_the_reference) @test(arm64_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&Self, Value) -> Result<u64, Refused>)]
    fn word(&self, value: Value) -> Result<u64, Refused>;
    /// 128 ビットの値。
    ///
    /// # 契約
    /// - 拒む: 128 ビットの値の番号でなければ `Broken`
    /// - 後: 値 @test(x64_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&Self, Vector) -> Result<u128, Refused>)]
    fn vector(&self, value: Vector) -> Result<u128, Refused>;
}

impl<M: Isa<Word = u64>> Values for Machine<'_, M> {
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&Self, Value) -> Result<u64, Refused>)]
    fn word(&self, value: Value) -> Result<u64, Refused> {
        self.value(value)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&Self, Vector) -> Result<u128, Refused>)]
    fn vector(&self, value: Vector) -> Result<u128, Refused> {
        Machine::vector(self, value)
    }
}

/// 実行できる 64 ビットの CPU。
pub trait Guest: Isa<Word = u64> {
    /// CPU の状態。
    type Cpu: Copy;
    /// 番地 `start` のブロックを `cpu` から始められるか。
    ///
    /// # 契約
    /// - 拒む: 次の命令の番地が `start` でなければ `Elsewhere`、一つの命令ごとに止める状態なら `SingleStep`
    /// - 後: 拒まなければ始められる @test(x64_blocks_and_their_rewrites_match_the_reference) @test(arm64_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(&Self::Cpu, u64) -> Result<(), Refused>)]
    fn admit(cpu: &Self::Cpu, start: u64) -> Result<(), Refused>;
    /// 入口の状態の値。
    ///
    /// # 契約
    /// - 後: `cpu` の `input` の値 @test(x64_blocks_and_their_rewrites_match_the_reference) @test(arm64_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: 状態の値はどの値でも
    #[flux_rs::spec(fn(&Self::Cpu, Self::Input) -> Datum<u64>)]
    fn input(cpu: &Self::Cpu, input: Self::Input) -> Datum<u64>;
    /// 作用を行う。`values` は計算してある値。
    ///
    /// # 契約
    /// - 拒む: `values` が拒めばその理由
    /// - 後: 作用の結果 @test(x64_blocks_and_their_rewrites_match_the_reference) @test(arm64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: bus
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn<B, V>(&mut B, Self::Effect, &V) -> Result<Done, Refused>)]
    fn perform<B: Bus<Addr64>, V: Values>(bus: &mut B, effect: Self::Effect, values: &V) -> Result<Done, Refused>;
    /// 命令の後の状態。
    ///
    /// # 契約
    /// - 拒む: `values` が拒めばその理由、状態に置けない値なら `Broken`
    /// - 後: 入口の状態 `entry` の、ブロックが変えうる所を `state` の値にした状態 @test(x64_blocks_and_their_rewrites_match_the_reference) @test(arm64_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn<V>(&Self::Cpu, Self::State, &V) -> Result<Self::Cpu, Refused>)]
    fn after<V: Values>(entry: &Self::Cpu, state: Self::State, values: &V) -> Result<Self::Cpu, Refused>;
    /// フラグの値。
    ///
    /// # 契約
    /// - 後: statepoint のフラグの値と同じ形の、`cpu` のフラグ @test(x64_blocks_and_their_rewrites_match_the_reference) @test(arm64_blocks_and_their_rewrites_match_the_reference)
    ///
    /// 篩型で絞らない: ビットの並びはどの値でも
    #[flux_rs::spec(fn(&Self::Cpu) -> u64)]
    fn flags(cpu: &Self::Cpu) -> u64;
}

/// `cpu` からブロックを実行する。メモリは `bus` を通して読み書きし、書き込みのたびに `rewritten(bus)` を問う。
///
/// # Errors
///
/// 約束の成り立たないブロックか、始められない状態 ([`Guest::admit`]) なら [`Refused`] (何も変えない)。
///
/// # 契約
/// - 拒む: 約束の成り立たないブロックは `Malformed`、始められない状態は [`Guest::admit`] の理由。確かめた約束の後で番号が外れれば `Broken`、命令の遅延したフラグが statepoint のフラグと違えば `Lazy`
/// - 後: 参照実行器を、完了する命令の数だけ動かしたのと同じ状態。完了しない命令の前で止まれば left、ブロックの命令の範囲への書き込みか `rewritten` が真ならその命令の後で止まり rewritten を立てる @test(x64_blocks_and_their_rewrites_match_the_reference) @test(arm64_blocks_and_their_rewrites_match_the_reference)
/// - 変える: bus
/// - 失敗: 変えうる bus — Malformed と admit の理由は何も変えない。Lazy と Broken は、その命令までの書き込みを済ませている @test(x64_blocks_and_their_rewrites_match_the_reference)
pub fn eval_watched<M: Guest, B: Bus<Addr64>>(block: &Block<M>, cpu: &M::Cpu, bus: &mut B, rewritten: impl Fn(&B) -> bool) -> Result<Ran<M::Cpu>, Refused> {
    let mut machine = Machine::new(block)?;
    M::admit(cpu, block.start())?;
    let len = block.end.wrapping_sub(block.start());
    let mut now = *cpu;
    for (done, step) in block.steps.iter().enumerate() {
        let mut changed = false;
        for k in step.range() {
            machine.compute(k, |input| M::input(cpu, input))?;
            let at = usize::try_from(k).map_err(|_| BROKEN)?;
            let value = match M::perform(bus, block.effect(at).ok_or(BROKEN)?, &machine)? {
                Done::Word(value) => Datum::Word(value),
                Done::Vector(value) => Datum::Vector(value),
                Done::Wrote(addr, bytes) => {
                    changed = (0..bytes).any(|at| addr.wrapping_add(at).wrapping_sub(block.start()) < len) || rewritten(bus);
                    Datum::Word(0)
                }
                Done::Left => return Ok(Ran { steps: done, cpu: now, left: true, rewritten: false }),
            };
            machine.loaded(k, value)?;
        }
        machine.compute(step.range().end, |input| M::input(cpu, input))?;
        now = M::after(cpu, step.after(), &machine)?;
        if let Some(lazy) = step.lazy() {
            let prior = u32::try_from(machine.value(lazy.prior)?).map_err(|_| BROKEN)?;
            if u64::from(lazy.op.flags(machine.value(lazy.a)?, machine.value(lazy.b)?, prior)) != M::flags(&now) {
                return Err(Refused::Lazy);
            }
        }
        if changed {
            return Ok(Ran { steps: done.saturating_add(1), cpu: now, left: false, rewritten: true });
        }
    }
    Ok(Ran { steps: block.steps.len(), cpu: now, left: false, rewritten: false })
}
