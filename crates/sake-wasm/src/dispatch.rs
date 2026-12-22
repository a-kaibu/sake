//! 実行の統括: ブロックを翻訳して Wasm の実行器で動かし、参照実行器の [`sake_cpu::exec::run`]
//! と同じ止まり方・同じ状態・同じ実行量で返す。
//!
//! 翻訳できない命令 (読めない・解読できない) と、TF が立っているときの命令は、参照実行器の
//! [`step`] が一つずつ実行する。どちらも止まる理由と状態は参照実行器そのものである。
//!
//! 翻訳したブロックの置き場 (コードキャッシュ) は、次の五つで古いコードを走らせない:
//!
//! - 置き場は一つのメモリ ([`Backing::space`]) に結びつく。違うメモリを渡されたら、全て捨てる。
//! - ブロックは翻訳したときの頁の世代 ([`Backing::generation`]) と境界 (`Gate`) を持ち、入る
//!   たびに確かめる。世代が変わっていれば (ゲスト・参照実行器・ホストの誰が書いても、保護を
//!   変えても)、境界が違えば、捨てて翻訳し直す。
//! - 実行中のブロックが書き込んだ後、書いた所が自分の命令と重なるか、自分の頁の世代が変わって
//!   いれば (同じ実体を別のアドレスから書いた)、生成したコードはその命令を終えた所で返る
//!   ([`crate::abi::Stored::Code`])。続きは上の確かめで翻訳し直される。
//! - ブロックは互いに直接は飛ばず、次のブロックを毎回この表で引く。表から消せば、そのブロック
//!   へのリンクは全て消える。
//!
//! 表には上限 ([`Limits`]) があり、超えるときは表を空にしてから入れる (どのブロックを残すかの
//! 選び方を持たず、実行は決定的なまま)。バイト数の上限は、実行器が実際に持っている module の
//! バイト数 ([`Engine::held`]) に対する上限である。表から外した module は実行器へ返す
//! ([`Engine::release`])。上限より大きな一つのブロックは置かず、その命令は参照実行器が実行する。

use std::collections::BTreeMap;

use sake_cpu::exec::{BlockLimit, Exit, Gate, MemFault, Ran, fetch_decode};
use sake_cpu::segment::{Empty, Selectors};
use sake_cpu::Cpu;
use sake_meter::{Frame, Meter, Off, Phase};

use crate::abi::{Code, Running, Span, trap_from};
pub use crate::cache::Limits;
use crate::cache::Heat;
use crate::shelf::{Placed, Shelf};
pub use crate::shelf::Loader;
use crate::compiler::{Error as CompileError, Shape};
use crate::emit::{TargetProfile, Tiering};
use crate::translate::Block;
use sake_guestmem::backing::Backing;
use sake_guestmem::Page;

mod load;
pub use self::load::BATCH_MOST;
mod coverage;
mod split;
mod stages;

pub use crate::links::Chain;
pub use self::coverage::{Coverage, Stage};
use sake_meter::jit::{Fallback, Stats};
use self::stages::{Bounds, Heads, baseline, fitting, interpret, interpret_block, shape};

/// 置いたブロックの中身。
struct Content {
    block: Block,
    /// 段。
    tier: Tier,
}

impl Placed<u32> for Content {
    fn span(&self) -> Span {
        Span { start: self.block.start, bytes: self.block.bytes }
    }

    ///
    /// 篩型で絞らない: バイト列はどの長さでも (読み出すだけ)
    #[flux_rs::spec(fn(&Self) -> &[u8])]
    fn wasm(&self) -> &[u8] {
        &self.block.wasm
    }

    /// baseline のまま走った回数を数えているブロックは、入口から入るたびに数えるのでつながない。
    fn links(&self) -> bool {
        !matches!(self.tier, Tier::Baseline(_))
    }
}

/// ブロックの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tier {
    /// baseline。走った回数を数える。
    Baseline(u32),
    /// baseline のまま (最適化の段へ上げない、または上げられない)。
    Settled,
    /// 最適化の段。x87 の値をこの形で持つ。
    Optimized(Shape),
}

/// Wasm の実行器 (試験では Wasm の解釈器、製品ではホストの JavaScript の実行環境)。
pub trait Engine: Loader<u32> + sake_guestmem::region::RegionSource {
    /// `run(budget)` を呼ぶ。状態の記憶は [`crate::abi::encode`] で作り、返った後に
    /// [`crate::abi::decode`] で `cpu` へ戻す。メモリの import は `bus` で答え、最後に失敗した
    /// アクセスを返す。`store` の結果は [`crate::abi::Stored::of`] で、実行中のブロックの命令
    /// (状態の記憶の [`crate::abi::RUNNING`] を `chain` で引いたもの。つないでいないなら入口の
    /// ブロックの `code`) に照らして作る。書き込みが見張った頁を書いたら ([`Backing::watch_epoch`]
    /// が増えたら)、その場で全てのつなぎを外し、[`Called::unlinked`] を立てる。
    ///
    /// # 契約
    /// - 前: `module` は instantiate が返して release していない module @caller
    /// - 拒む: 実行器が失敗すれば `Err`
    /// - 後: `run(run.budget)` を呼んだ結果。状態の記憶の初めの `run.sync` の範囲を abi::encode で作り、返った後にその範囲を abi::decode で `cpu` へ戻す。メモリの import は `bus` で答え、store の結果は実行中のブロックの命令に照らす。見張った頁を書いたらその場で全てのつなぎを外し unlinked を立てる @test(every_run_matches_the_reference_from_cold_to_optimized) @test(a_chained_store_through_an_alias_unlinks_the_block_it_rewrites)
    /// - 変える: self, cpu, bus
    /// - 失敗: 変えうる self, cpu, bus — 実行器の失敗の前に実行した命令の分。統括は Broken を返して実行を止める
    fn call<B: Backing>(&mut self, module: &Self::Module, cpu: &mut Cpu, bus: &mut B, run: crate::abi::Run, code: Running, chain: &Chain) -> Result<Called, Self::Error>;
}

/// `run` の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Called {
    /// 理由の番号。
    pub code: i32,
    /// 実行した命令の数。
    pub steps: u64,
    /// そのうち、最適化の段のブロックが実行した命令の数 (つないだ先の段で数える)。
    pub optimized_steps: u64,
    /// トラップの種類と値。
    pub trap: (i32, i32),
    /// 最後に失敗したメモリのアクセス。
    pub fault: Option<MemFault>,
    /// 書き込みが見張った頁を書いたので、呼び出しの途中でつなぎを全て外した。
    pub unlinked: bool,
    /// 最後に走ったブロックの先頭 (状態の記憶の [`crate::abi::RUNNING`]。つないだブロックへ移っていれば、移った先)。
    pub running: u32,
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

/// 翻訳したブロックの置き場と、実行器。
pub struct Translator<E, M> {
    shelf: Shelf<E, M, u32, Page, Content>,
    profile: TargetProfile,
    /// 置いたブロックを翻訳したときの、空のセグメント (翻訳したコードは空かを調べないので、変われば全て捨てる)。
    empty: Empty,
    /// 最適化の段の x87 のブロックの形 ([`Shape`]) を覚えた入口。Extended はいつもその形で作る ([`Translator::build`] がその形で作った
    /// 入口と、精度が行き来した入口)。他は、その精度で抜けて一度作り直した入口 ([`Translator::reshape`])。上限
    /// ([`Limits::blocks`]) を超えるときは空にする。
    shapes: BTreeMap<u32, Shape>,
    /// ブロックの module の頭 (最初に翻訳するときに作る)。
    heads: Option<Heads>,
    /// どの命令をどの段が実行したかの記録 (取らなければ `None`)。
    coverage: Option<Coverage>,
    /// 呼び出しの前後に写す状態の範囲。ブロックの要る範囲 ([`crate::abi::Sync::of`]) を一度でも読み込んだら、その部分を写したまま
    /// (つないだブロックから一度の呼び出しの中で移るので、ブロックごとには選べない)。
    sync: crate::abi::Sync,
}

impl<E, M> Translator<E, M> {
    /// `engine` で動かす。
    ///
    /// # 契約
    /// - 後: 実行器 `engine` で、段の選び方 `profile` と上限 `limits` の、何も置いていない統括 @test(every_run_matches_the_reference_from_cold_to_optimized)
    pub const fn new(engine: E, profile: TargetProfile, limits: Limits) -> Translator<E, M> {
        Translator { shelf: Shelf::new(engine, limits), profile, empty: Selectors::WINDOWS.empty(), shapes: BTreeMap::new(), heads: None, coverage: None, sync: crate::abi::Sync::INTEGER }
    }

    /// 段の選び方と上限 (記録が実行器の識別として持つ)。
    ///
    /// # 契約
    /// - 後: 作ったときの段の選び方と上限 @test(sake::trace a_translated_run_replays_only_with_the_same_executor)
    #[must_use]
    pub const fn setup(&self) -> (TargetProfile, Limits) {
        (self.profile, self.shelf.blocks.limits())
    }

    /// どの命令をどの段が実行したかを記録する (その間はブロックをつながない)。
    ///
    /// # 契約
    /// - 後: 空の記録を持ち、以後の実行で参照実行器が実行した命令の番地と、命令を実行したブロックの先頭・段・バイト数を記録し、ブロックをつながない統括 @test(every_instruction_runs_in_the_stage_it_is_forced_to)
    #[must_use]
    pub fn with_coverage(self) -> Translator<E, M> {
        // 走ったアドレスをブロックごとに数えるので、まとめない。
        let profile = TargetProfile { regions: crate::region::Regions::Single, ..self.profile };
        Translator { coverage: Some(Coverage::default()), profile, heads: None, ..self }
    }

    /// どの命令をどの段が実行したかの記録 ([`Translator::with_coverage`] でなければ `None`)。
    ///
    /// # 契約
    /// - 拒む: with_coverage で作っていなければ `None`
    /// - 後: 記録 @test(every_instruction_runs_in_the_stage_it_is_forced_to)
    #[must_use]
    pub const fn coverage(&self) -> Option<&Coverage> {
        self.coverage.as_ref()
    }

    /// 実行した命令の内訳。
    ///
    /// # 契約
    /// - 後: 実行した命令の内訳 @test(every_run_matches_the_reference_from_cold_to_optimized)
    #[must_use]
    pub const fn stats(&self) -> Stats {
        self.shelf.stats
    }

    /// 置いているブロックの数。
    ///
    /// # 契約
    /// - 後: 置いているブロックの数 (上限 limits.blocks 以下) @test(any_cache_limits_run_the_same_as_the_reference)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub fn blocks(&self) -> usize {
        self.shelf.blocks.len()
    }

    /// 置いているブロックの Wasm のバイト数の合計。
    ///
    /// # 契約
    /// - 後: 置いているブロックの Wasm のバイト数の合計 @test(any_cache_limits_run_the_same_as_the_reference)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub const fn bytes(&self) -> usize {
        self.shelf.blocks.bytes()
    }

    /// 実行器。
    ///
    /// # 契約
    /// - 後: 実行器 @test(retranslating_many_times_keeps_the_held_code_within_the_limit)
    pub const fn engine(&self) -> &E {
        &self.shelf.engine
    }

    /// 実行器 (書き換えられる)。
    ///
    /// # 契約
    /// - 後: 実行器 (書き換えられる) @test(baseline_blocks_with_the_fast_path_run_the_same)
    /// - 変える: self.shelf
    pub const fn engine_mut(&mut self) -> &mut E {
        &mut self.shelf.engine
    }

    /// 置いているブロック。
    ///
    /// # 契約
    /// - 拒む: 先頭が `start` のブロックを置いていなければ `None`
    /// - 後: 置いているブロック @test(a_block_led_by_an_unlifted_instruction_is_split_so_the_rest_tiers_up)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn(&Self, u32) -> Option<&Block>)]
    pub fn block(&self, start: u32) -> Option<&Block> {
        self.shelf.blocks.get(start).map(|entry| &entry.content.block)
    }
}

impl<E, M> Translator<E, M> {
    /// 置いているブロックを全て捨て、module を実行器へ返す。
    ///
    /// # 契約
    /// - 後: つなぎを外し、置いているブロックを全て捨てて module を実行器へ返し、冷たい入口の数と 80 ビットの形で作る入口も忘れる @test(another_memory_with_the_same_generations_is_translated_again)
    /// - 変える: self.shelf, self.shapes
    pub fn forget(&mut self)
    where
        E: Engine<Module = M>,
    {
        self.shelf.forget();
        self.shapes.clear();
    }

    /// `eip` から翻訳して置く。翻訳できない・上限より大きいなら `false`。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: `eip` から段の選び方で翻訳して置き `true` (最適化の段は `shape` の形か、覚えていれば 80 ビットの形)。翻訳できない、上限より大きい、置けないなら `false`
    /// - 変える: bus, meter, self.shelf, self.shapes, self.heads, self.sync
    /// - 失敗: 変えうる bus, meter, self.shelf, self.shapes, self.heads, self.sync — 上限で空にした置き場、翻訳した数、実行器の失敗の理由、初めて使う翻訳の頭
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, Shape, &mut R) -> Result<bool, Broken<E::Error>>)]
    fn place<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, shape: Shape, meter: &mut R) -> Result<bool, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        if self.shelf.blocks.limits().blocks == 0 {
            return Ok(false);
        }
        let remembered = self.remembered(eip, shape);
        let built = (self.profile.tiering == Tiering::Direct).then(|| self.build(bus, eip, gate, remembered, meter));
        let profile = self.profile;
        let (head, empty) = (&self.heads.get_or_insert_with(|| Heads::new(profile)).baseline, self.empty);
        // もうすぐ翻訳する入口を一緒に読み込むのは、いまの精度の形で作ったブロックだけ (80 ビットの形の module にまとめると、
        // f64 の形で速く走る入口まで 80 ビットの形になる)。
        let shared = matches!(built, Some(Ok((_, made))) if made == shape);
        let (block, tier) = match built {
            Some(Ok((block, made))) => (Some(block), Tier::Optimized(made)),
            Some(Err(CompileError::Empty(_))) => (baseline(bus, eip, gate, empty, TargetProfile { block_limit: BlockLimit::ONE, ..self.profile }, head, meter), Tier::Settled),
            Some(Err(CompileError::Unemitted)) => (baseline(bus, eip, gate, empty, self.profile, head, meter), Tier::Settled),
            None => (baseline(bus, eip, gate, empty, self.profile, head, meter), if self.profile.tiering == Tiering::Baseline { Tier::Settled } else { Tier::Baseline(0) }),
        };
        let Some(block) = block else { return Ok(false) };
        if block.wasm.len() > self.shelf.blocks.limits().bytes {
            return Ok(false);
        }
        let mut batch = vec![Content { block, tier }];
        if shared {
            self.add_warm(bus, gate, shape, &mut batch, meter);
        }
        for content in &batch {
            self.shelf.stats.translated = self.shelf.stats.translated.saturating_add(1);
            if matches!(content.tier, Tier::Optimized(_)) {
                self.shelf.stats.optimized = self.shelf.stats.optimized.saturating_add(1);
            }
        }
        self.load(bus, batch, gate, meter)
    }

    /// 走った回数を数え、`tier_up` に届いた baseline のブロックを最適化の段で作り直す。持ち上げる
    /// 命令が一つも無ければ、そのブロックは baseline のまま (以後は数えない)。
    ///
    /// # 契約
    /// - 前: 先頭 `eip` のブロックの境界と世代は確かめてある @caller
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: baseline のブロックの走った回数を数え、tier_up に届いたら最適化の段で (`shape` の形か、覚えていれば 80 ビットの形で) 作り直す。最初の命令を持ち上げなければ一命令のブロックに分ける
    /// - 変える: bus, meter, self.shelf, self.shapes, self.heads, self.sync
    /// - 失敗: 変えうる bus, meter, self.shelf, self.shapes, self.heads, self.sync — 捨てた古いブロック、上限で空にした置き場、実行器の失敗の理由、初めて使う翻訳の頭
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットで回る)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, u32, Option<Gate>, Shape, &mut R) -> Result<(), Broken<E::Error>>)]
    fn count<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, shape: Shape, meter: &mut R) -> Result<(), Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        let threshold = match self.profile.tiering {
            Tiering::After(threshold) => threshold,
            Tiering::Baseline | Tiering::Direct => return Ok(()),
        };
        let Some(entry) = self.shelf.blocks.get_mut(eip).map(|entry| &mut entry.content) else { return Ok(()) };
        let Tier::Baseline(runs) = entry.tier else { return Ok(()) };
        let runs = runs.saturating_add(1);
        if runs < threshold {
            entry.tier = Tier::Baseline(runs);
            return Ok(());
        }
        entry.tier = Tier::Settled;
        let remembered = self.remembered(eip, shape);
        let built = match self.build(bus, eip, gate, remembered, meter) {
            Ok(built) => built,
            // 最初の命令を持ち上げない: その命令だけの baseline のブロックに作り直す。続きの命令は
            // 別の入口になり、数えて最適化の段へ上がれる (作り直さないと、続きも baseline のまま走る)。
            Err(CompileError::Empty(_)) => return self.split_unlifted(bus, eip, gate, meter),
            Err(CompileError::Unemitted) => return Ok(()),
        };
        self.replace(bus, built, gate, meter)?;
        Ok(())
    }
}

impl<E, M> Translator<E, M> {
    /// [`sake_cpu::exec::run`] と同じ契約で、最大 `budget` 個の命令を実行する。
    ///
    /// # 契約
    /// - 拒む: 実行器が失敗するか、生成したコードが約束に合わない (知らない理由・トラップ、失敗したアクセスの無い Fault、実行量を越えた実行) なら `Broken`
    /// - 後: sake_cpu::exec::run と同じ止まり方・命令の数・CPU の状態・メモリで、最大 `budget` 個の命令を実行する。別のメモリなら置き場を空にする。前の実行の終わりに封じた印が保たれていればつなぎを残し、そうでなければ外してから始め、成功した実行の終わりに印を封じる @test(links_survive_between_runs_until_what_they_rely_on_changes) @test(every_run_matches_the_reference_from_cold_to_optimized) @test(any_cache_limits_run_the_same_as_the_reference) @test(random_programs_run_the_same_as_the_reference)
    /// - 変える: bus, cpu, self.shelf, self.empty, self.shapes, self.coverage, self.heads, self.sync
    /// - 失敗: 変えうる bus, cpu, self.shelf, self.empty, self.shapes, self.coverage, self.heads, self.sync — 失敗の前に実行した命令の分と置き場、初めて使う翻訳の頭。呼び出し側は実行を止める (最初のブロックを読み込めなければ cpu と bus は変わらない) @test(a_failing_engine_stops_the_run_with_its_error)
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<B>(&mut Self, &mut Cpu, &mut B, Option<Gate>, u64) -> Result<Ran, Broken<E::Error>>)]
    pub fn run<B: Backing>(&mut self, cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64) -> Result<Ran, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        self.run_metered(cpu, bus, gate, budget, &mut Off)
    }

    /// 空のセグメントが、置いたブロックを翻訳したときと違えば、置き場を空にする。
    ///
    /// # 契約
    /// - 後: 空のセグメントが `empty` でなければ、置き場と形の覚えを空にしてコードの頁を外す。同じなら何も変えない @test(an_access_through_an_empty_segment_faults_in_every_tier)
    /// - 変える: bus, self.shelf, self.empty, self.shapes
    fn segments<B: Backing>(&mut self, empty: Empty, bus: &mut B)
    where
        E: Engine<Module = M>,
    {
        if self.empty != empty {
            self.shelf.forget();
            bus.release_code();
            self.shapes.clear();
            self.empty = empty;
        }
    }

    /// [`Translator::run`] と同じく実行し、段ごとの枠と実行した命令の数を計測器 `meter` に伝える。
    ///
    /// # 契約
    /// - 拒む: Translator::run と同じ
    /// - 後: Translator::run と同じ止まり方・命令の数・CPU の状態・メモリ。参照実行器・翻訳・持ち上げ・簡約・重複ロードの削減・生成・読み込み・初めての呼び出し・つなぎ・置き場を空にする間はその段の枠に入り、実行した命令は全て一度ずつ計測器に伝える @test(a_metered_run_matches_the_unmetered_run_and_reports_every_step)
    /// - 変える: bus, cpu, meter, self.shelf, self.empty, self.shapes, self.coverage, self.heads, self.sync
    /// - 失敗: 変えうる bus, cpu, meter, self.shelf, self.empty, self.shapes, self.coverage, self.heads, self.sync — Translator::run と同じ @test(a_failing_engine_stops_the_run_with_its_error)
    ///
    /// 篩型で絞らない: 実行量はどの値でも (残りを数えるだけ)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut Cpu, &mut B, Option<Gate>, u64, &mut R) -> Result<Ran, Broken<E::Error>>)]
    pub fn run_metered<B: Backing, R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64, meter: &mut R) -> Result<Ran, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        self.segments(cpu.selectors.empty(), bus);
        if self.shelf.resume(bus, gate) {
            self.shapes.clear();
        }
        // 失敗した実行は封じない (`?` で返り、次の実行はつなぎを外してから始める)。
        let mut steps = 0u64;
        let heat = Heat { translate_after: self.profile.translate_after, batch_after: self.profile.batch_after, most: self.shelf.blocks.limits().blocks };
        let bounds = Bounds { gate, budget, limit: self.profile.block_limit, why: Fallback::Cold };
        let ran = loop {
            if gate.is_some_and(|gate| gate.contains(cpu.eip)) {
                break Ran { exit: Exit::Gate(cpu.eip), steps };
            }
            if steps >= budget {
                break Ran { exit: Exit::Budget, steps };
            }
            let eip = cpu.eip;
            if !self.shelf.blocks.current(bus, eip, gate) {
                self.shelf.remove(eip);
                if self.shelf.cold.entered(eip, heat) {
                    if let Some(ran) = interpret_block(cpu, bus, bounds, &mut steps, &mut self.shelf.stats, &mut self.coverage, meter) {
                        break ran;
                    }
                    continue;
                }
                if !self.place(bus, eip, gate, shape(cpu), meter)? {
                    if let Some(ran) = interpret(cpu, bus, Fallback::Unplaced, &mut steps, &mut self.shelf.stats, &mut self.coverage, meter) {
                        break ran;
                    }
                    continue;
                }
            }
            // 記録を取る間は、どのブロックが命令を実行したかを呼び出しごとに数えるので、つながない。
            if self.coverage.is_none() {
                self.shelf.link(bus, eip, meter).map_err(Broken::Engine)?;
            }
            let Some(entry) = self.shelf.blocks.get_mut(eip) else { continue };
            // 段は印を付ける前に写す (可変で借りた後に同じ欄を型紙で分けると Flux が止まる)。
            let tier = entry.content.tier;
            let first = entry.entered();
            let (stage, tier) = match tier {
                Tier::Baseline(_) | Tier::Settled => (Stage::Baseline, sake_meter::Tier::Baseline),
                Tier::Optimized(_) => (Stage::Optimized, sake_meter::Tier::Optimized),
            };
            let module = &entry.module;
            let code = entry.running();
            let left = budget.saturating_sub(steps);
            // 初めての呼び出しだけ枠に入る (よく走るブロックの呼び出しごとに時計を読まない)。
            let open = first.then(|| meter.enter(Frame::Phase(Phase::FirstCall)));
            let called = self.shelf.engine.call(module, cpu, bus, crate::abi::Run { budget: left, sync: self.sync }, code, &self.shelf.chain);
            if let Some(open) = open {
                meter.leave(open);
            }
            let called = called.map_err(Broken::Engine)?;
            if let Some(coverage) = self.coverage.as_mut()
                && called.steps > 0
            {
                coverage.called.insert((code.span.start, stage), code.span.bytes);
            }
            meter.steps(called.steps.min(left));
            self.shelf.stats.calls = self.shelf.stats.calls.saturating_add(1);
            if called.unlinked {
                self.shelf.chain.clear();
                bus.unwatch();
            }
            if called.steps > left || called.optimized_steps > called.steps {
                return Err(Broken::Overrun);
            }
            steps = steps.saturating_add(called.steps);
            self.shelf.stats.compiled = self.shelf.stats.compiled.saturating_add(called.steps);
            self.shelf.stats.optimized_steps = self.shelf.stats.optimized_steps.saturating_add(called.optimized_steps);
            let code = Code::from_number(called.code).ok_or(Broken::Code(called.code))?;
            // 段を上げる前に、走ったブロックを見る。
            let unfit = if code == Code::Interpret { self.unfit(called.running, fitting(cpu)) } else { None };
            // 走らせている間に自分の頁が書かれたブロックは、すぐ捨てる。
            if self.shelf.blocks.current(bus, eip, gate) {
                self.count(bus, eip, gate, shape(cpu), meter)?;
            } else {
                self.shelf.remove(eip);
            }
            meter.block(sake_meter::BlockRun { entry: eip.into(), tier, steps: called.steps, exit: code.exit() });
            match code {
                Code::Budget | Code::Next => {}
                Code::Fault => {
                    // 参照実行器と同じく、読んで書き戻す命令の読み出しの失敗は書き込みの失敗として報せる。
                    let fault = called.fault.ok_or(Broken::NoFault)?;
                    let fault = fetch_decode(bus, cpu.eip).map_or(fault, |inst| inst.op.reported(fault));
                    break Ran { exit: Exit::Fault(fault), steps };
                }
                Code::Trap => {
                    let (kind, value) = called.trap;
                    let trap = trap_from(kind, value).ok_or(Broken::Trap(kind, value))?;
                    break Ran { exit: Exit::Trap(trap), steps };
                }
                Code::Interpret => {
                    if let Some(shape) = unfit {
                        self.reshape(bus, called.running, gate, shape, meter)?;
                    }
                    if let Some(ran) = interpret(cpu, bus, Fallback::Inside, &mut steps, &mut self.shelf.stats, &mut self.coverage, meter) {
                        break ran;
                    }
                }
                // 周の入口へ戻った: 参照実行器が翻訳と同じ区切りまで (実行量の中で) 実行し直す。
                // 領域の途中のブロックの入口なら、実行量が残っていないこともある。
                Code::Short if steps >= budget => {}
                Code::Short => {
                    if let Some(ran) = interpret_block(cpu, bus, Bounds { why: Fallback::Short, ..bounds }, &mut steps, &mut self.shelf.stats, &mut self.coverage, meter) {
                        break ran;
                    }
                }
            }
        };
        self.shelf.chain.seal(bus, gate);
        Ok(ran)
    }
}
