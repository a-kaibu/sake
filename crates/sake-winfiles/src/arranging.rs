//! 道筋の指すものを調べ、並べ、写し、移し、消す。
//!
//! たくさんの道筋を一つの呼び出しで扱う処理 (shell32 の `SHFileOperation`・`ShellExecute`) が使う。どれも対応する kernel32 の関数と
//! 同じ扱い (開いているファイルの共有、属性、時刻、変化の通知) をする。規則は guest/shfileop.golden。

#[cfg(test)]
mod tests;

use sake_host::{Change, HostPath, ListedKind};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes::Marks;
use sake_kernel32_core::memory::regions::At as Offset;
use sake_num::len32;
use sake_text::{Wide, Wtf8};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::changing::change_path;
use crate::path::{Ending, MAX_PATH_CHARS, PathError, decode, matches, ntfs_order, resolve_wide, search_units};
use crate::relocating::copy::{copy_pair, source_held_below, target_held};
use crate::relocating::moving::move_pair;
use crate::relocating::{Pair, Relocating};
use crate::searching::Searching;
use crate::volume::Kind;

const TRUE: u32 = 1;

/// 並べることも、写し、移すこともできる記憶域。
pub trait Arranging: Searching + Relocating {}

impl<T: Searching + Relocating> Arranging for T {}

/// 道筋と、その指すものの種類。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// 道筋。
    pub path: HostPath,
    /// 種類。
    pub kind: Kind,
}

/// ディレクトリの中の一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    /// 名前。
    pub name: Wtf8,
    /// 種類。
    pub kind: Kind,
}

fn refused(error: PathError) -> Halt {
    error.stop(Kernel32Case::PathWithoutName)
}

/// `at` の名前の単位と、終わりの 0 までのバイト数。
fn read_name(state: &mut dyn Arranging, at: Va, encoding: Encoding) -> Result<(Vec<u16>, Option<u32>), Halt> {
    let over = || Halt::Refused(Kernel32Case::NameOverMaxPath.into());
    let limit = MAX_PATH_CHARS.saturating_add(1);
    match encoding {
        Encoding::Ansi => {
            let text = state.ansi_path_name(at, limit)?.ok_or_else(over)?;
            let bytes = len32(text.len().saturating_add(1));
            Ok((decode(&text, state.name_page()).map_err(refused)?, bytes))
        }
        Encoding::Wide => {
            let text = state.guest().wide_string(at, limit)?.ok_or_else(over)?;
            let bytes = len32(text.len().saturating_add(1).saturating_mul(2));
            Ok((text, bytes))
        }
    }
}

/// 0 で終わる名前を並べ、空の名前で終わる並び (番地 `list` から) を UTF-16 で読む。空の名前は含まない。
///
/// # 契約
/// - 後: 並べた名前 @test(a_list_is_read_up_to_the_empty_name) @test(sake::guests shfileop::the_default_host_matches_windows)
///
/// # Errors
/// NULL の番地と MAX_PATH を超える名前、読めない文字。読めない番地は [`Halt::Fault`]。
pub fn read_names(state: &mut dyn Arranging, list: Va, encoding: Encoding) -> Result<Vec<Vec<u16>>, Halt> {
    if list.get() == 0 {
        return Err(Halt::Refused(Kernel32Case::NullName.into()));
    }
    let mut names = Vec::new();
    let mut at = list;
    loop {
        let (units, bytes) = read_name(state, at, encoding)?;
        if units.is_empty() {
            return Ok(names);
        }
        names.push(units);
        let Some(offset) = bytes else { return Err(Halt::Refused(Kernel32Case::NameOverMaxPath.into())) };
        at = Va::new(Offset { base: at.get(), offset }.address());
    }
}

/// 名前 `units` の道筋。相対の名前は `base` から読む。根は名前の無い道筋。
///
/// # 契約
/// - 後: 絶対の名前は `base` によらない @test(a_name_is_read_from_its_base)
///
/// # Errors
/// 扱わない形の名前と名前の誤り。
pub fn resolve(units: &[u16], base: &HostPath) -> Result<HostPath, Halt> {
    resolve_wide(&Wide::new(units.to_vec()), base).map_err(refused)
}

/// 道筋 `path` のもの。無ければ `None`。
///
/// # Errors
/// 無い・途中が無い以外の記憶域の失敗。
pub fn find(state: &mut dyn Arranging, path: &HostPath) -> Result<Option<Kind>, Halt> {
    match state.kind_of(path, Ending::Name)? {
        Ok(kind) => Ok(Some(kind)),
        // 無い・途中が無い・消えるのを待つ名前は、どれも無いものとして扱う (guest/shfileop.golden の missing)。
        Err(_) => Ok(None),
    }
}

/// ディレクトリ `directory` の中のもの (`.` と `..` は除く)。NTFS の名前の順。
///
/// # 契約
/// - 後: 名前の順に並べる @test(children_come_in_the_order_of_ntfs) @test(sake::guests shfileop::the_default_host_matches_windows)
///
/// # Errors
/// 記憶域の失敗。
pub fn children(state: &mut dyn Arranging, directory: &HostPath) -> Result<Vec<Child>, Halt> {
    let mut listed = state.list(directory).map_err(Halt::Storage)?;
    listed.sort_by_cached_key(|entry| ntfs_order(&entry.name));
    let mut children = Vec::with_capacity(listed.len());
    for entry in listed {
        let kind = match entry.kind {
            ListedKind::File { .. } => Kind::File,
            ListedKind::Directory => Kind::Directory,
        };
        children.push(Child { name: entry.name, kind });
    }
    Ok(children)
}

/// 最後の部分にワイルドカードのある名前 `units` に当たるもの。NTFS の名前の順。
///
/// # 契約
/// - 後: 型紙に合うもの全て @test(children_come_in_the_order_of_ntfs) @test(sake::guests shfileop::the_default_host_matches_windows)
///
/// # Errors
/// 扱わない形の名前と、探すディレクトリが無いことを含む記憶域の失敗。
pub fn matching(state: &mut dyn Arranging, units: &[u16]) -> Result<Vec<Source>, Halt> {
    let search = search_units(units, state.current_dir()).map_err(refused)?;
    let mut found = Vec::new();
    for child in children(state, &search.dir)? {
        if matches(&search.pattern, &child.name) {
            found.push(Source { path: search.dir.child(child.name), kind: child.kind });
        }
    }
    Ok(found)
}

/// 断られた変更の理由。開いたハンドルが塞いでいれば、塞いでいる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    /// 開いたハンドルが元を塞いでいる。
    Source,
    /// 開いたハンドルが写しの先のファイルを塞いでいる。
    Target,
    /// 開いたハンドルが、移す先の置き換えられるファイルを塞いでいる。
    Replaced,
    /// 他の理由。
    Other,
}

/// 答え `answer` が TRUE でなければ断られた理由。共有の衝突なら `held`。
fn settled(answer: &Answer, held: Denied) -> Result<(), Denied> {
    if answer.value == TRUE {
        Ok(())
    } else {
        Err(if answer.error == Some(WinError::SHARING_VIOLATION) { held } else { Denied::Other })
    }
}

/// ファイルを写す (先が在れば上に書く)。
///
/// # 契約
/// - 後: CopyFile の写しと同じ @test(a_copy_and_a_move_arrange_the_tree) @test(sake::guests shfileop::the_default_host_matches_windows) @test(sake::guests shlocked::the_default_host_matches_windows)
///
/// # Errors
/// [`copy_pair`] の拒むもの。
pub fn copy(state: &mut dyn Arranging, pair: &Pair) -> Result<Result<(), Denied>, Halt> {
    let held = if target_held(state, pair) { Denied::Target } else { Denied::Source };
    Ok(settled(&copy_pair(state, pair, false)?, held))
}

/// ファイルかディレクトリを移す (在るファイルは置き換える)。
///
/// # 契約
/// - 後: 旗 MOVEFILE_REPLACE_EXISTING の MoveFileEx と同じ @test(a_copy_and_a_move_arrange_the_tree) @test(sake::guests shfileop::the_default_host_matches_windows) @test(sake::guests shlocked::the_default_host_matches_windows)
///
/// # Errors
/// [`move_pair`] の拒むもの。
pub fn shift(state: &mut dyn Arranging, pair: &Pair) -> Result<Result<(), Denied>, Halt> {
    let (below, replaced) = (source_held_below(state, pair), target_held(state, pair));
    let moved = move_pair(state, pair, true)?;
    // 中のファイルを開いたディレクトリは、MoveFile が ERROR_ACCESS_DENIED を返す。
    if moved.value != TRUE && moved.error == Some(WinError::ACCESS_DENIED) && (below || replaced) {
        return Ok(Err(if below { Denied::Source } else { Denied::Replaced }));
    }
    Ok(settled(&moved, Denied::Source))
}

/// ディレクトリを作るか、ファイルか空のディレクトリを消す。
///
/// # 契約
/// - 後: CreateDirectory・DeleteFile・RemoveDirectory と同じ変更 @test(a_protected_file_is_removed_once_unprotected) @test(sake::guests shfileop::the_default_host_matches_windows)
///
/// # Errors
/// [`change_path`] の拒むもの。
pub fn change(state: &mut dyn Arranging, path: &HostPath, change: Change) -> Result<Result<(), Denied>, Halt> {
    Ok(settled(&change_path(state, path, change)?, Denied::Source))
}

/// 道筋 `path` のファイルの読み取り専用を外す (確かめを出さない SHFileOperation は、読み取り専用のファイルも上書きし、消す)。
///
/// # 契約
/// - 後: 読み取り専用の印の付いたファイルは印が無くなる @test(a_protected_file_is_removed_once_unprotected) @test(sake::guests shfileop::the_default_host_matches_windows)
pub fn unprotect(state: &mut dyn Arranging, path: &HostPath) {
    let folded = path.folded();
    if let Some(Marks::File(marks)) = state.remembered(&folded) {
        state.keep(folded, Marks::File(marks.writable()));
    }
}
