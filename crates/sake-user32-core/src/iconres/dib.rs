//! 像の DIB の見出し。

use crate::cases::User32Case;
use crate::le::{dword, word};

use super::{INFO_LEN, SIDE_LIMIT};

/// PNG の像の初めの 4 バイト。
const PNG: u32 = 0x474E_5089;
/// BITMAPINFOHEADER でない、Windows の受ける見出しの大きさ (BITMAPCOREHEADER、V4、V5)。測っていない。
const OTHER_HEADERS: [u32; 4] = [12, 108, 124, PNG];

/// 読めた見出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// 幅と高さ。
    pub side: u32,
    /// 画素のビット数。
    pub bits: u16,
}

impl Header {
    /// 色の表の色の数。
    pub(super) const fn colors(self) -> u32 {
        match self.bits {
            1 => 2,
            4 => 16,
            8 => 256,
            _ => 0,
        }
    }

    /// XOR の面の一行のバイト数。
    pub(super) fn xor_row(self) -> u32 {
        row(self.side, u32::from(self.bits))
    }

    /// AND の面の一行のバイト数。
    pub(super) const fn and_row(self) -> u32 {
        row(self.side, 1)
    }

    /// 見出し、色の表、二つの面のバイト数。
    ///
    /// # 契約
    /// - 後: 見出しと色の表の後の、高さ分の二つの面の行 @test(headers_name_their_planes)
    #[must_use]
    pub fn needed(self) -> u32 {
        let planes = self.xor_row().saturating_add(self.and_row()).saturating_mul(self.side);
        INFO_LEN.saturating_add(self.colors().saturating_mul(4)).saturating_add(planes)
    }
}

/// `side` 個の `bits` ビットの画素の行の、4 の倍数のバイト数。
const fn row(side: u32, bits: u32) -> u32 {
    (side.saturating_mul(bits).saturating_add(31) / 32).saturating_mul(4)
}

/// 像の初めの 40 バイトの見出し。
///
/// # 契約
/// - 拒む: PNG と他の形の見出し、測っていない幅・高さ・面の数・ビット数・圧縮・色の数
/// - 後: 見出しの大きさが 40 でなければ `None` @test(headers_name_their_planes) @test(sake::guests iconres::the_default_host_matches_windows)
pub fn header(head: &[u8]) -> Result<Option<Header>, User32Case> {
    if OTHER_HEADERS.contains(&dword(head, 0)) {
        return Err(User32Case::IconResourceForm);
    }
    if dword(head, 0) != INFO_LEN {
        return Ok(None);
    }
    let header = Header { side: dword(head, 4), bits: word(head, 14) };
    let measured = (1..=SIDE_LIMIT).contains(&header.side)
        && dword(head, 8) == header.side.saturating_mul(2)
        && word(head, 12) == 1
        && [1, 4, 8, 24, 32].contains(&header.bits)
        && dword(head, 16) == 0
        && [0, header.colors()].contains(&dword(head, 32));
    if measured { Ok(Some(header)) } else { Err(User32Case::IconResourceForm) }
}
