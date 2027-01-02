//! fork した子の空間に、写さない指定と消す指定を効かせる。

use sake_guestmem::region::Region;
use sake_process::areas::{Copying, Wiping};

use super::{Failure, ProcessMemory, no_memory};
use crate::end::{End, state};

impl<R: Region> ProcessMemory<'_, R> {
    /// fork した子の空間で、写さない範囲を外し、消す範囲を 0 のページにする。
    ///
    /// # 契約
    /// - 後: `MADV_DONTFORK` の所には何も無く、`MADV_WIPEONFORK` の所は 0 と読める @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — 途中で資源が尽きる
    pub(crate) fn inherit(&mut self) -> Result<(), End> {
        self.inherited().map_err(|failure| match failure {
            Failure::End(end) => end,
            Failure::Errno(_) | Failure::Unsupported(_) | Failure::Killed(_) | Failure::Waits(_) => state("fork で写した空間の範囲を整えられない"),
        })
    }

    fn inherited(&mut self) -> Result<(), Failure> {
        let mut marked = Vec::new();
        for area in self.layout.areas.as_slice() {
            if area.marks.copying == Copying::Skipped || area.marks.wiping == Wiping::Wiped {
                marked.push(*area);
            }
        }
        for area in marked {
            match area.marks.copying {
                Copying::Skipped => self.remove(area.start, area.end)?,
                Copying::Copied => self.space.unmap(&(area.start..area.end))?.map_err(no_memory)?,
            }
        }
        Ok(())
    }
}
