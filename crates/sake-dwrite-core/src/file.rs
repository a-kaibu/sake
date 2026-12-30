//! 書体のファイル (IDWriteFontFile) と、道筋を答える読み手 (IDWriteLocalFontFileLoader) の、鍵と方法。
//!
//! ファイルの鍵は、ファイルの書き込みの時刻の FILETIME 8 バイトの後に、道筋を終わりの 0 まで並べた UTF-16。書体の置き場所
//! (C:\\WINDOWS\\FONTS) の下の道筋は、印 `*` と名前に縮める (Windows 実機 guest/dwobj.golden・dwkey.golden の key)。

use core::iter;

pub mod analyze;
pub mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 置き場所の下の名前だけを持つ鍵の印。
const SYSTEM_PLACE: u16 = 0x2A;
/// 書体の置き場所。
const PLACE: &str = "C:\\WINDOWS\\FONTS\\";
/// DWRITE_E_FILEFORMAT 系の、読めない鍵の失敗。
const BAD_KEY: u32 = 0x8898_5007;
/// DWRITE_FONT_FILE_TYPE_TRUETYPE。
const TRUETYPE_FILE: u32 = 2;
/// DWRITE_FONT_FILE_TYPE_OPENTYPE_COLLECTION。
const COLLECTION_FILE: u32 = 3;
/// DWRITE_FONT_FACE_TYPE_OPENTYPE_COLLECTION。
const COLLECTION_FACE: u32 = 2;

/// 書き込みの時刻が `time` で、道筋が `path` のファイルの鍵。
///
/// # 契約
/// - 後: 時刻 8 バイト、道筋、終わりの 0。書体の置き場所の下の道筋は、印と名前に縮める @kani(dwrite_written_keys) @kani(dwrite_file_keys) @test(a_key_names_its_file) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwkey::the_default_host_matches_windows)
#[must_use]
pub fn key_of(time: u64, path: &str) -> Vec<u8> {
    let mut units: Vec<u16> = match path.strip_prefix(PLACE) {
        Some(name) => iter::once(SYSTEM_PLACE).chain(name.encode_utf16()).collect(),
        None => path.encode_utf16().collect(),
    };
    units.push(0);
    let mut key = time.to_le_bytes().to_vec();
    key.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    key
}

/// 鍵 `key` の時刻と道筋。
///
/// # 契約
/// - 拒む: 時刻の後が UTF-16 の並びでないか、0 で終わらなければ `None`
/// - 後: 書き込みの時刻と、初めの 0 までの道筋。初めの印は書体の置き場所に替える @kani(dwrite_written_keys) @kani(dwrite_file_keys) @test(a_key_names_its_file) @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwkey::the_default_host_matches_windows)
#[must_use]
pub fn read_key(key: &[u8]) -> Option<(u64, Vec<u16>)> {
    let (time, rest) = key.split_first_chunk::<8>()?;
    let (pairs, odd) = rest.as_chunks();
    if !odd.is_empty() {
        return None;
    }
    if pairs.last() != Some(&[0; 2]) {
        return None;
    }
    let text: Vec<u16> = pairs.iter().map(|pair| u16::from_le_bytes(*pair)).take_while(|unit| *unit != 0).collect();
    let path = match text.split_first() {
        Some((&SYSTEM_PLACE, name)) => {
            let mut path: Vec<u16> = PLACE.encode_utf16().collect();
            path.extend_from_slice(name);
            path
        }
        _ => text,
    };
    Some((u64::from_le_bytes(*time), path))
}

/// 実体の種類 `face` (DWRITE_FONT_FACE_TYPE) の書体を持つファイルの種類 (DWRITE_FONT_FILE_TYPE)。
///
/// # 契約
/// - 後: 書体の集まりの実体なら集まり、他は一つの書体 @kani(dwrite_file_kinds)
#[must_use]
pub const fn file_kind(face: u32) -> u32 {
    if face == COLLECTION_FACE { COLLECTION_FILE } else { TRUETYPE_FILE }
}
