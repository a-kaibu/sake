//! 実体の内容の保存 ([`SavedBackings`])。
//!
//! 書くのは、ゲストから見えるものと、その最大の量だけである。領域の中の位置、速い経路の表、翻訳したコードの頁、書き込みの数、見張りは、
//! 動かすホストと実行器ごとに作り直す。

use sake_ordered::{BTreeMap, BTreeSet};

use kome::{BackingId, Kernel, ProcessId};
use sake_guestmem::PAGE;
use sake_guestmem::region::Region;
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_save::Save;

use super::{Backings, Content, OutOfHostMemory};
use crate::copies::Copies;
use crate::guest::len64;

/// 全ての実体の内容。[`kome::Kernel::save`] が書いた状態と組で使う。
#[derive(Save, Clone, Debug, PartialEq, Eq)]
pub struct SavedBackings {
    /// 置いてある実体の内容。
    #[save(1)]
    placed: BTreeMap<BackingId, Bytes>,
    /// 内容を置けず、kome の回収を待っている実体。
    #[save(2)]
    unplaced: BTreeSet<BackingId>,
    /// イメージの、書くまでの写しのページ。
    #[save(3)]
    copies: Copies,
    /// 書き込み時の複製の権限で見せたことのあるプロセス。
    #[save(4)]
    copying: BTreeSet<ProcessId>,
    /// 同時に置いていたバイト数の最大。
    #[save(5)]
    peak: u64,
}

/// 一つの実体の内容。
#[derive(Save, Clone, Debug, PartialEq, Eq)]
struct Bytes {
    #[save(1)]
    len: u64,
    /// 0 でないバイトのある頁の、番号と内容 (最後の頁は実体の終わりまで)。
    #[save(2)]
    pages: BTreeMap<u64, Vec<u8>>,
}

/// 保存から戻せなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreError {
    /// kome の状態と組になっていない (内容の無い実体か、長さの違う実体がある)。
    Mismatch,
    /// kome がコードの頁の集まりを発行できない。
    Kernel(kome::Error),
    /// 内容を置くホストのメモリが足りない。
    Memory(OutOfHostMemory),
}

impl Backings {
    /// 全ての実体の内容を `region` から写す。置いてある実体を `region` が読めなければ `None` (`region` が違う)。
    ///
    /// # 契約
    /// - 前: `region` はこの表の実体を置いた領域 @caller
    /// - 後: ゲストから見える内容の写し @test(saved_contents_come_back_in_a_new_region)
    #[must_use]
    pub fn saved<R: Region + ?Sized>(&self, region: &R) -> Option<SavedBackings> {
        let mut placed = BTreeMap::new();
        let mut unplaced = BTreeSet::new();
        for (backing, content) in &self.ledger {
            match content {
                Content::Placed => {
                    placed.insert(*backing, self.bytes(region, *backing)?);
                }
                Content::Unplaced => {
                    unplaced.insert(*backing);
                }
            }
        }
        Some(SavedBackings { placed, unplaced, copies: self.copies.clone(), copying: self.copying.clone(), peak: self.peak })
    }

    /// `backing` の内容。
    fn bytes<R: Region + ?Sized>(&self, region: &R, backing: BackingId) -> Option<Bytes> {
        let (_, len) = self.layout.locate(backing)?;
        let mut pages = BTreeMap::new();
        for (page, at) in (0..len).step_by(usize::clamped(PAGE)).enumerate() {
            let mut bytes = vec![0; usize::clamped(len.saturating_sub(at).min(u64::from(PAGE)))];
            if !self.read(region, backing, at, &mut bytes) {
                return None;
            }
            if bytes.iter().any(|byte| *byte != 0) {
                pages.insert(len64(page), bytes);
            }
        }
        Some(Bytes { len, pages })
    }

    /// `saved` の内容を、新しい領域 `region` の先頭から `capacity` バイトまでに置く。
    ///
    /// # Errors
    ///
    /// `kernel` と組になっていない、またはホストのメモリが足りない ([`RestoreError`])。
    ///
    /// # 契約
    /// - 前: `region` には何も置いたことが無い @caller
    /// - 拒む: `kernel` の実体の内容が無いか、長さが違うか、長さの外の頁があれば `Mismatch` @test(contents_are_refused_without_their_kernel) @test(a_page_outside_its_backing_is_refused)
    /// - 後: 写したときと同じ内容。速い経路の表と翻訳したコードの頁と書き込みの数は空 @test(saved_contents_come_back_in_a_new_region)
    /// - 変える: kernel, region
    /// - 失敗: 変えうる kernel, region — `kernel` はコードの頁の集まりを発行した数だけが変わる
    pub fn restored<R: Region + ?Sized>(kernel: &mut Kernel, region: &mut R, capacity: u64, saved: SavedBackings) -> Result<Backings, RestoreError> {
        let SavedBackings { placed, unplaced, copies, copying, peak } = saved;
        // kome が回収の知らせをまだ配っていない実体は、kome には無く、内容だけがある。
        let agrees = kernel.backings().all(|(backing, len)| placed.get(&backing).map(|bytes| bytes.len == len).absent_with(Absent::NotFound, || unplaced.contains(&backing)));
        if !agrees {
            return Err(RestoreError::Mismatch);
        }
        let mut backings = Backings::new(kernel, capacity).map_err(RestoreError::Kernel)?;
        for (backing, Bytes { len, pages }) in placed {
            backings.insert(region, backing, len).map_err(RestoreError::Memory)?;
            for (page, bytes) in pages {
                let at = page.checked_mul(u64::from(PAGE)).and_then(|offset| backings.position(backing, offset, bytes.len()));
                if !at.is_some_and(|at| region.write(at, &bytes)) {
                    return Err(RestoreError::Mismatch);
                }
            }
        }
        backings.ledger.extend(unplaced.into_iter().map(|backing| (backing, Content::Unplaced)));
        backings.copies = copies;
        backings.copying = copying;
        backings.peak = backings.peak.max(peak);
        Ok(backings)
    }
}

#[cfg(test)]
mod tests;
