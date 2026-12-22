//! レジストリのキーの名前を `\\` で区切ってたどる (RegOpenKeyA・RegOpenKeyExA・RegCreateKeyExA・RegDeleteKeyA)。
//! 開くときの区切りの読み方は Windows 実機 (808、guest/regslash.golden) で測った。

use super::tree::{KeyId, Known, Registry, folded, units};
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::Advapi32Case;
use crate::win::state;

/// 名前の区切り `\`。
pub(super) const BACKSLASH: u16 = 0x5C;

/// 名前の区切りの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spelling {
    /// 開く (RegOpenKeyA・RegOpenKeyExA): 終わりの `\` と続いた `\\` の空の区切りは飛ばす (guest/regslash.golden の
    /// trail_*・double)。先頭の `\` は RegOpenKeyExA が ERROR_BAD_PATHNAME で先に答える。
    Open,
    /// 作る・消す: 空の区切りは測っていない。
    Strict,
}

/// 名前の並びの一つ。
///
/// # 契約
/// - 拒む: 先頭の `\` (どちらの読み方も、ここへ来るものは測っていない)、`Strict` の空の区切り (`\\` か終わりの `\`) なら `End`
/// - 後: `\` で区切った名前の並び (`Open` は空の区切りを除く) @test(sake::guests regslash::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (区切るだけ)
#[flux_rs::spec(fn(&str, &[u16], Spelling) -> Result<Vec<&[u16]>, End>)]
pub(super) fn parts<'a>(api: &'static str, name: &'a [u16], spelling: Spelling) -> Result<Vec<&'a [u16]>, End> {
    if name.first() == Some(&BACKSLASH) {
        return Err(unsupported(api, Advapi32Case::KeyNameLeadingBackslash));
    }
    let mut list = Vec::new();
    for part in name.split(|unit| *unit == BACKSLASH) {
        match segment(spelling, part.is_empty()) {
            Some(true) => list.push(part),
            Some(false) => {}
            None => return Err(unsupported(api, Advapi32Case::KeyNameEmptySegment)),
        }
    }
    Ok(list)
}

/// 区切りの一つ (空なら `empty`) の扱い。
///
/// # 契約
/// - 拒む: `Strict` の空の区切りなら `None`
/// - 後: 空でなければ残す (`true`)、`Open` の空の区切りは飛ばす (`false`) @kani(registry_name_segments) @test(sake::guests regslash::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Spelling, bool) -> Option<bool>)]
#[must_use]
pub(super) const fn segment(spelling: Spelling, empty: bool) -> Option<bool> {
    match (empty, spelling) {
        (false, _) => Some(true),
        (true, Spelling::Open) => Some(false),
        (true, Spelling::Strict) => None,
    }
}

/// 子を探す。知らない子を通るかも確かめる。
///
/// # 契約
/// - 拒む: 無いキー、中身を測っていない (Windows の持つ [`Known::Partial`]・[`Known::Values`] の) キーの並べていない子なら `End`
/// - 後: 大文字と小文字を区別せずに一致する子。無いと測った子を含め、無ければ `None` @test(sake::guests cpukey::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&Registry, &str, KeyId, &[u16]) -> Result<Option<KeyId>, End>)]
pub(super) fn child(registry: &Registry, api: &'static str, parent: KeyId, name: &[u16]) -> Result<Option<KeyId>, End> {
    let node = registry.node(parent).ok_or(state("レジストリのキー"))?;
    match (node.children.get(&folded(name)), node.known) {
        (Some(id), _) => Ok(Some(*id)),
        (None, Known::Partial) if node.missing.iter().any(|missing| folded(&units(missing)) == folded(name)) => Ok(None),
        (None, Known::All | Known::Names) => Ok(None),
        (None, Known::Values | Known::Partial) => Err(unsupported(api, Advapi32Case::UnmeasuredWindowsSubkey)),
    }
}

/// 名前の並び (`\` で区切る) をたどる。
///
/// # 契約
/// - 拒む: [`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の並びを `spelling` で読んだ先のキー (空の名前は `from`)。無ければ `None`
///
/// 篩型で絞らない: 名前はどの長さでも (区切って比べるだけ)
#[flux_rs::spec(fn(&Registry, &str, KeyId, &[u16], Spelling) -> Result<Option<KeyId>, End>)]
pub(super) fn walk(registry: &Registry, api: &'static str, from: KeyId, name: &[u16], spelling: Spelling) -> Result<Option<KeyId>, End> {
    if name.is_empty() {
        return Ok(Some(from));
    }
    let mut at = from;
    for part in parts(api, name, spelling)? {
        match child(registry, api, at, part)? {
            Some(id) => at = id,
            None => return Ok(None),
        }
    }
    Ok(Some(at))
}
