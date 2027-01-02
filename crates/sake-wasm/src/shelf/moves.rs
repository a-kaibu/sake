//! 置き場と、置き場の外 ([`super::parked`]) の間の出し入れ: メモリが切り替わったら module を返さずに外へ置き、
//! 同じ命令の所へ入ったら戻す。

use super::*;
use super::stored;

impl<E: Loader<A, Module = M>, M, A: Linked, P: PageOf<A>, T: Placed<A>> Shelf<E, M, A, P, T> {
    /// 実行を始める。違うメモリなら置いているブロックを置き場の外へ移し、前の実行の終わりに封じた印が保たれていなければ
    /// (実行の合間にホストがつないだブロックの頁を書いた、境界・対応が変わった) つなぎを外す。保たれていればつなぎと
    /// 見張りを残す (API の呼び出しや実行量の区切りで戻るたびにつなぎ直さない)。
    ///
    /// # 契約
    /// - 後: 別のメモリなら置き場を空にしてコードの頁を外す。前の実行の終わりに封じた印が保たれていればつなぎを残し、そうでなければ外して、つないで見張った頁があれば見張りも外す @test(links_survive_between_runs_until_what_they_rely_on_changes) @test(another_memory_with_the_same_generations_is_translated_again)。別のメモリなら真 (番地で覚えたことは、もう当てはまらない)
    pub(crate) fn resume<B: Backing<A, P>>(&mut self, bus: &mut B, gate: Option<Gate<A>>) -> bool {
        let other = self.space != Some(bus.space());
        if other {
            self.park();
            bus.release_code();
            self.space = Some(bus.space());
        }
        if !self.chain.resume(bus, gate) {
            self.unlink();
            if self.chain.take_watching() {
                bus.unwatch();
            }
        }
        other
    }

    /// 置いているブロックを全て置き場の外へ移す。冷たい入口の数は忘れる。
    ///
    /// # 契約
    /// - 後: 置き場は空。頁の内容を持つブロックは module を返さずに外に置く (上限を超えた分は返す) @test(programs_taking_turns_keep_their_translations) @test(parked_blocks_give_way_when_the_cache_is_full)
    pub(crate) fn park(&mut self) {
        self.unlink();
        for drained in self.blocks.drain() {
            match drained {
                Ok(kept) => {
                    let start = kept.content.entry();
                    if let Some(old) = self.parked.push(start, kept) {
                        self.engine.release(old);
                    }
                }
                Err(module) => self.engine.release(module),
            }
        }
        while self.parked.len() > self.blocks.limits().blocks {
            let Some(module) = self.parked.pop() else { break };
            self.engine.release(module);
        }
        self.pages.prune();
        self.cold.clear();
    }

    /// 置き場と置き場の外のブロックを全て捨て、module を実行器へ返す。
    ///
    /// # 契約
    /// - 後: つなぎを外し、持っているブロックを全て捨てて module を実行器へ返し、冷たい入口の数も忘れる @test(an_access_through_an_empty_segment_faults_in_every_tier) @test(wide_memory_path_changes_only_between_empty_caches)
    pub(crate) fn forget(&mut self) {
        self.unlink();
        for drained in self.blocks.drain() {
            match drained {
                Ok(kept) => self.engine.release(kept.module),
                Err(module) => self.engine.release(module),
            }
        }
        while let Some(module) = self.parked.pop() {
            self.engine.release(module);
        }
        self.pages.prune();
        self.cold.clear();
    }

    /// `start` の、いまのメモリと境界で呼べるブロックが置き場にあるか。古くなったブロックは捨て、置き場の外に同じ境界と
    /// 頁の内容のブロックがあれば戻す。
    ///
    /// # 契約
    /// - 後: 置き場に世代と境界の合うブロックがあれば真。古いブロックは [`Shelf::remove`] で捨て、置き場の外に同じ境界と内容のものがあれば置いて真。どちらも無ければ偽 @test(programs_taking_turns_keep_their_translations) @test(a_block_returns_only_to_memory_with_the_same_pages)
    pub(crate) fn available<B: Backing<A, P>, R: Meter + ?Sized>(&mut self, bus: &mut B, start: A, gate: Option<Gate<A>>, assumed: T::Assumed, meter: &mut R) -> bool {
        if self.blocks.current(bus, start, gate) {
            return true;
        }
        self.remove(start);
        let pages = &mut self.pages;
        let Some(kept) = self.parked.take(start, gate, assumed, |spans| pages.read_all(bus, spans)) else { return false };
        self.make_room(bus, 0, meter);
        self.insert(bus, kept.content, kept.module, kept.gate)
    }

    /// 置き場にも置き場の外にも無い `start` のブロックが保存したブロックにあれば、その組を読み込んで置き場の外へ移し、置く。
    ///
    /// # 契約
    /// - 拒む: 実行器が読み込めなければその失敗
    /// - 後: 境界と頁の内容が同じブロックを置けたら真 @test(saved_blocks_are_not_translated_again) @test(saved_blocks_of_other_code_are_not_run)
    /// - 失敗: 変えうる bus, meter, self — 取り出した組は捨てる
    pub(crate) fn recall<B: Backing<A, P>, R: Meter + ?Sized>(&mut self, bus: &mut B, start: A, gate: Option<Gate<A>>, assumed: T::Assumed, meter: &mut R) -> Result<bool, E::Error> {
        let pages = &mut self.pages;
        let Some(records) = self.stored.take(start, gate, |spans| pages.read_all(bus, spans)) else { return Ok(false) };
        let wasm: Vec<&[u8]> = records.iter().map(|record| record.content.wasm()).collect();
        let Some(modules) = self.instantiated(bus, &wasm, meter)? else { return Ok(false) };
        let mut modules = modules.into_iter();
        for record in records {
            let Some(module) = modules.next() else { break };
            let entry = record.content.entry();
            if let Some(old) = self.parked.push(entry, stored::loaded(record, module)) {
                self.engine.release(old);
            }
        }
        for extra in modules {
            self.engine.release(extra);
        }
        Ok(self.available(bus, start, gate, assumed, meter))
    }

    /// 置いているブロックを置き場の外へ移してから、持っている全てのブロックの中身と境界と頁の内容を `visit` に渡す
    /// (置き場の外、まだ読み込んでいない保存したブロックの順)。
    ///
    /// # 契約
    /// - 後: 持っているブロックを一度ずつ渡す @test(saved_blocks_are_not_translated_again)
    pub(crate) fn each(&mut self, mut visit: impl FnMut(&T, Option<Gate<A>>, &Image)) {
        self.park();
        self.space = None;
        for kept in self.parked.iter() {
            visit(&kept.content, kept.gate, &kept.image);
        }
        for (content, gate, image) in self.stored.records() {
            visit(content, gate, image);
        }
    }

    /// ブロックの module の並び `wasm` を一つにまとめ、場所を空けてから読み込む。
    ///
    /// # 契約
    /// - 拒む: まとめられなければ `None`。実行器が読み込めなければその失敗
    /// - 後: `wasm` の順の module @test(every_run_matches_the_reference_from_cold_to_optimized) @test(saved_blocks_are_not_translated_again)
    pub(super) fn instantiated<B: Backing<A, P>, R: Meter + ?Sized>(&mut self, bus: &mut B, wasm: &[&[u8]], meter: &mut R) -> Result<Option<Vec<M>>, E::Error> {
        let Some(packed) = crate::batch::Batch::of(wasm) else { return Ok(None) };
        self.make_room(bus, packed.bytes().len(), meter);
        let open = meter.enter(Frame::Phase(Phase::Instantiate));
        let modules = self.engine.instantiate(&packed);
        meter.leave(open);
        modules.map(Some)
    }
}
