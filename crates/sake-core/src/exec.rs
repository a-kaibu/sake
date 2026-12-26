//! 命令を実行するもの (実行器) の契約。

use sake_cpu::Cpu;
use sake_cpu::exec::{Gate, Ran};

use sake_isa::{Addr64, Interpreted};
use sake_meter::{Meter, Off};
use sake_guestmem::region::{Region, VecRegion};

use sake_mem::mem::Memory;

/// 命令を実行するもの: 参照実行器 ([`Reference`]) か、翻訳したコードを動かす統括 (sake-jit の `Jit`。
/// sake は翻訳器を知らず、前段が注入する)。どちらも [`sake_cpu::exec::run`] と同じ契約で止まる。
pub trait Executor {
    /// 計測器を持つか。持たない実行器の実行では、実行統括の計測点は型の上で消える (計測しない実行は
    /// 枠の出入りも出来事の組み立ても、時計も読まない)。[`Executor::meter`] が `Some` を返すのは、
    /// これが真の実行器だけ。
    const METERED: bool;

    /// 実行器が作るゲストのメモリの内容の領域 (翻訳したブロックが直に読み書きできる記憶の中)。
    type Region: Region;

    /// 新しい実行を始める。前の実行のために持っているもの (翻訳したコード) を捨て、新しい実行のゲストの
    /// メモリの内容を置く領域 ([`Region`]) を返す。領域はこれでしか得られないので、前の実行のコードを
    /// 持ったまま新しい実行を始めることは書けない。
    ///
    /// # 契約
    /// - 後: 前の実行のために持っているもの (翻訳したコード) を捨て、新しい実行のゲストのメモリの内容を置く、翻訳したブロックが直に読み書きできる領域 @test(the_headless_scenario_translated_matches_windows)
    /// - 変える: self
    fn begin(&mut self) -> Self::Region;

    /// 領域 `region` の先頭の、翻訳したブロックの記憶の中の番地。ブロックを持たない実行器 (参照実行器)
    /// は `None` (領域にブロックの記憶の中の番地を求めない)。
    ///
    /// # 契約
    /// - 拒む: ブロックを持たない実行器 (参照実行器) なら `None`
    /// - 後: ブロックを動かす実行器なら、領域の先頭の、ブロックの記憶の中の番地 @test(the_fast_path_opens_only_with_the_base_the_executor_gives)
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (領域の先頭を返すだけ)
    fn blocks(region: &Self::Region) -> Option<u32>;

    /// `cpu` を `memory` の上で、境界 `gate` (無ければ出口の番地を持たない) に入るか `budget` 個の命令を実行するまで進める。
    ///
    /// # Errors
    ///
    /// 実行器そのものの障害 (生成したコードや Wasm の実行器の誤り)。
    ///
    /// # 契約
    /// - 拒む: 実行器そのものの障害 (生成したコードや Wasm の実行器の誤り) なら、その理由
    /// - 後: `cpu` を `memory` の上で、境界 `gate` (無ければ出口の番地を持たない) に入るか `budget` 個の命令を実行するまで進め、止まった理由と実行した命令の数 @test(every_run_matches_the_reference_from_cold_to_optimized)
    /// - 変える: cpu, memory, self
    /// - 失敗: 変えうる cpu, memory, self — 実行器の障害は命令の途中で起こりうる。実行は止める @test(a_failing_engine_stops_the_run_with_its_error)
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64) -> Result<Ran, &str>)]
    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64) -> Result<Ran, &'static str> {
        self.run_into(cpu, memory, gate, budget, &mut Off)
    }

    /// [`Executor::run`] と同じく実行し、段ごとの枠と実行した命令の数を `meter` に伝える。
    ///
    /// # Errors
    ///
    /// [`Executor::run`] と同じ。
    ///
    /// # 契約
    /// - 拒む: Executor::run と同じ
    /// - 後: Executor::run と同じ止まり方・命令の数・CPU とメモリ。実行した命令は全て一度ずつ `meter` に伝える @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: cpu, memory, meter, self
    /// - 失敗: 変えうる cpu, memory, meter, self — Executor::run と同じ
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<R>(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64, &mut R) -> Result<Ran, &str>)]
    fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64, meter: &mut R) -> Result<Ran, &'static str>;

    /// 領域 `region` の先頭の、x64 の翻訳したブロックの記憶の中の番地 ([`Executor::blocks`] と同じ)。
    ///
    /// # 契約
    /// - 拒む: x64 のブロックが領域を直に読み書きできない実行器なら `None`
    /// - 後: 直に読み書きできる実行器なら、領域の先頭の、ブロックの記憶の中の番地 @test(sake::x64translated translated_x64_guests_end_as_the_reference)
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (領域の先頭を返すだけ)
    fn blocks_x64(region: &Self::Region) -> Option<u32>;

    /// x64 の `cpu` を `memory` の上で、境界 `gate` に入るか `budget` 個の命令を実行するまで進め、実行した命令の数を `meter` に伝える。
    ///
    /// # Errors
    ///
    /// 実行器そのものの障害。
    ///
    /// # 契約
    /// - 拒む: 実行器そのものの障害なら、その理由
    /// - 後: [`sake_x64::exec::run`] と同じ止まり方・命令の数・CPU とメモリ @test(sake::x64translated translated_x64_guests_end_as_the_reference)
    /// - 変える: cpu, memory, meter, self
    /// - 失敗: 変えうる cpu, memory, meter, self — 実行器の障害は命令の途中で起こりうる。実行は止める
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<R>(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64, &mut R) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64_into<R: Meter + ?Sized>(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64, meter: &mut R) -> Result<sake_x64::exec::Ran, &'static str>;

    /// [`Executor::run_x64_into`] を計測せずに呼ぶ ([`Metered`] は自分の計測器に伝える)。
    ///
    /// # Errors
    ///
    /// [`Executor::run_x64_into`] と同じ。
    ///
    /// # 契約
    /// - 拒む: Executor::run_x64_into と同じ
    /// - 後: Executor::run_x64_into と同じ @test(sake::x64translated translated_x64_guests_end_as_the_reference)
    /// - 変える: cpu, memory, self
    /// - 失敗: 変えうる cpu, memory, self — Executor::run_x64_into と同じ
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64) -> Result<sake_x64::exec::Ran, &'static str> {
        self.run_x64_into(cpu, memory, gate, budget, &mut Off)
    }

    /// 実行器が持つ計測器 ([`Metered`])。持たなければ `None`。実行統括は、ここへ自分の枠 (実行・
    /// サービス・kome の操作など) も伝える。
    ///
    /// # 契約
    /// - 拒む: 計測器を持たなければ `None`
    /// - 後: 実行器が持つ計測器 @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    /// - 変える: self
    fn meter(&mut self) -> Option<&mut dyn Meter>;

    /// 翻訳の統括の数 (翻訳したブロック・捨てたブロック・実行した命令の内訳・落ちた理由)。翻訳しない
    /// 実行器は `None`。
    ///
    /// # 契約
    /// - 拒む: 翻訳しない実行器なら `None`
    /// - 後: 翻訳の統括が今までに数えた数 @test(a_profiled_run_matches_the_plain_run_and_names_its_frames)
    fn counts(&self) -> Option<sake_meter::jit::Stats>;

    /// 実行器の識別: 種類と、実行の結果を変えうる設定 (段の選び方とコードキャッシュの上限)。
    /// 記録はこれを持ち、再生は同じ識別の実行器でだけ行う。
    ///
    /// # 契約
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

    fn begin(&mut self) -> X::Region {
        self.inner.begin()
    }

    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (領域の先頭を返すだけ)
    fn blocks(region: &X::Region) -> Option<u32> {
        X::blocks(region)
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64) -> Result<Ran, &str>)]
    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64) -> Result<Ran, &'static str> {
        self.inner.run_into(cpu, memory, gate, budget, &mut self.meter)
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<N>(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64, &mut N) -> Result<Ran, &str>)]
    fn run_into<N: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64, meter: &mut N) -> Result<Ran, &'static str> {
        self.inner.run_into(cpu, memory, gate, budget, meter)
    }

    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (領域の先頭を返すだけ)
    fn blocks_x64(region: &X::Region) -> Option<u32> {
        X::blocks_x64(region)
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<N>(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64, &mut N) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64_into<N: Meter + ?Sized>(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64, meter: &mut N) -> Result<sake_x64::exec::Ran, &'static str> {
        self.inner.run_x64_into(cpu, memory, gate, budget, meter)
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64) -> Result<sake_x64::exec::Ran, &'static str> {
        self.inner.run_x64_into(cpu, memory, gate, budget, &mut self.meter)
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        Some(&mut self.meter)
    }

    fn counts(&self) -> Option<sake_meter::jit::Stats> {
        self.inner.counts()
    }

    fn identity(&self) -> String {
        self.inner.identity()
    }
}

/// 64 ビットの番地で動く CPU `C` の命令を実行するもの: 参照実行器か、翻訳したコードを動かす統括 (sake-jit の `WideJit`)。
/// CPU の種類は型の引数で受け取る。どちらも同じ契約で止まる。
pub trait WideExecutor<C> {
    /// 実行器が作るゲストのメモリの内容の領域 (翻訳したブロックが直に読み書きできる記憶の中)。
    type Region: Region;
    /// 止まった理由。
    type Exit;

    /// 新しい実行を始める ([`Executor::begin`] と同じ)。
    ///
    /// # 契約
    /// - 後: 前の実行のために持っているもの (翻訳したコード) を捨て、新しい実行のゲストのメモリの内容を置く領域 @test(translated_programs_end_as_the_reference)
    /// - 変える: self
    fn start(&mut self) -> Self::Region;

    /// 領域 `region` の先頭の、翻訳したブロックの記憶の中の番地 ([`Executor::blocks`] と同じ)。
    ///
    /// # 契約
    /// - 拒む: ブロックを持たない実行器 (参照実行器) なら `None`
    /// - 後: ブロックを動かす実行器なら、領域の先頭の、ブロックの記憶の中の番地 @test(translated_programs_end_as_the_reference)
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (領域の先頭を返すだけ)
    fn base(region: &Self::Region) -> Option<u32>;

    /// `cpu` を `memory` の上で、止まるか `budget` 個の命令を実行するまで進める。
    ///
    /// # Errors
    ///
    /// 実行器そのものの障害 (生成したコードや Wasm の実行器の誤り)。
    ///
    /// # 契約
    /// - 拒む: 実行器そのものの障害なら、その理由
    /// - 後: 止まった理由と、完了した命令の数。どの実行器でも同じ @test(translated_programs_end_as_the_reference)
    /// - 変える: cpu, memory, self
    /// - 失敗: 変えうる cpu, memory, self — 実行器の障害は命令の途中で起こりうる。実行は止める
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut C, &mut Memory, u64) -> Result<(Self::Exit, u64), &str>)]
    fn advance(&mut self, cpu: &mut C, memory: &mut Memory<'_>, budget: u64) -> Result<(Self::Exit, u64), &'static str>;
}

/// 参照実行器 ([`sake_mem::run::narrow`] と、64 ビットの CPU の [`Interpreted::interpret`])。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reference;

impl Executor for Reference {
    const METERED: bool = false;

    type Region = VecRegion;

    fn begin(&mut self) -> VecRegion {
        VecRegion::default()
    }

    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (無いことを返すだけ)
    fn blocks(_: &VecRegion) -> Option<u32> {
        None
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<R>(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64, &mut R) -> Result<Ran, &str>)]
    fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64, meter: &mut R) -> Result<Ran, &'static str> {
        let ran = sake_mem::run::narrow(cpu, memory, gate, budget);
        meter.steps(ran.steps);
        Ok(ran)
    }

    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (無いことを返すだけ)
    fn blocks_x64(_: &VecRegion) -> Option<u32> {
        None
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<R>(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64, &mut R) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64_into<R: Meter + ?Sized>(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64, meter: &mut R) -> Result<sake_x64::exec::Ran, &'static str> {
        let ran = sake_mem::run::wide(cpu, memory, gate, budget);
        meter.steps(ran.steps);
        Ok(ran)
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        None
    }

    fn counts(&self) -> Option<sake_meter::jit::Stats> {
        None
    }

    fn identity(&self) -> String {
        "reference".to_owned()
    }
}

/// 借りた実行器も実行器である (`sake::run::run_with` は呼び出し側の実行器を借りる)。
impl<C: Interpreted> WideExecutor<C> for Reference {
    type Region = VecRegion;
    type Exit = C::Exit;

    fn start(&mut self) -> VecRegion {
        VecRegion::default()
    }

    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (無いことを返すだけ)
    fn base(_: &VecRegion) -> Option<u32> {
        None
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut C, &mut Memory, u64) -> Result<(C::Exit, u64), &str>)]
    fn advance(&mut self, cpu: &mut C, memory: &mut Memory<'_>, budget: u64) -> Result<(C::Exit, u64), &'static str> {
        let ran = cpu.interpret(memory, budget);
        Ok((ran.exit, ran.steps))
    }
}

impl<E: Executor + ?Sized> Executor for &mut E {
    const METERED: bool = E::METERED;

    type Region = E::Region;

    fn begin(&mut self) -> E::Region {
        (**self).begin()
    }

    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (領域の先頭を返すだけ)
    fn blocks(region: &E::Region) -> Option<u32> {
        E::blocks(region)
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64) -> Result<Ran, &str>)]
    fn run(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64) -> Result<Ran, &'static str> {
        (**self).run(cpu, memory, gate, budget)
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<R>(&mut Self, &mut Cpu, &mut Memory, Option<Gate>, u64, &mut R) -> Result<Ran, &str>)]
    fn run_into<R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, memory: &mut Memory<'_>, gate: Option<Gate>, budget: u64, meter: &mut R) -> Result<Ran, &'static str> {
        (**self).run_into(cpu, memory, gate, budget, meter)
    }

    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (領域の先頭を返すだけ)
    fn blocks_x64(region: &E::Region) -> Option<u32> {
        E::blocks_x64(region)
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<R>(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64, &mut R) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64_into<R: Meter + ?Sized>(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64, meter: &mut R) -> Result<sake_x64::exec::Ran, &'static str> {
        (**self).run_x64_into(cpu, memory, gate, budget, meter)
    }

    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn(&mut Self, &mut sake_x64::Cpu, &mut Memory, Option<sake_isa::Gate<Addr64>>, u64) -> Result<sake_x64::exec::Ran, &str>)]
    fn run_x64(&mut self, cpu: &mut sake_x64::Cpu, memory: &mut Memory<'_>, gate: Option<sake_isa::Gate<Addr64>>, budget: u64) -> Result<sake_x64::exec::Ran, &'static str> {
        (**self).run_x64(cpu, memory, gate, budget)
    }

    fn meter(&mut self) -> Option<&mut dyn Meter> {
        (**self).meter()
    }

    fn counts(&self) -> Option<sake_meter::jit::Stats> {
        (**self).counts()
    }

    fn identity(&self) -> String {
        (**self).identity()
    }
}
