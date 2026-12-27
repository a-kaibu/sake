//! `/proc/<番号>/maps` の内容。

use sake_files::Mapped;
use sake_linux_core::maps::{Line, Rights};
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
        for area in self.areas.as_slice() {
            for piece in self.backings.split(&(area.start..area.end)) {
                let rights = Rights { read: area.prot.allows(Access::Read), write: area.prot.allows(Access::Write), execute: area.prot.allows(Access::Execute), shared: matches!(area.kind, Kind::Shared(_) | Kind::Shown(_)) };
                let range = piece.range;
                let line = if let Some(backing) = piece.backing {
                    let found = file(backing.file)?;
                    Line { range, rights, offset: backing.offset, device: DEVICE, inode: inode_of(found.inode), name: &found.name }.text()
                } else {
                    self.anonymous(area, range, rights)
                };
                text.extend(line);
            }
        }
        Ok(text)
    }

    /// ファイルの無い範囲 `range` (`area` の中) の一行。
    fn anonymous(&self, area: &Area, range: std::ops::Range<u64>, rights: Rights) -> Vec<u8> {
        let (device, inode, name): (u32, u64, &[u8]) = match area.kind {
            Kind::Stack => (0, 0, b"[stack]"),
            Kind::Shared(shared) => (SHARED_DEVICE, u64::from(shared.number).saturating_add(1), b"/dev/zero (deleted)"),
            Kind::Private | Kind::Unreserved if range.start < self.break_now && range.end > self.break_start => (0, 0, b"[heap]"),
            Kind::Private | Kind::Unreserved | Kind::Object(_) | Kind::Absent(_) | Kind::Shown(_) => (0, 0, b""),
        };
        Line { range, rights, offset: 0, device, inode, name }.text()
    }
}
