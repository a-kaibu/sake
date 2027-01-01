//! 目録の指す DIB の絵。

use sake_num::{Absent, OrAbsent as _};

use super::order::{Shape, Source};
use super::{Read, dword, word};
use crate::file::{Fault, Picture, Reads, Rows, Unread};
use crate::{Depth, Format, Size};

/// 読む見出しの長さ (BITMAPINFOHEADER)。
const HEADER: usize = 40;

/// 画素の深さ。
#[derive(Clone, Copy, Debug)]
enum Bits {
    /// パレットの番目。
    Indexed(Depth),
    /// 5 ビットずつの青・緑・赤。
    High,
    /// 8 ビットずつの青・緑・赤。
    True,
    /// 8 ビットずつの青・緑・赤・透明度。
    Alpha,
}

impl Bits {
    /// 一つの画素のビット数。
    ///
    /// # 契約
    /// - 後: 1・4・8・16・24・32 @test(icons_are_decoded_to_bgra)
    fn count(self) -> usize {
        match self {
            Bits::Indexed(depth) => usize::from(depth.bits()),
            Bits::High => 16,
            Bits::True => 24,
            Bits::Alpha => 32,
        }
    }
}

/// 大きさ `listed` と目録に書いた DIB を読む。`alone` は目録が一つだけか。
///
/// # 契約
/// - 拒む: 走る長さの圧縮は `Pixels`、ほかの圧縮が一つだけの目録にあれば `Header`、目録が一つだけで深さが 2 なら `Header`、0 なら `Pixels`、目録と違う大きさ・ほかの圧縮と深さは `Unmeasured` @test(broken_icons_answer_as_windows)
/// - 後: 見出しの長さが違うか、パレットか画素が足りなければ数に入れない @test(broken_icons_answer_as_windows)
pub(super) fn read(body: &[u8], listed: Size, alone: bool) -> Result<Read, Unread> {
    if body.len() < HEADER || dword(body, 0) != Some(40) {
        return Ok(Read::Dropped);
    }
    let (Some(width), Some(height), Some(count), Some(compression), Some(used)) = (dword(body, 4), dword(body, 8), word(body, 14), dword(body, 16), dword(body, 32)) else { return Ok(Read::Dropped) };
    match compression {
        0 => {}
        1 | 2 => return Err(Fault::Pixels.into()),
        4 | 6 if alone => return Err(Fault::Header.into()),
        _ => return Err(Unread::Unmeasured),
    }
    let bits = match count {
        1 => Bits::Indexed(Depth::One),
        4 => Bits::Indexed(Depth::Four),
        8 => Bits::Indexed(Depth::Eight),
        16 => Bits::High,
        24 => Bits::True,
        32 => Bits::Alpha,
        2 if alone => return Err(Fault::Header.into()),
        0 if alone => return Err(Fault::Pixels.into()),
        _ => return Err(Unread::Unmeasured),
    };
    if width != listed.width || Some(height) != listed.height.checked_mul(2) {
        return Err(Unread::Unmeasured);
    }
    let colors = match bits {
        Bits::Indexed(depth) if used == 0 => 1_u32.checked_shl(u32::from(depth.bits())).ok_or(Unread::Unmeasured)?,
        Bits::Indexed(_) => used,
        Bits::High | Bits::True | Bits::Alpha if used == 0 => 0,
        Bits::High | Bits::True | Bits::Alpha => return Err(Unread::Unmeasured),
    };
    let Some(parts) = Parts::of(body, listed, bits, colors) else { return Ok(Read::Dropped) };
    let shape = Shape { size: listed, source: Source::Dib(u32::from(count)) };
    let picture = Picture { size: listed, format: Format::Bgra32, resolution: [96.0; 2], palette: None, pixels: Ok(parts.rows()?), reads: Reads::Once };
    Ok(Read::Frame(picture, shape))
}

/// DIB の見出しの後の並び。
struct Parts<'a> {
    /// 大きさ。
    size: Size,
    /// 深さ。
    bits: Bits,
    /// 青・緑・赤と使わない 1 バイトのパレット。
    palette: &'a [u8],
    /// 下の行から並ぶ画素。
    pixels: &'a [u8],
    /// 画素の一行の間隔。
    stride: usize,
    /// 下の行から並ぶ透明の印。
    mask: &'a [u8],
    /// 透明の印の一行の間隔。
    step: usize,
}

impl<'a> Parts<'a> {
    /// `body` を並びに分ける。
    ///
    /// # 契約
    /// - 拒む: パレットか画素が足りなければ `None` @test(broken_icons_answer_as_windows)
    /// - 後: 4 バイトに揃えた行の画素と、その後の透明の印 @test(icons_are_decoded_to_bgra)
    fn of(body: &'a [u8], size: Size, bits: Bits, colors: u32) -> Option<Parts<'a>> {
        let width = usize::try_from(size.width).ok()?;
        let height = usize::try_from(size.height).ok()?;
        let stride = width.checked_mul(bits.count())?.div_ceil(32).checked_mul(4)?;
        let (palette, rest) = body.get(HEADER..)?.split_at_checked(usize::try_from(colors).ok()?.checked_mul(4)?)?;
        let (pixels, mask) = rest.split_at_checked(stride.checked_mul(height)?)?;
        Some(Parts { size, bits, palette, pixels, stride, mask, step: width.div_ceil(32).checked_mul(4)? })
    }

    /// 下から `line` 番目の行の、`x` 番目の画素。
    ///
    /// # 契約
    /// - 後: 青・緑・赤・透明度。透明度の無い深さは 255、パレットの外の番目は黒 @test(icons_are_decoded_to_bgra)
    fn pixel(&self, line: &[u8], x: usize) -> [u8; 4] {
        let byte = |at: usize| line.get(at).copied().absent(Absent::PastEnd, 0);
        match self.bits {
            Bits::Indexed(depth) => {
                let bits = usize::from(depth.bits());
                let at = x.saturating_mul(bits);
                let shift = 8_usize.saturating_sub(bits).saturating_sub(at % 8);
                let mask = 0xff_u8.checked_shr(u32::from(8_u8.saturating_sub(depth.bits()))).absent(Absent::OutOfRange, 0);
                let index = usize::from(u32::try_from(shift).ok().and_then(|shift| byte(at / 8).checked_shr(shift)).absent(Absent::OutOfRange, 0) & mask);
                match self.palette.get(index.saturating_mul(4)..).and_then(<[u8]>::first_chunk::<3>) {
                    Some(&[blue, green, red]) => [blue, green, red, 255],
                    None => [0, 0, 0, 255],
                }
            }
            Bits::High => {
                let value = u16::from_le_bytes([byte(x.saturating_mul(2)), byte(x.saturating_mul(2).saturating_add(1))]);
                let wide = |shift: u32| {
                    let five = value.checked_shr(shift).absent(Absent::OutOfRange, 0) & 31;
                    let [low, _] = (five.wrapping_shl(3) | five.wrapping_shr(2)).to_le_bytes();
                    low
                };
                [wide(0), wide(5), wide(10), 255]
            }
            Bits::True => {
                let at = x.saturating_mul(3);
                [byte(at), byte(at.saturating_add(1)), byte(at.saturating_add(2)), 255]
            }
            Bits::Alpha => {
                let at = x.saturating_mul(4);
                [byte(at), byte(at.saturating_add(1)), byte(at.saturating_add(2)), byte(at.saturating_add(3))]
            }
        }
    }

    /// 上の行から並ぶ Bgra32 の画素。
    ///
    /// # 契約
    /// - 拒む: 大きさが数え切れなければ `Pixels`、要る透明の印が足りなければ `Unmeasured` (Windows は前に読んだ中身を印にする) @test(icons_are_decoded_to_bgra) @test(broken_icons_answer_as_windows)
    /// - 後: 透明度が一つでも 0 でない 32 ビットの絵は書いたまま。ほかは、印のある画素が 0、無い画素の透明度が 255 @test(icons_are_decoded_to_bgra)
    fn rows(&self) -> Result<Rows, Unread> {
        let width = usize::try_from(self.size.width).map_err(|_| Fault::Pixels)?;
        let own = matches!(self.bits, Bits::Alpha) && self.pixels.as_chunks::<4>().0.iter().any(|pixel| matches!(pixel, [_, _, _, alpha] if *alpha != 0));
        let needed = usize::try_from(self.size.height).ok().and_then(|height| height.checked_mul(self.step)).ok_or(Fault::Pixels)?;
        if !own && self.mask.len() < needed {
            return Err(Unread::Unmeasured);
        }
        let mut rows = Rows::new(vec![0; width.saturating_mul(4)]);
        for (at, line) in (0..self.size.height).zip(self.pixels.chunks_exact(self.stride.max(1))) {
            let mask = usize::try_from(at).ok().and_then(|at| self.mask.get(at.checked_mul(self.step)?..)?.get(..self.step));
            let mut row = Vec::with_capacity(width.saturating_mul(4));
            for x in 0..width {
                let pixel = self.pixel(line, x);
                if own {
                    row.extend_from_slice(&pixel);
                    continue;
                }
                let bit = 0x80_u8.checked_shr(u32::try_from(x % 8).map_err(|_| Fault::Pixels)?).ok_or(Fault::Pixels)?;
                let clear = mask.and_then(|mask| mask.get(x / 8)).is_some_and(|&byte| byte & bit != 0);
                let [blue, green, red, _] = pixel;
                row.extend_from_slice(&if clear { [0; 4] } else { [blue, green, red, 255] });
            }
            rows.put(self.size.height.saturating_sub(1).saturating_sub(at), row);
        }
        Ok(rows)
    }
}
