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

use crate::abi::TrapCode;
use sake_ordered::BTreeMap;

use sake_cpu::exec::MemFault;
use sake_cpu::segment::{Empty, Selectors};
use sake_cpu::Cpu;

use crate::abi::{Running, Span, Spans};
use sake_num::{Absent, OrAbsent as _};
pub use crate::cache::Limits;
use crate::shelf::{Placed, Shelf};
pub use crate::shelf::{Build, Loader, Refused};
use crate::compiler::Shape;
use crate::emit::TargetProfile;
use crate::translate::Block;
use sake_guestmem::backing::Backing;
use sake_guestmem::Page;

mod keep;
mod load;
pub use self::load::BATCH_MOST;
mod coverage;
mod split;
mod stages;
mod manage;
mod run;

pub use crate::links::Chain;
pub use self::coverage::{Coverage, Stage};
use sake_meter::jit::{Fallback, Stats};
use self::stages::Heads;

/// 置いたブロックの中身。
struct Content {
    block: Block,
    /// 段。
    tier: Tier,
    /// 翻訳したときの、空のセグメント。
    empty: Empty,
}

impl Placed<u32> for Content {
    type Assumed = Empty;

    fn assumed(&self) -> Empty {
        self.empty
    }

    fn span(&self) -> Span {
        Span { start: self.block.start, bytes: self.block.bytes }
    }

    fn spans(&self) -> Spans {
        // 挟む呼び出し先は [`crate::abi::CALLEES_MOST`] 個まで。
        self.block.callees.iter().fold(Spans::one(self.span()), |spans, callee| spans.clone().with(*callee).absent(Absent::PastEnd, spans))
    }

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
    pub trap: TrapCode,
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
    Trap(TrapCode),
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
    /// 持ち上げの節の領域 (翻訳ごとに使い回す。中身は常に空)。
    recycle: Vec<sake_ssa::ir::Node>,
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
        Translator { shelf: Shelf::new(engine, limits), profile, empty: Selectors::WINDOWS.empty(), shapes: BTreeMap::new(), heads: None, recycle: Vec::new(), coverage: None, sync: crate::abi::Sync::INTEGER }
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
    pub fn blocks(&self) -> usize {
        self.shelf.blocks.len()
    }

    /// 置いているブロックの Wasm のバイト数の合計。
    ///
    /// # 契約
    /// - 後: 置いているブロックの Wasm のバイト数の合計 @test(any_cache_limits_run_the_same_as_the_reference)
    #[must_use]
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
    pub const fn engine_mut(&mut self) -> &mut E {
        &mut self.shelf.engine
    }

    /// 置いているブロック。
    ///
    /// # 契約
    /// - 拒む: 先頭が `start` のブロックを置いていなければ `None`
    /// - 後: 置いているブロック @test(a_block_led_by_an_unlifted_instruction_is_split_so_the_rest_tiers_up)
    pub fn block(&self, start: u32) -> Option<&Block> {
        self.shelf.blocks.get(start).map(|entry| &entry.content.block)
    }
}
