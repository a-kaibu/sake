//! 翻訳したブロックの置き場 ([`Cache`]) と、まだ翻訳しない冷たい入口の数え ([`Cold`])。番地の幅によらない部分で、32 ビットの
//! 統括 ([`crate::dispatch`]) と 64 ビットの統括 ([`crate::wide::dispatch`]) が共に使う。
//!
//! 置き場は module を実行器へ返さない: 外した module を返り値で渡し、統括がつなぎを外してから実行器へ返す。

use sake_num::{Absent, OrAbsent as _};
use std::ops::Bound;

mod table;

use table::Table;

use sake_guestmem::PageOf;
use sake_guestmem::backing::{Backing, Generation, Stamp};
use sake_isa::{Address, Gate};

use crate::abi::{Linked, Running, Spans, Watch};
use crate::shelf::{Image, Kept, Placed};

mod cold;
pub(crate) use self::cold::{Cold, Heat};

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
    /// 翻訳したときの頁の内容。命令として読めない頁があれば `None` (置き場の外へは残さない)。
    image: Option<Image>,
    /// 頁の世代が翻訳したときと同じだと最後に確かめた時の、メモリの印。印が同じ間は確かめ直さない。
    checked: Option<Stamp>,
    /// 追い出しの時計 ([`Cache::evict`]) が前に通ってから、入口から呼んだか、つないだ。
    used: bool,
    /// 一度でも入口から呼んだ (初めての呼び出しは、実行器の遅延コンパイルを含むので別に測る)。
    called: bool,
}

impl<A: Copy, P: Copy, M, T: Placed<A>> Entry<A, P, M, T> {
    /// 命令が占めるバイトと頁、翻訳したときの頁の世代。
    ///
    /// # 契約
    /// - 後: 中身の占めるバイトと、置いたときの頁と世代 @test(a_write_through_an_alias_rewrites_the_running_block)
    pub(crate) fn running(&self) -> Running<A, P> {
        Running { span: self.content.spans(), watch: self.watch.clone() }
    }

    /// 入口から呼ぶ印を付け、初めての呼び出しなら `true`。
    ///
    /// # 契約
    /// - 後: 使った印と呼んだ印を持つ。前に呼んだ印が無ければ `true` @test(a_full_cache_keeps_the_blocks_in_use)
    pub(crate) const fn entered(&mut self) -> bool {
        self.used = true;
        !core::mem::replace(&mut self.called, true)
    }
}

/// `spans` の命令が占める頁と、今の世代 (同じ頁は一度)。一つの範囲が三頁以上に掛かれば `None`。
fn pages_of<A: Address, P: PageOf<A>, B: Backing<A, P>>(bus: &B, spans: &Spans<A>) -> Option<Vec<(P, Generation)>> {
    let mut pages: Vec<(P, Generation)> = Vec::new();
    for span in spans.iter() {
        let first = P::holding(span.start);
        let last = P::holding(span.start.plus(u64::from(span.bytes.saturating_sub(1))));
        if last != first && last != first.after() {
            return None;
        }
        for page in [first, last] {
            if pages.iter().all(|(held, _)| *held != page) {
                pages.push((page, bus.generation(page)));
            }
        }
    }
    Some(pages)
}

/// `spans` の命令が占める頁をコードの頁にし (速い経路で書かせない: 以後の書き込みは全て遅い経路を通り、世代を進める。保護は
/// 世代を変えない)、置くブロックの命令とする。
pub(crate) fn guarded<A: Address, P: PageOf<A>, B: Backing<A, P>>(bus: &mut B, spans: Spans<A>) -> Option<Running<A, P>> {
    let pages = pages_of(bus, &spans)?;
    let protected = pages.iter().all(|(page, _)| bus.protect_code(*page));
    let watch = Watch::new(&pages).filter(|_| protected)?;
    Some(Running { span: spans, watch })
}

/// 翻訳したブロックの置き場。先頭の番地で引く。
pub(crate) struct Cache<A, P, M, T> {
    limits: Limits,
    entries: Table<A, Entry<A, P, M, T>>,
    /// 置いたブロックの Wasm のバイト数の合計。
    bytes: usize,
    /// 追い出しの時計の針: 最後に調べたブロックの先頭 (次はこの番地より後の最初のブロック、無ければ最初のブロック)。
    hand: Option<A>,
}

impl<A: Linked, P: PageOf<A>, M, T: Placed<A>> Cache<A, P, M, T> {
    /// # 契約
    /// - 後: 上限が `limits` の、何も置いていない置き場 @test(every_run_matches_the_reference_from_cold_to_optimized)
    pub(crate) const fn new(limits: Limits) -> Cache<A, P, M, T> {
        Cache { limits, entries: Table::new(), bytes: 0, hand: None }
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
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// 置いているブロックの Wasm のバイト数の合計。
    ///
    /// # 契約
    /// - 後: 置いているブロックの Wasm のバイト数の合計 @test(any_cache_limits_run_the_same_as_the_reference)
    pub(crate) const fn bytes(&self) -> usize {
        self.bytes
    }

    /// # 契約
    /// - 拒む: 先頭が `start` のブロックを置いていなければ `None`
    /// - 後: 先頭が `start` のブロック @test(every_run_matches_the_reference_from_cold_to_optimized)
    pub(crate) fn get(&self, start: A) -> Option<&Entry<A, P, M, T>> {
        self.entries.get(start)
    }

    /// # 契約
    /// - 拒む: 先頭が `start` のブロックを置いていなければ `None`
    /// - 後: 先頭が `start` のブロック (書き換えられる) @test(every_run_matches_the_reference_from_cold_to_optimized)
    pub(crate) fn get_mut(&mut self, start: A) -> Option<&mut Entry<A, P, M, T>> {
        self.entries.get_mut(start)
    }

    /// `start` のブロックを置いていて、境界が `gate` で、その頁の世代が翻訳したときのままか。
    ///
    /// # 契約
    /// - 後: 先頭が `start` のブロックを置いていて、境界が `gate` で、その頁の世代が翻訳したときのままか。メモリの印が最後に確かめた時と同じなら数え直さずに真 @test(a_host_write_between_runs_retranslates_the_block)
    pub(crate) fn current<B: Backing<A, P>>(&mut self, bus: &B, start: A, gate: Option<Gate<A>>) -> bool {
        let Some(entry) = self.entries.get_mut(start).filter(|entry| entry.gate == gate) else { return false };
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
    pub(crate) fn insert(&mut self, running: Running<A, P>, module: M, gate: Option<Gate<A>>, content: T, image: Option<Image>) -> Option<M> {
        let start = content.entry();
        let old = self.remove(start);
        self.bytes = self.bytes.saturating_add(content.wasm().len());
        self.entries.insert(start, Entry { module, content, watch: running.watch, gate, image, checked: None, used: false, called: false });
        old
    }

    /// 先頭が `start` のブロックを外し、その module を返す。
    ///
    /// # 契約
    /// - 拒む: 先頭が `start` のブロックを置いていなければ `None`
    /// - 後: 外したブロックの module @test(retranslating_many_times_keeps_the_held_code_within_the_limit)
    pub(crate) fn remove(&mut self, start: A) -> Option<M> {
        let entry = self.entries.remove(start)?;
        self.bytes = self.bytes.saturating_sub(entry.content.wasm().len());
        Some(entry.module)
    }

    /// 全てのブロックを外して返す (先頭の順)。頁の内容を持たないブロックは、module を `Err` で返す。
    ///
    /// # 契約
    /// - 後: 何も置いていず、置いていたブロック @test(another_memory_with_the_same_generations_is_translated_again) @test(programs_taking_turns_keep_their_translations)
    pub(crate) fn drain(&mut self) -> Vec<Result<Kept<A, M, T>, M>> {
        self.bytes = 0;
        self.entries.drain().map(|Entry { module, content, gate, image, .. }| match image {
            Some(image) => Ok(Kept { module, content, gate, image }),
            None => Err(module),
        }).collect()
    }

    /// 中身が `which` を満たすブロックの先頭。
    ///
    /// # 契約
    /// - 後: `which` が真を返す中身のブロックの先頭 @test(a_loop_of_exact_floats_stays_translated_until_the_first_rounding)
    pub(crate) fn starts<F: Fn(&T) -> bool>(&self, which: F) -> Vec<A> {
        let mut starts = Vec::new();
        for (start, entry) in self.entries.iter() {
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
    pub(crate) fn full(&self, held: usize, size: usize) -> bool {
        self.entries.len() >= self.limits.blocks || held.saturating_add(size) > self.limits.bytes
    }

    /// 実行器が `held` バイトを持っているとき、`size` バイトの module を足しても上限の 1/16 の余りが残らないか。
    /// 追い出すときはここまで追い出す: 追い出すたびにつなぎを全て外すので、上限ちょうどまでしか追い出さないと、
    /// 上限に届いた後は読み込むたびに全てをつなぎ直す。
    ///
    /// # 契約
    /// - 後: ブロックの数に上限の 1/16 を足すと上限に届くか、`held` に `size` と上限のバイト数の 1/8 を足すと上限を超えるか @test(a_full_cache_rarely_drops_the_links)
    pub(crate) fn crowded(&self, held: usize, size: usize) -> bool {
        self.entries.len().saturating_add(self.limits.blocks / 16) >= self.limits.blocks || held.saturating_add(size).saturating_add(self.limits.bytes / 16) > self.limits.bytes
    }

    /// `running` が真を返す先頭のブロックに、使った印を付ける。
    ///
    /// # 契約
    /// - 後: `linked` が真を返す先頭のブロックは使った印を持つ。他のブロックの印は変えない @test(a_full_cache_keeps_the_blocks_in_use)
    pub(crate) fn touch(&mut self, linked: impl Fn(A) -> bool) {
        self.entries.for_each(|start, entry| entry.used |= linked(start));
    }

    /// 時計の針の次から、使った印の無い最初のブロックを外し、module を返す (通り過ぎた使った印は消す)。針はそのブロックで止まる。
    /// 追い出す順は置いたブロックの番地と使った印だけで決まる (実行ごとに同じ)。
    ///
    /// # 契約
    /// - 拒む: 置き場が空なら `None`
    /// - 後: 針の次から番地の順に (最後の次は最初へ) 調べ、使った印のあるブロックは印を消して飛ばし、印の無い最初のブロックを置き場から外してその module。全てに印があれば一周で全ての印が消え、針の次の位置のブロック @test(a_full_cache_keeps_the_blocks_in_use)
    pub(crate) fn evict(&mut self) -> Option<M> {
        // 一周で全ての印を消すので、もう一つ調べれば印の無いブロックが必ず見つかる。
        for _ in 0..=self.entries.len() {
            let after = self.hand.map(Bound::Excluded).absent(Absent::Omitted, Bound::Unbounded);
            let start = self.entries.following(after)?;
            self.hand = Some(start);
            let entry = self.entries.get_mut(start)?;
            if !core::mem::replace(&mut entry.used, false) {
                return self.remove(start);
            }
        }
        None
    }
}
