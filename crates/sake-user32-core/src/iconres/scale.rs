//! DIB の面を読んで、求めた大きさにする。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_raster::gdi::iconfit::{Pixel, fitted, masked, picked};

use super::{Header, Made, Plane, SIDE_LIMIT};
use crate::cases::User32Case;
use crate::icon::packed_plane;

/// 求める幅と高さ (0 は 32)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Desired(pub Size<u32>);

/// システムのアイコンとカーソルの幅と高さ。
const SYSTEM_SIDE: u32 = 32;
/// LR_MONOCHROME で白になる、赤・緑・青の和の下限。
const WHITE_SUM: u32 = 383;

fn len_of(value: u32) -> usize {
    match usize::try_from(value) {
        Ok(len) => len,
        Err(core::num::TryFromIntError { .. }) => usize::MAX,
    }
}

/// 下の行から並ぶ面 `plane` の、上から `y` 行目。
fn line(plane: &[u8], row: u32, rows: u32, y: u32) -> &[u8] {
    let start = len_of(rows.saturating_sub(1).saturating_sub(y).saturating_mul(row));
    plane.get(start..start.saturating_add(len_of(row))).absent(Absent::PastEnd, &[])
}

/// 行の `at` 番目のバイト。
fn byte_at(line: &[u8], at: u32) -> u8 {
    match line.get(len_of(at)) {
        Some(byte) => *byte,
        None => 0,
    }
}

/// 行の `x` 番目のビット (上のビットが左)。
fn bit(line: &[u8], x: u32) -> bool {
    let byte = byte_at(line, x / 8);
    byte & (0x80 >> (x % 8)) != 0
}

/// 白黒の面の画素 (上の行から)。
fn bits_of(plane: &[u8], row: u32, side: u32) -> Vec<bool> {
    let mut out = Vec::new();
    for y in 0..side {
        let line = line(plane, row, side, y);
        for x in 0..side {
            out.push(bit(line, x));
        }
    }
    out
}

/// 色の面の画素 (上の行から、青・緑・赤・上の 8 ビット)。色の表の画素の上の 8 ビットは 0。
fn pixels_of(table: &[u8], plane: &[u8], header: Header) -> Vec<Pixel> {
    let mut out = Vec::new();
    for y in 0..header.side {
        let line = line(plane, header.xor_row(), header.side, y);
        for x in 0..header.side {
            let byte = |at: u32| byte_at(line, at);
            let indexed = |index: u8| {
                let at = usize::from(index).saturating_mul(4);
                match table.get(at..at.saturating_add(3)) {
                    Some(&[blue, green, red]) => [blue, green, red, 0],
                    Some(_) | None => [0; 4],
                }
            };
            let at = x.saturating_mul(u32::from(header.bits / 8));
            out.push(match header.bits {
                4 => indexed(if x % 2 == 0 { byte(x / 2) >> 4 } else { byte(x / 2) & 0xF }),
                8 => indexed(byte(x)),
                24 => [byte(at), byte(at.saturating_add(1)), byte(at.saturating_add(2)), 0],
                _ => [byte(at), byte(at.saturating_add(1)), byte(at.saturating_add(2)), byte(at.saturating_add(3))],
            });
        }
    }
    out
}

/// LR_MONOCHROME の画素: 黒と白の近い方。
fn black_or_white([blue, green, red, _]: Pixel) -> Pixel {
    let sum = u32::from(blue).saturating_add(u32::from(green)).saturating_add(u32::from(red));
    if sum >= WHITE_SUM { [0xFF, 0xFF, 0xFF, 0] } else { [0; 4] }
}

fn packed(bits: &[bool], size: Size<u32>) -> Vec<u8> {
    let words: Vec<u32> = bits.iter().map(|bit| u32::from(*bit)).collect();
    packed_plane(&words, size)
}

/// `from` の大きさの像の熱点 `hot` の、大きさ `to` での位置 (四捨五入)。
pub(super) fn moved(hot: (u16, u16), from: u32, to: Size<u32>) -> (u32, u32) {
    let along = |at: u16, to: u32| u32::from(at).saturating_mul(to).saturating_add(from / 2).checked_div(from).absent_default(Absent::DividedByZero);
    (along(hot.0, to.width), along(hot.1, to.height))
}

/// 見出し `header` の DIB `dib` から、大きさ `desired` の像を作る。熱点は (0, 0)。
///
/// # 契約
/// - 拒む: [`SIDE_LIMIT`] を超える大きさ、32 ビットの像の LR_MONOCHROME
/// - 後: 求めた大きさ (0 は 32) の AND の面と XOR の面 @test(created_icons_have_the_asked_size) @test(sake::guests iconres::the_default_host_matches_windows)
pub fn made(dib: &[u8], header: Header, Desired(desired): Desired, monochrome: bool) -> Result<Made, User32Case> {
    let or_system = |side: u32| if side == 0 { SYSTEM_SIDE } else { side };
    let size = Size { width: or_system(desired.width), height: or_system(desired.height) };
    if size.width > SIDE_LIMIT || size.height > SIDE_LIMIT || (monochrome && header.bits == 32) {
        return Err(User32Case::CursorImageForm);
    }
    let table = len_of(40u32.saturating_add(header.colors().saturating_mul(4)));
    let and_at = table.saturating_add(len_of(header.xor_row().saturating_mul(header.side)));
    let (Some(colors), Some(xor), Some(and)) = (dib.get(40..table), dib.get(table..and_at), dib.get(and_at..len_of(header.needed()))) else {
        return Err(User32Case::CursorImageForm);
    };
    let from = Size { width: len_of(header.side), height: len_of(header.side) };
    let to = Size { width: len_of(size.width), height: len_of(size.height) };
    let and = packed(&masked(&bits_of(and, header.and_row(), header.side), from, to), size);
    let xor = if header.bits == 1 {
        Plane::Mono(packed(&masked(&bits_of(xor, header.xor_row(), header.side), from, to), size))
    } else {
        let pixels = pixels_of(colors, xor, header);
        let scaled = if header.bits == 32 { fitted(&pixels, from, to) } else { picked(&pixels, from, to) };
        let words = |pixels: Vec<Pixel>| pixels.into_iter().map(u32::from_le_bytes).collect();
        if header.bits == 32 {
            Plane::Alpha(words(scaled))
        } else if monochrome {
            Plane::Color(words(scaled.into_iter().map(black_or_white).collect()))
        } else {
            Plane::Color(words(scaled))
        }
    };
    Ok(Made { hot: sake_geom::Point { x: 0, y: 0 }, size, and, xor })
}
