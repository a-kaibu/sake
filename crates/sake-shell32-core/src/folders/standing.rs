//! CSIDL の番号の行き先。

use super::Folder;

/// 道筋の無いフォルダー (CSIDL_DRIVES)。
const DRIVES: u32 = 0x11;
/// 道筋の無いフォルダー (CSIDL_NETWORK)。
const NETWORK: u32 = 0x12;
/// Windows に無い、測った番号。
const UNKNOWN: [u32; 2] = [0x3F, 0x7F];

/// 番号の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// 道筋のあるフォルダー。
    Folder(Folder),
    /// インターネットやコントロール パネルなどの仮想のフォルダー (ITEMIDLIST の項目の数)。
    Virtual(u8),
    /// ドライブの一覧。
    Drives,
    /// ネットワーク。
    Network,
    /// Windows に無い番号。
    Unknown,
}

/// 旗を除いた CSIDL の番号 `number` の行き先。測っていない番号は `None`。
///
/// # 契約
/// - 後: 道筋のある番号は [`Folder::of_csidl`]、仮想のフォルダーは [`Folder::virtual_items`] @test(every_number_has_one_place) @test(sake::guests knownfolders::the_default_host_matches_windows)
pub(crate) fn place(number: u32) -> Option<Place> {
    if let Some(folder) = Folder::of_csidl(number) {
        return Some(Place::Folder(folder));
    }
    if let Some(items) = Folder::virtual_items(number) {
        return Some(Place::Virtual(items));
    }
    match number {
        DRIVES => Some(Place::Drives),
        NETWORK => Some(Place::Network),
        _ if UNKNOWN.contains(&number) => Some(Place::Unknown),
        _ => None,
    }
}
