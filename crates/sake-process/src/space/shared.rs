//! 幾つもの番地に置ける内容。どの番地から書いても、番地を通さずに書いても、同じ内容が変わる。

use std::ops::Range;
use kome::{BackingId, BackingOffset, MapSource, Prot, Resource};
use sake_guestmem::region::Region;

use crate::abort::{Abort, limited, state};
use crate::space::{Space, guest_range};

/// 番地とは別に持つ内容。どこにも置いていなくても、[`Space::release`] で手放すまで残る。
/// 作ったプロセスのもので、他のプロセスの見方で使うと失敗する。
#[derive(Debug, PartialEq, Eq)]
#[must_use]
pub struct Shared {
    backing: BackingId,
}

impl<R: Region> Space<'_, R> {
    /// `size` バイト (ページの倍数で、0 でない) の 0 の内容を作る。資源の上限なら `Ok(Err(資源))`。
    ///
    /// # 契約
    /// - 後: 全て 0 で、どの番地にも置いていない内容 @test(shared_contents_follow_one_model)
    /// - 失敗: 作ったものは放す @test(a_space_out_of_resources_still_ends_clean)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<Result<Shared, Resource>, Abort>)]
    pub fn share(&mut self, size: u64) -> Result<Result<Shared, Resource>, Abort> {
        let backing = match limited(self.all.kernel.create_backing(self.process, size))? {
            Ok(backing) => backing,
            Err(resource) => return Ok(Err(resource)),
        };
        if self.all.backings.insert(&mut self.all.region, backing, size).is_err() {
            self.all.kernel.release_backing(self.process, backing)?;
            return Ok(Err(Resource::HostMemory));
        }
        Ok(Ok(Shared { backing }))
    }

    /// 空いている `range` に、`shared` の `from` からを権限 `prot` で置く。範囲と `from` はページの境で、内容の中に収まる。
    ///
    /// # 契約
    /// - 後: 範囲は `shared` の内容を見せる @test(shared_contents_follow_one_model)
    #[flux_rs::spec(fn(&mut Self, &Range<u64>, Prot, &Shared, u64) -> Result<Result<(), Resource>, Abort>)]
    pub fn place_shared(&mut self, range: &Range<u64>, prot: Prot, shared: &Shared, from: u64) -> Result<Result<(), Resource>, Abort> {
        let source = MapSource::Backing { backing: shared.backing, offset: BackingOffset::new(from) };
        Ok(limited(self.all.backings.map(&mut self.all.kernel, self.process, guest_range(range)?, source, prot))?.map(|_| ()))
    }

    /// `shared` の `at` から `out` の長さだけ、番地を通さずに読む。
    ///
    /// # 契約
    /// - 拒む: 内容の外へ出れば何も読まない @test(nothing_past_the_end_is_shared)
    /// - 後: `out` は今の内容 @test(shared_contents_follow_one_model)
    #[flux_rs::spec(fn(&Self, &Shared, u64, &mut [u8]) -> Result<(), Abort>)]
    pub fn read_shared(&self, shared: &Shared, at: u64, out: &mut [u8]) -> Result<(), Abort> {
        if self.all.backings.read(&self.all.region, shared.backing, at, out) { Ok(()) } else { Err(state("分け合う内容の外を読む")) }
    }

    /// `shared` の `at` へ `data` を、番地と権限を通さずに書く。
    ///
    /// # 契約
    /// - 拒む: 内容の外へ出れば何も書かない @test(nothing_past_the_end_is_shared)
    /// - 後: 置いてあるどの番地からも `data` が見える @test(shared_contents_follow_one_model)
    #[flux_rs::spec(fn(&mut Self, &Shared, u64, &[u8]) -> Result<(), Abort>)]
    pub fn write_shared(&mut self, shared: &Shared, at: u64, data: &[u8]) -> Result<(), Abort> {
        if self.all.backings.write(&mut self.all.region, shared.backing, at, data) { Ok(()) } else { Err(state("分け合う内容の外へ書く")) }
    }

    /// `shared` を手放す。置いてある番地が残る間は、内容も残る。
    ///
    /// # 契約
    /// - 後: 最後の番地を外せば内容は放される @test(shared_contents_follow_one_model)
    #[flux_rs::spec(fn(&mut Self, Shared) -> Result<(), Abort>)]
    pub fn release(&mut self, Shared { backing }: Shared) -> Result<(), Abort> {
        self.all.kernel.release_backing(self.process, backing)?;
        Ok(())
    }
}
