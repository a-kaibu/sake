//! ファイルの情報の欄の並び (WIN32_FILE_ATTRIBUTE_DATA・BY_HANDLE_FILE_INFORMATION)。

use sake_kernel32_core::files::attributes::{Attributes, Marks};
use sake_kernel32_core::files::seek::split;

use crate::stamps::Stamp;

/// C: のボリュームの番号 (実機では装置ごとに違うので、0 でない決まった値)。
pub const VOLUME_SERIAL: u32 = 0x5A4B_4531;

/// FILE_ATTRIBUTE_NORMAL。
const NORMAL: u32 = 0x80;

/// 名前の数 (sake の記憶域はハードリンクを作らない)。
pub const LINKS: u32 = 1;

/// 覚えている印 `marks` の名前をファイルとして見た GetFileAttributesA の答え。覚えていなければ作った直後のファイルと同じ
/// ARCHIVE (guest/tmpattr.golden・guest/fileattr.golden)。
///
/// # 契約
/// - 後: ファイルの印なら [`Attributes::file_bits`]、他は 0x20 @test(sake::guests fileattr::the_default_host_matches_windows) @kani(file_attribute_bits_of_files)
#[must_use]
pub const fn file_bits(marks: Option<Marks>) -> u32 {
    Marks::file_or(marks, Attributes::FRESH_FILE).file_bits()
}

/// 覚えている印 `marks` の名前をディレクトリとして見た GetFileAttributesA の答え。覚えていなければ DIRECTORY だけ。
///
/// # 契約
/// - 後: ディレクトリの印なら [`Attributes::directory_bits`]、他は 0x10 @test(sake::guests fileattr::the_default_host_matches_windows) @kani(file_attribute_bits_of_files)
#[must_use]
pub const fn directory_bits(marks: Option<Marks>) -> u32 {
    match marks {
        Some(Marks::Directory(marks)) => marks.directory_bits(),
        Some(Marks::File(_)) | None => Attributes::FRESH_DIRECTORY.directory_bits(),
    }
}

/// 作った・触れた・書いた時刻の並び (FILETIME 三つの DWORD、下の半分が先)。
///
/// # 契約
/// - 後: 作った時刻、触れた時刻、書いた時刻の順の、下と上の半分 @kani(stat_fields)
#[must_use]
pub fn times(stamp: Stamp) -> [u32; 6] {
    let [(a, b), (c, d), (e, f)] = [stamp.created, stamp.accessed, stamp.written].map(split);
    [a, b, c, d, e, f]
}

/// WIN32_FILE_ATTRIBUTE_DATA の欄。
///
/// # 契約
/// - 後: 属性、三つの時刻、長さの上と下の半分 @kani(stat_fields)
#[must_use]
pub fn attribute_data(attributes: u32, stamp: Stamp, len: u64) -> [u32; 9] {
    let [a, b, c, d, e, f] = times(stamp);
    let (low, high) = split(len);
    [attributes, a, b, c, d, e, f, high, low]
}

/// BY_HANDLE_FILE_INFORMATION に書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listing {
    /// 属性。
    pub attributes: u32,
    /// 時刻と番号。
    pub stamp: Stamp,
    /// 長さ。
    pub len: u64,
    /// 名前の数。
    pub links: u32,
}

/// パイプの端の情報に書くもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PipeListing {
    /// 長さに見える数。
    pub len: u64,
    /// ファイルの番号。
    pub number: u64,
}

/// BY_HANDLE_FILE_INFORMATION の欄。
///
/// # 契約
/// - 後: 属性、三つの時刻、ボリュームの番号、長さの上と下の半分、名前の数 `links`、ファイルの番号の上と下の半分 @kani(stat_fields)
#[must_use]
pub fn handle_information(Listing { attributes, stamp, len, links }: Listing) -> [u32; 13] {
    let [attributes, a, b, c, d, e, f, high, low] = attribute_data(attributes, stamp, len);
    let (number_low, number_high) = split(stamp.number);
    [attributes, a, b, c, d, e, f, VOLUME_SERIAL, high, low, links, number_high, number_low]
}

/// パイプの端の BY_HANDLE_FILE_INFORMATION の欄。
///
/// # 契約
/// - 後: 属性は FILE_ATTRIBUTE_NORMAL、三つの時刻とボリュームの番号は 0、長さの上と下の半分、名前の数 1、番号の上と下の半分 @kani(stat_fields) @test(sake::guests pipedup::the_default_host_matches_windows)
#[must_use]
pub fn pipe_information(PipeListing { len, number }: PipeListing) -> [u32; 13] {
    let ((low, high), (number_low, number_high)) = (split(len), split(number));
    [NORMAL, 0, 0, 0, 0, 0, 0, 0, high, low, LINKS, number_high, number_low]
}

/// DWORD の並び `fields` のバイト。
///
/// # 契約
/// - 後: 各々のリトルエンディアンの 4 バイトを並べたもの @test(sake::guests attrex::the_default_host_matches_windows)
#[must_use]
pub fn bytes_of(fields: &[u32]) -> Vec<u8> {
    fields.iter().flat_map(|field| field.to_le_bytes()).collect()
}
