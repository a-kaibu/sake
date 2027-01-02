//! `ImageList_Write` が書くバイトの形。

use sake_num::{Absent, OrAbsent};

use crate::imagelist::List;
use crate::imagelist::making::SPARE;

/// 重ねの番号のうち、見出しに書く数。
const SAVED_OVERLAYS: u32 = 4;
/// 見出しの目印 (`IL`) と版。
const OPENING: [u8; 4] = [b'I', b'L', 0x01, 0x01];
/// BITMAPFILEHEADER と BITMAPINFOHEADER の大きさ。
const FILE_LEN: u32 = 14;
const INFO_LEN: u32 = 40;

/// 値の下の 16 ビット。
const fn half(value: u32) -> [u8; 2] {
    let [low, high, ..] = value.to_le_bytes();
    [low, high]
}

/// 並び `list` の見出し。`flags` は ILC_* の印。
#[must_use]
pub fn head(list: &List, flags: u32) -> [u8; 28] {
    let overlay = |number: u32| half(list.overlays.get(&number).map(|overlay| overlay.image).absent(Absent::NotFound, u32::MAX));
    let [width, height] = list.size;
    let fields = [
        OPENING.as_slice(),
        &half(list.count),
        // 見出しの持てる数は、混ぜる画像の枠を含む。
        &half(list.capacity.saturating_add(SPARE)),
        &half(list.grow),
        &half(width),
        &half(height),
        &list.background.to_le_bytes(),
        &half(flags),
    ];
    let mut bytes = [0; 28];
    let written = fields.into_iter().flatten().copied().chain((1..=SAVED_OVERLAYS).flat_map(overlay));
    for (into, byte) in bytes.iter_mut().zip(written) {
        *into = byte;
    }
    bytes
}

/// 帯の DIB にするもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dib {
    /// 幅と高さ。
    pub size: (u32, u32),
    /// 画素のビット数 (1・4・8・16・24・32)。
    pub depth: u32,
    /// 色表。
    pub palette: Vec<u8>,
    /// 上の行からの画素の生の値。
    pub pixels: Vec<u32>,
}

/// 一行の画素を、ビット数 `depth` で詰める。1 ビットは下の 24 ビットが 0 でない画素が 1。
fn line(row: &[u32], depth: u32, into: &mut Vec<u8>) {
    match depth {
        1 => into.extend(row.chunks(8).map(|eight| eight.iter().zip([0x80_u8, 0x40, 0x20, 0x10, 8, 4, 2, 1]).filter(|(pixel, _)| *pixel & 0x00FF_FFFF != 0).fold(0, |byte, (_, bit)| byte | bit))),
        4 => into.extend(row.chunks(2).map(|two| two.iter().zip([4_u32, 0]).fold(0, |byte, (pixel, shift)| byte | half(pixel.wrapping_shl(shift) & 0xFF)[0]))),
        8 => into.extend(row.iter().map(|pixel| half(*pixel)[0])),
        16 => into.extend(row.iter().flat_map(|pixel| half(*pixel))),
        24 => into.extend(row.iter().flat_map(|pixel| {
            let [blue, green, red, _] = pixel.to_le_bytes();
            [blue, green, red]
        })),
        _ => into.extend(row.iter().flat_map(|pixel| pixel.to_le_bytes())),
    }
}

/// 一行のバイト数 (4 バイトに揃える)。
const fn stride(width: u32, depth: u32) -> u32 {
    width.saturating_mul(depth).div_ceil(32).saturating_mul(4)
}

/// 帯の三つの部分: BITMAPFILEHEADER、BITMAPINFOHEADER と色表、下の行からの画素。
#[must_use]
pub fn dib(Dib { size: (width, height), depth, palette, pixels }: Dib) -> [Vec<u8>; 3] {
    let stride = sake_num::host_len(stride(width, depth));
    let mut bits = Vec::with_capacity(stride.saturating_mul(sake_num::host_len(height)));
    for row in pixels.chunks(sake_num::host_len(width.max(1))).rev() {
        let end = bits.len().saturating_add(stride);
        line(row, depth, &mut bits);
        bits.resize(end, 0);
    }
    let offset = FILE_LEN.saturating_add(INFO_LEN).saturating_add(sake_num::len32(palette.len()).absent(Absent::OutOfRange, u32::MAX)).to_le_bytes();
    let file = [b"BM".as_slice(), &offset, &[0; 4], &offset].concat();
    let sizes = [INFO_LEN, width, height].map(u32::to_le_bytes).concat();
    let planes = [half(1), half(depth)].concat();
    let image = [0, sake_num::len32(bits.len()).absent(Absent::OutOfRange, u32::MAX), 0, 0, 0, 0].map(u32::to_le_bytes).concat();
    [file, [sizes, planes, image, palette].concat(), bits]
}
