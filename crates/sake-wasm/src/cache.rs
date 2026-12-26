//! 翻訳したブロックの置き場 ([`Cache`]) と、まだ翻訳しない冷たい入口の数え ([`Cold`])。番地の幅によらない部分で、32 ビットの
//! 統括 ([`crate::dispatch`]) と 64 ビットの統括 ([`crate::wide::dispatch`]) が共に使う。
//!
//! 置き場は module を実行器へ返さない: 外した module を返り値で渡し、統括がつなぎを外してから実行器へ返す。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::{BTreeMap, BTreeSet};
use std::ops::Bound;

use sake_guestmem::PageOf;
use sake_guestmem::backing::{Backing, Generation, Stamp};
use sake_isa::{Address, Gate};

use crate::abi::{Running, Span, Watch};
use crate::shelf::Placed;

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
pub(crate) struct Entry<A, P, M, T> {
    /// 実行器が読み込んだ module。
    pub(crate) module: M,
    /// 統括ごとの中身。
    pub(crate) content: T,
    /// 命令が占める頁と、翻訳したときのその世代。
    watch: Watch<P>,
    /// 翻訳したときの境界。
    gate: Option<Gate<A>>,
    /// 頁の世代が翻訳したときと同じだと最後に確かめた時の、メモリの印。印が同じ間は確かめ直さない。
    checked: Option<Stamp>,
    /// 追い出しの時計 ([`Cache::evict`]) が前に通ってから、入口から呼んだか、つないだ。
    used: bool,
    /// 一度でも入口から呼んだ (初めての呼び出しは、実行器の遅延コンパイルを含むので別に測る)。
    called: bool,
}

impl<A, P: Copy, M, T: Placed<A>> Entry<A, P, M, T> {
    /// 命令が占めるバイトと頁、翻訳したときの頁の世代。
    ///
    /// # 契約
    /// - 後: 中身の占めるバイトと、置いたときの頁と世代 @test(a_write_through_an_alias_rewrites_the_running_block)
    pub(crate) fn running(&self) -> Running<A, P> {
        Running { span: self.content.span(), watch: self.watch }
    }

    /// 入口から呼ぶ印を付け、初めての呼び出しなら `true`。
    ///
    /// # 契約
    /// - 後: 使った印と呼んだ印を持つ。前に呼んだ印が無ければ `true` @test(a_full_cache_keeps_the_blocks_in_use)
    /// - 変える: self.called, self.used
    pub(crate) const fn entered(&mut self) -> bool {
        self.used = true;
        !core::mem::replace(&mut self.called, true)
    }
}

/// `span` の命令が占める頁と、今の世代。
fn pages_of<A: Address, P: PageOf<A>, B: Backing<A, P>>(bus: &B, span: Span<A>) -> Vec<(P, Generation)> {
    let first = P::holding(span.start);
    let last = P::holding(span.start.plus(u64::from(span.bytes.saturating_sub(1))));
    let mut pages = vec![(first, bus.generation(first))];
    let mut page = first;
    while page != last {
        page = page.after();
        pages.push((page, bus.generation(page)));
    }
    pages
}

/// `span` の命令が占める頁をコードの頁にし (速い経路で書かせない: 以後の書き込みは全て遅い経路を通り、世代を進める。保護は
/// 世代を変えない)、置くブロックの命令とする。
pub(crate) fn guarded<A: Address, P: PageOf<A>, B: Backing<A, P>>(bus: &mut B, span: Span<A>) -> Option<Running<A, P>> {
    let pages = pages_of(bus, span);
    let protected = pages.iter().all(|(page, _)| bus.protect_code(*page));
    let watch = Watch::new(&pages).filter(|_| protected)?;
    Some(Running { span, watch })
}

/// 翻訳したブロックの置き場。先頭の番地で引く。
pub(crate) struct Cache<A, P, M, T> {
    limits: Limits,
    entries: BTreeMap<A, Entry<A, P, M, T>>,
    /// 置いたブロックの Wasm のバイト数の合計。
    bytes: usize,
    /// 追い出しの時計の針: 最後に調べたブロックの先頭 (次はこの番地より後の最初のブロック、無ければ最初のブロック)。
    hand: Option<A>,
}

impl<A: Address, P: PageOf<A>, M, T: Placed<A>> Cache<A, P, M, T> {
    /// # 契約
    /// - 後: 上限が `limits` の、何も置いていない置き場 @test(every_run_matches_the_reference_from_cold_to_optimized)
    pub(crate) const fn new(limits: Limits) -> Cache<A, P, M, T> {
        Cache { limits, entries: BTreeMap::new(), bytes: 0, hand: None }
    }

    /// # 契約
    /// - 後: 作ったときの上限 @test(sake::trace a_translated_run_replays_only_with_the_same_executor)
    pub(crate) const fn limits(&self) -> Limits {
        self.limits
    }

    /// 置いているブロックの数。
    ///
    /// # 契約
    /// - 後: 置いているブロックの数 @test(any_cache_limits_run_the_same_as_the_reference)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// 置いているブロックの Wasm のバイト数の合計。
    ///
    /// # 契約
    /// - 後: 置いているブロックの Wasm のバイト数の合計 @test(any_cache_limits_run_the_same_as_the_reference)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub(crate) const fn bytes(&self) -> usize {
        self.bytes
    }

    /// # 契約
    /// - 拒む: 先頭が `start` のブロックを置いていなければ `None`
    /// - 後: 先頭が `start` のブロック @test(every_run_matches_the_reference_from_cold_to_optimized)
    pub(crate) fn get(&self, start: A) -> Option<&Entry<A, P, M, T>> {
        self.entries.get(&start)
    }

    /// # 契約
    /// - 拒む: 先頭が `start` のブロックを置いていなければ `None`
    /// - 後: 先頭が `start` のブロック (書き換えられる) @test(every_run_matches_the_reference_from_cold_to_optimized)
    /// - 変える: self.entries
    pub(crate) fn get_mut(&mut self, start: A) -> Option<&mut Entry<A, P, M, T>> {
        self.entries.get_mut(&start)
    }

    /// `start` のブロックを置いていて、境界が `gate` で、その頁の世代が翻訳したときのままか。
    ///
    /// # 契約
    /// - 後: 先頭が `start` のブロックを置いていて、境界が `gate` で、その頁の世代が翻訳したときのままか。メモリの印が最後に確かめた時と同じなら数え直さずに真 @test(a_host_write_between_runs_retranslates_the_block)
    /// - 変える: self.entries
    pub(crate) fn current<B: Backing<A, P>>(&mut self, bus: &B, start: A, gate: Option<Gate<A>>) -> bool {
        let Some(entry) = self.entries.get_mut(&start).filter(|entry| entry.gate == gate) else { return false };
        let stamp = bus.stamp();
        if stamp.is_some() && entry.checked == stamp {
            return true;
        }
        let current = !entry.watch.changed(bus);
        entry.checked = if current { stamp } else { None };
        current
    }

    /// ブロックを置き、同じ先頭の古いブロックの module を返す。
    ///
    /// # 契約
    /// - 拒む: 同じ先頭のブロックを置いていなければ `None` (新しいブロックは置く)
    /// - 後: `running` のブロックを、まだ世代を確かめず使ってもいないものとして置く。同じ先頭の古いブロックは外し、その module @test(retranslating_many_times_keeps_the_held_code_within_the_limit)
    /// - 変える: self.entries, self.bytes
    pub(crate) fn insert(&mut self, running: Running<A, P>, module: M, gate: Option<Gate<A>>, content: T) -> Option<M> {
        let old = self.remove(running.span.start);
        self.bytes = self.bytes.saturating_add(content.wasm().len());
        self.entries.insert(running.span.start, Entry { module, content, watch: running.watch, gate, checked: None, used: false, called: false });
        old
    }

    /// 先頭が `start` のブロックを外し、その module を返す。
    ///
    /// # 契約
    /// - 拒む: 先頭が `start` のブロックを置いていなければ `None`
    /// - 後: 外したブロックの module @test(retranslating_many_times_keeps_the_held_code_within_the_limit)
    /// - 変える: self.entries, self.bytes
    pub(crate) fn remove(&mut self, start: A) -> Option<M> {
        let entry = self.entries.remove(&start)?;
        self.bytes = self.bytes.saturating_sub(entry.content.wasm().len());
        Some(entry.module)
    }

    /// 全てのブロックを外し、その module を先頭の順に返す。
    ///
    /// # 契約
    /// - 後: 何も置いていず、置いていたブロックの module @test(another_memory_with_the_same_generations_is_translated_again)
    /// - 変える: self.entries, self.bytes
    pub(crate) fn drain(&mut self) -> Vec<M> {
        self.bytes = 0;
        core::mem::take(&mut self.entries).into_values().map(|entry| entry.module).collect()
    }

    /// 中身が `which` を満たすブロックの先頭。
    ///
    /// # 契約
    /// - 後: `which` が真を返す中身のブロックの先頭 @test(a_loop_of_exact_floats_stays_translated_until_the_first_rounding)
    pub(crate) fn starts<F: Fn(&T) -> bool>(&self, which: F) -> Vec<A> {
        let mut starts = Vec::new();
        for (start, entry) in &self.entries {
            if which(&entry.content) {
                starts.push(*start);
            }
        }
        starts
    }

    /// 実行器が `held` バイトを持っているとき、`size` バイトの module を足すと上限に届くか。
    ///
    /// # 契約
    /// - 後: ブロックの数が上限に届いているか、`held` に `size` を足すと上限のバイト数を超えるか @test(any_cache_limits_run_the_same_as_the_reference)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (上限と比べるだけ)
    pub(crate) fn full(&self, held: usize, size: usize) -> bool {
        self.entries.len() >= self.limits.blocks || held.saturating_add(size) > self.limits.bytes
    }

    /// 実行器が `held` バイトを持っているとき、`size` バイトの module を足しても上限の 1/16 の余りが残らないか。
    /// 追い出すときはここまで追い出す: 追い出すたびにつなぎを全て外すので、上限ちょうどまでしか追い出さないと、
    /// 上限に届いた後は読み込むたびに全てをつなぎ直す。
    ///
    /// # 契約
    /// - 後: ブロックの数に上限の 1/16 を足すと上限に届くか、`held` に `size` と上限のバイト数の 1/8 を足すと上限を超えるか @test(a_full_cache_rarely_drops_the_links)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (上限と比べるだけ)
    pub(crate) fn crowded(&self, held: usize, size: usize) -> bool {
        self.entries.len().saturating_add(self.limits.blocks / 16) >= self.limits.blocks || held.saturating_add(size).saturating_add(self.limits.bytes / 16) > self.limits.bytes
    }

    /// `running` が真を返す先頭のブロックに、使った印を付ける。
    ///
    /// # 契約
    /// - 後: `linked` が真を返す先頭のブロックは使った印を持つ。他のブロックの印は変えない @test(a_full_cache_keeps_the_blocks_in_use)
    /// - 変える: self.entries
    pub(crate) fn touch(&mut self, linked: impl Fn(A) -> bool) {
        for (start, entry) in &mut self.entries {
            if linked(*start) {
                entry.used = true;
            }
        }
    }

    /// 時計の針の次から、使った印の無い最初のブロックを外し、module を返す (通り過ぎた使った印は消す)。針はそのブロックで止まる。
    /// 追い出す順は置いたブロックの番地と使った印だけで決まる (実行ごとに同じ)。
    ///
    /// # 契約
    /// - 拒む: 置き場が空なら `None`
    /// - 後: 針の次から番地の順に (最後の次は最初へ) 調べ、使った印のあるブロックは印を消して飛ばし、印の無い最初のブロックを置き場から外してその module。全てに印があれば一周で全ての印が消え、針の次の位置のブロック @test(a_full_cache_keeps_the_blocks_in_use)
    /// - 変える: self.entries, self.bytes, self.hand
    pub(crate) fn evict(&mut self) -> Option<M> {
        // 一周で全ての印を消すので、もう一つ調べれば印の無いブロックが必ず見つかる。
        for _ in 0..=self.entries.len() {
            let after = self.hand.map(Bound::Excluded).absent(Absent::Omitted, Bound::Unbounded);
            let start = self.entries.range((after, Bound::Unbounded)).next().or_else(|| self.entries.iter().next()).map(|(start, _)| *start)?;
            self.hand = Some(start);
            let entry = self.entries.get_mut(&start)?;
            if !core::mem::replace(&mut entry.used, false) {
                return self.remove(start);
            }
        }
        None
    }
}

/// まだ翻訳していない入口の、参照実行器で入った回数。
pub(crate) struct Cold<A> {
    /// 入口ごとの回数。上限を超えるときは空にする (置き場と同じく、残す入口を選ばない)。
    counts: BTreeMap<A, u32>,
    /// 回数がまとめて翻訳する回数に届いた入口 (次に翻訳する入口と一緒に翻訳する)。`counts` の部分集合。
    warm: BTreeSet<A>,
}

/// 冷たい入口を翻訳するまでの回数と、数える入口の上限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Heat {
    /// 参照実行器でこの回数入った入口を、次に入ったときに翻訳する。
    pub(crate) translate_after: u32,
    /// 参照実行器でこの回数入った入口は、他の入口を翻訳するときに一緒に翻訳する。
    pub(crate) batch_after: u32,
    /// 数える入口の上限。
    pub(crate) most: usize,
}

impl<A: Address> Cold<A> {
    /// # 契約
    /// - 後: どの入口も数えていない @test(warm_entries_are_loaded_in_one_module)
    pub(crate) const fn new() -> Cold<A> {
        Cold { counts: BTreeMap::new(), warm: BTreeSet::new() }
    }

    /// まだ冷たい入口なら数えて `true`。回数が届いたら数えるのをやめて `false` (翻訳する)。
    ///
    /// # 契約
    /// - 後: 入口 `at` に参照実行器で入った回数が translate_after に届いていなければ数えて `true` (数えた回数が batch_after に届いたら warm に入れる)、届いたら数えるのをやめて `false`。数える入口が上限に届いたら全て忘れる @test(warm_entries_are_loaded_in_one_module)
    /// - 変える: self.counts, self.warm
    pub(crate) fn entered(&mut self, at: A, heat: Heat) -> bool {
        let runs = self.counts.get(&at).copied().absent(Absent::NotFound, 0);
        if runs >= heat.translate_after {
            self.forget(at);
            return false;
        }
        if self.counts.len() >= heat.most && !self.counts.contains_key(&at) {
            self.clear();
        }
        let runs = runs.saturating_add(1);
        self.counts.insert(at, runs);
        if runs >= heat.batch_after {
            self.warm.insert(at);
        }
        true
    }

    /// 番地の最も小さい warm の入口を、warm から外して返す (数えは残す)。
    ///
    /// # 契約
    /// - 拒む: warm の入口が無ければ `None`
    /// - 後: 番地の最も小さい warm の入口。warm から外す @test(warm_entries_are_loaded_in_one_module)
    /// - 変える: self.warm
    pub(crate) fn pop_warm(&mut self) -> Option<A> {
        self.warm.pop_first()
    }

    /// 入口 `at` を数えるのをやめる。
    ///
    /// # 契約
    /// - 後: 入口 `at` は数えていない @test(warm_entries_are_loaded_in_one_module)
    /// - 変える: self.counts, self.warm
    pub(crate) fn forget(&mut self, at: A) {
        self.counts.remove(&at);
        self.warm.remove(&at);
    }

    /// 全ての入口を数えるのをやめる。
    ///
    /// # 契約
    /// - 後: どの入口も数えていない @test(another_memory_with_the_same_generations_is_translated_again)
    /// - 変える: self.counts, self.warm
    pub(crate) fn clear(&mut self) {
        self.counts.clear();
        self.warm.clear();
    }
}
