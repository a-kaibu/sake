//! 翻訳したブロックの出し入れ ([`Shelf`]): 実行器への読み込み・置き場・つなぎ・冷たい入口の数えを一つに持ち、つなぎを外してから
//! module を返す順を守る。番地の幅によらず、32 ビットの統括 ([`crate::dispatch`]) と 64 ビットの統括
//! ([`crate::wide::dispatch`]) が共に使う。

use sake_guestmem::PageOf;
use sake_guestmem::backing::{Backing, Space};
use sake_isa::Gate;
use sake_meter::jit::Stats;
use sake_meter::{Frame, Meter, Phase};

use sake_num::{Absent, OrAbsent as _};
use crate::abi::{Linked, Slot, Span};
use crate::cache::{Cache, Cold, Limits, guarded};
use crate::links::{Chain, Claim};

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
    /// - 変える: self
    /// - 失敗: 何も変えない @test(a_failing_engine_stops_the_run_with_its_error)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (module のバイト列)
    #[flux_rs::spec(fn(&mut Self, &crate::batch::Batch) -> Result<Vec<Self::Module>, Self::Error>)]
    fn instantiate(&mut self, batch: &crate::batch::Batch) -> Result<Vec<Self::Module>, Self::Error>;
    /// 先頭が `start` のブロック `module` を、統括が決めたつなぎの表の欄 `slot` に置き、欄の印を `start` にする
    /// (その欄にあった別のブロックは外れる)。欄は統括だけが決める ([`Slot`])。
    ///
    /// # 契約
    /// - 前: `module` は instantiate が返して release していない module @caller
    /// - 拒む: 実行器が置けなければ `Err`
    /// - 後: ブロック `module` をつなぎの表の欄 `slot` に置き、欄の印を `start` にする (欄にあった別のブロックは外れる) @test(chained_calls_returns_and_jumps_match_at_every_budget) @test(two_blocks_on_one_slot_both_stay_linked)
    /// - 変える: self
    /// - 失敗: 変えうる self — 欄の印だけを書いたかもしれない。印と関数が揃わない欄へは移らない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表へ載せるだけ)
    #[flux_rs::spec(fn(&mut Self, Slot, A, &Self::Module) -> Result<(), Self::Error>)]
    fn link(&mut self, slot: Slot, start: A, module: &Self::Module) -> Result<(), Self::Error>;
    /// つなぎの表の欄を全て空にする。
    ///
    /// # 契約
    /// - 後: つなぎの表の欄を全て空にする @test(chained_calls_returns_and_jumps_match_at_every_budget)
    /// - 変える: self
    fn unlink(&mut self);
    /// つなぎの表の欄 `slot` だけを空にする。
    ///
    /// # 契約
    /// - 前: `slot` は [`Loader::link`] で置いた欄 @caller
    /// - 後: 欄 `slot` を空にする。他の欄は変えない @test(a_block_rebuilt_for_a_new_tier_keeps_other_links)
    /// - 変える: self
    fn unlink_slot(&mut self, slot: Slot);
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
    ///
    /// 篩型で絞らない: バイト数はどの値でも (数えを返すだけ)
    fn held(&self) -> usize;
}

/// 置くブロックの中身。
pub(crate) trait Placed<A> {
    /// 命令が占めるバイト。
    ///
    /// # 契約
    /// - 後: 翻訳した命令が占めるバイト @test(a_write_through_an_alias_rewrites_the_running_block)
    fn span(&self) -> Span<A>;
    /// ブロックだけの module。
    ///
    /// # 契約
    /// - 後: 生成した Wasm のバイト列 @test(every_run_matches_the_reference_from_cold_to_optimized)
    ///
    /// 篩型で絞らない: バイト列はどの長さでも (読み出すだけ)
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
}

impl<E, M, A: Linked, P: PageOf<A>, T: Placed<A>> Shelf<E, M, A, P, T> {
    /// # 契約
    /// - 後: 実行器 `engine` で、上限 `limits` の、何も置いていない置き場 @test(every_run_matches_the_reference_from_cold_to_optimized)
    pub(crate) const fn new(engine: E, limits: Limits) -> Shelf<E, M, A, P, T> {
        Shelf { engine, blocks: Cache::new(limits), space: None, chain: Chain::new(), cold: Cold::new(), stats: Stats::ZERO }
    }
}

impl<E: Loader<A, Module = M>, M, A: Linked, P: PageOf<A>, T: Placed<A>> Shelf<E, M, A, P, T> {
    /// 実行を始める。違うメモリなら置き場を空にし、前の実行の終わりに封じた印が保たれていなければ (実行の合間にホストが
    /// つないだブロックの頁を書いた、境界・対応が変わった) つなぎを外す。保たれていればつなぎと見張りを残す (API の
    /// 呼び出しや実行量の区切りで戻るたびにつなぎ直さない)。
    ///
    /// # 契約
    /// - 後: 別のメモリなら置き場を空にしてコードの頁を外す。前の実行の終わりに封じた印が保たれていればつなぎを残し、そうでなければ外して見張りも外す @test(links_survive_between_runs_until_what_they_rely_on_changes) @test(another_memory_with_the_same_generations_is_translated_again)。別のメモリなら真 (番地で覚えたことは、もう当てはまらない)
    /// - 変える: bus, self.blocks, self.chain, self.cold, self.engine, self.space
    pub(crate) fn resume<B: Backing<A, P>>(&mut self, bus: &mut B, gate: Option<Gate<A>>) -> bool {
        let other = self.space != Some(bus.space());
        if other {
            self.forget();
            bus.release_code();
            self.space = Some(bus.space());
        }
        if !self.chain.resume(bus, gate) {
            self.unlink();
            bus.unwatch();
        }
        other
    }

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
    /// - 変える: bus, meter, self.chain, self.engine, self.stats
    /// - 失敗: 変えうる meter, self.chain, self.engine — 実行器の失敗の理由。欄の持ち主と見張りは変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (表へ載せるだけ)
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
    /// - 変える: self.blocks, self.chain, self.engine, self.stats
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
    /// - 変える: self.blocks, self.chain, self.engine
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
    /// - 変える: self.blocks, self.engine
    fn drop_block(&mut self, start: A) {
        if let Some(old) = self.blocks.remove(start) {
            self.engine.release(old);
        }
    }

    /// 置いているブロックを全て捨て、module を実行器へ返す。
    ///
    /// # 契約
    /// - 後: つなぎを外し、置いているブロックを全て捨てて module を実行器へ返し、冷たい入口の数も忘れる @test(another_memory_with_the_same_generations_is_translated_again)
    /// - 変える: self.blocks, self.chain, self.cold, self.engine
    pub(crate) fn forget(&mut self) {
        self.unlink();
        for module in self.blocks.drain() {
            self.engine.release(module);
        }
        self.cold.clear();
    }

    /// `size` バイトの module を読み込めるように、上限に届くなら時計の順 (CLOCK) でブロックを追い出す。前に
    /// 針が通ってから使った (入口から呼んだ・いまつないでいる) ブロックは印を消して一周だけ残し、使っていない
    /// ブロックから追い出す。追い出す順は置いたブロックの番地と使った印だけで決まる (実行ごとに同じ)。全て
    /// 追い出したら、冷たい入口の数も忘れてコードの頁を外す (一つのブロックは上限に収まることを呼び出し側が
    /// 確かめてある)。
    ///
    /// # 契約
    /// - 後: ブロックの数か、実行器が持つバイト数に `size` を足したものが上限に届くなら、つなぎを外し、上限の 1/16 の余りができるまで針の位置から使っていないブロックを追い出して (使ったブロックは印を消して飛ばす) 追い出した回数に数える。置き場が空になったら冷たい入口の数を忘れてコードの頁を外す @test(a_full_cache_keeps_the_blocks_in_use) @test(a_full_cache_rarely_drops_the_links) @test(any_cache_limits_run_the_same_as_the_reference)
    /// - 変える: bus, meter, self.blocks, self.chain, self.cold, self.engine, self.stats
    ///
    /// 篩型で絞らない: 大きさはどの値でも (場所を空けるだけ)
    #[flux_rs::spec(fn<B, R>(&mut Self, &mut B, usize, &mut R) -> ())]
    fn make_room<B: Backing<A, P>, R: Meter + ?Sized>(&mut self, bus: &mut B, size: usize, meter: &mut R) {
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
    fn insert<B: Backing<A, P>>(&mut self, bus: &mut B, content: T, module: M, gate: Option<Gate<A>>) -> bool {
        let Some(running) = guarded(bus, content.span()) else {
            self.engine.release(module);
            return false;
        };
        self.discard(running.span.start);
        if let Some(old) = self.blocks.insert(running, module, gate, content) {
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
    /// - 変える: bus, meter, self.blocks, self.chain, self.cold, self.engine, self.stats
    /// - 失敗: 変えうる bus, meter, self.blocks, self.chain, self.cold, self.engine, self.stats — 上限で空にした置き場と実行器の失敗の理由
    pub(crate) fn load<B: Backing<A, P>, R: Meter + ?Sized>(&mut self, bus: &mut B, batch: Vec<T>, gate: Option<Gate<A>>, meter: &mut R) -> Result<bool, E::Error> {
        let wasm: Vec<&[u8]> = batch.iter().map(Placed::wasm).collect();
        let Some(packed) = crate::batch::Batch::of(&wasm) else { return Ok(false) };
        self.make_room(bus, packed.bytes().len(), meter);
        let open = meter.enter(Frame::Phase(Phase::Instantiate));
        let modules = self.engine.instantiate(&packed);
        meter.leave(open);
        let mut modules = modules?.into_iter();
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
