//! 項目の名前を記憶域で引き、ファイルとフォルダーの事実を調べる。

#[cfg(test)]
mod tests;

use sake_host::{HostPath, ListedKind, fold_unit};
use sake_text::Wtf8;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, refuse_fault};
use sake_winfiles::looking::attribute_bits;
use sake_winfiles::volume::Kind;

use super::{Facts, Item, Parsed, parse};
use crate::browse::Entry;
use crate::cases::Shell32Case;
use crate::folders::Folder;
use crate::shell::{Shell, guest, refused};

/// FILE_ATTRIBUTE_READONLY。
const READONLY: u32 = 1;
/// FILE_ATTRIBUTE_HIDDEN。
const HIDDEN: u32 = 2;
/// FILE_ATTRIBUTE_SYSTEM。
const SYSTEM: u32 = 4;
/// 名前の長さの上限。
const MAX_NAME: usize = 32_767;

/// 名前から項目を探した結末。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sought {
    /// 有った。
    Found(Item),
    /// 無い。`nested` は途中のディレクトリが無い。
    Missing {
        /// 途中が無い。
        nested: bool,
    },
    /// 無いドライブ。
    NoDrive,
    /// 誤った名前。持つ値は最後のエラー。
    Malformed(WinError),
}

/// 記憶域で引けたもの。
struct Node {
    path: HostPath,
    /// 記憶域の名前の列。
    stored: Vec<Vec<u16>>,
    kind: Kind,
}

/// 名前の列を引けなかった訳。
enum Lost {
    /// 無い。`nested` は途中が無い。
    Missing { nested: bool },
    /// 途中がファイル。
    BelowFile,
}

/// 畳んだ単位の列。
fn folded(name: &[u16]) -> Vec<u16> {
    let mut units = Vec::with_capacity(name.len());
    for &unit in name {
        units.push(fold_unit(unit));
    }
    units
}

/// ディレクトリ `dir` の中の名前とその種類。
fn children(state: &mut dyn Shell, dir: &HostPath) -> Result<Vec<(Wtf8, Kind)>, Halt> {
    let mut children = Vec::new();
    for entry in state.files().list(dir).map_err(Halt::Storage)? {
        let kind = match entry.kind {
            ListedKind::File { .. } => Kind::File,
            ListedKind::Directory => Kind::Directory,
        };
        children.push((entry.name, kind));
    }
    Ok(children)
}

/// 名前の列 `parts` を C: から引く。
///
/// # 契約
/// - 後: 大文字と小文字を区別せずに一つずつ引く。最後の名前が無ければ途中は有る @test(a_placed_file_is_found_in_any_case)
fn walk(state: &mut dyn Shell, parts: &[Vec<u16>]) -> Result<Result<Node, Lost>, Halt> {
    let mut node = Node { path: HostPath::new(Vec::new()), stored: Vec::with_capacity(parts.len()), kind: Kind::Directory };
    let mut left = parts.len();
    for part in parts {
        if node.kind == Kind::File {
            return Ok(Err(Lost::BelowFile));
        }
        left = left.saturating_sub(1);
        let wanted = folded(part);
        let mut matched = None;
        for (name, kind) in children(state, &node.path)? {
            let units = name.to_units();
            if folded(&units) == wanted {
                matched = Some((name, units, kind));
                break;
            }
        }
        let Some((name, units, kind)) = matched else { return Ok(Err(Lost::Missing { nested: left != 0 })) };
        node.path = node.path.child(name);
        node.stored.push(units);
        node.kind = kind;
    }
    Ok(Ok(node))
}

/// デスクトップのフォルダーの道筋の文字列。
pub(super) fn desktop(state: &dyn Shell) -> String {
    Folder::Desktop.path(state.word())
}

/// デスクトップのフォルダーの、C: からの名前の列。
fn desktop_parts(state: &dyn Shell) -> Vec<Vec<u16>> {
    let mut parts = Vec::new();
    for part in Folder::Desktop.parts(state.word()) {
        parts.push(part.encode_utf16().collect());
    }
    parts
}

/// 名前の列 `parts` がデスクトップのフォルダーかその中か。
fn on_desktop(state: &dyn Shell, parts: &[Vec<u16>]) -> bool {
    let desktop = desktop_parts(state);
    let Some(leading) = parts.get(..desktop.len()) else { return false };
    leading.iter().zip(&desktop).all(|(part, known)| folded(part) == folded(known))
}

/// 名前 `name` の項目を探す。
///
/// # 契約
/// - 拒む: 読めない名前、測っていない形の名前、デスクトップのフォルダーとその中 (測っていない)、ドライブが無くデスクトップに在る名前
/// - 後: 名前の形 ([`parse`]) と、記憶域に有るか @test(a_placed_file_is_found_in_any_case) @test(sake::guests shellitem::the_default_host_matches_windows)
pub(crate) fn seek(state: &mut dyn Shell, name: Va) -> Result<Sought, Halt> {
    let units = refuse_fault(guest(state).wide_string(name, MAX_NAME), Shell32Case::UnreadableItemName)?.ok_or_else(|| refused(Shell32Case::UnreadableItemName))?;
    let unmeasured = || refused(Shell32Case::UnmeasuredItemName);
    Ok(match parse(&units) {
        Parsed::Computer => Sought::Found(Item::Computer),
        Parsed::Drive => Sought::Found(Item::Drive),
        Parsed::Below(parts) if on_desktop(state, &parts) => return Err(unmeasured()),
        Parsed::Below(parts) => match walk(state, &parts)? {
            Ok(node) => Sought::Found(Item::Node(node.stored)),
            Err(Lost::Missing { nested }) => Sought::Missing { nested },
            Err(Lost::BelowFile) => Sought::Malformed(WinError::MORE_DATA),
        },
        Parsed::Relative { nested, parts } => {
            let mut all = desktop_parts(state);
            all.extend(parts);
            if walk(state, &all)?.is_ok() {
                return Err(unmeasured());
            }
            Sought::Missing { nested }
        }
        Parsed::NoDrive => Sought::NoDrive,
        Parsed::Malformed(error) => Sought::Malformed(error),
        Parsed::Unmeasured => return Err(unmeasured()),
    })
}

/// 道筋 `path` の種類 `kind` の項目の事実。
fn facts_of(state: &mut dyn Shell, path: &HostPath, kind: Kind) -> Result<Facts, Halt> {
    let folder = kind == Kind::Directory;
    let subfolders = folder && children(state, path)?.iter().any(|(_, kind)| *kind == Kind::Directory);
    let bits = attribute_bits(state.files(), path, kind);
    Ok(Facts { folder, subfolders, readonly: bits & READONLY != 0, hidden: bits & HIDDEN != 0, system: bits & SYSTEM != 0 })
}

/// 項目 `parts` のファイルかフォルダーの事実。作った後に消えていれば止める。
pub(super) fn facts(state: &mut dyn Shell, parts: &[Vec<u16>]) -> Result<Facts, Halt> {
    match walk(state, parts)? {
        Ok(node) => facts_of(state, &node.path, node.kind),
        Err(Lost::Missing { .. } | Lost::BelowFile) => Err(refused(Shell32Case::ItemGone)),
    }
}

/// フォルダー `parts` の中身の名前と事実。
///
/// # 契約
/// - 拒む: 無いフォルダーと、記憶域の失敗
/// - 後: 中の名前ごとに一つ @test(a_folder_lists_what_was_placed) @test(sake::guests seldir::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn entries(state: &mut dyn Shell, parts: &[Vec<u16>]) -> Result<Vec<Entry>, Halt> {
    let folder = match walk(state, parts)? {
        Ok(node) if node.kind == Kind::Directory => node.path,
        Ok(_) | Err(Lost::Missing { .. } | Lost::BelowFile) => return Err(refused(Shell32Case::ItemGone)),
    };
    let mut found = Vec::new();
    for (name, kind) in children(state, &folder)? {
        let units = name.to_units();
        let facts = facts_of(state, &folder.child(name), kind)?;
        found.push(Entry { name: units, folder: facts.folder, hidden: facts.hidden, system: facts.system, subfolders: facts.subfolders });
    }
    Ok(found)
}
