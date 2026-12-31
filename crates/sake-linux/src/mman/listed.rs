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

impl Layout {
    /// 対応の並び。`file` は、写したファイルの番号の今の様子。
    ///
    /// # 契約
    /// - 後: 番地の順に、範囲ごと (写したファイルの違う所は分ける) の一行 @test(processes_behave_like_linux)
    pub(crate) fn listed(&self, mut file: impl FnMut(u32) -> Result<Mapped, End>) -> Result<Vec<u8>, End> {
        let mut text = Vec::new();
        // ファイルを写した所の、まだ続きが来るかもしれない一行。内容の無いページで分けた範囲は、Linux では一行。
        let mut held: Option<(Range<u64>, Rights, Backing)> = None;
        for area in self.areas.as_slice() {
            for piece in self.backings.split(&(area.start..area.end)) {
                let shared = matches!(area.kind, Kind::Shared(_) | Kind::Shown(_)) || piece.backing.is_some_and(|backing| backing.shown.is_some());
                let rights = Rights { read: area.prot.allows(Access::Read), write: area.prot.allows(Access::Write), execute: area.prot.allows(Access::Execute), shared };
                let range = piece.range;
                if let (Some((before, granted, from)), Some(backing)) = (&mut held, piece.backing)
                    && before.end == range.start
                    && *granted == rights
                    && from.file == backing.file
                    && from.offset.saturating_add(before.end.saturating_sub(before.start)) == backing.offset
                {
                    before.end = range.end;
                    continue;
                }
                if let Some((range, rights, backing)) = held.take() {
                    text.extend(Self::mapped_line(range, rights, backing, &mut file)?);
                }
                match piece.backing {
                    Some(backing) => held = Some((range, rights, backing)),
                    None => text.extend(self.anonymous(area, range, rights)),
                }
            }
        }
        if let Some((range, rights, backing)) = held {
            text.extend(Self::mapped_line(range, rights, backing, &mut file)?);
        }
        Ok(text)
    }

    /// ファイルを写した範囲 `range` の一行。
    fn mapped_line(range: Range<u64>, rights: Rights, backing: Backing, file: &mut impl FnMut(u32) -> Result<Mapped, End>) -> Result<Vec<u8>, End> {
        let found = file(backing.file)?;
        Ok(Line { range, rights, offset: backing.offset, device: DEVICE, inode: inode_of(found.inode), name: &found.name }.text())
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
