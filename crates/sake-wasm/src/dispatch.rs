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
use sake_cpu::Cpu;
use sake_meter::{Frame, Meter, Off, Phase};

use crate::abi::{Code, Running, Span, Watch, trap_from};
use crate::compiler::Error as CompileError;
use crate::emit::{TargetProfile, Tiering};
use crate::translate::Block;
use sake_guestmem::backing::{Backing, Generation, Space, Stamp};
use sake_guestmem::Page;

mod chain;
mod coverage;
mod stages;

pub use chain::Chain;
pub use coverage::{Coverage, Stage};
use sake_meter::jit::{Fallback, Fallbacks, Stats};
use stages::{Bounds, Heads, baseline, interpret, interpret_block, lift};

/// コードキャッシュの上限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// ブロックの数。
    pub blocks: usize,
    /// 生成した Wasm のバイト数の合計。
    pub bytes: usize,
}

impl Limits {
    /// 既定の上限。
    pub const DEFAULT: Limits = Limits { blocks: 16_384, bytes: 64 << 20 };
}

/// 参照実行を挟んでもつないだブロックの前提が変わっていないかを調べる印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LinkWitness {
    space: Space,
    stamp: Stamp,
    watched: u64,
}

impl LinkWitness {
    /// 分からない値や上限に届いた数は、つなぎを残す根拠にしない。
    ///
    /// # 契約
    /// - 拒む: 印が無いか、世代・見張った書き込みの数が上限なら `None`
    /// - 後: メモリ、対応と内容の印、見張った書き込みの数 @test(link_retention_needs_the_same_known_unsaturated_witness)
    fn known(space: Space, stamp: Option<Stamp>, watched: u64) -> Option<Self> {
        let stamp = stamp?;
        if [stamp.map.0, stamp.map.1, stamp.contents, watched].contains(&u64::MAX) {
            return None;
        }
        Some(Self { space, stamp, watched })
    }

    /// # 契約
    /// - 後: 前後の印が両方分かり、メモリ・対応・内容・見張った書き込みの数が全て同じなら真 @test(link_retention_needs_the_same_known_unsaturated_witness)
    fn unchanged(before: Option<Self>, after: Option<Self>) -> bool {
        before.is_some() && before == after
    }
}

/// 置いたブロック。
struct Entry<M> {
    block: Block,
    module: M,
    /// ブロックが占める頁と、翻訳したときの世代。
    watch: Watch,
    /// 翻訳したときの境界。
    gate: Option<Gate>,
    /// 段。
    tier: Tier,
    /// 一度でも呼んだ (初めての呼び出しは、実行器の遅延コンパイルを含むので別に測る)。
    called: bool,
    /// 頁の世代が翻訳したときと同じだと最後に確かめた時の、メモリの印。印が同じ間は確かめ直さない。
    checked: Option<Stamp>,
    /// 追い出しの時計 ([`Translator::make_room`]) が前に通ってから、入口から呼んだか、つないだ。
    used: bool,
}

/// ブロックの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tier {
    /// baseline。走った回数を数える。
    Baseline(u32),
    /// baseline のまま (最適化の段へ上げない、または上げられない)。
    Settled,
    /// 最適化の段。
    Optimized,
}

/// `block` が占める頁と、今の世代。
///
/// # 契約
/// - 後: ブロック `block` が占める頁 (最初から最後まで、頁の番号は 20 ビットで回る) と今の世代
fn pages_of<B: Backing>(bus: &B, block: &Block) -> Vec<(Page, Generation)> {
    let first = Page::of(block.start);
    let last = Page::of(block.start.wrapping_add(block.bytes.saturating_sub(1)));
    let mut pages = vec![(first, bus.generation(first))];
    let mut page = first;
    while page != last {
        page = page.next();
        pages.push((page, bus.generation(page)));
    }
    pages
}

/// Wasm の実行器 (試験では Wasm の解釈器、製品ではホストの JavaScript の実行環境)。
pub trait Engine: sake_guestmem::region::RegionSource {
    /// 読み込んだ module。
    type Module;
    /// 実行器の失敗。
    type Error;
    /// module を読み込む。
    ///
    /// # 契約
    /// - 拒む: 実行器が module を読み込めなければ `Err`
    /// - 後: module `wasm` を読み込んだもの。持っているバイト数 (held) に数える @test(every_run_matches_the_reference_from_cold_to_optimized)
    /// - 変える: self
    /// - 失敗: 何も変えない @test(a_failing_engine_stops_the_run_with_its_error)
    fn instantiate(&mut self, wasm: &[u8]) -> Result<Self::Module, Self::Error>;
    /// `run(budget)` を呼ぶ。状態の記憶は [`crate::abi::encode`] で作り、返った後に
    /// [`crate::abi::decode`] で `cpu` へ戻す。メモリの import は `bus` で答え、最後に失敗した
    /// アクセスを返す。`store` の結果は [`crate::abi::Stored::of`] で、実行中のブロックの命令
    /// (状態の記憶の [`crate::abi::RUNNING`] を `chain` で引いたもの。つないでいないなら入口の
    /// ブロックの `code`) に照らして作る。書き込みが見張った頁を書いたら ([`Backing::watched_writes`]
    /// が増えたら)、その場で全てのつなぎを外し、[`Called::unlinked`] を立てる。
    ///
    /// # 契約
    /// - 前: `module` は instantiate が返して release していない module @caller
    /// - 拒む: 実行器が失敗すれば `Err`
    /// - 後: `run(run.budget)` を呼んだ結果。状態の記憶の初めの `run.sync` の範囲を abi::encode で作り、返った後にその範囲を abi::decode で `cpu` へ戻す。メモリの import は `bus` で答え、store の結果は実行中のブロックの命令に照らす。見張った頁を書いたらその場で全てのつなぎを外し unlinked を立てる @test(every_run_matches_the_reference_from_cold_to_optimized) @test(a_chained_store_through_an_alias_unlinks_the_block_it_rewrites)
    /// - 変える: self, cpu, bus
    /// - 失敗: 変えうる self, cpu, bus — 実行器の失敗の前に実行した命令の分。統括は Broken を返して実行を止める
    fn call<B: Backing>(&mut self, module: &Self::Module, cpu: &mut Cpu, bus: &mut B, run: crate::abi::Run, code: Running, chain: &Chain) -> Result<Called, Self::Error>;
    /// 先頭が `start` のブロック `module` を、つなぎの表の欄 [`crate::abi::link_slot`] に置き、
    /// 欄の印を `start` にする (その欄にあった別のブロックは外れる)。
    ///
    /// # 契約
    /// - 前: `module` は instantiate が返して release していない module @caller
    /// - 拒む: 実行器が置けなければ `Err`
    /// - 後: ブロック `module` をつなぎの表の欄 link_slot(`start`) に置き、欄の印を `start` にする (欄にあった別のブロックは外れる) @test(chained_calls_returns_and_jumps_match_at_every_budget)
    /// - 変える: self
    /// - 失敗: 変えうる self — 欄の印だけを書いたかもしれない。印と関数が揃わない欄へは移らない
    fn link(&mut self, start: u32, module: &Self::Module) -> Result<(), Self::Error>;
    /// つなぎの表の欄を全て空にする。
    ///
    /// # 契約
    /// - 後: つなぎの表の欄を全て空にする @test(chained_calls_returns_and_jumps_match_at_every_budget)
    /// - 変える: self
    fn unlink(&mut self);
    /// 置き場から外した module を返す。返した module は二度と呼ばない。表に関数が残っていれば先に
    /// 全て外す (返した module へ、表からも移らない)。実行器を捨てるときも表を空にする: 表が実行器より
    /// 長く生きる実行環境 (V8 の Sake) でも、捨てた実行器の翻訳へ次の実行から移らない。
    ///
    /// # 契約
    /// - 前: `module` は instantiate が返して release していない module @caller
    /// - 後: 置き場から外した module を返す。返した module は二度と呼ばず、表からも届かない @test(retranslating_many_times_keeps_the_held_code_within_the_limit) @test(sake-node::node node::a_stopped_run_leaves_no_code_for_the_next_run)
    /// - 変える: self
    fn release(&mut self, module: Self::Module);
    /// 実行器が持っている module の Wasm のバイト数 (返された後もまだ解放していない分を含む)。
    ///
    /// # 契約
    /// - 後: 実行器が持っている module の Wasm のバイト数 (返された後もまだ解放していない分を含む) @test(retranslating_many_times_keeps_the_held_code_within_the_limit)
    fn held(&self) -> usize;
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
    engine: E,
    profile: TargetProfile,
    limits: Limits,
    blocks: BTreeMap<u32, Entry<M>>,
    /// 置いたブロックの Wasm のバイト数の合計。
    bytes: usize,
    /// 置いたブロックを翻訳したメモリ。
    space: Option<Space>,
    /// この実行 ([`Translator::run`] の一度) の間につないだブロック。
    chain: Chain,
    /// 追い出しの時計の針: 次に追い出すかを調べるブロックの先頭 (この番地以上で最初のブロック、無ければ最初のブロック)。
    hand: u32,
    /// まだ翻訳していない入口ごとの、参照実行器で入った回数 ([`TargetProfile::translate_after`])。
    /// 上限 ([`Limits::blocks`]) を超えるときは空にする (置き場と同じく、残す入口を選ばない)。
    cold: BTreeMap<u32, u32>,
    stats: Stats,
    /// ブロックの module の頭 (最初に翻訳するときに作る)。
    heads: Option<Heads>,
    /// どの命令をどの段が実行したかの記録 (取らなければ `None`)。
    coverage: Option<Coverage>,
    /// 呼び出しの前後に写す状態の範囲。XMM を触るブロックを一度でも読み込んだら [`crate::abi::Sync::Simd`] のまま
    /// (つないだブロックから一度の呼び出しの中で移るので、ブロックごとには選べない)。
    sync: crate::abi::Sync,
}

impl<E, M> Translator<E, M> {
    /// `engine` で動かす。
    ///
    /// # 契約
    /// - 後: 実行器 `engine` で、段の選び方 `profile` と上限 `limits` の、何も置いていない統括 @test(every_run_matches_the_reference_from_cold_to_optimized)
    pub const fn new(engine: E, profile: TargetProfile, limits: Limits) -> Translator<E, M> {
        let stats = Stats { compiled: 0, interpreted: 0, translated: 0, invalidated: 0, flushes: 0, optimized: 0, optimized_steps: 0, calls: 0, deduped: 0, fallbacks: Fallbacks { cold: 0, unplaced: 0, inside: 0, short: 0 } };
        Translator { engine, profile, limits, blocks: BTreeMap::new(), bytes: 0, space: None, chain: Chain::new(), hand: 0, cold: BTreeMap::new(), stats, heads: None, coverage: None, sync: crate::abi::Sync::Integer }
    }

    /// 段の選び方と上限 (記録が実行器の識別として持つ)。
    ///
    /// # 契約
    /// - 後: 作ったときの段の選び方と上限 @test(sake::trace a_translated_run_replays_only_with_the_same_executor)
    #[must_use]
    pub const fn setup(&self) -> (TargetProfile, Limits) {
        (self.profile, self.limits)
    }

    /// どの命令をどの段が実行したかを記録する (その間はブロックをつながない)。
    ///
    /// # 契約
    /// - 後: 空の記録を持ち、以後の実行で参照実行器が実行した命令の番地と、命令を実行したブロックの先頭・段・バイト数を記録し、ブロックをつながない統括 @test(every_instruction_runs_in_the_stage_it_is_forced_to)
    #[must_use]
    pub fn with_coverage(self) -> Translator<E, M> {
        Translator { coverage: Some(Coverage::default()), ..self }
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
        self.stats
    }

    /// 置いているブロックの数。
    ///
    /// # 契約
    /// - 後: 置いているブロックの数 (上限 limits.blocks 以下) @test(any_cache_limits_run_the_same_as_the_reference)
    #[must_use]
    pub fn blocks(&self) -> usize {
        self.blocks.len()
    }

    /// 置いているブロックの Wasm のバイト数の合計。
    ///
    /// # 契約
    /// - 後: 置いているブロックの Wasm のバイト数の合計 @test(any_cache_limits_run_the_same_as_the_reference)
    #[must_use]
    pub const fn bytes(&self) -> usize {
        self.bytes
    }

    /// 実行器。
    ///
    /// # 契約
    /// - 後: 実行器 @test(retranslating_many_times_keeps_the_held_code_within_the_limit)
    pub const fn engine(&self) -> &E {
        &self.engine
    }

    /// 実行器 (書き換えられる)。
    ///
    /// # 契約
    /// - 後: 実行器 (書き換えられる) @test(baseline_blocks_with_the_fast_path_run_the_same)
    /// - 変える: self.engine
    pub fn engine_mut(&mut self) -> &mut E {
        &mut self.engine
    }

    /// 置いているブロック。
    ///
    /// # 契約
    /// - 拒む: 先頭が `start` のブロックを置いていなければ `None`
    /// - 後: 置いているブロック @test(a_block_led_by_an_unlifted_instruction_is_split_so_the_rest_tiers_up)
    pub fn block(&self, start: u32) -> Option<&Block> {
        self.blocks.get(&start).map(|entry| &entry.block)
    }

    /// `start` のブロックを置いていて、境界が `gate` で、その頁の世代が翻訳したときのままか。
    ///
    /// # 契約
    /// - 後: 先頭が `start` のブロックを置いていて、境界が `gate` で、その頁の世代が翻訳したときのままか。メモリの印が最後に確かめた時と同じなら数え直さずに真
    /// - 変える: self.blocks
    fn current<B: Backing>(&mut self, bus: &B, start: u32, gate: Option<Gate>) -> bool {
        let Some(entry) = self.blocks.get_mut(&start).filter(|entry| entry.gate == gate) else { return false };
        let stamp = bus.stamp();
        if stamp.is_some() && entry.checked == stamp {
            return true;
        }
        let current = !entry.watch.changed(bus);
        entry.checked = if current { stamp } else { None };
        current
    }
}

impl<E, M> Translator<E, M> {
    /// つなぎを全て外す (module を返す前、置き場が変わる前)。
    ///
    /// # 契約
    /// - 後: つなぎを全て外す (つないでいれば実行器の表も空にする)
    /// - 変える: self.chain, self.engine
    fn unlink(&mut self)
    where
        E: Engine<Module = M>,
    {
        if !self.chain.is_empty() {
            self.engine.unlink();
        }
        self.chain.clear();
    }

    /// 参照実行や新しい入口の読み出しの前につなぎの印を確かめる。
    ///
    /// # 契約
    /// - 後: つなぎが無ければ `None`。印が分かれば記録し、分からなければ先につなぎを外す
    /// - 変える: self.chain, self.engine
    fn link_witness<B: Backing>(&mut self, bus: &B) -> Option<LinkWitness>
    where
        E: Engine<Module = M>,
    {
        if self.chain.is_empty() {
            return None;
        }
        let witness = LinkWitness::known(bus.space(), bus.stamp(), bus.watched_writes());
        if witness.is_none() {
            self.unlink();
        }
        witness
    }

    /// 次の翻訳済みブロックへ入る前に、残っているつなぎの印を確かめる。
    ///
    /// # 契約
    /// - 後: つなぎが残っていて、前後で同じ既知の印を確かめられなければ外す。変わっていなければ残す
    /// - 変える: self.chain, self.engine
    fn check_link_witness<B: Backing>(&mut self, bus: &B, before: Option<LinkWitness>)
    where
        E: Engine<Module = M>,
    {
        if self.chain.is_empty() {
            return;
        }
        let after = LinkWitness::known(bus.space(), bus.stamp(), bus.watched_writes());
        if !LinkWitness::unchanged(before, after) {
            self.unlink();
        }
    }

    /// 入口から入るブロック `start` を、数え終えていれば (baseline のまま走った回数を数えていなければ)
    /// つなぐ。境界と世代は呼び出し側が確かめてある。
    ///
    /// # 契約
    /// - 前: 先頭 `start` のブロックの境界と世代は確かめてある @caller
    /// - 拒む: 実行器が置けなければ `Engine`
    /// - 後: 置いた baseline でないブロック `start` を、まだ欄に無ければつなぎ、その頁を見張り、つないだブロックの命令を覚える
    /// - 変える: bus, meter, self.chain, self.engine
    /// - 失敗: 変えうる meter, self.engine — 実行器の失敗の理由。chain と見張りは変えない
    fn link<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, start: u32, meter: &mut R) -> Result<(), Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        let slot = crate::abi::link_slot(start);
        if self.coverage.is_some() || self.chain.holder(slot) == Some(start) {
            return Ok(());
        }
        let Some(entry) = self.blocks.get(&start) else { return Ok(()) };
        if matches!(entry.tier, Tier::Baseline(_)) {
            return Ok(());
        }
        let open = meter.enter(Frame::Phase(Phase::Link));
        let linked = self.engine.link(start, &entry.module);
        meter.leave(open);
        linked.map_err(Broken::Engine)?;
        for page in entry.watch.pages() {
            bus.watch(page);
        }
        self.chain.insert(slot, start, Running { span: Span { start: entry.block.start, bytes: entry.block.bytes }, watch: entry.watch });
        Ok(())
    }

    /// 先頭 `start` のブロックが古くなった (世代か境界が変わった) なら捨てる。置いていない (初めて入る・
    /// 冷たい) 入口では何もしない: つないだブロックはどれも置いてあるブロックなので、外すつなぎが無い。
    ///
    /// # 契約
    /// - 後: 先頭 `start` のブロックを置いていれば、つなぎを外してから捨てて module を返し、捨てた数に数える。置いていなければ何も変えない (つなぎを残す) @test(a_miss_at_a_new_address_keeps_the_links)
    /// - 変える: self.blocks, self.bytes, self.chain, self.engine, self.stats
    fn remove(&mut self, start: u32)
    where
        E: Engine<Module = M>,
    {
        if !self.blocks.contains_key(&start) {
            return;
        }
        self.unlink();
        if let Some(entry) = self.blocks.remove(&start) {
            self.bytes = self.bytes.saturating_sub(entry.block.wasm.len());
            self.stats.invalidated = self.stats.invalidated.saturating_add(1);
            self.engine.release(entry.module);
        }
    }

    /// 置いているブロックを全て捨て、module を実行器へ返す。
    ///
    /// # 契約
    /// - 後: つなぎを外し、置いているブロックを全て捨てて module を実行器へ返し、冷たい入口の数も忘れる @test(another_memory_with_the_same_generations_is_translated_again)
    /// - 変える: self.blocks, self.bytes, self.chain, self.cold, self.engine
    pub fn forget<B: Backing>(&mut self)
    where
        E: Engine<Module = M>,
    {
        self.unlink();
        for (_, entry) in core::mem::take(&mut self.blocks) {
            self.engine.release(entry.module);
        }
        self.bytes = 0;
        self.cold.clear();
    }

    /// まだ冷たい (参照実行器で入った回数が [`TargetProfile::translate_after`] に届いていない) 入口なら
    /// 数えて `true`。届いたら数えるのをやめて `false` (翻訳する)。
    ///
    /// # 契約
    /// - 後: 入口 `eip` に参照実行器で入った回数が translate_after に届いていなければ数えて `true`、届いたら数えるのをやめて `false`。数える入口が上限に届いたら全て忘れる
    /// - 変える: self.cold
    fn cold(&mut self, eip: u32) -> bool {
        let runs = self.cold.get(&eip).copied().unwrap_or(0);
        if runs >= self.profile.translate_after {
            self.cold.remove(&eip);
            return false;
        }
        if self.cold.len() >= self.limits.blocks && !self.cold.contains_key(&eip) {
            self.cold.clear();
        }
        self.cold.insert(eip, runs.saturating_add(1));
        true
    }

    /// `size` バイトの module を読み込めるように、上限に届くなら時計の順 (CLOCK) でブロックを追い出す。前に
    /// 針が通ってから使った (入口から呼んだ・この実行でつないだ) ブロックは印を消して一周だけ残し、使っていない
    /// ブロックから追い出す。追い出す順は置いたブロックの番地と使った印だけで決まる (実行ごとに同じ)。全て
    /// 追い出したら、冷たい入口の数も忘れてコードの頁を外す (一つのブロックは上限に収まることを呼び出し側が
    /// 確かめてある)。
    ///
    /// # 契約
    /// - 後: ブロックの数か、実行器が持つバイト数に `size` を足したものが上限に届くなら、つなぎを外し、届かなくなるまで針の位置から使っていないブロックを追い出して (使ったブロックは印を消して飛ばす) 追い出した回数に数える。置き場が空になったら冷たい入口の数を忘れてコードの頁を外す @test(a_full_cache_keeps_the_blocks_in_use) @test(any_cache_limits_run_the_same_as_the_reference)
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.hand, self.stats
    fn make_room<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, size: usize, meter: &mut R)
    where
        E: Engine<Module = M>,
    {
        let Limits { blocks: most_blocks, bytes: most_bytes } = self.limits;
        let full = |blocks: usize, held: usize| blocks >= most_blocks || held.saturating_add(size) > most_bytes;
        if !full(self.blocks.len(), self.engine.held()) {
            return;
        }
        let open = meter.enter(Frame::Phase(Phase::Flush));
        // この実行でつないだブロックは、入口から呼ばずに走っていても使っている。
        for (start, entry) in &mut self.blocks {
            if self.chain.running(*start).is_some() {
                entry.used = true;
            }
        }
        self.unlink();
        while full(self.blocks.len(), self.engine.held()) && self.evict_one() {}
        if self.blocks.is_empty() {
            self.cold.clear();
            bus.release_code();
        }
        self.stats.flushes = self.stats.flushes.saturating_add(1);
        meter.leave(open);
    }

    /// 時計の針から、使った印の無い最初のブロックを追い出し、module を実行器へ返す (通り過ぎた使った印は消す)。
    /// 針はその次へ進む。
    ///
    /// # 契約
    /// - 拒む: 置き場が空なら `false`
    /// - 後: 針の位置から番地の順に (最後の次は最初へ) 調べ、使った印のあるブロックは印を消して飛ばし、印の無い最初のブロックを置き場から外して module を返し `true`。全てに印があれば一周で全ての印が消え、針の位置のブロック。針はそのブロックの次の番地 @test(a_full_cache_keeps_the_blocks_in_use)
    /// - 変える: self.blocks, self.bytes, self.chain, self.engine, self.hand
    fn evict_one(&mut self) -> bool
    where
        E: Engine<Module = M>,
    {
        let rounds = self.blocks.len().saturating_add(1);
        let mut chosen = None;
        for _ in 0..rounds {
            let hand = self.hand;
            let Some(start) = self.blocks.range(hand..).next().or_else(|| self.blocks.iter().next()).map(|(start, _)| *start) else { return false };
            self.hand = start.checked_add(1).unwrap_or(0);
            let Some(entry) = self.blocks.get_mut(&start) else { return false };
            if !core::mem::replace(&mut entry.used, false) {
                chosen = Some(start);
                break;
            }
        }
        // 一周で全ての印を消すので、印の無いブロックが必ず見つかる。
        let Some(start) = chosen else { return false };
        self.unlink();
        let Some(entry) = self.blocks.remove(&start) else { return false };
        self.bytes = self.bytes.saturating_sub(entry.block.wasm.len());
        self.engine.release(entry.module);
        true
    }

    /// 読み込んだ module を置く。三頁以上を占めるブロックは置かず、module を返して `false`。
    ///
    /// # 契約
    /// - 前: `module` は `block` を読み込んだもの @caller
    /// - 後: 占める頁をコードの頁にでき、二頁以下なら、ブロックを置いて `true` (同じ先頭の古いブロックは捨てる)。そうでなければ module を返して `false`
    /// - 変える: bus, self.blocks, self.bytes, self.chain, self.engine
    fn insert<B: Backing>(&mut self, bus: &mut B, block: Block, module: M, gate: Option<Gate>, tier: Tier) -> bool
    where
        E: Engine<Module = M>,
    {
        // 速い経路で書かせない頁にする (以後の書き込みは全て遅い経路を通り、世代を進める)。保護は世代を
        // 変えない。
        let pages = pages_of(bus, &block);
        let protected = pages.iter().all(|(page, _)| bus.protect_code(*page));
        let Some(watch) = Watch::new(&pages).filter(|_| protected) else {
            self.engine.release(module);
            return false;
        };
        self.bytes = self.bytes.saturating_add(block.wasm.len());
        if self.blocks.contains_key(&block.start) {
            self.unlink();
        }
        if let Some(old) = self.blocks.insert(block.start, Entry { block, module, watch, gate, tier, called: false, checked: None, used: false }) {
            self.bytes = self.bytes.saturating_sub(old.block.wasm.len());
            self.engine.release(old.module);
        }
        true
    }

    /// `eip` から翻訳して置く。翻訳できない・上限より大きいなら `false`。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: `eip` から段の選び方で翻訳して置き `true`。翻訳できない、上限より大きい、置けないなら `false`
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.hand, self.heads, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.hand, self.heads, self.stats, self.sync — 上限で空にした置き場、翻訳した数、実行器の失敗の理由、初めて使う翻訳の頭
    fn place<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, meter: &mut R) -> Result<bool, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        if self.limits.blocks == 0 {
            return Ok(false);
        }
        let limit = self.profile.block_limit;
        let heads = self.heads.get_or_insert_with(|| Heads::new(limit));
        let head = &heads.baseline;
        let (block, tier) = match self.profile.tiering {
            Tiering::Baseline => (baseline(bus, eip, gate, self.profile, head, meter), Tier::Settled),
            Tiering::After(_) => (baseline(bus, eip, gate, self.profile, head, meter), Tier::Baseline(0)),
            Tiering::Direct => match lift(bus, eip, gate, &heads.optimized, &mut self.stats, meter) {
                Ok(block) => (Some(block), Tier::Optimized),
                Err(CompileError::Empty(_)) => (baseline(bus, eip, gate, TargetProfile { block_limit: BlockLimit::ONE, ..self.profile }, head, meter), Tier::Settled),
                Err(CompileError::Unemitted) => (baseline(bus, eip, gate, self.profile, head, meter), Tier::Settled),
            },
        };
        let Some(block) = block else { return Ok(false) };
        if block.wasm.len() > self.limits.bytes {
            return Ok(false);
        }
        self.stats.translated = self.stats.translated.saturating_add(1);
        if tier == Tier::Optimized {
            self.stats.optimized = self.stats.optimized.saturating_add(1);
        }
        self.load(bus, block, gate, tier, meter)
    }

    /// `block` を読み込んで置く (上限に届くなら先に表を空にする)。置けなければ `false`。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: 上限に届くなら先に空にし、`block` を読み込んで置く。置けなければ `false`。`block` が XMM を触るなら、以後の呼び出しは XMM と MXCSR も写す
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.hand, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.hand, self.stats, self.sync — 上限で空にした置き場と実行器の失敗の理由
    fn load<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, block: Block, gate: Option<Gate>, tier: Tier, meter: &mut R) -> Result<bool, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        self.make_room(bus, block.wasm.len(), meter);
        if block.simd {
            self.sync = crate::abi::Sync::Simd;
        }
        let open = meter.enter(Frame::Phase(Phase::Instantiate));
        let module = self.engine.instantiate(&block.wasm);
        meter.leave(open);
        let module = module.map_err(Broken::Engine)?;
        Ok(self.insert(bus, block, module, gate, tier))
    }

    /// 先頭 `eip` のブロックを、作り直すために捨てる (世代が変わって捨てたのではない)。
    ///
    /// # 契約
    /// - 後: 先頭 `eip` のブロックを置いていれば、つなぎを外してから作り直すために捨てる (捨てた数には数えない)。置いていなければ何も変えない @test(a_block_led_by_an_unlifted_instruction_is_split_so_the_rest_tiers_up) @test(a_miss_at_a_new_address_keeps_the_links)
    /// - 変える: self.blocks, self.bytes, self.chain, self.engine
    fn discard(&mut self, eip: u32)
    where
        E: Engine<Module = M>,
    {
        if !self.blocks.contains_key(&eip) {
            return;
        }
        self.unlink();
        if let Some(old) = self.blocks.remove(&eip) {
            self.bytes = self.bytes.saturating_sub(old.block.wasm.len());
            self.engine.release(old.module);
        }
    }

    /// 走った回数を数え、`tier_up` に届いた baseline のブロックを最適化の段で作り直す。持ち上げる
    /// 命令が一つも無ければ、そのブロックは baseline のまま (以後は数えない)。
    ///
    /// # 契約
    /// - 前: 先頭 `eip` のブロックの境界と世代は確かめてある @caller
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: baseline のブロックの走った回数を数え、tier_up に届いたら最適化の段で作り直す。最初の命令を持ち上げなければ一命令のブロックに分ける
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.hand, self.heads, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.hand, self.heads, self.stats, self.sync — 捨てた古いブロック、上限で空にした置き場、実行器の失敗の理由、初めて使う翻訳の頭
    fn count<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, meter: &mut R) -> Result<(), Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        let threshold = match self.profile.tiering {
            Tiering::After(threshold) => threshold,
            Tiering::Baseline | Tiering::Direct => return Ok(()),
        };
        let Some(entry) = self.blocks.get_mut(&eip) else { return Ok(()) };
        let Tier::Baseline(runs) = entry.tier else { return Ok(()) };
        let runs = runs.saturating_add(1);
        if runs < threshold {
            entry.tier = Tier::Baseline(runs);
            return Ok(());
        }
        entry.tier = Tier::Settled;
        let limit = self.profile.block_limit;
        let block = match lift(bus, eip, gate, &self.heads.get_or_insert_with(|| Heads::new(limit)).optimized, &mut self.stats, meter) {
            Ok(block) => block,
            // 最初の命令を持ち上げない: その命令だけの baseline のブロックに作り直す。続きの命令は
            // 別の入口になり、数えて最適化の段へ上がれる (作り直さないと、続きも baseline のまま走る)。
            Err(CompileError::Empty(_)) => return self.split_unlifted(bus, eip, gate, meter),
            Err(CompileError::Unemitted) => return Ok(()),
        };
        if block.wasm.len() > self.limits.bytes {
            return Ok(());
        }
        self.discard(eip);
        self.stats.optimized = self.stats.optimized.saturating_add(1);
        self.load(bus, block, gate, Tier::Optimized, meter)?;
        Ok(())
    }
}

impl<E, M> Translator<E, M> {
    /// 先頭 `eip` の baseline のブロックを、最初の命令だけのブロックに作り直す (以後は数えない)。
    /// 既に一つの命令のブロックなら、そのまま。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければ `Engine`
    /// - 後: 先頭 `eip` の二命令以上の baseline のブロックを、最初の命令だけのブロックに作り直す (以後は数えない) @test(a_block_led_by_an_unlifted_instruction_is_split_so_the_rest_tiers_up)
    /// - 変える: bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.hand, self.heads, self.stats, self.sync
    /// - 失敗: 変えうる bus, meter, self.blocks, self.bytes, self.chain, self.cold, self.engine, self.hand, self.heads, self.stats, self.sync — 捨てた古いブロック、上限で空にした置き場、実行器の失敗の理由、初めて使う翻訳の頭
    fn split_unlifted<B: Backing, R: Meter + ?Sized>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>, meter: &mut R) -> Result<(), Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        if self.blocks.get(&eip).is_none_or(|entry| entry.block.insts <= 1) {
            return Ok(());
        }
        let single = TargetProfile { block_limit: BlockLimit::ONE, ..self.profile };
        let limit = self.profile.block_limit;
        let Some(block) = baseline(bus, eip, gate, single, &self.heads.get_or_insert_with(|| Heads::new(limit)).baseline, meter) else { return Ok(()) };
        self.discard(eip);
        self.stats.translated = self.stats.translated.saturating_add(1);
        self.load(bus, block, gate, Tier::Settled, meter)?;
        Ok(())
    }
}

impl<E, M> Translator<E, M> {
    /// [`sake_cpu::exec::run`] と同じ契約で、最大 `budget` 個の命令を実行する。
    ///
    /// # 契約
    /// - 拒む: 実行器が失敗するか、生成したコードが約束に合わない (知らない理由・トラップ、失敗したアクセスの無い Fault、実行量を越えた実行) なら `Broken`
    /// - 後: sake_cpu::exec::run と同じ止まり方・命令の数・CPU の状態・メモリで、最大 `budget` 個の命令を実行する。別のメモリなら置き場を空にし、つなぎはこの実行の中だけ @test(every_run_matches_the_reference_from_cold_to_optimized) @test(any_cache_limits_run_the_same_as_the_reference) @test(random_programs_run_the_same_as_the_reference)
    /// - 変える: bus, cpu, self.blocks, self.bytes, self.chain, self.cold, self.coverage, self.engine, self.hand, self.heads, self.space, self.stats, self.sync
    /// - 失敗: 変えうる bus, cpu, self.blocks, self.bytes, self.chain, self.cold, self.coverage, self.engine, self.hand, self.heads, self.space, self.stats, self.sync — 失敗の前に実行した命令の分と置き場、初めて使う翻訳の頭。呼び出し側は実行を止める (最初のブロックを読み込めなければ cpu と bus は変わらない) @test(a_failing_engine_stops_the_run_with_its_error)
    pub fn run<B: Backing>(&mut self, cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64) -> Result<Ran, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        self.run_metered(cpu, bus, gate, budget, &mut Off)
    }

    /// [`Translator::run`] と同じく実行し、段ごとの枠と実行した命令の数を計測器 `meter` に伝える。
    ///
    /// # 契約
    /// - 拒む: Translator::run と同じ
    /// - 後: Translator::run と同じ止まり方・命令の数・CPU の状態・メモリ。参照実行器・翻訳・持ち上げ・簡約・重複ロードの削減・生成・読み込み・初めての呼び出し・つなぎ・置き場を空にする間はその段の枠に入り、実行した命令は全て一度ずつ計測器に伝える @test(a_metered_run_matches_the_unmetered_run_and_reports_every_step)
    /// - 変える: bus, cpu, meter, self.blocks, self.bytes, self.chain, self.cold, self.coverage, self.engine, self.hand, self.heads, self.space, self.stats, self.sync
    /// - 失敗: 変えうる bus, cpu, meter, self.blocks, self.bytes, self.chain, self.cold, self.coverage, self.engine, self.hand, self.heads, self.space, self.stats, self.sync — Translator::run と同じ @test(a_failing_engine_stops_the_run_with_its_error)
    pub fn run_metered<B: Backing, R: Meter + ?Sized>(&mut self, cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64, meter: &mut R) -> Result<Ran, Broken<E::Error>>
    where
        E: Engine<Module = M>,
    {
        let mut steps = 0u64;
        if self.space != Some(bus.space()) {
            self.forget::<B>();
            bus.release_code();
            self.space = Some(bus.space());
        }
        // つなぎは一度の実行の中だけ: 実行の合間にホストが書いた命令、変わった境界・対応は、入口で
        // 確かめ直すまでつながない。
        self.unlink();
        bus.unwatch();
        let bounds = Bounds { gate, budget, limit: self.profile.block_limit, why: Fallback::Cold };
        loop {
            if gate.is_some_and(|gate| gate.contains(cpu.eip)) {
                return Ok(Ran { exit: Exit::Gate(cpu.eip), steps });
            }
            if steps >= budget {
                return Ok(Ran { exit: Exit::Budget, steps });
            }
            let eip = cpu.eip;
            if !self.current(bus, eip, gate) {
                self.remove(eip);
                let before = self.link_witness(bus);
                if self.cold(eip) {
                    let stopped = interpret_block(cpu, bus, bounds, &mut steps, &mut self.stats, &mut self.coverage, meter);
                    self.check_link_witness(bus, before);
                    if let Some(ran) = stopped {
                        return Ok(ran);
                    }
                    continue;
                }
                // 翻訳できなかった場合も、入口の読み出しから参照実行の終わりまでを一度に確かめる。
                let placed = self.place(bus, eip, gate, meter);
                if matches!(&placed, Ok(false)) {
                    let stopped = interpret(cpu, bus, Fallback::Unplaced, &mut steps, &mut self.stats, &mut self.coverage, meter);
                    self.check_link_witness(bus, before);
                    if let Some(ran) = stopped {
                        return Ok(ran);
                    }
                    continue;
                }
                self.check_link_witness(bus, before);
                placed?;
            }
            self.link(bus, eip, meter)?;
            let Some(entry) = self.blocks.get_mut(&eip) else { continue };
            let first = !core::mem::replace(&mut entry.called, true);
            entry.used = true;
            let (stage, tier) = match entry.tier {
                Tier::Baseline(_) | Tier::Settled => (Stage::Baseline, sake_meter::Tier::Baseline),
                Tier::Optimized => (Stage::Optimized, sake_meter::Tier::Optimized),
            };
            let module = &entry.module;
            let code = Running { span: Span { start: entry.block.start, bytes: entry.block.bytes }, watch: entry.watch };
            let left = budget.saturating_sub(steps);
            // 初めての呼び出しだけ枠に入る (よく走るブロックの呼び出しごとに時計を読まない)。
            let open = first.then(|| meter.enter(Frame::Phase(Phase::FirstCall)));
            let called = self.engine.call(module, cpu, bus, crate::abi::Run { budget: left, sync: self.sync }, code, &self.chain);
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
            self.stats.calls = self.stats.calls.saturating_add(1);
            if called.unlinked {
                self.chain.clear();
                bus.unwatch();
            }
            if called.steps > left || called.optimized_steps > called.steps {
                return Err(Broken::Overrun);
            }
            steps = steps.saturating_add(called.steps);
            self.stats.compiled = self.stats.compiled.saturating_add(called.steps);
            self.stats.optimized_steps = self.stats.optimized_steps.saturating_add(called.optimized_steps);
            // 走らせている間に自分の頁が書かれたブロックは、すぐ捨てる。
            if self.current(bus, eip, gate) {
                self.count(bus, eip, gate, meter)?;
            } else {
                self.remove(eip);
            }
            let code = Code::from_number(called.code).ok_or(Broken::Code(called.code))?;
            meter.block(sake_meter::BlockRun { entry: eip, tier, steps: called.steps, exit: code.exit() });
            match code {
                Code::Budget | Code::Next => {}
                Code::Fault => {
                    // 参照実行器と同じく、読んで書き戻す命令の読み出しの失敗は書き込みの失敗として報せる。
                    let fault = called.fault.ok_or(Broken::NoFault)?;
                    let fault = fetch_decode(bus, cpu.eip).map_or(fault, |inst| fault.reported_for(inst.op));
                    return Ok(Ran { exit: Exit::Fault(fault), steps });
                }
                Code::Trap => {
                    let (kind, value) = called.trap;
                    let trap = trap_from(kind, value).ok_or(Broken::Trap(kind, value))?;
                    return Ok(Ran { exit: Exit::Trap(trap), steps });
                }
                Code::Interpret => {
                    if let Some(ran) = interpret(cpu, bus, Fallback::Inside, &mut steps, &mut self.stats, &mut self.coverage, meter) {
                        return Ok(ran);
                    }
                }
                // 周の入口へ戻った: 参照実行器が翻訳と同じ区切りまで (実行量の中で) 実行し直す。
                Code::Short => {
                    if let Some(ran) = interpret_block(cpu, bus, Bounds { why: Fallback::Short, ..bounds }, &mut steps, &mut self.stats, &mut self.coverage, meter) {
                        return Ok(ran);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LinkWitness, Space, Stamp};

    #[test]
    fn link_retention_needs_the_same_known_unsaturated_witness() {
        let space = Space(1, 2);
        let stamp = Stamp { map: (1, 3), contents: 4 };
        let before = LinkWitness::known(space, Some(stamp), 5);
        assert!(LinkWitness::unchanged(before, before));
        for other in [
            LinkWitness::known(Space(1, 8), Some(stamp), 5),
            LinkWitness::known(space, Some(Stamp { map: (8, 3), ..stamp }), 5),
            LinkWitness::known(space, Some(Stamp { map: (1, 8), ..stamp }), 5),
            LinkWitness::known(space, Some(Stamp { contents: 8, ..stamp }), 5),
            LinkWitness::known(space, Some(stamp), 8),
        ] {
            assert!(other.is_some());
            assert!(!LinkWitness::unchanged(before, other));
            assert!(!LinkWitness::unchanged(other, before));
        }
        for unknown in [
            LinkWitness::known(space, None, 5),
            LinkWitness::known(space, Some(Stamp { map: (u64::MAX, 3), ..stamp }), 5),
            LinkWitness::known(space, Some(Stamp { map: (1, u64::MAX), ..stamp }), 5),
            LinkWitness::known(space, Some(Stamp { contents: u64::MAX, ..stamp }), 5),
            LinkWitness::known(space, Some(stamp), u64::MAX),
        ] {
            assert!(unknown.is_none());
            assert!(!LinkWitness::unchanged(before, unknown));
            assert!(!LinkWitness::unchanged(unknown, before));
            assert!(!LinkWitness::unchanged(unknown, unknown));
        }
    }
}
