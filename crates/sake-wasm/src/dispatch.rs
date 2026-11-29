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

use sake_cpu::exec::{Bus, Exit, Gate, MemFault, Ran, completed, fetch_decode, step};
use sake_cpu::Cpu;

use crate::abi::{Code, Running, Span, Watch, trap_from};
use crate::emit::{TargetProfile, Tiering};
use crate::head::{Head, Imports};
use crate::translate::{Block, ends_block, translate};

/// 頁の世代: 頁の対応か保護が変わると `map` が、内容が変わると `contents` が変わる。
/// どちらかが違えば、その頁の上で翻訳したブロックは捨てる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Generation {
    /// 頁の対応と保護。
    pub map: MapId,
    /// 頁の内容の世代 (別名で見せた同じ内容への書き込みも数える)。
    pub contents: u64,
}

/// 頁の対応と保護の識別。頁に見えるバイト (どの実体のどこか) か頁の権限が変われば、前と違う値になる。
///
/// 頁の全体が一つの実体の一続きの区間に見えていれば、その区間と権限そのもの ([`MapId::Page`]) で、
/// 他の頁の対応の変更 (ヒープの確保・ファイルの対応づけ) では変わらない。アドレス空間の世代
/// ([`MapId::Space`]) で表すと、どこかの対応が変わるたびに全てのブロックを訳し直す
/// (docs/measurements.md「頁ごとの対応の識別」)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapId {
    /// 頁の全体が、実体 `backing` の `offset` バイト目から見え、権限が `prot` (読み・書き・実行の
    /// ビット)。
    Page {
        /// 実体の識別。
        backing: u64,
        /// 頁の先頭に対応する、実体の中の位置。
        offset: u64,
        /// 権限 (1: 読み、2: 書き、4: 実行)。
        prot: u8,
    },
    /// アドレス空間の対応と保護の世代 (どこかの対応か保護が変わるたびに進む)。頁が一つの区間に
    /// 見えていないときに使う。
    Space(u64),
}

impl Default for MapId {
    fn default() -> MapId {
        MapId::Space(0)
    }
}

/// メモリの識別。同じ [`Translator`] に渡しうる別のメモリ (別の実行・別のアドレス空間) とは違う値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Space(pub u64, pub u64);

/// ゲストのメモリ。頁 (4 KiB) ごとに世代を持つ。
pub trait Backing: Bus {
    /// 頁 `page` (アドレスを 12 ビット右へずらした値) の世代。
    fn generation(&self, page: u32) -> Generation;
    /// このメモリの識別。
    fn space(&self) -> Space;
    /// 頁 `page` に見えている実体の頁を見張る。以後、その実体の頁への書き込みは (どの別名の
    /// アドレスからでも) [`Backing::watched_writes`] を増やす。
    fn watch(&mut self, page: u32);
    /// 見張りを全て外す。
    fn unwatch(&mut self);
    /// 見張った実体の頁への書き込みの数 (増えたかだけを比べる)。
    fn watched_writes(&self) -> u64;
    /// 速い経路の表と領域。無ければ `None` (ブロックの全てのアクセスは遅い経路を通る)。
    fn fast(&self) -> Option<Fast<'_>>;
    /// ブロックが速い経路で外れて遅い経路で答えたアクセスの頁を、載せられれば表に載せる (次からは
    /// 速い経路で当たる)。載せられない頁 (翻訳したコードの頁への書き込みなど) は載せない。
    fn missed(&mut self, addr: u32, write: bool);
    /// 頁 `page` に見えている実体の頁を、翻訳したコードの頁にする。以後その実体の頁への書き込みは
    /// (どの別名・どのプロセスからでも) 速い経路を通らない。できなければ `false` (その頁の上の
    /// ブロックは置かない)。翻訳した直後、ブロックを置く前に呼ぶ。
    fn protect_code(&mut self, page: u32) -> bool;
    /// 翻訳したコードの頁を全て外す (置き場を空にした後)。
    fn release_code(&mut self);
}

/// 速い経路の表 ([`crate::abi::TLB_SLOTS`] 項目、一項目は読み出しの頁・書き込みの頁・位置の差の三語)。
pub trait FastTable {
    /// 項目の数。
    fn slots(&self) -> u32;
    /// 最初の項目の、ホスト (sake) のメモリの中の番地。表はこの番地から動かない。
    fn host_addr(&self) -> usize;
    /// 全ての項目を `out` へ書く (一語 4 バイト、小さい方から)。長さが合わなければ `false`。
    fn copy_to(&self, out: &mut [u8]) -> bool;
}

/// 速い経路: 表と、領域の先頭の `env.guest` の中の番地 ([`crate::region::Region::base`])。
#[derive(Clone, Copy)]
pub struct Fast<'a> {
    /// 表。
    pub table: &'a dyn FastTable,
    /// 領域の先頭の番地。
    pub region: u32,
}

/// つないだブロック: 先頭の EIP から、実行中のブロックの命令 ([`Running`])。実行器は、状態の記憶の
/// [`crate::abi::RUNNING`] でここを引いて、つないだ先のブロックの書き込みを照らす。
#[derive(Debug, Default)]
pub struct Chain {
    /// つないだことのあるブロック (欄を後のブロックに取られても残す。書き込みを照らすのに使う)。
    running: BTreeMap<u32, Running>,
    /// 欄ごとの、いま欄を持つブロックの先頭。
    slots: BTreeMap<u32, u32>,
}

impl Chain {
    /// 先頭が `start` のつないだブロックの命令。つないでいなければ `None`。
    #[must_use]
    pub fn running(&self, start: u32) -> Option<Running> {
        self.running.get(&start).copied()
    }

    /// 何もつないでいない。
    fn clear(&mut self) {
        self.running.clear();
        self.slots.clear();
    }
}

/// 頁の大きさのビット数。
pub const PAGE_BITS: u32 = 12;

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
fn pages_of<B: Backing>(bus: &B, block: &Block) -> Vec<(u32, Generation)> {
    let first = block.start >> PAGE_BITS;
    let last = block.start.wrapping_add(block.bytes.saturating_sub(1)) >> PAGE_BITS;
    let mut pages = vec![(first, bus.generation(first))];
    let mut page = first;
    while page != last {
        page = page.wrapping_add(1) & (u32::MAX >> PAGE_BITS);
        pages.push((page, bus.generation(page)));
    }
    pages
}

/// Wasm の実行器 (試験では Wasm の解釈器、製品ではホストの JavaScript の実行環境)。
pub trait Engine<B: Backing> {
    /// 読み込んだ module。
    type Module;
    /// 実行器の失敗。
    type Error;
    /// module を読み込む。
    fn instantiate(&mut self, wasm: &[u8]) -> Result<Self::Module, Self::Error>;
    /// `run(budget)` を呼ぶ。状態の記憶は [`crate::abi::encode`] で作り、返った後に
    /// [`crate::abi::decode`] で `cpu` へ戻す。メモリの import は `bus` で答え、最後に失敗した
    /// アクセスを返す。`store` の結果は [`crate::abi::Stored::of`] で、実行中のブロックの命令
    /// (状態の記憶の [`crate::abi::RUNNING`] を `chain` で引いたもの。つないでいないなら入口の
    /// ブロックの `code`) に照らして作る。書き込みが見張った頁を書いたら ([`Backing::watched_writes`]
    /// が増えたら)、その場で全てのつなぎを外し、[`Called::unlinked`] を立てる。
    fn call(&mut self, module: &Self::Module, cpu: &mut Cpu, bus: &mut B, budget: u64, code: Running, chain: &Chain) -> Result<Called, Self::Error>;
    /// 先頭が `start` のブロック `module` を、つなぎの表の欄 [`crate::abi::link_slot`] に置き、
    /// 欄の印を `start` にする (その欄にあった別のブロックは外れる)。
    fn link(&mut self, start: u32, module: &Self::Module) -> Result<(), Self::Error>;
    /// つなぎの表の欄を全て空にする。
    fn unlink(&mut self);
    /// ゲストのメモリの内容を置く領域。ブロックの記憶 `env.guest` の中に置く ([`crate::region`])。
    fn region(&mut self) -> Box<dyn crate::region::Region>;
    /// 置き場から外した module を返す。返した module は二度と呼ばない。
    fn release(&mut self, module: Self::Module);
    /// 実行器が持っている module の Wasm のバイト数 (返された後もまだ解放していない分を含む)。
    fn held(&self) -> usize;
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

/// 実行した命令の内訳。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// 翻訳したコードが実行した命令の数。
    pub compiled: u64,
    /// 参照実行器が実行した命令の数 (翻訳できない命令と、TF が立っているとき)。
    pub interpreted: u64,
    /// 翻訳したブロックの数。
    pub translated: u64,
    /// 世代が変わって捨てたブロックの数。
    pub invalidated: u64,
    /// 上限に届いて表を空にした回数。
    pub flushes: u64,
    /// 最適化の段で作り直したブロックの数。
    pub optimized: u64,
    /// 最適化の段のブロックが実行した命令の数 (`compiled` の内数)。
    pub optimized_steps: u64,
    /// ブロックを呼んだ回数。
    pub calls: u64,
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
    /// まだ翻訳していない入口ごとの、参照実行器で入った回数 ([`TargetProfile::translate_after`])。
    /// 上限 ([`Limits::blocks`]) を超えるときは空にする (置き場と同じく、残す入口を選ばない)。
    cold: BTreeMap<u32, u32>,
    stats: Stats,
    /// ブロックの module の頭 (最初に翻訳するときに作る)。
    heads: Option<Heads>,
}

impl<E, M> Translator<E, M> {
    /// `engine` で動かす。
    pub const fn new(engine: E, profile: TargetProfile, limits: Limits) -> Translator<E, M> {
        let stats = Stats { compiled: 0, interpreted: 0, translated: 0, invalidated: 0, flushes: 0, optimized: 0, optimized_steps: 0, calls: 0 };
        Translator { engine, profile, limits, blocks: BTreeMap::new(), bytes: 0, space: None, chain: Chain { running: BTreeMap::new(), slots: BTreeMap::new() }, cold: BTreeMap::new(), stats, heads: None }
    }

    /// 実行した命令の内訳。
    #[must_use]
    pub const fn stats(&self) -> Stats {
        self.stats
    }

    /// 置いているブロックの数。
    #[must_use]
    pub fn blocks(&self) -> usize {
        self.blocks.len()
    }

    /// 置いているブロックの Wasm のバイト数の合計。
    #[must_use]
    pub const fn bytes(&self) -> usize {
        self.bytes
    }

    /// 実行器。
    pub const fn engine(&self) -> &E {
        &self.engine
    }

    /// 実行器 (書き換えられる)。
    pub fn engine_mut(&mut self) -> &mut E {
        &mut self.engine
    }

    /// 置いているブロック。
    pub fn block(&self, start: u32) -> Option<&Block> {
        self.blocks.get(&start).map(|entry| &entry.block)
    }

    /// `start` のブロックを置いていて、境界が `gate` で、その頁の世代が翻訳したときのままか。
    fn current<B: Backing>(&self, bus: &B, start: u32, gate: Option<Gate>) -> bool {
        self.blocks.get(&start).is_some_and(|entry| entry.gate == gate && !entry.watch.changed(bus))
    }
}

impl<E, M> Translator<E, M> {
    /// つなぎを全て外す (module を返す前、置き場が変わる前)。
    fn unlink<B: Backing>(&mut self)
    where
        E: Engine<B, Module = M>,
    {
        if !self.chain.slots.is_empty() {
            self.engine.unlink();
        }
        self.chain.clear();
    }

    /// 入口から入るブロック `start` を、数え終えていれば (baseline のまま走った回数を数えていなければ)
    /// つなぐ。境界と世代は呼び出し側が確かめてある。
    fn link<B: Backing>(&mut self, bus: &mut B, start: u32) -> Result<(), Broken<E::Error>>
    where
        E: Engine<B, Module = M>,
    {
        let slot = crate::abi::link_slot(start);
        if self.chain.slots.get(&slot) == Some(&start) {
            return Ok(());
        }
        let Some(entry) = self.blocks.get(&start) else { return Ok(()) };
        if matches!(entry.tier, Tier::Baseline(_)) {
            return Ok(());
        }
        self.engine.link(start, &entry.module).map_err(Broken::Engine)?;
        for page in entry.watch.pages() {
            bus.watch(page);
        }
        self.chain.slots.insert(slot, start);
        self.chain.running.insert(start, Running { span: Span { start: entry.block.start, bytes: entry.block.bytes }, watch: entry.watch });
        Ok(())
    }

    fn remove<B: Backing>(&mut self, start: u32)
    where
        E: Engine<B, Module = M>,
    {
        self.unlink::<B>();
        if let Some(entry) = self.blocks.remove(&start) {
            self.bytes = self.bytes.saturating_sub(entry.block.wasm.len());
            self.stats.invalidated = self.stats.invalidated.saturating_add(1);
            self.engine.release(entry.module);
        }
    }

    /// 置いているブロックを全て捨て、module を実行器へ返す。
    pub fn forget<B: Backing>(&mut self)
    where
        E: Engine<B, Module = M>,
    {
        self.unlink::<B>();
        for (_, entry) in core::mem::take(&mut self.blocks) {
            self.engine.release(entry.module);
        }
        self.bytes = 0;
        self.cold.clear();
    }

    /// まだ冷たい (参照実行器で入った回数が [`TargetProfile::translate_after`] に届いていない) 入口なら
    /// 数えて `true`。届いたら数えるのをやめて `false` (翻訳する)。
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

    /// `size` バイトの module を読み込めるように、上限に届くなら表を空にする (一つのブロックは
    /// 上限に収まることを呼び出し側が確かめてある)。
    fn make_room<B: Backing>(&mut self, bus: &mut B, size: usize)
    where
        E: Engine<B, Module = M>,
    {
        if self.blocks.len() >= self.limits.blocks || self.engine.held().saturating_add(size) > self.limits.bytes {
            self.forget::<B>();
            bus.release_code();
            self.stats.flushes = self.stats.flushes.saturating_add(1);
        }
    }

    /// 読み込んだ module を置く。三頁以上を占めるブロックは置かず、module を返して `false`。
    fn insert<B: Backing>(&mut self, bus: &mut B, block: Block, module: M, gate: Option<Gate>, tier: Tier) -> bool
    where
        E: Engine<B, Module = M>,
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
            self.unlink::<B>();
        }
        if let Some(old) = self.blocks.insert(block.start, Entry { block, module, watch, gate, tier }) {
            self.bytes = self.bytes.saturating_sub(old.block.wasm.len());
            self.engine.release(old.module);
        }
        true
    }

    /// `eip` から翻訳して置く。翻訳できない・上限より大きいなら `false`。
    fn place<B: Backing>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>) -> Result<bool, Broken<E::Error>>
    where
        E: Engine<B, Module = M>,
    {
        if self.limits.blocks == 0 {
            return Ok(false);
        }
        let heads = self.heads.get_or_insert_with(Heads::new);
        let head = &heads.baseline;
        let (block, tier) = match self.profile.tiering {
            Tiering::Baseline => (translate(bus, eip, gate, self.profile, head), Tier::Settled),
            Tiering::After(_) => (translate(bus, eip, gate, self.profile, head), Tier::Baseline(0)),
            Tiering::Direct => match lift(bus, eip, gate, &heads.optimized) {
                Lifted::Block(block) => (Some(block), Tier::Optimized),
                Lifted::Unlifted => (translate(bus, eip, gate, TargetProfile { block_limit: 1, ..self.profile }, head), Tier::Settled),
                Lifted::Unemitted => (translate(bus, eip, gate, self.profile, head), Tier::Settled),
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
        self.load(bus, block, gate, tier)
    }

    /// `block` を読み込んで置く (上限に届くなら先に表を空にする)。置けなければ `false`。
    fn load<B: Backing>(&mut self, bus: &mut B, block: Block, gate: Option<Gate>, tier: Tier) -> Result<bool, Broken<E::Error>>
    where
        E: Engine<B, Module = M>,
    {
        self.make_room(bus, block.wasm.len());
        let module = self.engine.instantiate(&block.wasm).map_err(Broken::Engine)?;
        Ok(self.insert(bus, block, module, gate, tier))
    }

    /// 先頭 `eip` のブロックを、作り直すために捨てる (世代が変わって捨てたのではない)。
    fn discard<B: Backing>(&mut self, eip: u32)
    where
        E: Engine<B, Module = M>,
    {
        self.unlink::<B>();
        if let Some(old) = self.blocks.remove(&eip) {
            self.bytes = self.bytes.saturating_sub(old.block.wasm.len());
            self.engine.release(old.module);
        }
    }

    /// 走った回数を数え、`tier_up` に届いた baseline のブロックを最適化の段で作り直す。持ち上げる
    /// 命令が一つも無ければ、そのブロックは baseline のまま (以後は数えない)。
    fn count<B: Backing>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>) -> Result<(), Broken<E::Error>>
    where
        E: Engine<B, Module = M>,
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
        let block = match lift(bus, eip, gate, &self.heads.get_or_insert_with(Heads::new).optimized) {
            Lifted::Block(block) => block,
            // 最初の命令を持ち上げない: その命令だけの baseline のブロックに作り直す。続きの命令は
            // 別の入口になり、数えて最適化の段へ上がれる (作り直さないと、続きも baseline のまま走る)。
            Lifted::Unlifted => return self.split_unlifted(bus, eip, gate),
            Lifted::Unemitted => return Ok(()),
        };
        if block.wasm.len() > self.limits.bytes {
            return Ok(());
        }
        self.discard::<B>(eip);
        self.stats.optimized = self.stats.optimized.saturating_add(1);
        self.load(bus, block, gate, Tier::Optimized)?;
        Ok(())
    }
}

impl<E, M> Translator<E, M> {
    /// 先頭 `eip` の baseline のブロックを、最初の命令だけのブロックに作り直す (以後は数えない)。
    /// 既に一つの命令のブロックなら、そのまま。
    fn split_unlifted<B: Backing>(&mut self, bus: &mut B, eip: u32, gate: Option<Gate>) -> Result<(), Broken<E::Error>>
    where
        E: Engine<B, Module = M>,
    {
        if self.blocks.get(&eip).is_none_or(|entry| entry.block.insts <= 1) {
            return Ok(());
        }
        let single = TargetProfile { block_limit: 1, ..self.profile };
        let Some(block) = translate(bus, eip, gate, single, &self.heads.get_or_insert_with(Heads::new).baseline) else { return Ok(()) };
        self.discard::<B>(eip);
        self.stats.translated = self.stats.translated.saturating_add(1);
        self.load(bus, block, gate, Tier::Settled)?;
        Ok(())
    }
}

/// ブロックの module の頭: baseline のブロック (全ての演算の import) と最適化の段のブロック (メモリの
/// 読み書きの import だけ)。
struct Heads {
    baseline: Head,
    optimized: Head,
}

impl Heads {
    fn new() -> Heads {
        Heads { baseline: Head::new(Imports::All), optimized: Head::new(Imports::Memory) }
    }
}

/// `eip` から Guest SSA に持ち上げて最適化の段で訳した結果。
enum Lifted {
    /// 最適化の段のブロック。
    Block(Block),
    /// 最初の命令を持ち上げない (Guest SSA が式にしない)。
    Unlifted,
    /// 持ち上げたが、最適化の段で module を作れない。
    Unemitted,
}

/// `eip` から持ち上げ、簡約と重複ロードの削減をして、最適化の段で訳す。
fn lift<B: Backing>(bus: &mut B, eip: u32, gate: Option<Gate>, head: &Head) -> Lifted {
    let simple = sake_ssa::simplify::simplify(&sake_ssa::lift::lift(bus, eip, gate));
    let deduped = sake_ssa::dedupe::dedupe_loads(&simple);
    // 除いた読み出しが無ければ、簡約し直しても変わらない (簡約は二度しても同じ、sake-ssa の試験)。
    let lifted = if deduped.effects.len() == simple.effects.len() { simple } else { sake_ssa::simplify::simplify(&deduped) };
    if lifted.steps.is_empty() {
        return Lifted::Unlifted;
    }
    let Some(wasm) = crate::tier::module(head, &lifted) else { return Lifted::Unemitted };
    Lifted::Block(Block { start: eip, end: lifted.end, insts: lifted.steps.len(), bytes: lifted.end.wrapping_sub(eip), wasm })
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

/// 参照実行器で、翻訳するときと同じ区切り (制御を移す命令、境界の手前、`limit` 個) まで実行する。
/// 止まったなら、その結果。
fn interpret_block<B: Bus>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64, limit: u16, steps: &mut u64, stats: &mut Stats) -> Option<Ran> {
    let mut done = 0u16;
    loop {
        let ends = fetch_decode(bus, cpu.eip).is_ok_and(|inst| ends_block(inst.op));
        if let Some(ran) = interpret(cpu, bus, steps, stats) {
            return Some(ran);
        }
        done = done.saturating_add(1);
        if ends || done >= limit || *steps >= budget || gate.is_some_and(|gate| gate.contains(cpu.eip)) {
            return None;
        }
    }
}

impl<E, M> Translator<E, M> {
    /// [`sake_cpu::exec::run`] と同じ契約で、最大 `budget` 個の命令を実行する。
    pub fn run<B: Backing>(&mut self, cpu: &mut Cpu, bus: &mut B, gate: Option<Gate>, budget: u64) -> Result<Ran, Broken<E::Error>>
    where
        E: Engine<B, Module = M>,
    {
        let mut steps = 0u64;
        if self.space != Some(bus.space()) {
            self.forget::<B>();
            bus.release_code();
            self.space = Some(bus.space());
        }
        // つなぎは一度の実行の中だけ: 実行の合間にホストが書いた命令、変わった境界・対応は、入口で
        // 確かめ直すまでつながない。
        self.unlink::<B>();
        bus.unwatch();
        loop {
            if gate.is_some_and(|gate| gate.contains(cpu.eip)) {
                return Ok(Ran { exit: Exit::Gate(cpu.eip), steps });
            }
            if steps >= budget {
                return Ok(Ran { exit: Exit::Budget, steps });
            }
            let eip = cpu.eip;
            if !self.current(bus, eip, gate) {
                self.remove::<B>(eip);
                if self.cold(eip) {
                    if let Some(ran) = interpret_block(cpu, bus, gate, budget, self.profile.block_limit, &mut steps, &mut self.stats) {
                        return Ok(ran);
                    }
                    continue;
                }
                if !self.place(bus, eip, gate)? {
                    if let Some(ran) = interpret(cpu, bus, &mut steps, &mut self.stats) {
                        return Ok(ran);
                    }
                    continue;
                }
            }
            self.link(bus, eip)?;
            let Some(entry) = self.blocks.get(&eip) else { continue };
            let module = &entry.module;
            let optimized = entry.tier == Tier::Optimized;
            let code = Running { span: Span { start: entry.block.start, bytes: entry.block.bytes }, watch: entry.watch };
            let left = budget.saturating_sub(steps);
            let called = self.engine.call(module, cpu, bus, left, code, &self.chain).map_err(Broken::Engine)?;
            self.stats.calls = self.stats.calls.saturating_add(1);
            if called.unlinked {
                self.chain.clear();
                bus.unwatch();
            }
            if called.steps > left {
                return Err(Broken::Overrun);
            }
            steps = steps.saturating_add(called.steps);
            self.stats.compiled = self.stats.compiled.saturating_add(called.steps);
            if optimized {
                self.stats.optimized_steps = self.stats.optimized_steps.saturating_add(called.steps);
            }
            // 走らせている間に自分の頁が書かれたブロックは、すぐ捨てる。
            if self.current(bus, eip, gate) {
                self.count(bus, eip, gate)?;
            } else {
                self.remove::<B>(eip);
            }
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
                // 周の入口へ戻った: 参照実行器が翻訳と同じ区切りまで (実行量の中で) 実行し直す。
                Code::Short => {
                    if let Some(ran) = interpret_block(cpu, bus, gate, budget, self.profile.block_limit, &mut steps, &mut self.stats) {
                        return Ok(ran);
                    }
                }
            }
        }
    }
}
