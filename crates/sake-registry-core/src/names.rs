//! レジストリのキーの名前を `\\` で区切ってたどる (RegOpenKeyA・RegOpenKeyExA・RegCreateKeyExA・RegDeleteKeyA)。
//! 開くときの区切りの読み方は Windows 実機 (808、guest/regslash.golden) で測った。

#[cfg(test)]
mod tests;

use sake_kernel32_core::handles::key::KeyId;
use sake_winapi::step::Halt;

use crate::cases::RegistryCase;
use crate::keys::{lost, refused};
use crate::tree::{Known, Registry, folded, units};

/// 名前の区切り `\`。
pub const BACKSLASH: u16 = 0x5C;
/// Inno Setup の作るアンインストールの鍵の名前の終わり (`_is1`)。
const INNO_KEY: [u16; 4] = [0x5F, 0x69, 0x73, 0x31];

/// 名前の区切りの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spelling {
    /// 開く (RegOpenKeyA・RegOpenKeyExA): 終わりの `\` と続いた `\\` の空の区切りは飛ばす (guest/regslash.golden の
    /// trail_*・double)。先頭の `\` は RegOpenKeyExA が ERROR_BAD_PATHNAME で先に答える。
    Open,
    /// 作る・消す: 空の区切りは測っていない。
    Strict,
}

/// 名前の並びの一つ。
///
/// # 契約
/// - 拒む: 先頭の `\` (どちらの読み方も、ここへ来るものは測っていない)、`Strict` の空の区切り (`\\` か終わりの `\`) 
/// - 後: `\` で区切った名前の並び (`Open` は空の区切りを除く) @test(sake::guests regslash::the_default_host_matches_windows)
pub(crate) fn parts(name: &[u16], spelling: Spelling) -> Result<Vec<&[u16]>, Halt> {
    if name.first() == Some(&BACKSLASH) {
        return Err(refused(RegistryCase::KeyNameLeadingBackslash));
    }
    let mut list = Vec::new();
    for part in name.split(|unit| *unit == BACKSLASH) {
        match segment(spelling, part.is_empty()) {
            Some(true) => list.push(part),
            Some(false) => {}
            None => return Err(refused(RegistryCase::KeyNameEmptySegment)),
        }
    }
    Ok(list)
}

/// 区切りの一つ (空なら `empty`) の扱い。
///
/// # 契約
/// - 拒む: `Strict` の空の区切りなら `None`
/// - 後: 空でなければ残す (`true`)、`Open` の空の区切りは飛ばす (`false`) @kani(registry_name_segments) @test(sake::guests regslash::the_default_host_matches_windows)
pub(crate) const fn segment(spelling: Spelling, empty: bool) -> Option<bool> {
    match (empty, spelling) {
        (false, _) => Some(true),
        (true, Spelling::Open) => Some(false),
        (true, Spelling::Strict) => None,
    }
}

/// 子を探す。知らない子を通るかも確かめる。
pub(crate) fn child(registry: &Registry, parent: KeyId, name: &[u16]) -> Result<Option<KeyId>, Halt> {
    let node = registry.node(parent).ok_or(lost())?;
    match (registry.child(parent, name), node.known) {
        (Some(id), _) => Ok(Some(id)),
        (None, Known::Partial) if node.missing.iter().any(|missing| folded(&units(missing)) == folded(name)) => Ok(None),
        (None, Known::All | Known::Names) => Ok(None),
        (None, Known::Listed(list)) if !list.holds(&folded(name)) => Ok(None),
        (None, Known::Installed) if name.ends_with(&INNO_KEY) => Ok(None),
        (None, Known::Values | Known::Partial | Known::Listed(_) | Known::Installed) => Err(refused(RegistryCase::UnmeasuredWindowsSubkey)),
    }
}

/// 名前の並び (`\` で区切る) をたどる。
pub(crate) fn walk(registry: &Registry, from: KeyId, name: &[u16], spelling: Spelling) -> Result<Option<KeyId>, Halt> {
    if name.is_empty() {
        return Ok(Some(from));
    }
    let mut at = from;
    for part in parts(name, spelling)? {
        match child(registry, at, part)? {
            Some(id) => at = id,
            None => return Ok(None),
        }
    }
    match registry.node(at).ok_or(lost())?.known {
        Known::Installed => Err(refused(RegistryCase::UnmeasuredWindowsSubkey)),
        Known::All | Known::Values | Known::Names | Known::Partial | Known::Listed(_) => Ok(Some(at)),
    }
}
