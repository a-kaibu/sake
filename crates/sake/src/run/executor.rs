//! 命令を実行するもの (実行器) の契約。

use sake_cpu::Cpu;
use sake_cpu::exec::{self, Gate, Ran};

use sake_meter::{Meter, Off};
use sake_guestmem::region::{Region, VecRegion};

use crate::mem::Memory;

/// 命令を実行するもの: 参照実行器 ([`Reference`]) か、翻訳したコードを動かす統括
/// (`sake_wasm::dispatch::Translator`)。どちらも [`exec::run`] と同じ契約で止まる。
pub trait Executor {
    /// 計測器を持つか。持たない実行器の実行では、実行統括の計測点は型の上で消える (計測しない実行は
    /// 枠の出入りも出来事の組み立ても、時計も読まない)。[`Executor::meter`] が `Some` を返すのは、
    /// これが真の実行器だけ。
    const METERED: bool;

    /// 新しい実行を始める。前の実行のために持っているもの (翻訳したコード) を捨てる。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 新しい実行を始める。前の実行のために持っているもの (翻訳したコード) を捨てる @test(the_headless_scenario_translated_matches_windows)
    /// - 変える: self
    fn begin(&mut self);

    /// 実行器が作るゲストのメモリの内容の領域 (翻訳したブロックが直に読み書きできる記憶の中)。
    type Region: Region;

    /// 新しい実行のゲストのメモリの内容を置く領域 ([`Region`])。翻訳したブロックが直に読み書きできる
    /// 所に置く。`begin` の後に一度呼ぶ。
    ///
    /// # 契約
    /// - 前: `begin` の後に一度呼ぶ @caller
    /// - 後: 新しい実行のゲストのメモリの内容を置く、翻訳したブロックが直に読み書きできる領域 @test(the_headless_scenario_translated_matches_windows)
    /// - 変える: self
    fn region(&mut self) -> Self::Region;

    /// 領域 `region` の先頭の、翻訳したブロックの記憶の中の番地。ブロックを持たない実行器 (参照実行器)
    /// は `None` (領域にブロックの記憶の中の番地を求めない)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: ブロックを持たない実行器 (参照実行器) なら `None`
    /// - 後: ブロックを動かす実行器なら、領域の先頭の、ブロックの記憶の中の番地 @test(the_fast_path_opens_only_with_the_base_the_executor_gives)
    fn blocks(region: &Self::Region) -> Option<u32>;

    /// `cpu` を `memory` の上で、境界 `gate` に入るか `budget` 個の命令を実行するまで進める。
    ///
    /// # Errors
    ///
    /// 実行器そのものの障害 (生成したコードや Wasm の実行器の誤り)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 実行器そのものの障害 (生成したコードや Wasm の実行器の誤り) なら、その理由
    /// - 後: `cpu` を `memory` の上で、境界 `gate` に入るか `budget` 個の命令を実行するまで進め、止まった理由と実行した命令の数 @test(every_run_matches_the_reference_from_cold_to_optimized)
    /// - 変える: cpu, memory, self
    /// - 失敗: 変えうる cpu, memory, self — 実行器の障害は命令の途中で起こりうる。実行は止める @test(a_failing_engine_stops_the_run_with_its_error)
    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64) -> Result<Ran, &'static str> {
        self.run_into(cpu, memory, gate, budget, &mut Off)
    }

    /// [`Executor::run`] と同じく実行し、段ごとの枠と実行した命令の数を `meter` に伝える。
    ///
    /// # Errors
    ///
    /// [`Executor::run`] と同じ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: Executor::run と同じ
    /// - 後: Executor::run と同じ止まり方・命令の数・CPU とメモリ。実行した命令は全て一度ずつ `meter` に伝える @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: cpu, memory, meter, self
    /// - 失敗: 変えうる cpu, memory, meter, self — Executor::run と同じ
    fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64, meter: &mut R) -> Result<Ran, &'static str>;

    /// 実行器が持つ計測器 ([`Metered`])。持たなければ `None`。実行統括は、ここへ自分の枠 (実行・
    /// サービス・kome の操作など) も伝える。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 計測器を持たなければ `None`
    /// - 後: 実行器が持つ計測器 @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: self
    fn meter(&mut self) -> Option<&mut dyn Meter>;

    /// 翻訳の統括の数 (翻訳したブロック・捨てたブロック・実行した命令の内訳・落ちた理由)。翻訳しない
    /// 実行器は `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 翻訳しない実行器なら `None`
    /// - 後: 翻訳の統括が今までに数えた数 @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    fn counts(&self) -> Option<sake_wasm::dispatch::Stats>;

    /// 実行器の識別: 種類と、実行の結果を変えうる設定 (段の選び方とコードキャッシュの上限)。
    /// 記録はこれを持ち、再生は同じ識別の実行器でだけ行う。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 実行器の種類 (翻訳する実行器は Wasm の実行器の型) と段の選び方とコードキャッシュの上限を書いた一行。計測器は含めない @test(a_translated_run_replays_only_with_the_same_executor)
    fn identity(&self) -> String;
}

/// 計測器 `meter` を持つ実行器: 命令は `inner` が実行し、実行統括と実行器の枠を `meter` に伝える。
#[derive(Debug)]
pub struct Metered<X, R> {
    /// 命令を実行するもの。
    pub inner: X,
    /// 計測器。
    pub meter: R,
}

impl<X: Executor, R: Meter> Executor for Metered<X, R> {
    const METERED: bool = true;

    type Region = X::Region;

    fn begin(&mut self) {
        self.inner.begin();
    }

    fn region(&mut self) -> X::Region {
        self.inner.region()
    }

    fn blocks(region: &X::Region) -> Option<u32> {
        X::blocks(region)
    }

    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64) -> Result<Ran, &'static str> {
        self.inner.run_into(cpu, memory, gate, budget, &mut self.meter)
    }

    fn run_into<N: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64, meter: &mut N) -> Result<Ran, &'static str> {
        self.inner.run_into(cpu, memory, gate, budget, meter)
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        Some(&mut self.meter)
    }

    fn counts(&self) -> Option<sake_wasm::dispatch::Stats> {
        self.inner.counts()
    }

    fn identity(&self) -> String {
        self.inner.identity()
    }
}

/// 参照実行器 ([`exec::run`])。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reference;

impl Executor for Reference {
    const METERED: bool = false;

    type Region = VecRegion;

    fn begin(&mut self) {}

    fn region(&mut self) -> VecRegion {
        VecRegion::default()
    }

    fn blocks(_: &VecRegion) -> Option<u32> {
        None
    }

    fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64, meter: &mut R) -> Result<Ran, &'static str> {
        let ran = exec::run(cpu, memory, Some(gate), budget);
        meter.steps(ran.steps);
        Ok(ran)
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        None
    }

    fn counts(&self) -> Option<sake_wasm::dispatch::Stats> {
        None
    }

    fn identity(&self) -> String {
        "reference".to_owned()
    }
}

impl<E, M> Executor for sake_wasm::dispatch::Translator<E, M>
where
    E: sake_wasm::dispatch::Engine<Module = M>,
{
    const METERED: bool = false;

    type Region = E::Region;

    fn begin(&mut self) {
        self.forget::<Memory<'_>>();
    }

    fn region(&mut self) -> E::Region {
        self.engine_mut().region()
    }

    fn blocks(region: &E::Region) -> Option<u32> {
        Some(sake_guestmem::region::BlockRegion::base(region))
    }

    fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64, meter: &mut R) -> Result<Ran, &'static str> {
        use sake_wasm::dispatch::Broken as Jit;
        sake_wasm::dispatch::Translator::run_metered(self, cpu, memory, Some(gate), budget, meter).map_err(|broken| match broken {
            Jit::Engine(_) => "Wasm の実行器が失敗した",
            Jit::Code(_) => "生成したコードが知らない理由で返った",
            Jit::Trap(_, _) => "生成したコードが知らないトラップを返した",
            Jit::NoFault => "生成したコードが失敗したアクセス無しに Fault で返った",
            Jit::Overrun => "生成したコードが実行量より多く実行した",
        })
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        None
    }

    fn counts(&self) -> Option<sake_wasm::dispatch::Stats> {
        Some(self.stats())
    }

    fn identity(&self) -> String {
        let (profile, limits) = self.setup();
        format!("translator {} {profile:?} {limits:?}", core::any::type_name::<E>())
    }
}

/// 借りた実行器も実行器である ([`super::run_with`] は呼び出し側の実行器を借りる)。
impl<E: Executor + ?Sized> Executor for &mut E {
    const METERED: bool = E::METERED;

    type Region = E::Region;

    fn begin(&mut self) {
        (**self).begin();
    }

    fn region(&mut self) -> E::Region {
        (**self).region()
    }

    fn blocks(region: &E::Region) -> Option<u32> {
        E::blocks(region)
    }

    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64) -> Result<Ran, &'static str> {
        (**self).run(cpu, memory, gate, budget)
    }

    fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Gate, budget: u64, meter: &mut R) -> Result<Ran, &'static str> {
        (**self).run_into(cpu, memory, gate, budget, meter)
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        (**self).meter()
    }

    fn counts(&self) -> Option<sake_wasm::dispatch::Stats> {
        (**self).counts()
    }

    fn identity(&self) -> String {
        (**self).identity()
    }
}
