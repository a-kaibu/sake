//! `/proc/<番号>/maps` の内容。

use std::ops::Range;

use sake_files::Mapped;
use sake_linux_core::maps::{Backing, Line, Rights};
use sake_process::areas::{Area, Kind};

use super::Layout;
use crate::calls::stat::{DEVICE, inode_of};
use crate::end::End;
use kome::Access;

/// 無名の共有ページの装置の番号 (tmpfs は 0 の組の 1 番)。
const SHARED_DEVICE: u32 = 1;

/// `/proc/<番号>/maps` の一行になる範囲。
struct Entry {
    area: Area,
    start: u64,
    end: u64,
    rights: Rights,
    backing: Option<Backing>,
}

impl Entry {
    /// `after` が、同じ権限で同じファイルの続きを写した所か。内容の無いページで分けた範囲は、Linux では一行。
    fn continued_by(&self, after: &Entry) -> bool {
        match (self.backing, after.backing) {
            (Some(from), Some(backing)) => self.end == after.start && self.rights == after.rights && from.file == backing.file && from.offset.saturating_add(self.end.saturating_sub(self.start)) == backing.offset,
            (Some(_) | None, Some(_) | None) => false,
        }
    }
}

impl Layout {
    /// 対応の並びの、行になる範囲。
    fn entries(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = Vec::new();
        for area in self.areas.as_slice() {
            for piece in self.backings.split(&(area.start..area.end)) {
                let shared = matches!(area.kind, Kind::Shared(_) | Kind::Shown(_)) || piece.backing.is_some_and(|backing| backing.shown.is_some());
                let rights = Rights { read: area.prot.allows(Access::Read), write: area.prot.allows(Access::Write), execute: area.prot.allows(Access::Execute), shared };
                let entry = Entry { area: *area, start: piece.range.start, end: piece.range.end, rights, backing: piece.backing };
                match entries.last_mut() {
                    Some(last) if last.continued_by(&entry) => last.end = entry.end,
                    Some(_) | None => entries.push(entry),
                }
            }
        }
        entries
    }

    /// 対応の並び。`file` は、写したファイルの番号の今の様子。
    ///
    /// # 契約
    /// - 後: 番地の順に、範囲ごと (写したファイルの違う所は分ける) の一行 @test(processes_behave_like_linux) @test(file_mappings_match_linux)
    pub(crate) fn listed(&self, mut file: impl FnMut(u32) -> Result<Mapped, End>) -> Result<Vec<u8>, End> {
        let mut text = Vec::new();
        for Entry { area, start, end, rights, backing } in self.entries() {
            let range = start..end.max(start);
            let line = match backing {
                Some(backing) => {
                    let found = file(backing.file)?;
                    Line { range, rights, offset: backing.offset, device: DEVICE, inode: inode_of(found.inode), name: &found.name }.text()
                }
                None => self.anonymous(&area, range, rights),
            };
            text.extend(line);
        }
        Ok(text)
    }

    /// ファイルの無い範囲 `range` (`area` の中) の一行。
    fn anonymous(&self, area: &Area, range: Range<u64>, rights: Rights) -> Vec<u8> {
        let (device, inode, name): (u32, u64, &[u8]) = match area.kind {
            Kind::Stack => (0, 0, b"[stack]"),
            Kind::Shared(shared) => (SHARED_DEVICE, u64::from(shared.number).saturating_add(1), b"/dev/zero (deleted)"),
            Kind::Private | Kind::Unreserved if range.start < self.break_now && range.end > self.break_start => (0, 0, b"[heap]"),
            Kind::Private | Kind::Unreserved | Kind::Object(_) | Kind::Absent(_) | Kind::Shown(_) => (0, 0, b""),
        };
        Line { range, rights, offset: 0, device, inode, name }.text()
    }
}
