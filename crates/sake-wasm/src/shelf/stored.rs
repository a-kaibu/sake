//! 前の実行で保存したブロック ([`Stored`])。module はまだ読み込んでいない。入口へ入って命令が同じと分かったら、その組を
//! まとめて読み込み、置き場の外 ([`super::parked`]) へ移す。
//!
//! ここのブロックを呼ぶ道は置き場の外を通る一つだけなので、命令か境界が違うブロックは呼ばれない。

use sake_isa::{Address, Gate};
use sake_ordered::BTreeMap;

use super::Placed;
use crate::abi::Spans;
use crate::batch::Batch;
use super::parked::{Image, Kept};

/// 一度にまとめて読み込むブロックの数。保存した順 (番地の順) に組にするので、同じ組は近い番地のコード。
const CHUNK: usize = 64;

/// module を読み込んでいないブロック。
pub(crate) struct Record<A, T> {
    /// 統括ごとの中身。
    pub(crate) content: T,
    /// 翻訳したときの境界。
    pub(crate) gate: Option<Gate<A>>,
    /// 翻訳したときの頁の内容。
    pub(crate) image: Image,
}

/// 保存したブロックの組と、入口の番地ごとの組。
pub(crate) struct Stored<A, T> {
    /// 読み込んだ組は空。
    chunks: Vec<Vec<Record<A, T>>>,
    at: BTreeMap<A, Vec<usize>>,
}

impl<A: Address, T: Placed<A>> Stored<A, T> {
    /// # 契約
    /// - 後: 何も持たない @test(saved_blocks_are_not_translated_again)
    pub(crate) const fn new() -> Stored<A, T> {
        Stored { chunks: Vec::new(), at: BTreeMap::new() }
    }

    /// # 契約
    /// - 後: `records` を、一つの module にまとめられる頭ごとに順に組に分けて足す。ブロックの module の形でないものは足さない @test(saved_blocks_are_not_translated_again) @test(saved_narrow_blocks_keep_their_vector_and_float_state)
    pub(crate) fn add(&mut self, records: Vec<Record<A, T>>) {
        let mut heads: BTreeMap<Vec<u8>, Vec<Record<A, T>>> = BTreeMap::new();
        for record in records {
            let Some(head) = Batch::head(record.content.wasm()) else { continue };
            heads.entry(head).or_default().push(record);
        }
        for (_, alike) in heads {
            self.chunked(alike);
        }
    }

    fn chunked(&mut self, records: Vec<Record<A, T>>) {
        let mut records = records.into_iter().peekable();
        while records.peek().is_some() {
            let chunk: Vec<Record<A, T>> = records.by_ref().take(CHUNK).collect();
            for record in &chunk {
                self.at.entry(record.content.entry()).or_default().push(self.chunks.len());
            }
            self.chunks.push(chunk);
        }
    }

    /// 入口 `start`、境界 `gate` で、頁の内容が `read` と同じブロックを含む組を取り出す。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: その組を外して返す @test(saved_blocks_are_not_translated_again) @test(saved_blocks_of_other_code_are_not_run)
    pub(crate) fn take(&mut self, start: A, gate: Option<Gate<A>>, read: impl FnMut(Spans<A>) -> Option<Image>) -> Option<Vec<Record<A, T>>> {
        let at = self.holding(start, gate, read)?;
        Some(self.remove(at))
    }

    /// [`Stored::take`] の組の番号。
    fn holding(&self, start: A, gate: Option<Gate<A>>, mut read: impl FnMut(Spans<A>) -> Option<Image>) -> Option<usize> {
        for &index in self.at.get(&start)? {
            for record in self.chunks.get(index)? {
                if record.content.entry() == start && record.gate == gate && read(record.content.spans()).is_some_and(|image| image == record.image) {
                    return Some(index);
                }
            }
        }
        None
    }

    /// 組 `at` を外して返す。
    fn remove(&mut self, at: usize) -> Vec<Record<A, T>> {
        let Some(slot) = self.chunks.get_mut(at) else { return Vec::new() };
        let chunk = core::mem::take(slot);
        for record in &chunk {
            if let Some(indices) = self.at.get_mut(&record.content.entry())
                && let Ok(gone) = indices.binary_search(&at)
            {
                indices.remove(gone);
            }
        }
        chunk
    }

    /// # 契約
    /// - 後: `which` を満たすブロックを捨てる @test(a_loop_of_exact_floats_stays_translated_until_the_first_rounding)
    pub(crate) fn discard(&mut self, which: impl Fn(&T) -> bool) {
        for chunk in &mut self.chunks {
            chunk.retain(|record| !which(&record.content));
        }
    }

    /// まだ読み込んでいないブロック。
    pub(crate) fn records(&self) -> impl Iterator<Item = (&T, Option<Gate<A>>, &Image)> {
        self.chunks.iter().flatten().map(|record| (&record.content, record.gate, &record.image))
    }
}

/// 置き場の外へ移す形。
///
/// # 契約
/// - 後: `record` の中身と境界と頁の内容に、読み込んだ `module` を添える @test(saved_blocks_are_not_translated_again)
pub(crate) fn loaded<A, M, T>(record: Record<A, T>, module: M) -> Kept<A, M, T> {
    let Record { content, gate, image } = record;
    Kept { module, content, gate, image }
}
