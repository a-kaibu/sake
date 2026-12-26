//! 書き込み時の複製 (FILE_MAP_COPY の見え方) のページを、そのプロセスだけの実体へ写して差し替える。

use kome::{BackingId, BackingOffset, Contents, GuestRange, HostError, Kernel, LinearLayout, MapGen, PrivatizeError, ProcessId};
use sake_guestmem::region::Region;

use super::Backings;
use crate::guest::len64;

/// 内容を読めない・書けないときの理由 (kome へ返す番号。sake の外へは出ない)。
const UNPLACED: HostError = HostError::new(1);

/// 置き場の表と領域を通した、kome の差し替えの内容の読み書き。
struct Copier<'a, R: Region + ?Sized> {
    layout: &'a LinearLayout,
    region: &'a mut R,
}

impl<R: Region + ?Sized> Copier<'_, R> {
    /// `backing` の `offset` から `len` バイトの領域の位置。
    ///
    /// # 契約
    /// - 拒む: 置いていないか、実体の外にかかれば `None`
    /// - 後: 領域の中の位置 @test(sake::guests filemap::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
    fn position(&self, backing: BackingId, offset: BackingOffset, len: usize) -> Option<u64> {
        let (start, size) = self.layout.locate(backing)?;
        offset.get().checked_add(len64(len)).filter(|end| *end <= size)?;
        start.get().checked_add(offset.get())
    }
}

impl<R: Region + ?Sized> Contents for Copier<'_, R> {
    /// # 契約
    /// - 拒む: 置いていない実体か、領域の外なら `UNPLACED`
    /// - 後: 実体の内容を `out` へ写した @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: out
    /// - 失敗: 変えうる out — 読む途中で止まる
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
    #[flux_rs::spec(fn(&Self, BackingId, BackingOffset, &mut [u8]) -> Result<(), HostError>)]
    fn read(&self, backing: BackingId, offset: BackingOffset, out: &mut [u8]) -> Result<(), HostError> {
        let at = self.position(backing, offset, out.len()).ok_or(UNPLACED)?;
        if self.region.read(at, out) { Ok(()) } else { Err(UNPLACED) }
    }

    /// # 契約
    /// - 拒む: 置いていない実体か、領域の外なら `UNPLACED`
    /// - 後: `data` を実体へ書いた @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: self.region
    /// - 失敗: 変えうる self.region — 書く途中で止まる
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
    #[flux_rs::spec(fn(&mut Self, BackingId, BackingOffset, &[u8]) -> Result<(), HostError>)]
    fn write(&mut self, backing: BackingId, offset: BackingOffset, data: &[u8]) -> Result<(), HostError> {
        let at = self.position(backing, offset, data.len()).ok_or(UNPLACED)?;
        if self.region.write(at, data) { Ok(()) } else { Err(UNPLACED) }
    }
}

impl Backings {
    /// `process` の書き込み時の複製の範囲 `range` を、置いてある新しい実体 `backing` の先頭へ写して差し替え、
    /// 速い経路の表へ知らせる (kome の [`kome::privatize_observed`])。
    ///
    /// # 契約
    /// - 前: `backing` は `range` と同じ長さで、[`Backings::insert`] で置いた、まだ誰も見せていない実体 @caller
    /// - 拒む: kome が差し替えを拒むか、内容を読み書きできなければその理由 (差し替えない)
    /// - 後: `backing` に範囲が見せていた内容があり、範囲は `backing` を書ける権限で見せる。写した内容を書き込みとして数えた @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: kernel, self.tlbs, self.watch_epoch, self.writes, self.writes_changed
    /// - 失敗: 変えうる kernel — kome が差し替えを拒むか、新しい実体へ内容を途中まで写して止まる (範囲は元の実体を見せたまま) @test(sake::guests filemap::the_default_host_matches_windows)
    pub fn privatize<R: Region + ?Sized>(&mut self, kernel: &mut Kernel, region: &mut R, process: ProcessId, range: GuestRange, backing: BackingId) -> Result<MapGen, PrivatizeError> {
        let mut copier = Copier { layout: &self.layout, region };
        let generation = kome::privatize_observed(kernel, &mut copier, &mut self.tlbs, process, range, backing, BackingOffset::new(0))?;
        let len = range.last().get().wrapping_sub(range.start().get()).saturating_add(1);
        self.wrote(backing, 0, len);
        Ok(generation)
    }
}

/// 関数のアクセスが書いた一つの区間と、書く前の内容。
#[derive(Debug)]
pub(super) struct Undo {
    backing: BackingId,
    offset: u64,
    before: Vec<u8>,
}

impl Backings {
    /// `process` を書き込み時の複製の権限 `prot` で見せるなら覚える (以後、関数のアクセスは書く前の内容を記録する)。
    ///
    /// # 契約
    /// - 後: `prot` が書き込み時の複製なら `process` を覚えた @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: self.copying
    pub(super) fn note_copying(&mut self, process: ProcessId, prot: kome::Prot) {
        if prot.is_copy_on_write() {
            self.copying.insert(process);
        }
    }
}

impl super::Memory<'_> {
    /// 記録するなら、`backing` の `offset` から `len` バイトの書く前の内容を覚える。
    ///
    /// # 契約
    /// - 拒む: 記録するのに内容を読めなければ偽 (書かない)
    /// - 後: 記録しないか、書く前の内容を覚えて真 @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: self.journal
    ///
    /// 篩型で絞らない: 位置と大きさはどの値でも (実体の中の区間を辿るだけ)
    #[flux_rs::spec(fn(&mut Self, BackingId, u64, usize) -> bool)]
    pub(super) fn keep_before(&mut self, backing: BackingId, offset: u64, len: usize) -> bool {
        let Some(journal) = &mut self.journal else { return true };
        let mut before = vec![0u8; len];
        if !self.backings.read(&*self.region, backing, offset, &mut before) {
            return false;
        }
        journal.push(Undo { backing, offset, before });
        true
    }

    /// 記録した書き込みを新しい順に書く前の内容へ戻す (書き込み時の複製のページを写して、同じアクセスをやり直す前)。
    ///
    /// # 契約
    /// - 拒む: 戻す内容を書けなければ偽
    /// - 後: 記録した区間の内容は、このアクセスの前と同じ。記録を空にした @test(sake::guests filemap::the_default_host_matches_windows) @test(a_copy_on_write_view_takes_every_write_once_and_keeps_the_original)
    /// - 変える: self.backings, self.journal, self.region
    /// - 失敗: 変えうる self.backings, self.journal, self.region — 戻す途中で止まる @test(sake::guests filemap::the_default_host_matches_windows)
    pub fn roll_back(&mut self) -> bool {
        let Some(journal) = &mut self.journal else { return true };
        let undo = core::mem::take(journal);
        undo.iter().rev().all(|Undo { backing, offset, before }| self.backings.write(&mut *self.region, *backing, *offset, before))
    }
}
