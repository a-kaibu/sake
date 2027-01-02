//! `/proc/<番号>/maps` の内容。

use std::ops::Range;

use sake_files::Mapped;
use sake_linux_core::maps::{AnonName, Backing, Line, Rights};
use sake_num::{Absent, OrAbsent as _};
use sake_process::areas::{Attachment, Area, Kind, Queued, SharedObject};

use super::Layout;
use crate::calls::stat::{DEVICE, inode_of};
use crate::end::End;
use crate::abi::Abi;
use crate::machine::x64::vsyscall;
use kome::Access;

/// 無名の共有ページの装置の番号 (tmpfs は 0 の組の 1 番)。
const SHARED_DEVICE: u32 = 1;
/// 名前の無い節の装置の番号 (0 の組の中)。
const ANONYMOUS_DEVICE: u32 = 0x10;

/// `/proc/<番号>/maps` の一行になる範囲。
pub(super) struct Entry {
    pub(super) area: Area,
    pub(super) start: u64,
    pub(super) end: u64,
    pub(super) rights: Rights,
    pub(super) backing: Option<Backing>,
    pub(super) name: Option<AnonName>,
}

impl Entry {
    /// `after` が、同じ権限と記録で同じファイルの続きを写した所か。内容の無いページで分けた範囲は、Linux では一行。
    fn continued_by(&self, after: &Entry) -> bool {
        match (self.backing, after.backing) {
            (Some(from), Some(backing)) => self.end == after.start && self.rights == after.rights && self.area.marks == after.area.marks && self.area.locked == after.area.locked && from.file == backing.file && from.offset.saturating_add(self.end.saturating_sub(self.start)) == backing.offset,
            (Some(_) | None, Some(_) | None) => false,
        }
    }
}

impl Layout {
    /// 対応の並びの、行になる範囲。
    pub(super) fn entries(&self) -> Vec<Entry> {
        let mut entries: Vec<Entry> = Vec::new();
        for area in self.areas.as_slice() {
            for piece in self.backings.split(&(area.start..area.end)) {
                let shared = matches!(area.kind, Kind::Shared(_) | Kind::Shown(_));
                let rights = Rights { read: area.prot.allows(Access::Read), write: area.prot.allows(Access::Write), execute: area.prot.allows(Access::Execute), shared };
                let entry = Entry { area: *area, start: piece.range.start, end: piece.range.end, rights, backing: piece.backing, name: piece.name };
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
        for entry in self.entries() {
            text.extend(self.line(&entry, &mut file)?);
        }
        // (x86-64 のプロセスには、決まった番地の呼び出しのページが最後にある。読めず、実行だけできる)
        if self.abi == Abi::X64 {
            text.extend(vsyscall_line());
        }
        Ok(text)
    }

    /// 範囲 `entry` の一行。
    pub(super) fn line(&self, entry: &Entry, file: &mut impl FnMut(u32) -> Result<Mapped, End>) -> Result<Vec<u8>, End> {
        let &Entry { area, start, end, rights, backing, ref name } = entry;
        let range = start..end.max(start);
        Ok(match backing {
            Some(backing) => {
                let found = file(backing.file)?;
                Line { range, rights, offset: backing.offset, device: DEVICE, inode: inode_of(found.inode), name: &found.name }.text()
            }
            None => self.anonymous(&area, range, rights, name.as_ref()),
        })
    }

    /// ファイルの無い範囲 `range` (`area` の中) の一行。
    fn anonymous(&self, area: &Area, range: Range<u64>, rights: Rights, label: Option<&AnonName>) -> Vec<u8> {
        let heap = range.start < self.break_now && range.end > self.break_start;
        match area.kind {
            Kind::Stack => unbacked(range, rights, b"[stack]"),
            Kind::Kernel(page) => unbacked(range, rights, page.listed_name()),
            Kind::Shared(shared) => shared_line(shared, range, rights, label),
            Kind::Private | Kind::Unreserved if heap => unbacked(range, rights, b"[heap]"),
            Kind::Private | Kind::Unreserved | Kind::Object(_) | Kind::Absent(_) | Kind::Shown(_) => match label {
                Some(label) => unbacked(range, rights, &bracketed(b"[anon:", label)),
                None => unbacked(range, rights, b""),
            },
        }
    }
}

/// x86-64 の、決まった番地の呼び出しのページの一行。
pub(super) fn vsyscall_line() -> Vec<u8> {
    Line { range: vsyscall::PAGE..vsyscall::PAGE.saturating_add(vsyscall::LEN), rights: Rights { read: false, write: false, execute: true, shared: false }, offset: 0, device: 0, inode: 0, name: b"[vsyscall]" }.text()
}

/// 付けた名前の、行の末の形。
fn bracketed(kind: &[u8], label: &AnonName) -> Vec<u8> {
    [kind, label.bytes(), b"]"].concat()
}

/// ファイルも inode も無い範囲の一行。
fn unbacked(range: Range<u64>, rights: Rights, name: &[u8]) -> Vec<u8> {
    Line { range, rights, offset: 0, device: 0, inode: 0, name }.text()
}

/// 分け合う無名の所の一行。
fn shared_line(shared: SharedObject, range: Range<u64>, rights: Rights, label: Option<&AnonName>) -> Vec<u8> {
    match shared {
        SharedObject::Anonymous { number, .. } => {
            let name = label.map(|label| bracketed(b"[anon_shmem:", label));
            Line { range, rights, offset: 0, device: SHARED_DEVICE, inode: u64::from(number).saturating_add(1), name: name.as_deref().absent(Absent::Omitted, b"/dev/zero (deleted)") }.text()
        }
        SharedObject::Segment(attached) => segment_line(attached, range, rights),
        SharedObject::Queue(mapped) => queue_line(mapped, range, rights),
        // (ファイルを映す所は、いつもファイルを覚えているので、ここには来ない)
        SharedObject::File(_) => unbacked(range, rights, b""),
    }
}

/// 輪の部分を置いた範囲の一行。位置は `IORING_OFF_*` から数える。
fn queue_line(Queued { number, part: _, offset: start, base }: Queued, range: Range<u64>, rights: Rights) -> Vec<u8> {
    let offset = start.saturating_add(range.start.wrapping_sub(base));
    Line { range, rights, offset, device: ANONYMOUS_DEVICE, inode: sake_files::pipe_number(number), name: b"anon_inode:[io_uring]" }.text()
}

/// System V の共有メモリを置いた範囲の一行。名前は組の鍵、inode は組の番号。
fn segment_line(Attachment { segment, key, base, .. }: Attachment, range: Range<u64>, rights: Rights) -> Vec<u8> {
    let name = format!("/SYSV{key:08x} (deleted)").into_bytes();
    let offset = range.start.wrapping_sub(base);
    Line { range, rights, offset, device: SHARED_DEVICE, inode: segment.into(), name: &name }.text()
}
