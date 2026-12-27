//! 画素の形式ごとの行の形。

use super::*;

/// 計算する形式での、一つの画素の値の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Layout {
    /// 色の数。
    #[save(1)]
    pub(super) channels: usize,
    /// 一つの色が 16 ビットか。
    #[save(2)]
    pub(super) wide: bool,
    /// 計算の前に三色へ透明度を掛け、後で割るか (透明度つきの 64 ビット)。
    #[save(3)]
    pub(super) multiplies: bool,
}

impl Layout {
    /// 計算する形式 `format` の並び。
    ///
    /// # 契約
    /// - 後: 色の数と幅 @test(pictures_match_the_measured_rules)
    pub(super) const fn of(format: Format) -> Layout {
        let wide = matches!(format, Format::Gray16 | Format::Rgb48 | Format::Rgba64);
        let channels = match format {
            Format::Gray8 | Format::Alpha8 | Format::Gray16 => 1,
            Format::Bgr24 | Format::Rgb24 | Format::Rgb48 => 3,
            Format::BlackWhite
            | Format::Gray2
            | Format::Gray4
            | Format::Bgr555
            | Format::Bgr565
            | Format::Bgr32
            | Format::Bgra32
            | Format::Pbgra32
            | Format::Rgb32
            | Format::Rgba32
            | Format::Prgba32
            | Format::Rgba64
            | Format::Cmyk32
            | Format::Index(_) => 4,
        };
        Layout { channels, wide, multiplies: matches!(format, Format::Rgba64) }
    }

    /// 詰めた一行を値の並びにして足す。
    ///
    /// # 契約
    /// - 後: 色ごとの値。`multiplies` なら三色は透明度を掛けて上の 16 ビット @test(pictures_match_the_measured_rules)
    #[flux_rs::spec(fn(Self, &[u8], &mut Vec<u16>))]
    pub(super) fn read(self, row: &[u8], samples: &mut Vec<u16>) {
        if !self.wide {
            for &byte in row {
                samples.push(u16::from(byte));
            }
            return;
        }
        for pixel in row.as_chunks::<2>().0.chunks(self.channels.max(1)) {
            let alpha = match pixel {
                [_, _, _, alpha] if self.multiplies => Some(u16::from_le_bytes(*alpha)),
                _ => None,
            };
            for (at, &word) in pixel.iter().enumerate() {
                let word = u16::from_le_bytes(word);
                samples.push(match alpha {
                    Some(alpha) if at < 3 => high_half(u32::from(word).wrapping_mul(u32::from(alpha))),
                    _ => word,
                });
            }
        }
    }

    /// 値の並びの一行を詰める。
    ///
    /// # 契約
    /// - 後: 詰めた画素。`multiplies` なら三色は 65536 倍を透明度で割って切り捨て、65535 で止める (透明なら 0) @test(pictures_match_the_measured_rules)
    pub(super) fn write(self, samples: &[u16]) -> Vec<u8> {
        let mut row = Vec::new();
        for pixel in samples.chunks(self.channels.max(1)) {
            let alpha = match *pixel {
                [_, _, _, alpha] if self.multiplies => Some(alpha),
                _ => None,
            };
            for (at, &value) in pixel.iter().enumerate() {
                let value = match alpha {
                    Some(alpha) if at < 3 => divided(value, alpha),
                    _ => value,
                };
                let [low, high] = value.to_le_bytes();
                row.push(low);
                if self.wide {
                    row.push(high);
                }
            }
        }
        row
    }
}

/// 計算する形式と、答える形式。
///
/// # 契約
/// - 拒む: 答えが単精度の小数になる組なら `FloatAnswer` @test(formats_match_the_measured_ones)
/// - 後: 計算する形式と答える形式 @test(formats_match_the_measured_ones)
pub(super) const fn formats(mode: Interpolation, from: Format) -> Result<(Format, Format), ScaleRefused> {
    let own = matches!(mode, Interpolation::HighQualityCubic);
    let fant = matches!(mode, Interpolation::Fant);
    Ok(match from {
        Format::Gray16 | Format::Rgba64 if fant => return Err(ScaleRefused::FloatAnswer),
        Format::Gray16 | Format::Rgb48 | Format::Rgba64 | Format::Alpha8 | Format::Rgb32 | Format::Prgba32 if own => (from, from),
        Format::Rgba32 if own => (Format::Prgba32, Format::Rgba32),
        Format::Bgr24 | Format::Rgb24 | Format::Bgr32 | Format::Pbgra32 => (from, from),
        Format::BlackWhite | Format::Gray2 | Format::Gray4 | Format::Gray8 => (Format::Gray8, Format::Gray8),
        Format::Bgra32 | Format::Rgb32 | Format::Rgba32 | Format::Prgba32 | Format::Alpha8 => (Format::Pbgra32, Format::Bgra32),
        Format::Gray16 | Format::Bgr555 | Format::Bgr565 | Format::Rgb48 | Format::Rgba64 | Format::Cmyk32 | Format::Index(_) => {
            (Format::Pbgra32, Format::Pbgra32)
        }
    })
}
