//! 名前の拡張子から決まる、型の名前と表示する名前 (guest/shinfo.golden)。
//!
//! Windows 実機で測った規則:
//! - 見るのは最後の `\` の後ろから終わりの `.` を除いた部分。拡張子はその最後の `.` の後ろ (`/` では分けない)。
//! - 型の名前は、Windows に初めからある拡張子は表の名前、他の拡張子は大文字にした拡張子と `File`、拡張子が無ければ `File`。
//!   ディレクトリは `File folder`、ドライブの根は `Local Disk`。
//! - 表示する名前は、表で隠すとした拡張子を除いた部分。他の拡張子とディレクトリの名前はそのまま。
//! - 大文字と小文字は型の名前に関わらず、表示する名前は渡した (在るものは在る名前の) まま。

#[cfg(test)]
mod tests;
mod types;

use types::TYPES;

/// 表示する名前で拡張子を隠すか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extension {
    /// 隠す。
    Hidden,
    /// 隠さない。
    Shown,
}

/// 名前がドライブの根 (`X:` か `X:\`) か。
///
/// # 契約
/// - 後: ドライブの根なら真 @test(prop_names_split_by_backslash_and_extension)
#[must_use]
pub const fn is_root(name: &[u8]) -> bool {
    matches!(name, [drive, b':'] | [drive, b':', b'\\'] if drive.is_ascii_alphabetic())
}

/// 名前の最後の部分 (終わりの `.` を除く) と、その拡張子。
///
/// # 契約
/// - 拒む: 最後の部分が空か `.` だけなら `None`
/// - 後: 最後の `\` の後ろと、その最後の `.` の後ろ @test(prop_names_split_by_backslash_and_extension)
#[must_use]
pub fn split(name: &[u8]) -> Option<(&[u8], Option<&[u8]>)> {
    let mut leaf = name.rsplit(|&byte| byte == b'\\').next()?;
    while let Some(rest) = leaf.strip_suffix(b".") {
        leaf = rest;
    }
    if leaf.is_empty() {
        return None;
    }
    let mut parts = leaf.rsplitn(2, |&byte| byte == b'.');
    let last = parts.next()?;
    Some((leaf, parts.next().is_some().then_some(last)))
}

/// 表の拡張子。
fn listed(extension: &[u8]) -> Option<(&'static str, Extension)> {
    let lower = extension.to_ascii_lowercase();
    let at = TYPES.binary_search_by(|(known, _, _)| known.as_bytes().cmp(&lower)).ok()?;
    TYPES.get(at).map(|&(_, name, hidden)| (name, hidden))
}

/// ファイルの型の名前。
///
/// # 契約
/// - 拒む: ASCII でない拡張子は `None`
/// - 後: 表の名前、他は大文字にした拡張子と ` File`、拡張子が無ければ `File` @test(prop_unlisted_types_name_their_extension)
#[must_use]
pub fn type_name(extension: Option<&[u8]>) -> Option<Vec<u8>> {
    let Some(extension) = extension else {
        return Some(b"File".to_vec());
    };
    if let Some((name, _)) = listed(extension) {
        return Some(name.as_bytes().to_vec());
    }
    if !extension.is_ascii() {
        return None;
    }
    let mut name = extension.to_ascii_uppercase();
    name.extend_from_slice(b" File");
    Some(name)
}

/// ファイルの表示する名前: 最後の部分 `leaf` から、隠す拡張子を除く。
///
/// # 契約
/// - 拒む: 隠す拡張子だけの名前 (`.txt` など。測っていない) は `None`
/// - 後: 隠す拡張子を `.` ごと除いた部分 @test(prop_unlisted_types_name_their_extension)
#[must_use]
pub fn display_name<'a>(leaf: &'a [u8], extension: Option<&[u8]>) -> Option<&'a [u8]> {
    let Some(extension) = extension.filter(|extension| listed(extension).is_some_and(|(_, hidden)| hidden == Extension::Hidden)) else {
        return Some(leaf);
    };
    let kept = leaf.len().checked_sub(extension.len())?.checked_sub(1)?;
    leaf.get(..kept).filter(|kept| !kept.is_empty())
}
