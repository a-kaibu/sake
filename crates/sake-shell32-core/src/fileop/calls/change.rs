//! ファイルを変える手順: ディレクトリを作る、写す、移す、消す、空いている名前を探す。

use sake_host::{Change, HostPath};
use sake_num::{Absent, OrAbsent as _};
use sake_text::Wtf8;
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;
use sake_winfiles::arranging::{self, Arranging, Denied, Source, children, find};
use sake_winfiles::relocating::Pair;
use sake_winfiles::volume::Kind;

use super::codes::{HELD_REPLACED, HELD_TARGET};
use super::run::{Run, Stop};
use crate::cases::Shell32Case;
use crate::fileop::{Question, blocked, collision_attempt, copy_name, numbered_name};
use crate::shell::refused;

/// 在る名前の避け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spare {
    /// 写し先と移し先の ` - Copy`。`again` は、この呼び出しがその行き先の名前を避けるのが二度目以降か。
    Copy { again: bool },
    /// 名前を変える先の ` (2)`。
    Numbered,
}

impl Spare {
    /// `attempt` 番目 (1 から) の候補。
    pub(super) fn name(self, name: &[u16], attempt: u32) -> Vec<u16> {
        match self {
            Spare::Copy { again } => copy_name(name, collision_attempt(attempt, again)),
            Spare::Numbered => numbered_name(name, attempt),
        }
    }
}

/// 根からの部分 `parts` の、初めの `length` 個の道筋。
fn leading(parts: &[Wtf8], length: usize) -> HostPath {
    HostPath::new(parts.get(..length).absent_default(Absent::PastEnd).to_vec())
}

/// 根からの部分 `parts` のディレクトリへの道をファイルが塞いでいれば返す番号、塞いでいなければ 0。
pub(super) fn obstructed(files: &mut dyn Arranging, parts: &[Wtf8]) -> Result<u32, Halt> {
    for length in 1..=parts.len() {
        if find(files, &leading(parts, length))? == Some(Kind::File) {
            return Ok(blocked(length == parts.len()));
        }
    }
    Ok(0)
}

/// `target` が在れば、在らない候補にする。
pub(super) fn free_name(files: &mut dyn Arranging, target: &HostPath, spare: Spare) -> Result<HostPath, Halt> {
    let Some((name, parents)) = target.parts().split_last() else {
        return Err(refused(Shell32Case::FileOperationShape));
    };
    let directory = HostPath::new(parents.to_vec());
    let name = name.to_units();
    let mut candidate = target.clone();
    let mut attempt = 1_u32;
    while find(files, &candidate)?.is_some() {
        candidate = directory.child(Wtf8::from_units(&spare.name(&name, attempt)));
        attempt = attempt.saturating_add(1);
    }
    Ok(candidate)
}

impl Run {
    /// 根からの部分 `parts` のディレクトリを、無いところから順に作る。道をファイルが塞いでいれば何も作らず番号を返す。
    pub(super) fn make(&self, files: &mut dyn Arranging, parts: &[Wtf8]) -> Result<u32, Stop> {
        let blocked = obstructed(files, parts)?;
        if blocked != 0 {
            return Ok(blocked);
        }
        for length in 1..=parts.len() {
            let path = leading(parts, length);
            if find(files, &path)?.is_none() {
                self.ask(Question::MakeDirectory)?;
                settled(arranging::change(files, &path, Change::CreateDirectory)?)?;
            }
        }
        Ok(0)
    }

    /// ファイルか、ディレクトリを中身ごと `to` へ写す (在るディレクトリには重ねる)。
    pub(super) fn copy(&self, files: &mut dyn Arranging, source: &Source, to: &HostPath) -> Result<(), Stop> {
        let present = find(files, to)?;
        if present == Some(Kind::Directory) || (source.kind == Kind::File && present.is_some()) {
            self.ask(Question::Overwrite)?;
        }
        if source.kind == Kind::File {
            arranging::unprotect(files, to);
            return settled(arranging::copy(files, &Pair { from: source.path.clone(), to: to.clone() })?);
        }
        // 自分の中へ写すときに作った先を写し続けないように、作る前に中身を読む。
        let inside = children(files, &source.path)?;
        if self.make(files, to.parts())? != 0 {
            return Err(Stop::Halt(refused(Shell32Case::FileOperationShape)));
        }
        for child in inside {
            let target = to.child(child.name.clone());
            self.copy(files, &Source { path: source.path.child(child.name), kind: child.kind }, &target)?;
        }
        Ok(())
    }

    /// ファイルかディレクトリを `to` へ移す (在るディレクトリには中身を重ねる)。
    pub(super) fn shift(&self, files: &mut dyn Arranging, source: &Source, to: &HostPath) -> Result<(), Stop> {
        let present = find(files, to)?;
        if present.is_some() {
            self.ask(Question::Overwrite)?;
        }
        if source.kind != Kind::Directory || present != Some(Kind::Directory) {
            return settled(arranging::shift(files, &Pair { from: source.path.clone(), to: to.clone() })?);
        }
        for child in children(files, &source.path)? {
            let target = to.child(child.name.clone());
            self.shift(files, &Source { path: source.path.child(child.name), kind: child.kind }, &target)?;
        }
        settled(arranging::change(files, &source.path, Change::RemoveDirectory)?)
    }
}

/// ファイルか、ディレクトリを中身ごと消す。
pub(super) fn remove(files: &mut dyn Arranging, source: &Source) -> Result<(), Stop> {
    let change = match source.kind {
        Kind::File => {
            arranging::unprotect(files, &source.path);
            Change::RemoveFile
        }
        Kind::Directory => {
            for child in children(files, &source.path)? {
                remove(files, &Source { path: source.path.child(child.name), kind: child.kind })?;
            }
            Change::RemoveDirectory
        }
    };
    settled(arranging::change(files, &source.path, change)?)
}

/// 断られた変更は操作を止める。開いたハンドルが写しの先を塞げば 0x7C、移す先の置き換えるファイルを塞げば 0x78、元を塞げば 0x20
/// (guest/shlocked.golden)。他の断りは測っていないので止まる。
pub(super) fn settled(done: Result<(), Denied>) -> Result<(), Stop> {
    let Err(denied) = done else { return Ok(()) };
    Err(match denied {
        Denied::Target => Stop::Refused(HELD_TARGET),
        Denied::Replaced => Stop::Refused(HELD_REPLACED),
        Denied::Source => Stop::Refused(WinError::SHARING_VIOLATION.number()),
        Denied::Other => Stop::Halt(refused(Shell32Case::FileOperationRefused)),
    })
}
