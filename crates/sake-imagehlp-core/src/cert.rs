//! 実行ファイルの証明書の表 (セキュリティのディレクトリ) を読み、項目を足し、外す。
//!
//! 全て Windows 実機 (guest/imagecert.golden) で測った。Windows の関数は三つの歩き方を使う。
//! - 数える (ImageEnumerateCertificates): 表の位置を 8 の倍数へ上げてから、項目ごとに 8 バイトの見出しを読む。長さ 0 の項目は失敗。
//! - 見出しと中身 (ImageGetCertificateHeader・Data・Remove): 表の位置から、項目の終わりを 8 の倍数へ上げて次へ進む。表はファイルの終わりで終わる。
//! - 足す (ImageAddCertificate): 表の中の項目を数え、表の終わりに中身を差し込む。後ろに残るバイトは後ろへずれる。

mod change;
mod walk;

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_pe::u32_at;

use crate::checksum::NEW_HEADER;

/// 見出しの版の欄の、`PE` の見出しからの位置。
const MAGIC: usize = 24;

/// 項目の見出しのバイト数。
const HEADER: usize = 8;

/// ImageGetCertificateHeader の写すバイト数 (WIN_CERTIFICATE の大きさ)。
pub const COPIED: usize = 12;

/// 全ての型 (CERT_SECTION_TYPE_ANY)。
const ANY: u32 = 0xFF;

/// Windows の測っていない使い方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unmeasured {
    /// ファイルより長い表に項目を足す。
    AddBeyondFile,
    /// 検査和を作れない像 (奇数の位置の見出しと奇数の長さ)。
    Checksum,
    /// 4 GiB を超える像や表。
    Size,
    /// 5 から 0xFD の型の数え方。
    Type,
}

/// 引数の型の指定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// 全ての型。
    Any,
    /// この型の項目。
    Only(u16),
    /// 受けない値 (0xFE と 0xFF より大きい値)。
    Refused,
}

impl Wanted {
    /// 型の引数 `value`。引数は WORD なので、下の 16 ビットだけを読む。
    ///
    /// # Errors
    ///
    /// 測っていない型。
    pub fn of(value: u32) -> Result<Self, Unmeasured> {
        match value & 0xFFFF {
            ANY => Ok(Self::Any),
            kind @ 0..=4 => Ok(u16::try_from(kind).ok().map(Self::Only).absent(Absent::OutOfRange, Self::Refused)),
            5..=0xFD => Err(Unmeasured::Type),
            _ => Ok(Self::Refused),
        }
    }
}

/// 数えた答え。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Enumerated {
    /// 合う項目の番号。
    Counted(Vec<u32>),
    /// 表が壊れている: 数は 0 を書き、それまでの番号を書いて ERROR_INVALID_PARAMETER。
    Broken(Vec<u32>),
    /// 表がファイルの終わりで終わらない: 何も書かず ERROR_BAD_EXE_FORMAT。
    Trailing,
    /// 受けない型: 何も書かず ERROR_INVALID_PARAMETER。
    Refused,
}

/// 表の項目の位置と長さ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// ファイルの中の位置。
    pub at: usize,
    /// `dwLength`。
    pub length: u32,
}

/// 足した、または外した像。失敗でも Windows はファイルを書き直すことがある。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    /// 新しいファイル。
    pub file: Vec<u8>,
    /// 書く番号: 足した項目の番号 (失敗なら数えた項目の数)。
    pub index: u32,
    /// 足せたか。偽なら ERROR_INVALID_PARAMETER。
    pub done: bool,
}

/// 外した像。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removed {
    /// 項目を外した像。
    Done(Vec<u8>),
    /// 長さ 0 の項目は何も詰めずに成功し、ファイルの位置も動かさない。
    Kept(Vec<u8>),
    /// 外せない (ERROR_INVALID_PARAMETER)。表がファイルの終わりで終わるなら、Windows は検査和を書き直す。
    Refused(Option<Vec<u8>>),
}

/// 証明書の表を持てる像。
#[derive(Debug, Clone, Copy)]
pub struct Image<'a> {
    file: &'a [u8],
    header: usize,
    directory: usize,
    start: usize,
    size: usize,
}

/// `value` を 8 の倍数へ上げる。32 ビットの位置に収まらなければ `None`。
pub(crate) fn aligned(value: usize) -> Option<usize> {
    let up = value.checked_add(7)? & !7;
    u32::try_from(up).ok().map(|_| up)
}

/// 位置 `at` の 32 ビットの値を usize で読む。
fn field(file: &[u8], at: usize) -> Option<usize> {
    u32_at(file, at).and_then(|value| usize::try_from(value).ok())
}

impl<'a> Image<'a> {
    /// ファイル `file` の像。imagehlp が受けなければ `None` (ERROR_INVALID_PARAMETER)。
    ///
    /// # 契約
    /// - 後: `MZ` と `PE\0\0`、版が 32 ビットか 64 ビット、リンカの版が 3 以上か小版が 5 以上で、セキュリティのディレクトリを読める像だけを受ける @test(images_need_a_new_enough_linker)
    #[must_use]
    pub fn open(file: &'a [u8]) -> Option<Self> {
        if !file.starts_with(b"MZ") {
            return None;
        }
        let header = field(file, NEW_HEADER)?;
        if u32_at(file, header) != Some(0x4550) {
            return None;
        }
        let optional = header.checked_add(MAGIC)?;
        let magic = [*file.get(optional)?, *file.get(optional.checked_add(1)?)?];
        let directories = match u16::from_le_bytes(magic) {
            0x10B => 96,
            0x20B => 112,
            _ => return None,
        };
        let major = *file.get(optional.checked_add(2)?)?;
        let minor = *file.get(optional.checked_add(3)?)?;
        if major < 3 && minor < 5 {
            return None;
        }
        // セキュリティのディレクトリは 5 番目で、NumberOfRvaAndSizes を見ない。
        let directory = optional.checked_add(directories)?.checked_add(32)?;
        let start = field(file, directory)?;
        let size = field(file, directory.checked_add(4)?)?;
        Some(Self { file, header, directory, start, size })
    }

    /// 表の終わり。
    const fn end(&self) -> Option<usize> {
        self.start.checked_add(self.size)
    }
}
