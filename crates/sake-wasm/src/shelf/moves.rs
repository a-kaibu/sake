//! 置き場と、置き場の外 ([`super::parked`]) の間の出し入れ: メモリが切り替わったら module を返さずに外へ置き、
//! 同じ命令の所へ入ったら戻す。

use super::*;

impl<E: Loader<A, Module = M>, M, A: Linked, P: PageOf<A>, T: Placed<A>> Shelf<E, M, A, P, T> {
    /// 実行を始める。違うメモリなら置いているブロックを置き場の外へ移し、前の実行の終わりに封じた印が保たれていなければ
    /// (実行の合間にホストがつないだブロックの頁を書いた、境界・対応が変わった) つなぎを外す。保たれていればつなぎと
    /// 見張りを残す (API の呼び出しや実行量の区切りで戻るたびにつなぎ直さない)。
    ///
    /// # 契約
    /// - 後: 別のメモリなら置き場を空にしてコードの頁を外す。前の実行の終わりに封じた印が保たれていればつなぎを残し、そうでなければ外して見張りも外す @test(links_survive_between_runs_until_what_they_rely_on_changes) @test(another_memory_with_the_same_generations_is_translated_again)。別のメモリなら真 (番地で覚えたことは、もう当てはまらない)
    pub(crate) fn resume<B: Backing<A, P>>(&mut self, bus: &mut B, gate: Option<Gate<A>>) -> bool {
        let other = self.space != Some(bus.space());
        if other {
            self.park();
            bus.release_code();
            self.space = Some(bus.space());
        }
        if !self.chain.resume(bus, gate) {
            self.unlink();
            bus.unwatch();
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
}
