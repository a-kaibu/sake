//! `MAP_SHARED` で映しているファイルの変更を、ページに置き直す。

use std::ops::Range;

use kome::Prot;
use sake_files::Files;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::maps::{Backing, Tracked};
use sake_num::len64;
use sake_process::abort::Abort;
use sake_process::areas::{Area, Kind};
use sake_process::space::page_up;

use super::ProcessMemory;
use crate::end::{End, state};
use crate::run::broken;

impl<R: Region> ProcessMemory<'_, R> {
    /// 置いた後に内容の変わったファイルを映す所を、今の内容で置き直す。ファイルの終わりより後のページは内容が無い (SIGBUS)。
    ///
    /// # 契約
    /// - 拒む: 資源の上限かファイルの層の失敗なら `End`
    /// - 後: 映す所の内容はファイルの今の内容で、権限は前のまま @test(file_mappings_match_linux)
    /// - 失敗: 変えうる self, files — 前の部分を置いた後で止まる
    pub(crate) fn refresh<S: Store>(&mut self, files: &mut Files<S>) -> Result<(), End> {
        let mut stale = Vec::new();
        for (range, backing) in self.layout.backings.shown() {
            let version = files.mapped_version(backing.file).map_err(broken)?;
            if let Some(shown) = backing.shown.filter(|shown| shown.version != version) {
                stale.push((range, Backing { shown: Some(Tracked { version, ..shown }), ..backing }));
            }
        }
        for (range, backing) in stale {
            let part = files.mapped_part(backing.file, backing.offset..backing.offset.saturating_add(range.end.saturating_sub(range.start))).map_err(broken)?;
            self.show(&range, &part)?;
            self.layout.backings.set(&range, backing);
        }
        Ok(())
    }

    /// `range` を、先頭からの内容が `part` のファイルのページにする。範囲ごとの権限は変えない。
    fn show(&mut self, range: &Range<u64>, part: &[u8]) -> Result<(), End> {
        let middle = range.start.saturating_add(page_up(len64(part.len()))).min(range.end);
        let mut areas: Vec<(Range<u64>, (Prot, bool))> = Vec::new();
        for area in self.layout.areas.as_slice() {
            if area.start < range.end && range.start < area.end {
                areas.push((area.start.max(range.start)..area.end.min(range.end), (area.prot, area.locked)));
            }
        }
        for (area, (prot, locked)) in areas {
            self.space.unmap(&area)?.map_err(Abort::Limit)?;
            self.layout.areas.remove(&area);
            let held = area.start..area.end.min(middle);
            if held.start < held.end {
                let skipped = usize::try_from(held.start.saturating_sub(range.start)).map_err(|_| state("映す位置がホストの番地を超える"))?;
                let mut contents = part.get(skipped..).ok_or(state("映す内容より先の位置"))?.to_vec();
                contents.resize(usize::try_from(held.end.saturating_sub(held.start)).map_err(|_| state("映す長さがホストの番地を超える"))?, 0);
                self.space.place(&held, prot, &contents)?.map_err(Abort::Limit)?;
                let number = self.layout.number();
                self.layout.areas.insert(Area { start: held.start, end: held.end, prot, kind: Kind::Object(number), locked });
            }
            let absent = area.start.max(middle)..area.end;
            if absent.start < absent.end {
                let number = self.layout.number();
                self.layout.areas.insert(Area { start: absent.start, end: absent.end, prot, kind: Kind::Absent(number), locked });
            }
        }
        Ok(())
    }
}
