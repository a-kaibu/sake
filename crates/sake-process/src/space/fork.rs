//! プロセスを写す (fork)。子は親と同じ番地に同じ権限の範囲を持つ。内容は写しになり、分け合うと言われた範囲だけは、同じ内容を親子で見せる。

use kome::{AddrWidth, BackingId, BackingOffset, GuestAddr, GuestRange, MapSource, ProcessId, Prot};
use sake_guestmem::region::Region;

use crate::abort::{Abort, state};
use crate::space::{PAGE_BYTES, Spaces};

/// 一度に写すバイト数。
const CHUNK: u64 = PAGE_BYTES;

impl<R: Region> Spaces<R> {
    /// `parent` を写した、番地の幅が `width` のプロセスを作る。`shared` が真と言う先頭の範囲は、内容を写さずに分け合う。
    ///
    /// # 契約
    /// - 前: `width` は `parent` の番地の幅 @caller
    /// - 拒む: kome の失敗と資源の上限なら `Abort`
    /// - 後: 子の範囲・権限・内容は親と同じ。この後の書き込みは、分け合う範囲でだけ互いに見える @test(a_forked_space_follows_two_models)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで写した子を残して止まる (実行は終わる) @test(a_fork_out_of_resources_stops)
    pub fn fork<F: Fn(u64) -> bool>(&mut self, parent: ProcessId, width: AddrWidth, shared: F) -> Result<ProcessId, Abort> {
        self.drain(parent)?;
        let child = self.create(width)?;
        let mut from = GuestAddr::new(0);
        while let Some(mapping) = self.kernel.next_mapping(parent, from)? {
            let range = mapping.range();
            match mapping.source() {
                MapSource::Reserved => {
                    self.backings.map(&mut self.kernel, child, range, MapSource::Reserved, mapping.prot())?;
                }
                MapSource::Backing { backing, offset } if shared(range.start().get()) => {
                    self.kernel.retain_backing(child, backing)?;
                    self.backings.map(&mut self.kernel, child, range, MapSource::Backing { backing, offset }, mapping.prot())?;
                    self.kernel.release_backing(child, backing)?;
                }
                MapSource::Backing { backing, offset } => self.copy(child, range, (backing, offset.get()), mapping.prot())?,
            }
            let Some(next) = range.last().get().checked_add(1) else { break };
            from = GuestAddr::new(next);
        }
        Ok(child)
    }

    /// `child` の `range` に、実体 `backing` の `offset` からの内容の写しを、権限 `prot` で置く。
    fn copy(&mut self, child: ProcessId, range: GuestRange, (backing, offset): (BackingId, u64), prot: Prot) -> Result<(), Abort> {
        let len = range.byte_len().ok_or(state("写す範囲"))?;
        let copy = self.kernel.create_backing(child, len)?;
        self.backings.insert(&mut self.region, copy, len).map_err(|_| Abort::Limit(kome::Resource::HostMemory))?;
        let mut bytes = vec![0; usize::try_from(CHUNK).map_err(|_| state("写す単位"))?];
        let mut at = 0;
        while at < len {
            let count = usize::try_from(len.wrapping_sub(at).min(CHUNK)).map_err(|_| state("写す長さ"))?;
            let chunk = bytes.get_mut(..count).ok_or(state("写す長さ"))?;
            if !self.backings.read(&self.region, backing, offset.wrapping_add(at), chunk) || !self.backings.write(&mut self.region, copy, at, chunk) {
                return Err(state("写す内容が実体の外"));
            }
            at = at.saturating_add(CHUNK);
        }
        self.backings.map(&mut self.kernel, child, range, MapSource::Backing { backing: copy, offset: BackingOffset::new(0) }, prot)?;
        self.kernel.release_backing(child, copy)?;
        Ok(())
    }
}
