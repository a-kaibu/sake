//! 置き場の外のブロックと比べる、頁の内容。同じ内容は一つを分け合い、いまのメモリの頁は、世代が変わるまで読み直さない
//! (一つの頁には数十のブロックがあり、ブロックを戻すたびに読むと、頁を読んで比べる時間が訳し直しに近づく)。

use std::sync::Arc;

use sake_guestmem::PageOf;
use sake_guestmem::backing::{Backing, Generation};
use sake_isa::Address;
use sake_ordered::BTreeMap;
use smallvec::SmallVec;

use crate::abi::{Span, Spans};

/// 一頁のバイト数。
pub(crate) const PAGE_LEN: usize = 1 << sake_guestmem::PAGE_BITS;

/// ブロックが占める頁の内容。ほとんどのブロックは二頁までに収まるので、その分は自分で持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Image(SmallVec<[Arc<[u8]>; 2]>);

impl Image {
    /// 占める頁の内容 (番地の順)。
    pub(crate) fn pages(&self) -> &[Arc<[u8]>] {
        &self.0
    }

    /// # 契約
    /// - 後: 占める頁の内容が `pages` の順の内容 @test(saved_blocks_are_not_translated_again)
    pub(crate) fn of(pages: impl IntoIterator<Item = Arc<[u8]>>) -> Image {
        Image(pages.into_iter().collect())
    }
}

/// 読んだ頁の内容。
pub(crate) struct Pages<P> {
    /// 分け合う内容。
    shared: BTreeMap<Arc<[u8]>, ()>,
    /// いまのメモリで読んだ頁と、読んだときの世代。
    seen: BTreeMap<P, (Generation, Arc<[u8]>)>,
}

impl<P: Ord + Copy> Pages<P> {
    /// # 契約
    /// - 後: 何も読んでいない @test(a_block_returns_only_to_memory_with_the_same_pages)
    pub(crate) const fn new() -> Pages<P> {
        Pages { shared: BTreeMap::new(), seen: BTreeMap::new() }
    }

    /// `spans` の全ての範囲が占める頁を、範囲の順に命令として読んだ内容。
    ///
    /// # 契約
    /// - 拒む: 占める頁のどれかを命令として読めなければ `None`
    /// - 後: 各範囲の [`Pages::read`] を範囲の順に並べた内容 @test(a_block_returns_only_to_memory_with_the_same_pages)
    pub(crate) fn read_all<A: Address, B: Backing<A, P>>(&mut self, bus: &mut B, spans: Spans<A>) -> Option<Image>
    where
        P: PageOf<A>,
    {
        let mut image = SmallVec::new();
        for span in spans.iter() {
            image.extend(self.read(bus, span)?.0);
        }
        Some(Image(image))
    }

    /// `span` の命令が占める頁を、命令として読んだ内容。
    ///
    /// # 契約
    /// - 拒む: 占める頁のどれかを命令として読めなければ `None`
    /// - 後: `span` が触れる頁の全体の内容を、番地の順に @test(a_block_returns_only_to_memory_with_the_same_pages) @test(a_page_rewritten_after_it_was_read_is_read_again)
    pub(crate) fn read<A: Address, B: Backing<A, P>>(&mut self, bus: &mut B, span: Span<A>) -> Option<Image>
    where
        P: PageOf<A>,
    {
        let size = u64::from(sake_guestmem::PAGE);
        let offset = span.start.since(A::default()).checked_rem(size)?;
        // 頁の先頭は、番地の型の端で回して offset だけ前。
        let first = span.start.plus(0u64.wrapping_sub(offset));
        let count = offset.saturating_add(u64::from(span.bytes.saturating_sub(1))).checked_div(size)?.saturating_add(1);
        let mut image = SmallVec::new();
        for index in 0..count {
            let at = first.plus(index.saturating_mul(size));
            let page = P::holding(at);
            let generation = bus.generation(page);
            let content = match self.seen.get(&page) {
                Some((known, content)) if *known == generation => Arc::clone(content),
                Some(_) | None => {
                    let mut bytes = [0u8; PAGE_LEN];
                    bus.fetch(at, &mut bytes).ok()?;
                    let content = self.share(&bytes);
                    self.seen.insert(page, (generation, Arc::clone(&content)));
                    content
                }
            };
            image.push(content);
        }
        Some(Image(image))
    }

    /// 内容が `page` の、分け合う一つ。
    fn share(&mut self, page: &[u8]) -> Arc<[u8]> {
        if let Some((shared, ())) = self.shared.get_key_value(page) {
            return Arc::clone(shared);
        }
        let shared: Arc<[u8]> = Arc::from(page);
        self.shared.insert(Arc::clone(&shared), ());
        shared
    }

    /// いまのメモリで読んだ頁を忘れ、どのブロックも使っていない内容を捨てる (メモリが替わるとき)。
    ///
    /// # 契約
    /// - 後: 読んだ頁は覚えていない。ここだけが持つ内容は残さない @test(a_block_returns_only_to_memory_with_the_same_pages)
    pub(crate) fn prune(&mut self) {
        self.seen = BTreeMap::new();
        for (page, ()) in core::mem::take(&mut self.shared) {
            if Arc::strong_count(&page) > 1 {
                self.shared.insert(page, ());
            }
        }
    }
}
