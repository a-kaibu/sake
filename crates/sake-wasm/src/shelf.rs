//! 翻訳したブロックの出し入れ ([`Shelf`]): 実行器への読み込み・置き場・つなぎ・冷たい入口の数えを一つに持ち、つなぎを外してから
//! module を返す順を守る。番地の幅によらず、32 ビットの統括 ([`crate::dispatch`]) と 64 ビットの統括
//! ([`crate::wide::dispatch`]) が共に使う。

use sake_guestmem::PageOf;
use sake_guestmem::backing::{Backing, Space};
use sake_isa::Gate;
use sake_meter::jit::Stats;
use sake_meter::{Frame, Meter, Phase};

use sake_num::{Absent, OrAbsent as _};
use crate::abi::{Linked, Slot, Span, Spans};
use crate::cache::{Cache, Cold, Limits, guarded};
use crate::links::{Chain, Claim};

mod moves;
mod parked;
mod saved;
mod stored;
pub(crate) use self::parked::{Image, Kept};
pub(crate) use self::saved::Keep;
pub use self::saved::{Build, Refused};
use self::parked::{Pages, Parked};
use self::stored::Stored;

/// ブロックの module を読み込み、つなぎの表に置く実行器 (番地の型 `A` の他は、CPU によらない部分)。
pub trait Loader<A> {
    /// 読み込んだ module。
    type Module;
    /// 実行器の失敗。
    type Error;
    /// まとめた module を読み込み、その関数 (ブロック) ごとの module を返す。V8 の module ごとの固定費を
    /// 分け合うため、読み込みはいつもまとめた module で受ける ([`crate::batch`])。
    ///
    /// # 契約
    /// - 拒む: 実行器が module を読み込めなければ `Err`
    /// - 後: `batch` を一度だけ読み込み、その関数の順の batch.count() 個の module。持っているバイト数 (held) にはまとめた module のバイト数を、全ての関数が返されるまで数える @test(every_run_matches_the_reference_from_cold_to_optimized) @test(warm_entries_are_loaded_in_one_module)
    /// - 失敗: 何も変えない @test(a_failing_engine_stops_the_run_with_its_error)
    #[flux_rs::spec(fn(&mut Self, &crate::batch::Batch) -> Result<Vec<Self::Module>, Self::Error>)]
    fn instantiate(&mut self, batch: &crate::batch::Batch) -> Result<Vec<Self::Module>, Self::Error>;
    /// 先頭が `start` のブロック `module` を、統括が決めたつなぎの表の欄 `slot` に置き、欄の印を `start` にする
    /// (その欄にあった別のブロックは外れる)。欄は統括だけが決める ([`Slot`])。
    ///
    /// # 契約
    /// - 前: `module` は instantiate が返して release していない module @caller
    /// - 拒む: 実行器が置けなければ `Err`
    /// - 後: ブロック `module` をつなぎの表の欄 `slot` に置き、欄の印を `start` にする (欄にあった別のブロックは外れる) @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(two_blocks_on_one_slot_both_stay_linked)
    /// - 失敗: 変えうる self — 欄の印だけを書いたかもしれない。印と関数が揃わない欄へは移らない
    #[flux_rs::spec(fn(&mut Self, Slot, A, &Self::Module) -> Result<(), Self::Error>)]
    fn link(&mut self, slot: Slot, start: A, module: &Self::Module) -> Result<(), Self::Error>;
    /// つなぎの表の欄を全て空にする。
    ///
    /// # 契約
    /// - 後: つなぎの表の欄を全て空にする @test(chained_calls_returns_and_jumps_match_at_every_budget)
    fn unlink(&mut self);
    /// つなぎの表の欄 `slot` だけを空にする。
    ///
    /// # 契約
    /// - 前: `slot` は [`Loader::link`] で置いた欄 @caller
    /// - 後: 欄 `slot` を空にする。他の欄は変えない @test(a_block_rebuilt_for_a_new_tier_keeps_other_links)
    fn unlink_slot(&mut self, slot: Slot);
    /// 置き場から外した module を返す。返した module は二度と呼ばない。表に関数が残っていれば先に
    /// 全て外す (返した module へ、表からも移らない)。実行器を捨てるときも表を空にする: 表が実行器より
    /// 長く生きる実行環境 (V8 の Sake) でも、捨てた実行器の翻訳へ次の実行から移らない。
    ///
    /// # 契約
    /// - 前: `module` は instantiate が返して release していない module @caller
    /// - 後: 置き場から外した module を返す。返した module は二度と呼ばず、表からも届かない @test(retranslating_many_times_keeps_the_held_code_within_the_limit) @test(sake-node::node node::a_stopped_run_leaves_no_code_for_the_next_run)
    fn release(&mut self, module: Self::Module);
    /// 実行器が持っている module の Wasm のバイト数 (返された後もまだ解放していない分を含む)。
    ///
    /// # 契約
    /// - 後: 実行器が持っている module の Wasm のバイト数 (返された後もまだ解放していない分を含む) @test(retranslating_many_times_keeps_the_held_code_within_the_limit)
    fn held(&self) -> usize;
}

/// 置くブロックの中身。
pub(crate) trait Placed<A> {
    /// 翻訳が命令のバイトの他に当てにした CPU の状態 (これが違えば、置き場の外から戻さない)。
    type Assumed: Copy + PartialEq;
    /// # 契約
    /// - 後: 翻訳したときの、当てにした状態 @test(a_block_returns_only_under_the_same_empty_segments)
    fn assumed(&self) -> Self::Assumed;
    /// 命令が占めるバイト。
    ///
    /// # 契約
    /// - 後: 翻訳した命令が占めるバイト @test(a_write_through_an_alias_rewrites_the_running_block)
    fn span(&self) -> Span<A>;
    /// 命令が占める全ての範囲: [`Placed::span`] と、取り込んだ呼び出し先の範囲。
    ///
    /// # 契約
    /// - 後: 翻訳した命令が占める範囲 @test(a_write_through_an_alias_rewrites_the_running_block)
    fn spans(&self) -> Spans<A>
    where
        A: Copy,
    {
        Spans::one(self.span())
    }
    /// 入口の番地 (置き場を引く番地)。占めるバイトの先頭でなくてもよい。
    ///
    /// # 契約
    /// - 後: 翻訳したコードを呼ぶ番地 @test(a_wide_loop_calling_lower_code_is_one_module)
    fn entry(&self) -> A {
        self.span().start
    }
    /// ブロックだけの module。
    ///
    /// # 契約
    /// - 後: 生成した Wasm のバイト列 @test(every_run_matches_the_reference_from_cold_to_optimized)
    fn wasm(&self) -> &[u8];
    /// つないでよいか。
    ///
    /// # 契約
    /// - 後: 他のブロックから直に移ってよければ真 @test(chained_calls_returns_and_jumps_match_at_every_budget)
    fn links(&self) -> bool;
}

/// 翻訳したブロックの出し入れ。
pub(crate) struct Shelf<E, M, A, P, T> {
    /// 実行器。
    pub(crate) engine: E,
    /// 置き場。
    pub(crate) blocks: Cache<A, P, M, T>,
    /// 置いたブロックを翻訳したメモリ。
    space: Option<Space>,
    /// つないだブロック (印が保たれる間は実行をまたいで残す)。
    pub(crate) chain: Chain<A, P>,
    /// まだ翻訳していない入口。
    pub(crate) cold: Cold<A>,
    /// 実行した命令の内訳。
    pub(crate) stats: Stats,
    /// 別のメモリに切り替わる前に置いていたブロック。
    parked: Parked<A, M, T>,
    /// 置いたブロックと [`Shelf::parked`] のブロックが分け合う、頁の内容。
    pages: Pages<P>,
    /// 前の実行で保存した、module を読み込んでいないブロック。
    pub(crate) stored: Stored<A, T>,
}

impl<E, M, A: Linked, P: PageOf<A>, T: Placed<A>> Shelf<E, M, A, P, T> {
    /// # 契約
    /// - 後: 実行器 `engine` で、上限 `limits` の、何も置いていない置き場 @test(every_run_matches_the_reference_from_cold_to_optimized)
    pub(crate) const fn new(engine: E, limits: Limits) -> Shelf<E, M, A, P, T> {
        Shelf { engine, blocks: Cache::new(limits), space: None, chain: Chain::new(), cold: Cold::new(), stats: Stats::ZERO, parked: Parked::new(), pages: Pages::new(), stored: Stored::new() }
    }
}

impl<E: Loader<A, Module = M>, M, A: Linked, P: PageOf<A>, T: Placed<A>> Shelf<E, M, A, P, T> {
    /// つなぎを全て外す (module を返す前、置き場が変わる前)。
    pub(crate) fn unlink(&mut self) {
        if !self.chain.is_empty() {
            self.engine.unlink();
        }
        self.chain.clear();
    }

    /// 入口から入るブロック `start` を、つないでよいブロックならつなぐ。境界と世代は呼び出し側が確かめてある。
    ///
    /// # 契約
    /// - 前: 先頭 `start` のブロックの境界と世代は確かめてある @caller
    /// - 拒む: 実行器が置けなければその失敗
    /// - 後: 置いた、つないでよいブロック `start` を、組のどちらの欄にも無く、組が欄を渡せば ([`Chain::claim`]) つなぎ、その頁を見張り、つないだブロックの命令を覚え、つないだ回数を数える。取り合われた組が今回は渡さなければ、つながずに組の覚えだけを進める @test(three_blocks_on_one_set_swap_once_in_a_while)
    /// - 失敗: 変えうる meter, self.chain, self.engine — 実行器の失敗の理由。欄の持ち主と見張りは変えない
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, A, &mut R) -> Result<(), E::Error>)]
    pub(crate) fn link<B: Backing<A, P>, R: Meter + ?Sized>(&mut self, bus: &mut B, start: A, meter: &mut R) -> Result<(), E::Error> {
        let Some(entry) = self.blocks.get(start).filter(|entry| entry.content.links()) else { return Ok(()) };
        // 組のどちらかにあるか (Held)、取り合われた組が今回は渡さなければ (Wait)、つながずに呼ぶ。
        let Claim::Take(slot) = self.chain.claim(start) else { return Ok(()) };
        let open = meter.enter(Frame::Phase(Phase::Link));
        let linked = self.engine.link(slot, start, &entry.module);
        meter.leave(open);
        linked?;
        self.stats.links = self.stats.links.saturating_add(1);
        for page in entry.running().watch.pages() {
            bus.watch(page);
        }
        self.chain.insert(slot, start, entry.running());
        Ok(())
    }

    /// 先頭 `start` のブロックが古くなった (世代か境界が変わった) なら捨てる。置いていない (初めて入る・
    /// 冷たい) 入口では何もしない: つないだブロックはどれも置いてあるブロックなので、外すつなぎが無い。
    ///
    /// # 契約
    /// - 後: 先頭 `start` のブロックを置いていれば、つなぎを全て外してから捨てて module を返し、捨てた数に数える。置いていなければ何も変えない (つなぎを残す) @test(a_miss_at_a_new_address_keeps_the_links)
    pub(crate) fn remove(&mut self, start: A) {
        if self.blocks.get(start).is_some() {
            // 古くなったブロックと同じ頁のブロックも古いかもしれないので、全て外す。
            self.unlink();
            self.drop_block(start);
            self.stats.invalidated = self.stats.invalidated.saturating_add(1);
        }
    }

    /// 先頭 `start` のブロックを、作り直すために捨てる (世代が変わって捨てたのではない)。命令は変わらないので、
    /// 他のブロックのつなぎは残し、このブロックの欄だけを空にする。
    ///
    /// # 契約
    /// - 拒む: 置いていなければ `false`
    /// - 後: 先頭 `start` のブロックを置いていれば、その欄だけを空にしてから作り直すために捨てて `true` (捨てた数には数えない)。置いていなければ何も変えない @test(a_block_led_by_an_unlifted_instruction_is_split_so_the_rest_tiers_up) @test(a_miss_at_a_new_address_keeps_the_links) @test(a_block_rebuilt_for_a_new_tier_keeps_other_links)
    pub(crate) fn discard(&mut self, start: A) -> bool {
        if self.blocks.get(start).is_none() {
            return false;
        }
        if let Some(slot) = self.chain.release(start) {
            self.engine.unlink_slot(slot);
        }
        self.drop_block(start);
        true
    }

    /// つなぎを外してある先頭 `start` のブロックを、置き場から除いて module を返す。
    ///
    /// # 契約
    /// - 前: 先頭 `start` のブロックはつないでいない @caller
    /// - 後: 置いていれば除いて module を返す @test(a_block_rebuilt_for_a_new_tier_keeps_other_links)
    fn drop_block(&mut self, start: A) {
        if let Some(old) = self.blocks.remove(start) {
            self.engine.release(old);
        }
    }

    /// `size` バイトの module を読み込めるように、上限に届くなら時計の順 (CLOCK) でブロックを追い出す。前に
    /// 針が通ってから使った (入口から呼んだ・いまつないでいる) ブロックは印を消して一周だけ残し、使っていない
    /// ブロックから追い出す。追い出す順は置いたブロックの番地と使った印だけで決まる (実行ごとに同じ)。全て
    /// 追い出したら、冷たい入口の数も忘れてコードの頁を外す (一つのブロックは上限に収まることを呼び出し側が
    /// 確かめてある)。
    ///
    /// # 契約
    /// - 後: ブロックの数か、実行器が持つバイト数に `size` を足したものが上限に届くなら、つなぎを外し、上限の 1/16 の余りができるまで針の位置から使っていないブロックを追い出して (使ったブロックは印を消して飛ばす) 追い出した回数に数える。置き場が空になったら冷たい入口の数を忘れてコードの頁を外す @test(a_full_cache_keeps_the_blocks_in_use) @test(a_full_cache_rarely_drops_the_links) @test(any_cache_limits_run_the_same_as_the_reference)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, usize, &mut R) -> ())]
    pub(super) fn make_room<B: Backing<A, P>, R: Meter + ?Sized>(&mut self, bus: &mut B, size: usize, meter: &mut R) {
        // 置き場の外のブロックから先に返す。
        while self.blocks.full(self.engine.held(), size) {
            let Some(module) = self.parked.pop() else { break };
            self.engine.release(module);
        }
        if !self.blocks.full(self.engine.held(), size) {
            return;
        }
        let open = meter.enter(Frame::Phase(Phase::Flush));
        // つないでいるブロックは、入口から呼ばずに走っていても使っている。
        let chain = &self.chain;
        self.blocks.touch(|start| chain.running(start).is_some());
        self.unlink();
        while self.blocks.crowded(self.engine.held(), size) {
            let Some(module) = self.blocks.evict() else { break };
            self.engine.release(module);
        }
        if self.blocks.len() == 0 {
            self.cold.clear();
            bus.release_code();
        }
        self.stats.flushes = self.stats.flushes.saturating_add(1);
        meter.leave(open);
    }

    /// 読み込んだ module を置く。三頁以上を占めるブロックは置かず、module を返して `false`。
    pub(super) fn insert<B: Backing<A, P>>(&mut self, bus: &mut B, content: T, module: M, gate: Option<Gate<A>>) -> bool {
        let Some(running) = guarded(bus, content.spans()) else {
            self.engine.release(module);
            return false;
        };
        self.discard(content.entry());
        let image = self.pages.read_all(bus, content.spans());
        if let Some(old) = self.blocks.insert(running, module, gate, content, image) {
            self.engine.release(old);
        }
        true
    }

    /// `batch` のブロックを一つの module にまとめて読み込み、それぞれを置く (上限に届くなら先に表を空にする)。
    /// 先頭のブロックを置けなければ `false`。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければその失敗
    /// - 後: 上限に届くなら先に空にし、`batch` を一つの module にまとめて一度だけ読み込み、それぞれのブロックを置く。先頭を置けなければ `false` @test(warm_entries_are_loaded_in_one_module)
    /// - 失敗: 変えうる bus, meter, self.blocks, self.chain, self.cold, self.engine, self.stats — 上限で空にした置き場と実行器の失敗の理由
    pub(crate) fn load<B: Backing<A, P>, R: Meter + ?Sized>(&mut self, bus: &mut B, batch: Vec<T>, gate: Option<Gate<A>>, meter: &mut R) -> Result<bool, E::Error> {
        let wasm: Vec<&[u8]> = batch.iter().map(Placed::wasm).collect();
        let Some(modules) = self.instantiated(bus, &wasm, meter)? else { return Ok(false) };
        let mut modules = modules.into_iter();
        let mut first = None;
        for content in batch {
            let Some(module) = modules.next() else { break };
            let placed = self.insert(bus, content, module, gate);
            first.get_or_insert(placed);
        }
        for extra in modules {
            self.engine.release(extra);
        }
        Ok(first.absent(Absent::Omitted, false))
    }
}
