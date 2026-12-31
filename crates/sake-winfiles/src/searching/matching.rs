//! 型紙に合う名前を集める。

use sake_host::{FoldedPath, HostPath, ListedKind, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::encoding::Encoding;
use sake_num::{Absent, OrAbsent as _};
use sake_text::Wtf8;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::finds::Found;
use super::{Searching, dot_entries, refused};
use crate::info::layout::{directory_bits, file_bits};
use crate::path::{MAX_PATH_CHARS, PathError, matches, ntfs_order, search, search_units};

/// 見つけた名前 `entry` の属性を覚えている道筋 (`.` はディレクトリ `dir` そのもの、`..` はその親。根の親は根)。
#[must_use]
pub fn marked_path(dir: &HostPath, entry: &Wtf8) -> FoldedPath {
    let mut parts = dir.parts().to_vec();
    if *entry == Wtf8::from("..") {
        parts.pop();
    } else if *entry != Wtf8::from(".") {
        parts.push(entry.clone());
    }
    HostPath::new(parts).folded()
}

/// 探すディレクトリの中で型紙に合うもの (根でなければ `.`・`..` を先に、後は NTFS の名前の順)。無いディレクトリと名前の
/// 誤りは、そのエラー。
///
/// # Errors
/// NULL と長すぎる名前、ファイルの中を探す道筋、記憶域の他の失敗。読めなければ [`Halt::Fault`]。
pub(super) fn matching(state: &mut dyn Searching, chars: Encoding, name: Va) -> Result<Result<Vec<Found>, WinError>, Halt> {
    if name.get() == 0 {
        return Err(refused(Kernel32Case::NullName));
    }
    let limit = MAX_PATH_CHARS.saturating_add(1);
    let too_long = || refused(Kernel32Case::NameOverMaxPath);
    let wanted = match chars {
        Encoding::Ansi => {
            let text = state.guest().c_string(name, limit)?.ok_or_else(too_long)?;
            search(&text, state.name_page(), state.current_dir())
        }
        Encoding::Wide => {
            let text = state.guest().wide_string(name, limit)?.ok_or_else(too_long)?;
            search_units(&text, state.current_dir())
        }
    };
    let wanted = match wanted {
        Ok(wanted) => wanted,
        Err(PathError::Guest(error)) => return Ok(Err(error)),
        Err(PathError::Unsupported(case)) => return Err(refused(case)),
    };
    let mut listed = match state.list(&wanted.dir) {
        Ok(listed) => listed,
        Err(StorageError::NotFound | StorageError::PathNotFound) => return Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(StorageError::NotDirectory) => return Err(refused(Kernel32Case::SearchPathInFile)),
        Err(error @ (StorageError::AccessDenied | StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::Failed)) => return Err(Halt::Storage(error)),
    };
    listed.sort_by_cached_key(|entry| ntfs_order(&entry.name));
    let dots = [".", ".."].map(|dot| (Wtf8::from(dot), ListedKind::Directory));
    // 根のディレクトリには `.` と `..` が無い (Windows 実機 guest/rootfind.golden: `.\*.*`・`*.*`・`C:\*.*`・`\*.*`
    // のどれも、C:\Windows\*.* と違って一つも返さない)。
    let now = state.clock();
    let mut found = Vec::new();
    let mut all = Vec::with_capacity(listed.len().saturating_add(2));
    all.extend(dots.into_iter().take(dot_entries(wanted.dir.parts().is_empty())));
    all.extend(listed.into_iter().map(|entry| (entry.name, entry.kind)));
    for (entry, kind) in all {
        if !matches(&wanted.pattern, &entry) {
            continue;
        }
        found.push(one(state, &wanted.dir, entry, kind, now));
    }
    Ok(Ok(found))
}

/// 見つけた一つの属性と長さと時刻。
fn one(state: &mut dyn Searching, dir: &HostPath, entry: Wtf8, kind: ListedKind, now: u64) -> Found {
    let path = marked_path(dir, &entry);
    let marks = state.remembered(&path);
    let stamp = state.table().stamp(&path, now);
    // 組の名前の一覧の情報は、その名前で最後に触れたときのもの (guest/linkshare.golden の list closed)。
    let listed = state.table().listed(&path);
    let marks = listed.map(|listed| listed.marks).absent(Absent::Omitted, marks);
    let stamp = listed.and_then(|listed| listed.stamp).absent(Absent::Declined, stamp);
    let (attributes, len) = match kind {
        ListedKind::File { len } => (file_bits(marks), listed.map(|listed| listed.len).absent(Absent::Omitted, len)),
        ListedKind::Directory => (directory_bits(marks), 0),
    };
    Found { name: entry, attributes, len, stamp }
}
