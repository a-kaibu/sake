//! Exif の APP1 の塊の読み手が、TIFF の中身を読む順。
//!
//! Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。初めの IFD の項目の数と次の IFD の位置を読んで
//! から、初めの IFD を読む。IFD は項目の数、項目を順に、次の IFD の位置、4 バイトを超える値を項目の順に読む。GPS の IFD は指す項目の
//! 直後に、Exif の IFD は初めの IFD の値の後に、次の IFD はその後に読む。

use sake_save::Save;

#[cfg(test)]
mod tests;
mod walk;

/// TIFF の見出しが足りない (WINCODEC_ERR_STREAMREAD)。
const SHORT: u32 = 0x8898_2f72;
/// TIFF の見出しが違うか、Exif の IFD が壊れている (WINCODEC_ERR_BADMETADATAHEADER)。
const BAD_HEADER: u32 = 0x8898_2f63;
/// 初めの IFD が中身に収まらない (WINCODEC_ERR_BADIMAGE)。
const BAD_IMAGE: u32 = 0x8898_2f60;
/// 初めの IFD の位置が中身の外 (E_INVALIDARG)。
const INVALID: u32 = 0x8007_0057;
/// Exif の IFD の位置が中身の外 (WINCODEC_ERR_VALUEOUTOFRANGE)。
const OUT_OF_RANGE: u32 = 0x8898_2f05;
/// Exif の IFD が初めの IFD を指す (WINCODEC_ERR_BADHEADER)。
const LOOPED: u32 = 0x8898_2f61;
/// Exif の IFD を指す項目。
const EXIF_POINTER: u16 = 0x8769;
/// GPS の IFD を指す項目。
const GPS_POINTER: u16 = 0x8825;
/// 相互運用の IFD を指す項目。
const INTEROP_POINTER: u16 = 0xa005;
/// 中身を別の読み手が読む項目 (XMP、Photoshop、IPTC)。読む順を測っていない。
const NESTED: [u16; 3] = [0x02bc, 0x8649, 0x83bb];

/// TIFF の中の一度の読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Read {
    /// TIFF の先頭からの位置。
    #[save(1)]
    pub at: u32,
    /// 大きさ。
    #[save(2)]
    pub len: u32,
    /// この読みの項目の呼び出しが失敗しても断らないなら、次に読む番目。
    #[save(3, absent = None)]
    pub resume: Option<u32>,
}

/// 読む順と、読んだ後の失敗。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// TIFF の中の読みの順。
    #[save(1)]
    pub reads: Vec<Read>,
    /// 全部読んだ後で失敗するなら、その HRESULT。
    #[save(2)]
    pub failure: Option<u32>,
}

/// IFD の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 初めの IFD。
    First,
    /// Exif の IFD。
    Exif,
    /// 次の IFD (縮小した絵)。
    Next,
    /// GPS の IFD。
    Gps,
    /// 相互運用の IFD。
    Interop,
}

/// IFD を読めなかった訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// 測った失敗。
    Failed(u32),
    /// 読む順を測っていない。
    Unmeasured,
}

/// 読んでいる途中。
struct Walk<'a> {
    /// TIFF の中身。
    tiff: &'a [u8],
    /// バイトの順が小さい方からか。
    little: bool,
    /// 読みの順。
    reads: Vec<Read>,
}

/// 読みを一つ足す。位置か大きさが 32 ビットに収まらなければ足さずに偽。
///
/// # 契約
/// - 拒む: 収まらない位置と大きさ @test(sake_windowscodecs_core::incoming::exif::tests::large_positions_are_not_pushed)
/// - 後: 読みが一つ増える @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
#[must_use]
pub(super) fn push(reads: &mut Vec<Read>, at: u64, len: u64) -> bool {
    let (Ok(at), Ok(len)) = (u32::try_from(at), u32::try_from(len)) else { return false };
    reads.push(Read { at, len, resume: None });
    true
}

/// TIFF の中身 `tiff` を読む順。測っていない作りなら `None`。
///
/// # 契約
/// - 拒む: 別の読み手の項目と、測っていない指し方と壊れ方は `None` @test(sake_windowscodecs_core::incoming::exif::tests::unmeasured_shapes_are_refused)
/// - 後: Windows の読む順と失敗 @test(sake_windowscodecs_core::incoming::exif::tests::every_measured_file_is_read_as_on_windows) @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows) @test(sake_windowscodecs_core::incoming::exif::tests::broken_files_fail_as_on_windows)
/// - 後: どの読みも中身に収まる @test(sake_windowscodecs_core::incoming::exif::tests::reads_stay_inside_the_data)
#[must_use]
pub fn plan(tiff: &[u8]) -> Option<Plan> {
    let mut walk = Walk { tiff, little: true, reads: Vec::new() };
    match walk.file() {
        Ok(()) => Some(Plan { reads: walk.reads, failure: None }),
        Err(Stop::Failed(result)) => Some(Plan { reads: walk.reads, failure: Some(result) }),
        Err(Stop::Unmeasured) => None,
    }
}

/// 項目の型の一つの大きさ。知らない型は 0。
///
/// # 契約
/// - 後: TIFF の型の大きさ @test(sake_windowscodecs_core::incoming::exif::tests::large_values_are_read)
const fn unit(kind: u16) -> u64 {
    match kind {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => 0,
    }
}

/// 項目。
#[derive(Clone, Copy)]
struct Entry {
    /// 番号。
    tag: u16,
    /// 型。
    kind: u16,
    /// 数。
    count: u32,
    /// 値か、値の位置。
    value: u32,
}

impl Entry {
    /// IFD を指す項目なら、その位置。
    ///
    /// # 契約
    /// - 後: LONG か IFD の型の一つの値 @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    const fn pointer(self) -> Option<u32> {
        if matches!(self.kind, 4 | 13) && self.count == 1 { Some(self.value) } else { None }
    }
}
