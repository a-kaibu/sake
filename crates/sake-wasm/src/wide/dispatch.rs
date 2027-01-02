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
use sake_ssa::Rounding;
use sake_ssa::ir::Block;
use sake_ssa::lift::{Outline, Reach};

use super::Target;
use super::head::Head;
use crate::abi::{Bases, Running, Span};
use crate::cache::Limits;
use crate::emit::{COLD_RUNS, WARM_RUNS};
use crate::fusion::MultiplyAdd;
use crate::links::Chain;
use crate::region::{Regions, Seen};
use crate::shelf::{Loader, Placed, Shelf};

mod keep;
mod run;
mod translate;
use self::keep::Form;
pub use crate::shelf::{Build, Refused};
use self::translate::{compile, interpret, notice};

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
    fn lift<B: Bus<Addr64>>(bus: &mut B, start: Addr64, gate: Option<Gate<Addr64>>, limit: BlockLimit, rounding: Rounding) -> Block<Self>;
    /// 番地 `start` から始まるブロックの外形。
    ///
    /// # 契約
    /// - 後: 同じ引数の [`Arch::lift`] のブロックの先頭・終わり・命令の数と、行き先 @test(an_x64_outline_agrees_with_the_lifted_block)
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
    /// - 失敗: 何も変えない @test(an_unknown_lazy_code_changes_nothing)
    #[flux_rs::spec(fn(&Self::Bytes, &mut Self::Cpu) -> Option<u64>)]
    fn decode_state(bytes: &Self::Bytes, cpu: &mut Self::Cpu) -> Option<u64>;
}

/// 64 ビットのブロックの実行器。
pub trait Engine<I: Arch>: Loader<Addr64> + RegionSource {
    /// ブロックの記憶 `env.guest` が、32 ビットの実行器 ([`crate::dispatch::Engine`]) と同じ記憶か。同じなら、32 ビットの
    /// 実行器が作った領域の内容を、64 ビットのブロックも直に読み書きできる。
    const SHARES_GUEST: bool;

    /// この実行器の Wasm の積和の丸め方 ([`crate::fusion::module`] で確かめる)。既定の答えは無い: 実行器ごとに確かめる。
    ///
    /// # 契約
    /// - 後: 一度だけ丸めると確かめられたときだけ [`MultiplyAdd::Once`] @test(wasmi_multiply_adds_fuse)
    fn multiply_add(&mut self) -> MultiplyAdd;

    /// `run(budget)` を呼ぶ。状態の記憶は [`Arch::encode`] で作り、返った後に [`Arch::decode_state`] で `cpu` へ戻す。メモリの
    /// import は `bus` で答え、`store` の結果は、実行中のブロックの命令 (状態の記憶の [`super::abi::NEXT`] を `chain` で引いた
    /// もの。つないでいないなら入口のブロックの `code`) に照らして作る。
    ///
    /// # 契約
    /// - 前: `module` は instantiate が返して release していない module @caller
    /// - 拒む: 実行器が失敗すれば `Err`
    /// - 後: `run(budget)` を呼んだ結果。書き込みが見張った頁を書いたら、その場で全てのつなぎを外し unlinked を立てる @test(x64_runs_match_the_reference_at_every_budget) @test(x64_code_rewritten_by_a_linked_block_runs_anew)
    /// - 失敗: 変えうる self, cpu, bus — 実行器の失敗の前に実行した命令の分。統括は Broken を返して実行を止める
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

    /// V8 上の 64 ビット Linux (32 ビットの [`crate::emit::TargetProfile::V8_LINUX`] と同じ回数)。
    pub const V8_LINUX: Profile = Profile { translate_after: 64, batch_after: 48, ..Self::OPTIMIZING };
}

/// 置いたブロックの中身。
struct Content {
    entry: Addr64,
    /// 領域の全てのブロックが占めるバイト。呼び出し先が入口より低ければ、入口より前から始まる。
    span: Span<Addr64>,
    wasm: Vec<u8>,
    form: Form,
}

impl Placed<Addr64> for Content {
    type Assumed = ();

    fn assumed(&self) {}

    fn span(&self) -> Span<Addr64> {
        self.span
    }

    fn entry(&self) -> Addr64 {
        self.entry
    }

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
    memory_path: super::MemoryPath,
}

/// 翻訳したブロックの置き場と、実行器。
pub struct WideTranslator<I, E, M> {
    shelf: Shelf<E, M, Addr64, WidePage, Content>,
    profile: Profile,
    /// 新しく翻訳するブロックのメモリへの経路。置いてあるブロックを全て捨てる時だけ変える。
    memory_path: super::MemoryPath,
    /// 新しく翻訳するブロックが、不正確の印について仮定すること。一度立ったら、印の立った形だけを作る。
    rounding: Rounding,
    /// ブロックの module の頭 (最初に翻訳するときに作る)。
    head: Option<Head>,
    /// 冷たい実行で見た、間接の呼び出しと分岐の行き先。
    seen: Seen<Addr64>,
    isa: PhantomData<fn() -> I>,
}

impl<I, E, M> WideTranslator<I, E, M> {
    /// `engine` で動かす。
    ///
    /// # 契約
    /// - 後: 実行器 `engine` で、翻訳の形 `profile` と上限 `limits` の、何も置いていない統括 @test(x64_runs_match_the_reference_at_every_budget)
    pub const fn new(engine: E, profile: Profile, limits: Limits) -> WideTranslator<I, E, M> {
        WideTranslator { shelf: Shelf::new(engine, limits), profile, memory_path: super::MemoryPath::Guarded, rounding: Rounding::Exact, head: None, seen: Seen::new(), isa: PhantomData }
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
    pub fn blocks(&self) -> usize {
        self.shelf.blocks.len()
    }

    /// 置いているブロックの Wasm のバイト数の合計。
    ///
    /// # 契約
    /// - 後: 置いているブロックの Wasm のバイト数の合計 @test(any_x64_cache_limits_run_the_same_as_the_reference)
    #[must_use]
    pub const fn bytes(&self) -> usize {
        self.shelf.blocks.bytes()
    }

    /// 実行器 (書き換えられる)。
    ///
    /// # 契約
    /// - 後: 実行器 (書き換えられる) @test(x64_runs_match_the_reference_at_every_budget)
    pub const fn engine_mut(&mut self) -> &mut E {
        &mut self.shelf.engine
    }
}
