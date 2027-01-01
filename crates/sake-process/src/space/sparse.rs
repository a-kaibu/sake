//! 触れた所だけに内容を置く、番地と別に持つ内容。どのプロセスの番地にも同じ内容を見せる (System V の共有メモリと、
//! 利用者とカーネルが分け合う輪と、ファイルを映す所)。番地を通さずに読み書きもできる。

use std::num::TryFromIntError;
use std::ops::Range;

use kome::{AddrWidth, BackingId, BackingOffset, ExitCode, MapSource, ProcessId, Prot};
use sake_guestmem::region::Region;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::abort::{Abort, state};
use crate::space::{PAGE_BYTES, Space, Spaces, guest_range};

/// 一度に内容を置く幅 (内容の先頭から数える区切り)。
const PIECE: u64 = 64 * PAGE_BYTES;

/// 内容の名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Object {
    /// 共有メモリの組の番号。
    Segment(u32),
    /// 分け合う輪の番号と、その部分。
    Queue {
        /// 輪の番号。
        number: u64,
        /// 輪の中の部分。
        part: u8,
    },
    /// ファイルの内容の番号。
    File(u32),
}

/// 内容の一つ。
struct Held {
    /// ページの境まで広げた大きさ。
    size: u64,
    /// 置いた区切りの番号ごとの内容。
    pieces: BTreeMap<u64, BackingId>,
}

/// 全ての内容。区切りは、走らないプロセス `holder` が持つ。
#[derive(Default)]
pub struct Sparse {
    holder: Option<ProcessId>,
    objects: BTreeMap<Object, Held>,
}

impl Sparse {
    /// 内容 `object` の置いた量。
    fn resident(&self, object: Object) -> u64 {
        let held = |found: &Held| found.pieces.keys().fold(0_u64, |total, piece| total.saturating_add(piece_length(found.size, *piece)));
        self.objects.get(&object).map(held).absent(Absent::NotFound, 0)
    }
}

/// 番地 `base` に、内容 `object` の先頭を置いた対応づけの中の範囲。
#[derive(Clone, Debug)]
pub struct Window {
    /// 内容の番号。
    pub object: Object,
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

    /// プロセスを通さずに、内容 `object` を手放す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 番号は使っていない @test(sparse_contents_are_read_and_written_without_addresses)
    pub fn discard_sparse(&mut self, object: Object) -> Result<(), Abort> {
        self.drop_sparse(object)
    }

    /// 共有メモリの組の置いた量の合計。
    #[must_use]
    pub fn segment_total(&self) -> u64 {
        let mut total = 0_u64;
        for object in self.sparse.objects.keys() {
            match object {
                Object::Segment(_) => total = total.saturating_add(self.sparse.resident(*object)),
                Object::Queue { .. } | Object::File(_) => {}
            }
        }
        total
    }

    /// 内容 `object` の区切りを手放す。内容が一つも無くなれば、持つプロセスも終わらせる。
    fn drop_sparse(&mut self, object: Object) -> Result<(), Abort> {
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
    pub fn open_sparse(&mut self, object: Object, size: u64) {
        self.all.sparse.objects.entry(object).or_insert_with(|| Held { size, pieces: BTreeMap::new() });
    }

    /// 内容 `object` を手放す。置いてある番地が残る間は、そこの内容は残る。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 番号は使っていない @test(sparse_contents_are_shared_between_spaces)
    pub fn close_sparse(&mut self, object: Object) -> Result<(), Abort> {
        self.all.drop_sparse(object)
    }

    /// 全ての内容の置いた量の合計。
    #[must_use]
    pub fn sparse_total(&self) -> u64 {
        self.all.sparse_total()
    }

    /// 共有メモリの組の置いた量の合計。
    #[must_use]
    pub fn segment_total(&self) -> u64 {
        self.all.segment_total()
    }

    /// 内容 `object` の置いた量。
    #[must_use]
    pub fn sparse_resident(&self, object: Object) -> u64 {
        self.all.sparse.resident(object)
    }

    /// `window` の中の、番地 `page` を含む区切りを、権限 `prot` で置く。内容の外なら偽。
    ///
    /// # 契約
    /// - 前: `page` は `window.within` の中のページの境で、置いていない。`window.within` の中は、区切りごとに全て置いたか全て置いていない @caller
    /// - 拒む: kome の失敗と資源の上限なら `Abort`
    /// - 後: 真なら `page` に内容がある。同じ内容を置いた番地は、どのプロセスでも同じバイトを見せる @test(sparse_contents_are_shared_between_spaces)
    pub fn place_sparse(&mut self, Window { object, base, within }: &Window, page: u64, prot: Prot) -> Result<bool, Abort> {
        let (object, offset) = (*object, page.wrapping_sub(*base));
        let piece = offset.wrapping_div(PIECE);
        let Some(size) = self.all.sparse.objects.get(&object).map(|found| found.size) else { return Ok(false) };
        if offset >= size {
            return Ok(false);
        }
        let start = base.saturating_add(piece.saturating_mul(PIECE));
        let range = start.max(within.start)..start.saturating_add(piece_length(size, piece)).min(within.end);
        let backing = self.all.backing_of(object, piece)?;
        let source = MapSource::Backing { backing, offset: BackingOffset::new(range.start.wrapping_sub(start)) };
        self.all.kernel.retain_backing(self.process, backing)?;
        self.all.backings.map(&mut self.all.kernel, self.process, guest_range(&range)?, source, prot)?;
        self.all.kernel.release_backing(self.process, backing)?;
        Ok(true)
    }
}

impl<R: Region> Spaces<R> {
    /// 内容 `object` の `at` から `out` の長さを、番地を通さずに読む。置いていない所は 0。
    ///
    /// # 契約
    /// - 拒む: 内容の外へ出れば何も読まない @test(sparse_contents_are_read_and_written_without_addresses)
    /// - 後: `out` は今の内容 @test(sparse_contents_are_read_and_written_without_addresses)
    pub fn read_sparse(&self, object: Object, at: u64, out: &mut [u8]) -> Result<(), Abort> {
        let found = self.sparse.objects.get(&object).filter(|found| within(found.size, at, out.len())).ok_or(state("分け合う内容の外を読む"))?;
        for (piece, start, range) in spans(at, out.len()) {
            let Some(part) = out.get_mut(range) else { return Err(state("分け合う内容の外を読む")) };
            match found.pieces.get(&piece) {
                Some(backing) if !self.backings.read(&self.region, *backing, start, part) => return Err(state("分け合う内容の外を読む")),
                Some(_) => {}
                None => part.fill(0),
            }
        }
        Ok(())
    }

    /// 内容 `object` の `at` へ `data` を、番地と権限を通さずに書く。
    ///
    /// # 契約
    /// - 拒む: 内容の外へ出れば何も書かない @test(sparse_contents_are_read_and_written_without_addresses)
    /// - 後: 置いてあるどの番地からも `data` が見える @test(sparse_contents_are_read_and_written_without_addresses)
    pub fn write_sparse(&mut self, object: Object, at: u64, data: &[u8]) -> Result<(), Abort> {
        if !self.sparse.objects.get(&object).is_some_and(|found| within(found.size, at, data.len())) {
            return Err(state("分け合う内容の外へ書く"));
        }
        for (piece, start, range) in spans(at, data.len()) {
            let part = data.get(range).ok_or(state("分け合う内容の外へ書く"))?;
            // (作っていない区切りは 0 なので、0 を書くためには作らない)
            if part.iter().all(|byte| *byte == 0) && !self.sparse.objects.get(&object).is_some_and(|found| found.pieces.contains_key(&piece)) {
                continue;
            }
            let backing = self.backing_of(object, piece)?;
            if !self.backings.write(&mut self.region, backing, start, part) {
                return Err(state("分け合う内容の外へ書く"));
            }
        }
        Ok(())
    }
}

impl<R: Region> Space<'_, R> {
    /// [`Spaces::read_sparse`] と同じ。
    pub fn read_sparse(&self, object: Object, at: u64, out: &mut [u8]) -> Result<(), Abort> {
        self.all.read_sparse(object, at, out)
    }

    /// [`Spaces::write_sparse`] と同じ。
    pub fn write_sparse(&mut self, object: Object, at: u64, data: &[u8]) -> Result<(), Abort> {
        self.all.write_sparse(object, at, data)
    }

    /// このプロセスの入っている、全てのアドレス空間。
    pub const fn all(&mut self) -> &mut Spaces<R> {
        self.all
    }
}

/// `at` から `len` バイトが大きさ `size` の内容に収まるか。
fn within(size: u64, at: u64, len: usize) -> bool {
    at.checked_add(sake_num::len64(len)).is_some_and(|end| end <= size)
}

/// `at` からの `len` バイトを、区切りごとの番号と区切りの中の位置と呼ぶ側の範囲に分ける。
fn spans(at: u64, len: usize) -> Vec<(u64, u64, Range<usize>)> {
    let mut spans = Vec::new();
    let mut done = 0_usize;
    while done < len {
        let from = at.saturating_add(sake_num::len64(done));
        let start = from.wrapping_rem(PIECE);
        let rest = len.saturating_sub(done);
        let take = match usize::try_from(PIECE.saturating_sub(start)) {
            Ok(room) => room.min(rest),
            Err(TryFromIntError { .. }) => rest,
        };
        spans.push((from.wrapping_div(PIECE), start, done..done.saturating_add(take)));
        done = done.saturating_add(take);
    }
    spans
}

impl<R: Region> Spaces<R> {
    /// 内容 `object` の区切り `piece`。無ければ作る。
    fn backing_of(&mut self, object: Object, piece: u64) -> Result<BackingId, Abort> {
        if let Some(backing) = self.sparse.objects.get(&object).and_then(|found| found.pieces.get(&piece).copied()) {
            return Ok(backing);
        }
        let holder = self.holder()?;
        self.piece(holder, object, piece)
    }

    /// 内容 `object` の区切り `piece` を作って、`holder` に持たせる。
    fn piece(&mut self, holder: ProcessId, object: Object, piece: u64) -> Result<BackingId, Abort> {
        let found = self.sparse.objects.get_mut(&object).ok_or(state("無い内容の区切り"))?;
        let length = piece_length(found.size, piece);
        let backing = self.kernel.create_backing(holder, length)?;
        self.backings.insert(&mut self.region, backing, length).map_err(|_| Abort::Limit(kome::Resource::HostMemory))?;
        found.pieces.insert(piece, backing);
        Ok(backing)
    }
}
