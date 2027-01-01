//! SHGFI_ATTRIBUTES が在るものについて答える SFGAO の立つ所 (guest/shattr.golden)。
//!
//! Windows 実機で測った規則:
//! - ファイルは、写せる・移せる・つなげる・名前を変えられる・消せる・特性がある・落とし先になる・ストリーム・ファイルシステム。
//!   ショートカットの拡張子 (`lnk` `url` `pif` `website`) は LINK、書庫の拡張子は FOLDER と BROWSABLE が足される。
//!   `library-ms` と `search-ms` は、それぞれ決まった組になる。
//! - 読み取り専用のファイルは READONLY、隠しは HIDDEN・NONENUMERATED・GHOSTED、システムは SYSTEM が足される。
//! - ディレクトリは、隠しの三つの他は、読み取り専用もシステムも足されない。中に、隠しでないフォルダー (ディレクトリと、FOLDER を
//!   持つファイル) が在れば HASSUBFOLDER が足される。
//! - ドライブの根は、移せると消せるが無い。

use crate::fileinfo::names;
use sake_kernel32_core::files::attributes::{HIDDEN, READONLY, SYSTEM};

#[cfg(test)]
mod tests;

const CAN_COPY: u32 = 0x1;
const CAN_MOVE: u32 = 0x2;
const CAN_LINK: u32 = 0x4;
const STORAGE: u32 = 0x8;
const CAN_RENAME: u32 = 0x10;
const CAN_DELETE: u32 = 0x20;
const HAS_PROPERTY_SHEET: u32 = 0x40;
const DROP_TARGET: u32 = 0x100;
const SFGAO_SYSTEM: u32 = 0x1000;
const GHOSTED: u32 = 0x8000;
const LINK: u32 = 0x1_0000;
const SFGAO_READONLY: u32 = 0x4_0000;
const SFGAO_HIDDEN: u32 = 0x8_0000;
const NON_ENUMERATED: u32 = 0x10_0000;
const STREAM: u32 = 0x40_0000;
const STORAGE_ANCESTOR: u32 = 0x80_0000;
const BROWSABLE: u32 = 0x800_0000;
const FILE_SYSTEM_ANCESTOR: u32 = 0x1000_0000;
const FOLDER: u32 = 0x2000_0000;
const FILE_SYSTEM: u32 = 0x4000_0000;
const HAS_SUBFOLDER: u32 = 0x8000_0000;

/// ドライブの根の組 (HASSUBFOLDER の他)。
const ROOT: u32 = FILE_SYSTEM | FOLDER | FILE_SYSTEM_ANCESTOR | STORAGE_ANCESTOR | CAN_COPY | CAN_LINK | STORAGE | CAN_RENAME | HAS_PROPERTY_SHEET | DROP_TARGET;
/// ディレクトリの組 (HASSUBFOLDER の他)。
const DIRECTORY: u32 = ROOT | CAN_MOVE | CAN_DELETE;
/// ファイルの組。
const FILE: u32 = FILE_SYSTEM | STREAM | CAN_COPY | CAN_MOVE | CAN_LINK | CAN_RENAME | CAN_DELETE | HAS_PROPERTY_SHEET | DROP_TARGET;
/// `library-ms` の組。
const LIBRARY: u32 = HAS_SUBFOLDER | FILE_SYSTEM | FOLDER | FILE_SYSTEM_ANCESTOR | BROWSABLE | STORAGE_ANCESTOR | STREAM | CAN_COPY | CAN_MOVE | CAN_LINK | STORAGE | CAN_RENAME | CAN_DELETE | HAS_PROPERTY_SHEET;
/// `search-ms` の組。
const SEARCH: u32 = LIBRARY & !STORAGE;

/// 書庫としてフォルダーになる拡張子。
const ARCHIVES: [&[u8]; 13] = [b"zip", b"cab", b"7z", b"rar", b"tar", b"gz", b"tgz", b"bz2", b"tbz2", b"xz", b"txz", b"zst", b"tzst"];
/// ショートカットになる拡張子。
const LINKS: [&[u8]; 4] = [b"lnk", b"url", b"pif", b"website"];

/// 名前 `name` のファイルの組 (読み取り専用・隠し・システムの他)。
fn of_file(name: &[u8]) -> u32 {
    let extension = names::split(name).and_then(|(_, extension)| extension);
    let is = |wanted: &[u8]| extension.is_some_and(|extension| extension.eq_ignore_ascii_case(wanted));
    let among = |list: &[&[u8]]| list.iter().any(|&wanted| is(wanted));
    if is(b"library-ms") {
        LIBRARY
    } else if is(b"search-ms") {
        SEARCH
    } else if among(&ARCHIVES) {
        FILE | FOLDER | BROWSABLE
    } else if among(&LINKS) {
        FILE | LINK
    } else {
        FILE
    }
}

/// 名前 `name` のものが、FOLDER を持つか (ディレクトリか、書庫などのファイル)。
///
/// # 契約
/// - 後: ディレクトリか、[`bits`] の FOLDER が立つファイル @test(prop_folders_are_those_with_the_folder_bit)
#[must_use]
pub fn is_folder(name: &[u8], directory: bool) -> bool {
    directory || of_file(name) & FOLDER != 0
}

/// 隠しの属性に対する組。
const fn hidden(attributes: u32) -> u32 {
    if attributes & HIDDEN != 0 { SFGAO_HIDDEN | NON_ENUMERATED | GHOSTED } else { 0 }
}

/// 中にフォルダーの在るときの組。
const fn subfolder(has: bool) -> u32 {
    if has { HAS_SUBFOLDER } else { 0 }
}

/// 名前 `name` のファイル (属性 `attributes`) の組。
///
/// # 契約
/// - 後: 拡張子の組と、属性の組 @test(prop_file_attributes_add_their_own_bits)
#[must_use]
pub fn file(name: &[u8], attributes: u32) -> u32 {
    let read_only = if attributes & READONLY != 0 { SFGAO_READONLY } else { 0 };
    let system = if attributes & SYSTEM != 0 { SFGAO_SYSTEM } else { 0 };
    of_file(name) | read_only | system | hidden(attributes)
}

/// 属性 `attributes` のディレクトリの組。`has` は隠しでないフォルダーが中に在るか。
///
/// # 契約
/// - 後: 隠しと中のフォルダーの他は、属性で変わらない @test(prop_directories_only_show_hidden_and_subfolders)
#[must_use]
pub const fn directory(attributes: u32, has: bool) -> u32 {
    DIRECTORY | hidden(attributes) | subfolder(has)
}

/// ドライブの根の組。`has` は [`directory`] と同じ。
///
/// # 契約
/// - 後: ディレクトリの組から CANMOVE と CANDELETE を除いたもの @test(prop_directories_only_show_hidden_and_subfolders)
#[must_use]
pub const fn root(has: bool) -> u32 {
    ROOT | subfolder(has)
}
