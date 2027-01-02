//! 道筋の名前の列と ITEMIDLIST。

use sake_winapi::encoding::Encoding;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, refuse_fault};

use super::{BrowseCase, refused};
use crate::item::Item;
use crate::itemlist::{append_item, item_at};

/// 読む項目の数の上限。
const MOST_ITEMS: usize = 16;
/// 読む文字の数の上限。
const MOST_UNITS: u32 = 4096;

/// `C:\a\b` の形の道筋のバイトの、根からの名前の列。
///
/// # 契約
/// - 拒む: C: の根からでない道筋と、ASCII でない字は `None`
/// - 後: `\` で分けた名前 (末尾の空は除く) @test(tests::a_path_splits_into_its_names)
#[must_use]
pub fn parts_of(path: &[u8]) -> Option<Vec<Vec<u16>>> {
    let (drive, rest) = path.split_first_chunk::<3>()?;
    if !drive[0].eq_ignore_ascii_case(&b'c') || drive[1] != b':' || drive[2] != b'\\' || !path.is_ascii() {
        return None;
    }
    let mut parts = Vec::new();
    let mut part = Vec::new();
    for &byte in rest {
        if byte == b'\\' {
            parts.push(std::mem::take(&mut part));
        } else {
            part.push(u16::from(byte));
        }
    }
    if !part.is_empty() {
        parts.push(part);
    }
    Some(parts)
}

/// 大文字と小文字の違いを除いて同じ名前か。
///
/// # 契約
/// - 後: ASCII の字は大文字と小文字を区別しない @test(tests::names_compare_without_case)
#[must_use]
pub fn same_name(one: &[u16], other: &[u16]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(&one, &other)| upper(one) == upper(other))
}

/// ASCII の小文字を大文字にする。
pub(super) fn upper(unit: u16) -> u16 {
    match u8::try_from(unit) {
        Ok(byte) => u16::from(byte.to_ascii_uppercase()),
        Err(_) => unit,
    }
}

/// 名前の列の項目の ITEMIDLIST。
///
/// # 契約
/// - 拒む: ASCII でない名前は [`BrowseCase::Name`]
/// - 後: C: の下の項目の一覧 @test(tests::a_path_splits_into_its_names)
pub(super) fn id_list(parts: &[Vec<u16>]) -> Result<Vec<u8>, Halt> {
    let item = if parts.is_empty() { Item::Drive } else { Item::Node(parts.to_vec()) };
    item.id_list().ok_or_else(|| refused(BrowseCase::Name))
}

/// ゲストの ITEMIDLIST `list` の道筋の名前の列。
///
/// # 契約
/// - 拒む: 読めない一覧、sake が作っていない一覧、道筋の無い一覧は `End`
/// - 後: 道筋の名前 @test(sake::guests shbrowse::the_default_host_matches_windows)
pub(super) fn parts_in(guest: &mut Guest<'_>, list: u32) -> Result<Vec<Vec<u16>>, Halt> {
    let mut path = Vec::new();
    let mut at = Va::new(list);
    for _ in 0..MOST_ITEMS {
        let size = u16::from_le_bytes(refuse_fault(guest.read::<2>(at), BrowseCase::Unreadable)?);
        if size == 0 {
            return parts_of(&path).ok_or_else(|| refused(BrowseCase::DriveRoot));
        }
        let item = item_at(at.get(), size);
        let body = refuse_fault(guest.read_vec(Va::new(item.body), item.len), BrowseCase::Unreadable)?;
        append_item(&mut path, &body).ok_or_else(|| refused(BrowseCase::Unreadable))?;
        at = Va::new(item.next);
    }
    Err(refused(BrowseCase::Unreadable))
}

/// 番地 `at` の、終わりの 0 を含めない文字列の単位。NULL は空。
///
/// # 契約
/// - 拒む: 読めないか長すぎる文字列は [`BrowseCase::Unreadable`]
/// - 後: 単位の列 @test(sake::guests shbrowse::the_default_host_matches_windows)
pub(super) fn text_at(guest: &mut Guest<'_>, at: u32, encoding: Encoding) -> Result<Vec<u16>, Halt> {
    let mut units = Vec::new();
    if at == 0 {
        return Ok(units);
    }
    for index in 0..MOST_UNITS {
        let unit = match encoding {
            Encoding::Wide => u16::from_le_bytes(refuse_fault(guest.read::<2>(Va::new(at.wrapping_add(index.wrapping_mul(2)))), BrowseCase::Unreadable)?),
            Encoding::Ansi => u16::from(u8::from_le_bytes(refuse_fault(guest.read::<1>(Va::new(at.wrapping_add(index))), BrowseCase::Unreadable)?)),
        };
        if unit == 0 {
            return Ok(units);
        }
        units.push(unit);
    }
    Err(refused(BrowseCase::Unreadable))
}
