//! 無名の所に名前を付ける (`PR_SET_VMA_ANON_NAME`)。

use core::ops::Range;

use sake_guestmem::region::Region;
use sake_linux_core::maps::AnonName;
use sake_linux_core::remap::{self, Stretch};
use sake_process::areas::{Kind, SharedObject};

use super::{Failure, ProcessMemory};
use crate::errno::Errno;

impl<R: Region> ProcessMemory<'_, R> {
    /// `prctl(PR_SET_VMA, PR_SET_VMA_ANON_NAME)`: 無名の所に名前を付けるか外す。
    ///
    /// # 契約
    /// - 拒む: 境でない番地は EINVAL、ファイルを映す所は (その前までは効いて) EBADF、対応の無い所があれば (他の所には効いた後で) ENOMEM
    /// - 後: `/proc/<番号>/maps` の無名の行が名前を持つ @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — 断る所の前までは付けている (Linux と同じ)
    pub(crate) fn name_memory(&mut self, at: u64, len: u64, name: Option<AnonName>) -> Result<u64, Failure> {
        let range = remap::advised(Stretch { at: self.layout.abi.untagged(at), length: len }, self.layout.abi.longs())?;
        let (mut reached, mut hole) = (range.start, false);
        while let Some(area) = self.layout.areas.at_or_above(reached).filter(|area| area.start < range.end && reached < range.end) {
            hole |= area.start > reached;
            let part = area.start.max(reached)..area.end.min(range.end);
            if self.filed(area.kind, &part) {
                return Err(Errno::BadDescriptor.into());
            }
            self.layout.backings.name(&part, name.clone());
            reached = part.end;
        }
        if hole || reached < range.end { Err(Errno::NoMemory.into()) } else { Ok(0) }
    }

    /// 種類 `kind` の範囲の中の `part` が、ファイルを映す所か。
    fn filed(&self, kind: Kind, part: &Range<u64>) -> bool {
        match kind {
            Kind::Shared(shared) => !matches!(shared, SharedObject::Anonymous { .. }),
            Kind::Shown(_) | Kind::Absent(_) => true,
            Kind::Private | Kind::Unreserved | Kind::Stack | Kind::Object(_) | Kind::Kernel(_) => self.layout.backings.split(part).iter().any(|piece| piece.backing.is_some()),
        }
    }
}
