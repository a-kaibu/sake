//! 触れた所だけに内容を置く、番地と別に持つ内容。どのプロセスの番地にも同じ内容を見せる (System V の共有メモリ)。

use std::ops::Range;

use kome::{AddrWidth, BackingId, BackingOffset, ExitCode, MapSource, ProcessId, Prot};
use sake_guestmem::region::Region;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::abort::{Abort, state};
use crate::space::{PAGE_BYTES, Space, Spaces, guest_range};

/// 一度に内容を置く幅 (内容の先頭から数える区切り)。
const PIECE: u64 = 64 * PAGE_BYTES;

/// 内容の一つ。
struct Object {
    /// ページの境まで広げた大きさ。
    size: u64,
    /// 置いた区切りの番号ごとの内容。
    pieces: BTreeMap<u64, BackingId>,
}

/// 全ての内容。区切りは、走らないプロセス `holder` が持つ。
#[derive(Default)]
pub struct Sparse {
    holder: Option<ProcessId>,
    objects: BTreeMap<u32, Object>,
}

impl Sparse {
    /// 内容 `object` の置いた量。
    fn resident(&self, object: u32) -> u64 {
        let held = |found: &Object| found.pieces.keys().fold(0_u64, |total, piece| total.saturating_add(piece_length(found.size, *piece)));
        self.objects.get(&object).map(held).absent(Absent::NotFound, 0)
    }
}

/// 番地 `base` に、内容 `object` の先頭を置いた対応づけの中の範囲。
#[derive(Clone, Debug)]
pub struct Window {
    /// 内容の番号。
    pub object: u32,
    /// 内容の先頭の番地。
    pub base: u64,
    /// 置いてよい番地。
    pub within: Range<u64>,
}

impl<R: Region> Spaces<R> {
    /// 全ての内容の置いた量の合計。
    #[must_use]
    pub fn sparse_total(&self) -> u64 {
        self.sparse.objects.keys().fold(0_u64, |total, object| total.saturating_add(self.sparse.resident(*object)))
    }

    /// 内容 `object` の区切りを手放す。内容が一つも無くなれば、持つプロセスも終わらせる。
    fn drop_sparse(&mut self, object: u32) -> Result<(), Abort> {
        let (Some(found), Some(holder)) = (self.sparse.objects.remove(&object), self.sparse.holder) else { return Ok(()) };
        for backing in found.pieces.values() {
            self.kernel.release_backing(holder, *backing)?;
        }
        if self.sparse.objects.is_empty() {
            self.end_holder(holder)?;
        }
        Ok(())
    }

    fn end_holder(&mut self, holder: ProcessId) -> Result<(), Abort> {
        self.kernel.exit_process(holder, ExitCode::new(0))?;
        self.drain(holder)?;
        self.sparse.holder = None;
        Ok(())
    }

    fn holder(&mut self) -> Result<ProcessId, Abort> {
        if let Some(holder) = self.sparse.holder {
            return Ok(holder);
        }
        let holder = self.create(AddrWidth::Bits32)?;
        self.sparse.holder = Some(holder);
        Ok(holder)
    }
}

/// 大きさ `size` の内容の、区切り `piece` の長さ。
fn piece_length(size: u64, piece: u64) -> u64 {
    size.saturating_sub(piece.saturating_mul(PIECE)).min(PIECE)
}

impl<R: Region> Space<'_, R> {
    /// 大きさ `size` (ページの倍数) の、番号 `object` の内容を始める。どこにも置かない。
    ///
    /// # 契約
    /// - 後: 全て 0 の内容 @test(sparse_contents_are_shared_between_spaces)
    pub fn open_sparse(&mut self, object: u32, size: u64) {
        self.all.sparse.objects.entry(object).or_insert_with(|| Object { size, pieces: BTreeMap::new() });
    }

    /// 内容 `object` を手放す。置いてある番地が残る間は、そこの内容は残る。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 番号は使っていない @test(sparse_contents_are_shared_between_spaces)
    pub fn close_sparse(&mut self, object: u32) -> Result<(), Abort> {
        self.all.drop_sparse(object)
    }

    /// 全ての内容の置いた量の合計。
    #[must_use]
    pub fn sparse_total(&self) -> u64 {
        self.all.sparse_total()
    }

    /// 内容 `object` の置いた量。
    #[must_use]
    pub fn sparse_resident(&self, object: u32) -> u64 {
        self.all.sparse.resident(object)
    }

    /// `window` の中の、番地 `page` を含む区切りを、権限 `prot` で置く。内容の外なら偽。
    ///
    /// # 契約
    /// - 前: `page` は `window.within` の中のページの境で、置いていない。`window.within` の中は、区切りごとに全て置いたか全て置いていない @caller
    /// - 拒む: kome の失敗と資源の上限なら `Abort`
    /// - 後: 真なら `page` に内容がある。同じ内容を置いた番地は、どのプロセスでも同じバイトを見せる @test(sparse_contents_are_shared_between_spaces)
    pub fn place_sparse(&mut self, Window { object, base, within }: &Window, page: u64, prot: Prot) -> Result<bool, Abort> {
        let offset = page.wrapping_sub(*base);
        let piece = offset.wrapping_div(PIECE);
        let Some(size) = self.all.sparse.objects.get(object).map(|found| found.size) else { return Ok(false) };
        if offset >= size {
            return Ok(false);
        }
        let start = base.saturating_add(piece.saturating_mul(PIECE));
        let range = start.max(within.start)..start.saturating_add(piece_length(size, piece)).min(within.end);
        let holder = self.all.holder()?;
        let found = self.all.sparse.objects.get(object).and_then(|found| found.pieces.get(&piece).copied());
        let backing = match found {
            Some(backing) => backing,
            None => self.all.piece(holder, *object, piece)?,
        };
        let source = MapSource::Backing { backing, offset: BackingOffset::new(range.start.wrapping_sub(start)) };
        self.all.kernel.retain_backing(self.process, backing)?;
        self.all.backings.map(&mut self.all.kernel, self.process, guest_range(&range)?, source, prot)?;
        self.all.kernel.release_backing(self.process, backing)?;
        Ok(true)
    }
}

impl<R: Region> Spaces<R> {
    /// 内容 `object` の区切り `piece` を作って、`holder` に持たせる。
    fn piece(&mut self, holder: ProcessId, object: u32, piece: u64) -> Result<BackingId, Abort> {
        let found = self.sparse.objects.get_mut(&object).ok_or(state("無い内容の区切り"))?;
        let length = piece_length(found.size, piece);
        let backing = self.kernel.create_backing(holder, length)?;
        self.backings.insert(&mut self.region, backing, length).map_err(|_| Abort::Limit(kome::Resource::HostMemory))?;
        found.pieces.insert(piece, backing);
        Ok(backing)
    }
}
