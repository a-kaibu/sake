//! 画素の他に分かること: 画素を写すときにファイルのどこを読むかと、画素の他に持つ物。
//!
//! 読む所は Windows の読み手がゲストの作った IStream に出した要求の順 (docs/measured/windowscodecs.md)。

use super::jpeg::Groups;

/// GIF と JPEG を一度に読むバイト数。
pub(super) const BLOCK: usize = 4096;

/// 画素を写すときに、ファイルのどこを読むか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reads {
    /// 写すたびに、写す行を上から一行ずつ。
    Lines {
        /// 画素の始まり。
        first: u64,
        /// 行の数。
        height: u32,
        /// 下の行から並ぶか。
        upward: bool,
        /// 行の間隔。
        stride: u64,
        /// 一行のバイト数。
        row: u64,
    },
    /// 初めに写すときに、ファイルの終わりまでを一度だけ。
    Once,
    /// 初めと、前より上の行へ戻るときに、画素の塊の初めから。値は、一度で全てを読めるときの終わり。
    Ahead {
        /// 読み終えた位置。
        end: Option<u64>,
    },
    /// 前より上の行へ戻るときに画素の初めから。見出しと同じ [`BLOCK`] バイトずつの置き場所を使う。
    Blocks {
        /// 行を飛ばして読むと前の行の残る絵の、行の組。
        groups: Option<Groups>,
    },
}

impl Reads {
    /// 一行ずつ読む絵の、`y` 行目の始まりと終わり。
    ///
    /// # 契約
    /// - 拒む: 一行ずつ読まない絵と、絵の外の行は `None` @kani(picture_lines_are_apart)
    /// - 後: 行のバイトの範囲。違う行の範囲は重ならない @kani(picture_lines_are_apart) @test(files_tell_where_they_are_read)
    ///
    /// 篩型で絞らない: 行はどの値でも (拒む)
    #[must_use]
    #[flux_rs::spec(fn(&Self, u32) -> Option<(u64, u64)>)]
    pub fn line(&self, y: u32) -> Option<(u64, u64)> {
        let Reads::Lines { first, height, upward, stride, row } = *self else { return None };
        let below = height.checked_sub(y)?.checked_sub(1)?;
        let start = u64::from(if upward { below } else { y }).checked_mul(stride)?.checked_add(first)?;
        Some((start, start.checked_add(row)?))
    }
}

/// `len` バイトのファイルの、見出しを読んだ後の位置。
///
/// # 契約
/// - 拒む: 二つ目の塊まで見出しが続く (`fits` が偽の) 長いファイルは `None` @test(files_tell_where_they_are_read)
/// - 後: 初めの [`BLOCK`] バイトの終わりか、ファイルの終わり @test(files_tell_where_they_are_read)
///
/// 篩型で絞らない: 長さはどの値でも (拒む)
#[flux_rs::spec(fn(usize, bool) -> Option<u64>)]
pub(super) fn first_block(len: usize, fits: bool) -> Option<u64> {
    if len <= BLOCK || fits { u64::try_from(len.min(BLOCK)).ok() } else { None }
}

/// 画素の他に持つ物。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    /// 色のプロファイル (JPEG の ICC と Exif、PNG の iCCP)。
    pub profile: bool,
    /// 小さい絵 (JPEG の JFIF の見出しと Exif)。
    pub thumbnail: bool,
}

impl Extras {
    /// PNG の、画素より前の塊から拾う。
    ///
    /// # 契約
    /// - 後: iCCP か eXIf の塊があれば色のプロファイル @test(files_tell_their_extras)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも
    #[flux_rs::spec(fn(&[u8]) -> Self)]
    pub(super) fn of_png(data: &[u8]) -> Extras {
        let mut rest = data.get(super::png::SIGNATURE.len()..).unwrap_or(&[]);
        while let Some((&[l0, l1, l2, l3, n0, n1, n2, n3], after)) = rest.split_first_chunk::<8>() {
            match &[n0, n1, n2, n3] {
                b"iCCP" | b"eXIf" => return Extras { profile: true, thumbnail: false },
                b"IDAT" | b"IEND" => break,
                _ => {}
            }
            let length = usize::try_from(u32::from_be_bytes([l0, l1, l2, l3])).unwrap_or(usize::MAX);
            rest = after.get(length.saturating_add(4)..).unwrap_or(&[]);
        }
        Extras::default()
    }

    /// JPEG の、初めの走査より前の印から拾う。
    ///
    /// # 契約
    /// - 後: 拾った物と、初めの走査の見出しの終わり @test(files_tell_their_extras) @test(files_tell_where_they_are_read)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも
    #[flux_rs::spec(fn(&[u8]) -> (Self, usize))]
    pub(super) fn of_jpeg(data: &[u8]) -> (Extras, usize) {
        let mut found = Extras::default();
        let mut rest = data.get(2..).unwrap_or(&[]);
        while let Some(&[0xff, marker, high, low]) = rest.first_chunk::<4>() {
            if marker == 0xff {
                // 印の前の埋め草。
                rest = rest.get(1..).unwrap_or(&[]);
                continue;
            }
            let length = usize::from(u16::from_be_bytes([high, low])).max(2);
            let body = rest.get(4..length.saturating_add(2)).unwrap_or(&[]);
            match marker {
                0xe0 if body.starts_with(b"JFIF\0") => found.thumbnail |= matches!(body.get(12..14), Some(&[across, down]) if across != 0 && down != 0),
                0xe0 if body.starts_with(b"JFXX\0") => found.thumbnail = true,
                0xe1 if body.starts_with(b"Exif\0") => found = Extras { profile: true, thumbnail: true },
                0xe2 if body.starts_with(b"ICC_PROFILE\0") => found.profile = true,
                _ => {}
            }
            rest = rest.get(length.saturating_add(2)..).unwrap_or(&[]);
            if marker == 0xda {
                break;
            }
        }
        (found, data.len().saturating_sub(rest.len()))
    }
}
