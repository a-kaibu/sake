//! 別のメモリに切り替わっても捨てずに置くブロック。プロセスを起こすたびに同じ実行ファイルと共有ライブラリの命令を
//! 訳し直さないよう、入口の番地と、見張る頁の内容が同じブロックは、読み込んだ module のまま置き場へ戻す。
//!
//! 比べるのは命令が占めるバイトだけでなく、見張る頁の全体: 置き場はブロックが古くなったかを頁の世代で決めるので、
//! 戻すときも同じ広さが同じでなければ戻さない。

use std::sync::Arc;

use sake_isa::{Address, Bus, Gate};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::abi::Span;
use super::Placed;

/// 一つの入口に置くブロックの数の上限 (同じ番地に違う命令を置くプログラム: シェルと、そこから起こすコマンド)。
pub(crate) const VARIANTS: usize = 4;

/// ブロックが占める頁の内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image(Vec<Arc<[u8]>>);

/// 読んだ頁の内容。同じ内容は一つを分け合う。
pub(crate) struct Pages(BTreeMap<Arc<[u8]>, ()>);

impl Pages {
    /// # 契約
    /// - 後: 何も読んでいない @test(a_block_returns_only_to_memory_with_the_same_pages)
    pub(crate) const fn new() -> Pages {
        Pages(BTreeMap::new())
    }

    /// `span` の命令が占める頁を、命令として読んだ内容。
    ///
    /// # 契約
    /// - 拒む: 占める頁のどれかを命令として読めなければ `None`
    /// - 後: `span` が触れる頁の全体の内容を、番地の順に @test(a_block_returns_only_to_memory_with_the_same_pages)
    pub(crate) fn read<A: Address, B: Bus<A>>(&mut self, bus: &mut B, span: Span<A>) -> Option<Image> {
        let size = u64::from(sake_guestmem::PAGE);
        let offset = span.start.since(A::default()).checked_rem(size)?;
        // 頁の先頭は、番地の型の端で回して offset だけ前。
        let first = span.start.plus(0u64.wrapping_sub(offset));
        let count = offset.saturating_add(u64::from(span.bytes.saturating_sub(1))).checked_div(size)?.saturating_add(1);
        let mut image = Vec::new();
        let mut page = vec![0u8; usize::try_from(size).ok()?];
        for index in 0..count {
            bus.fetch(first.plus(index.saturating_mul(size)), &mut page).ok()?;
            image.push(self.share(&page));
        }
        Some(Image(image))
    }

    /// 内容が `page` の、分け合う一つ。
    fn share(&mut self, page: &[u8]) -> Arc<[u8]> {
        if let Some((shared, ())) = self.0.get_key_value(page) {
            return Arc::clone(shared);
        }
        let shared: Arc<[u8]> = Arc::from(page);
        self.0.insert(Arc::clone(&shared), ());
        shared
    }

    /// どのブロックも使っていない内容を捨てる。
    ///
    /// # 契約
    /// - 後: ここだけが持つ内容は残さない @test(a_block_returns_only_to_memory_with_the_same_pages)
    pub(crate) fn prune(&mut self) {
        for (page, ()) in core::mem::take(&mut self.0) {
            if Arc::strong_count(&page) > 1 {
                self.0.insert(page, ());
            }
        }
    }
}

/// 置き場から外したが、module を実行器に返していないブロック。
pub(crate) struct Kept<A, M, T> {
    /// 実行器が読み込んだ module。
    pub(crate) module: M,
    /// 統括ごとの中身。
    pub(crate) content: T,
    /// 翻訳したときの境界。
    pub(crate) gate: Option<Gate<A>>,
    /// 翻訳したときの頁の内容。
    pub(crate) image: Image,
}

/// 入口の番地ごとの、置き場の外のブロック。module を実行器へ返すのは呼ぶ側 (外したものは返り値で渡す)。
pub(crate) struct Parked<A, M, T> {
    at: BTreeMap<A, Vec<Kept<A, M, T>>>,
    len: usize,
}

impl<A: Address, M, T: Placed<A>> Parked<A, M, T> {
    /// # 契約
    /// - 後: 何も置いていない @test(a_block_returns_only_to_memory_with_the_same_pages)
    pub(crate) const fn new() -> Parked<A, M, T> {
        Parked { at: BTreeMap::new(), len: 0 }
    }

    /// 置いているブロックの数。
    pub(crate) const fn len(&self) -> usize {
        self.len
    }

    /// 入口 `start` のブロックを置く。同じ境界と頁の内容のものか、[`VARIANTS`] を超える一番古いものは外して module を返す。
    ///
    /// # 契約
    /// - 後: `kept` を置く。外したものは一つまでで、その module @test(programs_taking_turns_keep_their_translations) @test(an_address_keeps_only_a_few_programs)
    pub(crate) fn push(&mut self, start: A, kept: Kept<A, M, T>) -> Option<M> {
        let mut here = self.at.remove(&start).absent(Absent::Unset, Vec::new());
        let same = here.iter().position(|old| old.gate == kept.gate && old.image == kept.image && old.content.assumed() == kept.content.assumed());
        let out = same.or_else(|| (here.len() >= VARIANTS).then_some(0)).map(|at| here.remove(at).module);
        here.push(kept);
        self.at.insert(start, here);
        if out.is_none() {
            self.len = self.len.saturating_add(1);
        }
        out
    }

    /// 入口 `start` の、境界が `gate`、当てにした状態が `assumed` で、頁の内容が `read` と同じブロックを取り出す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 境界と当てにした状態が同じで、占める所を `read` した内容が翻訳したときと同じブロックを外して返す @test(a_block_returns_only_to_memory_with_the_same_pages) @test(programs_taking_turns_keep_their_translations)
    pub(crate) fn take(&mut self, start: A, gate: Option<Gate<A>>, assumed: T::Assumed, mut read: impl FnMut(Span<A>) -> Option<Image>) -> Option<Kept<A, M, T>> {
        let here = self.at.get_mut(&start)?;
        let mut found = None;
        for (index, kept) in here.iter().enumerate() {
            if kept.gate == gate && kept.content.assumed() == assumed && read(kept.content.span()).is_some_and(|image| image == kept.image) {
                found = Some(index);
                break;
            }
        }
        let kept = here.remove(found?);
        if here.is_empty() {
            self.at.remove(&start);
        }
        self.len = self.len.saturating_sub(1);
        Some(kept)
    }

    /// 番地が一番小さい入口の、一番古いブロックを外して module を返す。
    ///
    /// # 契約
    /// - 拒む: 何も置いていなければ `None`
    /// - 後: 一つを外してその module @test(parked_blocks_give_way_when_the_cache_is_full)
    pub(crate) fn pop(&mut self) -> Option<M> {
        let (start, mut here) = self.at.pop_first()?;
        if here.is_empty() {
            return None;
        }
        let out = here.remove(0).module;
        if !here.is_empty() {
            self.at.insert(start, here);
        }
        self.len = self.len.saturating_sub(1);
        Some(out)
    }
}
