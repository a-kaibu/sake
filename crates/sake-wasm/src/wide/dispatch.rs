//! 64 ビットのブロックを選んで動かす統括: 参照実行器の `run` と同じ止まり方・同じ状態・同じ実行量で返す。
//!
//! 32 ビットの統括 ([`crate::dispatch`]) と同じ置き場 ([`Shelf`]) とつなぎを使い、古いコードを走らせない決まりも同じである。段は
//! 一つだけで、持ち上げる命令は最適化の段のブロックに、持ち上げない命令は一つずつ参照実行器が実行する。ブロックが完了しない命令に
//! 当たって Interpret で返ったら、その命令を参照実行器で実行して、止まる理由と途中の状態を得る。
//!
//! CPU の種類ごとに違う所は [`Arch`] に集める。

use core::marker::PhantomData;

use sake_cpu::exec::BlockLimit;
use sake_guestmem::WidePage;
use sake_guestmem::backing::Backing;
use sake_guestmem::region::RegionSource;
use sake_isa::{Addr64, Bus, Gate};
use sake_meter::jit::{Fallback, Stats};
use sake_meter::{Frame, Meter, Off, Phase};
use sake_ssa::Rounding;
use sake_ssa::ir::Block;
use sake_ssa::isa::Word;
use sake_ssa::lift::{Outline, Reach};

use super::Target;
use super::head::Head;
use crate::abi::{Bases, Code, Running, Span};
use crate::cache::{Heat, Limits};
use crate::compiler::Passes;
use crate::dispatch::{BATCH_MOST, Broken};
use crate::emit::{COLD_RUNS, WARM_RUNS};
use crate::links::Chain;
use crate::region::{Regions, loop_starts};
use crate::shelf::{Loader, Placed, Shelf};

/// 統括が動かす 64 ビットの CPU: 参照実行器の一命令と、持ち上げと、状態の記憶との行き来。
pub trait Arch: Target {
    /// CPU の状態。
    type Cpu;
    /// 解読した命令。
    type Inst: Copy;
    /// 止まった理由。
    type Exit: Copy;
    /// 状態の記憶の、CPU の状態の部分。
    type Bytes: AsRef<[u8]> + AsMut<[u8]>;
    /// 全て 0 の [`Arch::Bytes`]。
    const BLANK: Self::Bytes;
    /// 実行量を使い切った。
    const BUDGET: Self::Exit;
    /// 境界の番地 `at` に入った。
    ///
    /// # 契約
    /// - 後: 番地 `at` を持つ、境界で止まった理由 @test(x64_runs_match_the_reference_at_every_budget)
    fn gate(at: Addr64) -> Self::Exit;
    /// 次の命令の番地。
    ///
    /// # 契約
    /// - 後: `cpu` が次に実行する命令の番地 @test(x64_runs_match_the_reference_at_every_budget)
    fn pc(cpu: &Self::Cpu) -> Addr64;
    /// 一命令ごとに止まる状態か (x86 の TF)。生成したコードはこれを見ない。
    ///
    /// # 契約
    /// - 後: 次の一命令の後で止まる状態なら真 @test(a_trap_flag_stops_after_every_instruction)
    fn traps_after_each(cpu: &Self::Cpu) -> bool;
    /// 番地 `at` の命令を読んで解読する。
    ///
    /// # 契約
    /// - 拒む: 読めないか解読できなければ、その命令を実行したときに止まる理由 (状態は変えない)
    /// - 後: 番地 `at` の命令 @test(x64_runs_match_the_reference_at_every_budget)
    /// - 変える: bus
    /// - 失敗: 変えうる bus — 失敗の理由を控えてよい (ゲストのメモリは変えない)
    fn decode<B: Bus<Addr64>>(bus: &mut B, at: Addr64) -> Result<Self::Inst, Self::Exit>;
    /// 命令がブロックに入るか ([`Arch::lift`] の区切りと同じ)。
    ///
    /// # 契約
    /// - 後: 持ち上げがその命令で終わるか、その前で終わるか、続くか @test(the_x64_reach_is_where_the_lifter_ends)
    fn reach(inst: Self::Inst) -> Reach;
    /// 今の番地で解読した命令 `inst` を参照実行器で一つ実行し、完了した命令の数 (0 か 1) と、止まったならその理由を返す。
    ///
    /// # 契約
    /// - 前: `inst` は今の番地の命令の解読 @caller
    /// - 後: 参照実行器の一命令と同じ状態とメモリ。完了した命令の数と、止まった理由 @test(x64_runs_match_the_reference_at_every_budget)
    /// - 変える: bus, cpu
    ///
    /// 篩型で絞らない: 完了の数は 0 か 1 で、統括は足すだけ
    #[flux_rs::spec(fn(&mut Self::Cpu, &mut B, Self::Inst) -> (u64, Option<Self::Exit>))]
    fn step<B: Bus<Addr64>>(cpu: &mut Self::Cpu, bus: &mut B, inst: Self::Inst) -> (u64, Option<Self::Exit>);
    /// 浮動小数点の不正確の印。印の無いうちは、誤差の無い計算だけをブロックの中で終わらせる持ち上げにする。
    ///
    /// # 契約
    /// - 後: `cpu` の印が立っているなら [`Rounding::Rounded`] @test(a_loop_of_exact_floats_stays_translated_until_the_first_rounding) @test(arm64_floats_stay_translated_before_and_after_the_first_rounding)
    fn rounding(cpu: &Self::Cpu) -> Rounding;
    /// ブロックの形が、[`Arch::lift`] へ渡した `rounding` によるか。
    ///
    /// # 契約
    /// - 後: 印の仮定で変わりうるブロックなら真 @test(a_loop_of_exact_floats_stays_translated_until_the_first_rounding)
    fn rounds(block: &Block<Self>) -> bool;
    /// 番地 `start` から始まるブロック。
    ///
    /// # 契約
    /// - 後: 不正確の印が `rounding` だと仮定して、境界 `gate` の手前まで、命令 `limit` 個までを持ち上げたブロック @test(x64_blocks_and_their_rewrites_match_the_reference)
    /// - 変える: bus
    fn lift<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit, rounding: Rounding) -> Block<Self>;
    /// 番地 `start` から始まるブロックの外形。
    ///
    /// # 契約
    /// - 後: 同じ引数の [`Arch::lift`] のブロックの先頭・終わり・命令の数と、行き先 @test(an_x64_outline_agrees_with_the_lifted_block)
    /// - 変える: bus
    fn outline<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit) -> Outline<Addr64>;
    /// 呼び出しの前の状態の記憶。
    ///
    /// # 契約
    /// - 後: CPU の状態と、速い経路の表と領域の先頭 `bases` を持ち、命令の数が 0 の状態の記憶 @test(x64_modules_run_the_same_as_the_reference)
    fn encode(cpu: &Self::Cpu, bases: Bases) -> Self::Bytes;
    /// 呼び出しの後の状態の記憶を `cpu` へ写し、実行した命令の数を返す。
    ///
    /// # 契約
    /// - 拒む: 状態の記憶が約束に合わなければ `None`
    /// - 後: ブロックが変えうる状態を `cpu` へ写し、実行した命令の数を返す @test(x64_modules_run_the_same_as_the_reference)
    /// - 変える: cpu
    /// - 失敗: 何も変えない @test(an_unknown_lazy_code_changes_nothing)
    ///
    /// 篩型で絞らない: 命令の数はどの値でも
    #[flux_rs::spec(fn(&Self::Bytes, &mut Self::Cpu) -> Option<u64>)]
    fn decode_state(bytes: &Self::Bytes, cpu: &mut Self::Cpu) -> Option<u64>;
}

/// 64 ビットのブロックの実行器。
pub trait Engine<I: Arch>: Loader<Addr64> + RegionSource {
    /// ブロックの記憶 `env.guest` が、32 ビットの実行器 ([`crate::dispatch::Engine`]) と同じ記憶か。同じなら、32 ビットの
    /// 実行器が作った領域の内容を、64 ビットのブロックも直に読み書きできる。
    const SHARES_GUEST: bool;

    /// `run(budget)` を呼ぶ。状態の記憶は [`Arch::encode`] で作り、返った後に [`Arch::decode_state`] で `cpu` へ戻す。メモリの
    /// import は `bus` で答え、`store` の結果は、実行中のブロックの命令 (状態の記憶の [`super::abi::NEXT`] を `chain` で引いた
    /// もの。つないでいないなら入口のブロックの `code`) に照らして作る。
    ///
    /// # 契約
    /// - 前: `module` は instantiate が返して release していない module @caller
    /// - 拒む: 実行器が失敗すれば `Err`
    /// - 後: `run(budget)` を呼んだ結果。書き込みが見張った頁を書いたら、その場で全てのつなぎを外し unlinked を立てる @test(x64_runs_match_the_reference_at_every_budget) @test(x64_code_rewritten_by_a_linked_block_runs_anew)
    /// - 変える: self, cpu, bus
    /// - 失敗: 変えうる self, cpu, bus — 実行器の失敗の前に実行した命令の分。統括は Broken を返して実行を止める
    ///
    /// 篩型で絞らない: 実行量はどの値でも
    #[flux_rs::spec(fn<B>(&mut Self, &Self::Module, &mut I::Cpu, &mut B, u64, Running<Addr64, WidePage>, &Chain<Addr64, WidePage>) -> Result<Called, Self::Error>)]
    fn call<B: Backing<Addr64, WidePage>>(&mut self, module: &Self::Module, cpu: &mut I::Cpu, bus: &mut B, budget: u64, code: Running<Addr64, WidePage>, chain: &Chain<Addr64, WidePage>) -> Result<Called, Self::Error>;
}

/// `run` の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Called {
    /// 理由の番号。
    pub code: i32,
    /// 実行した命令の数。
    pub steps: u64,
    /// 書き込みが見張った頁を書いたので、呼び出しの途中でつなぎを全て外した。
    pub unlinked: bool,
}

/// [`WideTranslator::run`] の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran<X> {
    /// 止まった理由。
    pub exit: X,
    /// 完了した命令の数。
    pub steps: u64,
}

/// いつ、どれだけの命令を翻訳するか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    /// 一つのブロックの命令の数の上限。
    pub block_limit: BlockLimit,
    /// 翻訳する前に、ブロックの入口へ参照実行器で何回入るか (0 なら初めて入るときに翻訳する)。
    pub translate_after: u32,
    /// 翻訳するときに、参照実行器でこの回数以上入った冷たい入口も一緒に翻訳して一つの module にまとめる (`translate_after` 以上なら
    /// まとめない)。
    pub batch_after: u32,
    /// 分岐でつながるブロックを一つの関数にまとめるか ([`crate::region`])。
    pub regions: Regions,
}

impl Profile {
    /// 製品の形 (32 ビットの [`crate::emit::TargetProfile::OPTIMIZING`] と同じ回数)。
    pub const OPTIMIZING: Profile = Profile { block_limit: BlockLimit::MAX, translate_after: COLD_RUNS, batch_after: WARM_RUNS, regions: Regions::Joined };
}

/// 置いたブロックの中身。
struct Content {
    span: Span<Addr64>,
    wasm: Vec<u8>,
    /// 不正確の印が立っていないと仮定した形で、立っていれば別の形になる。
    exact: bool,
}

impl Placed<Addr64> for Content {
    fn span(&self) -> Span<Addr64> {
        self.span
    }

    ///
    /// 篩型で絞らない: バイト列はどの長さでも (読み出すだけ)
    fn wasm(&self) -> &[u8] {
        &self.wasm
    }

    fn links(&self) -> bool {
        true
    }
}

/// 参照実行器で走らせるときの区切りと、落ちた理由。
#[derive(Clone, Copy)]
struct Bounds {
    gate: Option<Gate<Addr64>>,
    budget: u64,
    limit: BlockLimit,
    why: Fallback,
}

/// 持ち上げの区切りと仮定 ([`Arch::lift`] へ渡すもの)。
#[derive(Clone, Copy)]
struct Shape {
    gate: Option<Gate<Addr64>>,
    limit: BlockLimit,
    rounding: Rounding,
    regions: Regions,
}

/// 翻訳したブロックの置き場と、実行器。
pub struct WideTranslator<I, E, M> {
    shelf: Shelf<E, M, Addr64, WidePage, Content>,
    profile: Profile,
    /// 新しく翻訳するブロックが、不正確の印について仮定すること。一度立ったら、印の立った形だけを作る。
    rounding: Rounding,
    /// ブロックの module の頭 (最初に翻訳するときに作る)。
    head: Option<Head>,
    isa: PhantomData<fn() -> I>,
}

/// 番地 `start` から翻訳する。
///
/// # 契約
/// - 拒む: 持ち上げる命令が無いか、module を作れなければ `None`
/// - 後: `start` からのブロック (まとめるなら `start` の領域のブロックの全て) を持ち上げて最適化した module と、`start` から一番遠い終わりまでの範囲。段ごとに計測器の枠に入り、重複ロードを除いたブロックごとに `stats.deduped` を一つ足す @test(x64_runs_match_the_reference_at_every_budget) @test(a_wide_loop_of_many_blocks_is_one_module)
/// - 変える: bus, meter, stats
fn compile<I: Arch, B: Bus<Addr64>, R: Meter + ?Sized>(bus: &mut B, start: Addr64, shape: Shape, head: &Head, stats: &mut Stats, meter: &mut R) -> Option<Content> {
    let Shape { gate, limit, rounding, regions } = shape;
    let starts = match regions {
        Regions::Single => vec![start],
        Regions::Joined => loop_starts::<Addr64, WidePage, _>(start, gate, |at| Some(I::outline(bus, at, gate, limit))),
    };
    let mut blocks: Vec<Block<I>> = Vec::with_capacity(starts.len());
    for at in starts {
        let open = meter.enter(Frame::Phase(Phase::Lift));
        let lifted = I::lift(bus, at, gate, limit, rounding);
        meter.leave(open);
        let prepared = crate::tier::optimize(lifted, Passes::default(), meter);
        stats.deduped = stats.deduped.saturating_add(u64::from(prepared.deduped));
        blocks.push(prepared.block);
    }
    let bytes = blocks.iter().map(|block| block.end.long().wrapping_sub(start.get())).max()?;
    let span = Span { start, bytes: u32::try_from(bytes).ok()? };
    let open = meter.enter(Frame::Phase(Phase::Emit));
    let wasm = super::module(head, &blocks);
    meter.leave(open);
    Some(Content { span, wasm: wasm?, exact: rounding == Rounding::Exact && blocks.iter().any(I::rounds) })
}

/// 参照実行器で `first` (今の番地の命令) から、ブロックと同じ区切り ([`Arch::reach`]、境界の手前、`bounds` の命令の数) まで
/// 実行する。止まったなら、その理由。
///
/// # 契約
/// - 前: `first` は今の番地の命令の解読 @caller
/// - 拒む: 区切りまで止まらなければ `None`
/// - 後: 参照実行器で、ブロックと同じ区切りまで実行し (最初の命令を持ち上げないなら、それだけを実行する)、完了した命令を `steps` と参照実行器の数と計測器に足し、落ちた理由を一つ数える。止まったならその理由 @test(cold_x64_runs_enter_only_where_blocks_start)
/// - 変える: bus, cpu, meter, stats, steps
///
/// 篩型で絞らない: 整数はどの値でも (実行の制御を動かすだけ)
#[flux_rs::spec(fn<I, B, R>(&mut I::Cpu, &mut B, I::Inst, Bounds, &mut u64, &mut Stats, &mut R) -> Option<I::Exit>)]
fn interpret<I: Arch, B: Bus<Addr64>, R: Meter + ?Sized>(cpu: &mut I::Cpu, bus: &mut B, first: I::Inst, bounds: Bounds, steps: &mut u64, stats: &mut Stats, meter: &mut R) -> Option<I::Exit> {
    let Bounds { gate, budget, limit, why } = bounds;
    stats.fallbacks.add(why);
    let open = meter.enter(Frame::Fallback(why));
    let mut done = 0usize;
    let mut inst = first;
    let stopped = loop {
        let reach = I::reach(inst);
        if done > 0 && matches!(reach, Reach::Before(_)) {
            break None;
        }
        let (completed, stopped) = I::step(cpu, bus, inst);
        *steps = steps.saturating_add(completed);
        stats.interpreted = stats.interpreted.saturating_add(completed);
        R::steps(meter, completed);
        if stopped.is_some() {
            break stopped;
        }
        done = done.saturating_add(1);
        let at = I::pc(cpu);
        if reach != Reach::Inside || limit.reached(done) || *steps >= budget || gate.is_some_and(|gate| gate.contains(at)) {
            break None;
        }
        match I::decode(bus, at) {
            Ok(next) => inst = next,
            Err(exit) => break Some(exit),
        }
    };
    meter.leave(open);
    stopped
}

impl<I, E, M> WideTranslator<I, E, M> {
    /// `engine` で動かす。
    ///
    /// # 契約
    /// - 後: 実行器 `engine` で、翻訳の形 `profile` と上限 `limits` の、何も置いていない統括 @test(x64_runs_match_the_reference_at_every_budget)
    pub const fn new(engine: E, profile: Profile, limits: Limits) -> WideTranslator<I, E, M> {
        WideTranslator { shelf: Shelf::new(engine, limits), profile, rounding: Rounding::Exact, head: None, isa: PhantomData }
    }

    /// 実行した命令の内訳。
    ///
    /// # 契約
    /// - 後: 実行した命令の内訳 @test(x64_runs_match_the_reference_at_every_budget)
    #[must_use]
    pub const fn stats(&self) -> Stats {
        self.shelf.stats
    }

    /// 置いているブロックの数。
    ///
    /// # 契約
    /// - 後: 置いているブロックの数 (上限 limits.blocks 以下) @test(any_x64_cache_limits_run_the_same_as_the_reference)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub fn blocks(&self) -> usize {
        self.shelf.blocks.len()
    }

    /// 置いているブロックの Wasm のバイト数の合計。
    ///
    /// # 契約
    /// - 後: 置いているブロックの Wasm のバイト数の合計 @test(any_x64_cache_limits_run_the_same_as_the_reference)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub const fn bytes(&self) -> usize {
        self.shelf.blocks.bytes()
    }

    /// 実行器 (書き換えられる)。
    ///
    /// # 契約
    /// - 後: 実行器 (書き換えられる) @test(x64_runs_match_the_reference_at_every_budget)
    /// - 変える: self.shelf
    pub const fn engine_mut(&mut self) -> &mut E {
        &mut self.shelf.engine
    }
}

impl<I: Arch, E: Engine<I, Module = M>, M> WideTranslator<I, E, M> {
    /// 置いているブロックを全て捨て、module を実行器へ返す。
    ///
    /// # 契約
    /// - 後: つなぎを外し、置いているブロックを全て捨てて module を実行器へ返し、冷たい入口の数も忘れる @test(translated_programs_end_as_the_reference)
    /// - 変える: self.rounding, self.shelf
    pub fn forget(&mut self) {
        self.shelf.forget();
        self.rounding = Rounding::Exact;
    }

    /// 不正確の印が初めて立ったなら、立っていないと仮定したブロックを捨てて、これからは立っている形で翻訳する。
    ///
    /// # 契約
    /// - 後: `cpu` の印が立っていれば、仮定は立っている方で、立っていない仮定のブロックは置いていない。他は何も変えない @test(a_loop_of_exact_floats_stays_translated_until_the_first_rounding)
    /// - 変える: self.rounding, self.shelf
    fn follow(&mut self, cpu: &I::Cpu) {
        if self.rounding == Rounding::Exact && I::rounding(cpu) == Rounding::Rounded {
            self.rounding = Rounding::Rounded;
            for start in self.shelf.blocks.starts(|content| content.exact) {
                self.shelf.discard(start);
            }
        }
    }

    /// 番地 `start` から翻訳して置く。もうすぐ翻訳する冷たい入口も一緒に翻訳し、一つの module にまとめて読み込む。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: `start` のブロックを置いて `true`。翻訳できない、上限より大きい、置けないなら `false`。冷たい入口は番地の順に、まとめた数が BATCH_MOST 個まで、バイト数の合計が上限まで一緒に置く @test(any_x64_cache_limits_run_the_same_as_the_reference)
    /// - 変える: bus, meter, self.shelf, self.head
    /// - 失敗: 変えうる bus, meter, self.shelf, self.head — 上限で空にした置き場、翻訳した数、実行器の失敗の理由、初めて使う翻訳の頭
    fn place<B: Backing<Addr64, WidePage>, R: Meter + ?Sized>(&mut self, bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, meter: &mut R) -> Result<bool, Broken<E::Error>> {
        let Limits { blocks, bytes: most } = self.shelf.blocks.limits();
        if blocks == 0 {
            return Ok(false);
        }
        let shape = Shape { gate, limit: self.profile.block_limit, rounding: self.rounding, regions: self.profile.regions };
        let head = self.head.get_or_insert_with(Head::new);
        let Some(first) = compile::<I, B, R>(bus, start, shape, head, &mut self.shelf.stats, meter) else { return Ok(false) };
        let mut bytes = first.wasm.len();
        if bytes > most {
            return Ok(false);
        }
        let mut batch = vec![first];
        while batch.len() < BATCH_MOST {
            let Some(next) = self.shelf.cold.pop_warm() else { break };
            let Some(block) = compile::<I, B, R>(bus, next, shape, head, &mut self.shelf.stats, meter) else { continue };
            let Some(total) = bytes.checked_add(block.wasm.len()).filter(|total| *total <= most) else { continue };
            bytes = total;
            self.shelf.cold.forget(next);
            batch.push(block);
        }
        for _ in &batch {
            self.shelf.stats.translated = self.shelf.stats.translated.saturating_add(1);
            self.shelf.stats.optimized = self.shelf.stats.optimized.saturating_add(1);
        }
        self.shelf.load(bus, batch, gate, meter).map_err(Broken::Engine)
    }

    /// 参照実行器の `run` と同じ契約で、最大 `budget` 個の命令を実行する。
    ///
    /// # 契約
    /// - 拒む: 実行器が失敗するか、生成したコードが約束に合わない (作らない理由、実行量を越えた実行) なら `Broken`
    /// - 後: 参照実行器の run と同じ止まり方・命令の数・CPU の状態・メモリで、最大 `budget` 個の命令を実行する @test(x64_runs_match_the_reference_at_every_budget) @test(any_x64_cache_limits_run_the_same_as_the_reference)
    /// - 変える: bus, cpu, self.shelf, self.head, self.rounding
    /// - 失敗: 変えうる bus, cpu, self.shelf, self.head, self.rounding — 失敗の前に実行した命令の分と置き場。呼び出し側は実行を止める @test(a_failing_wide_engine_stops_the_run_with_its_error)
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<B>(&mut Self, &mut I::Cpu, &mut B, Option<Gate<Addr64>>, u64) -> Result<Ran<I::Exit>, Broken<E::Error>>)]
    pub fn run<B: Backing<Addr64, WidePage>>(&mut self, cpu: &mut I::Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64) -> Result<Ran<I::Exit>, Broken<E::Error>> {
        self.run_metered(cpu, bus, gate, budget, &mut Off)
    }

    /// [`WideTranslator::run`] と同じく実行し、段ごとの枠と実行した命令の数を計測器 `meter` に伝える。
    ///
    /// # 契約
    /// - 拒む: WideTranslator::run と同じ
    /// - 後: WideTranslator::run と同じ止まり方・命令の数・CPU の状態・メモリ。実行した命令は全て一度ずつ計測器に伝える @test(x64_runs_match_the_reference_at_every_budget)
    /// - 変える: bus, cpu, meter, self.shelf, self.head, self.rounding
    /// - 失敗: 変えうる bus, cpu, meter, self.shelf, self.head, self.rounding — WideTranslator::run と同じ @test(a_failing_wide_engine_stops_the_run_with_its_error)
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut I::Cpu, &mut B, Option<Gate<Addr64>>, u64, &mut R) -> Result<Ran<I::Exit>, Broken<E::Error>>)]
    pub fn run_metered<B: Backing<Addr64, WidePage>, R: Meter + ?Sized>(&mut self, cpu: &mut I::Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64, meter: &mut R) -> Result<Ran<I::Exit>, Broken<E::Error>> {
        self.shelf.resume(bus, gate);
        self.follow(cpu);
        // 失敗した実行は封じない (`?` で返り、次の実行はつなぎを外してから始める)。
        let mut steps = 0u64;
        let heat = Heat { translate_after: self.profile.translate_after, batch_after: self.profile.batch_after, most: self.shelf.blocks.limits().blocks };
        let bounds = Bounds { gate, budget, limit: self.profile.block_limit, why: Fallback::Cold };
        let exit = loop {
            let at = I::pc(cpu);
            if gate.is_some_and(|gate| gate.contains(at)) {
                break I::gate(at);
            }
            if steps >= budget {
                break I::BUDGET;
            }
            // 参照実行器へ任せるなら、その区切り。
            let mut fallback = None;
            if I::traps_after_each(cpu) {
                fallback = Some(Bounds { limit: BlockLimit::ONE, why: Fallback::Inside, ..bounds });
            } else if !self.shelf.blocks.current(bus, at, gate) {
                self.shelf.remove(at);
                let inst = match I::decode(bus, at) {
                    Ok(inst) => inst,
                    Err(exit) => break exit,
                };
                if matches!(I::reach(inst), Reach::Before(_)) {
                    fallback = Some(Bounds { limit: BlockLimit::ONE, why: Fallback::Unplaced, ..bounds });
                } else if self.shelf.cold.entered(at, heat) {
                    fallback = Some(bounds);
                } else if !self.place(bus, at, gate, meter)? {
                    fallback = Some(Bounds { why: Fallback::Unplaced, ..bounds });
                }
            }
            if fallback.is_none() {
                self.shelf.link(bus, at, meter).map_err(Broken::Engine)?;
                let left = budget.saturating_sub(steps);
                let (code, done) = self.enter_block(cpu, bus, at, left, meter)?;
                steps = steps.saturating_add(done);
                match code {
                    Code::Next => {}
                    Code::Interpret => fallback = Some(Bounds { limit: BlockLimit::ONE, why: Fallback::Inside, ..bounds }),
                    // 領域は、実行量を使い切った所でも次のブロックが入らなければ Short で返る。そのときは参照実行器で一つも実行しない。
                    Code::Short => fallback = (steps < budget).then_some(Bounds { why: Fallback::Short, ..bounds }),
                    Code::Budget | Code::Fault | Code::Trap => return Err(Broken::Code(code.number())),
                }
            }
            let Some(bounds) = fallback else { continue };
            let stopped = match I::decode(bus, I::pc(cpu)) {
                Ok(inst) => interpret::<I, B, R>(cpu, bus, inst, bounds, &mut steps, &mut self.shelf.stats, meter),
                Err(exit) => Some(exit),
            };
            self.follow(cpu);
            if let Some(exit) = stopped {
                break exit;
            }
        };
        self.shelf.chain.seal(bus, gate);
        Ok(Ran { exit, steps })
    }

    /// 置いたブロック `at` を実行量 `left` で呼び、返った理由と実行した命令の数を返す。
    ///
    /// # 契約
    /// - 前: 先頭 `at` のブロックは置いてあり、境界と世代は確かめてある @caller
    /// - 拒む: 実行器が失敗すれば `Engine`、知らない理由の番号なら `Code`、実行量を越えて実行したら `Overrun`
    /// - 後: ブロック (とつないだブロック) を実行した状態とメモリ。途中でつなぎを外していれば覚えも消し、走らせている間に自分の頁が書かれたブロックは捨てる @test(x64_code_rewritten_by_a_linked_block_runs_anew)
    /// - 変える: bus, cpu, meter, self.shelf
    /// - 失敗: 変えうる bus, cpu, meter, self.shelf — 失敗の前に実行した命令の分
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut I::Cpu, &mut B, Addr64, u64, &mut R) -> Result<(Code, u64), Broken<E::Error>>)]
    fn enter_block<B: Backing<Addr64, WidePage>, R: Meter + ?Sized>(&mut self, cpu: &mut I::Cpu, bus: &mut B, at: Addr64, left: u64, meter: &mut R) -> Result<(Code, u64), Broken<E::Error>> {
        let Some(entry) = self.shelf.blocks.get_mut(at) else { return Ok((Code::Next, 0)) };
        let first = entry.entered();
        // 初めての呼び出しだけ枠に入る (よく走るブロックの呼び出しごとに時計を読まない)。
        let open = first.then(|| meter.enter(Frame::Phase(Phase::FirstCall)));
        let called = self.shelf.engine.call(&entry.module, cpu, bus, left, entry.running(), &self.shelf.chain);
        if let Some(open) = open {
            meter.leave(open);
        }
        let called = called.map_err(Broken::Engine)?;
        meter.steps(called.steps.min(left));
        let stats = &mut self.shelf.stats;
        stats.calls = stats.calls.saturating_add(1);
        stats.compiled = stats.compiled.saturating_add(called.steps);
        stats.optimized_steps = stats.optimized_steps.saturating_add(called.steps);
        if called.unlinked {
            self.shelf.chain.clear();
            bus.unwatch();
        }
        if called.steps > left {
            return Err(Broken::Overrun);
        }
        let code = Code::from_number(called.code).ok_or(Broken::Code(called.code))?;
        meter.block(sake_meter::BlockRun { entry: at.get(), tier: sake_meter::Tier::Optimized, steps: called.steps, exit: code.exit() });
        Ok((code, called.steps))
    }
}
