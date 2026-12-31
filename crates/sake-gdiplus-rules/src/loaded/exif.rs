//! JPEG の JFIF と Exif の解像度 (guest/gdipexif.golden)。
//!
//! GDI+ は単位・横・縦の三つの値を区画の順に書き換えて持つ。JFIF の区画は三つ全てを書き、
//! 最初の APP1 が Exif なら、先頭の IFD にある値だけを上書きする (型の合わない値は読まない)。
//! 単位がインチでも cm でもないか、横か縦が 0 なら解像度は無い。無い値は 1。

use sake_num::{Absent, OrAbsent as _};
use sake_vector::real::Real;

use super::formats::{Density, Resolution, segments};
use super::Refusal;

/// Exif の解像度の単位の値。
const INCH: u16 = 2;
const CENTIMETER: u16 = 3;
/// JFIF の密度の単位の値 (インチと cm)。他は縦横の比だけ。
const JFIF_INCH: u8 = 1;
const JFIF_CENTIMETER: u8 = 2;
/// 1 インチの cm の数。
const CENTIMETERS_PER_INCH: f32 = 2.54;

/// 単位・横・縦。まだ書かれていなければ `None`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Fields {
    unit: Option<u16>,
    across: Option<u32>,
    down: Option<u32>,
}

impl Fields {
    /// JFIF の区画の中身 (識別子を含む) を写す。短ければ何も変えない。
    fn jfif(&mut self, body: &[u8]) {
        let Some(&[unit, across_high, across_low, down_high, down_low]) = body.get(7..12).and_then(|words| words.first_chunk()) else { return };
        self.unit = Some(match unit {
            JFIF_INCH => INCH,
            JFIF_CENTIMETER => CENTIMETER,
            _ => 0,
        });
        self.across = Some(u32::from(u16::from_be_bytes([across_high, across_low])));
        self.down = Some(u32::from(u16::from_be_bytes([down_high, down_low])));
    }

    /// Exif の TIFF の先頭の IFD の値を写す。
    fn exif(&mut self, tiff: &[u8]) -> Result<(), Refusal> {
        let big = tiff.starts_with(b"MM");
        let word = |at: usize| tiff.get(at..).and_then(|rest| rest.first_chunk()).map(|&bytes| if big { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) });
        let long = |at: usize| tiff.get(at..).and_then(|rest| rest.first_chunk()).map(|&bytes| if big { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) });
        let start = long(4).and_then(|at| usize::try_from(at).ok()).ok_or(Refusal::Unmeasured)?;
        for entry in 0..word(start).ok_or(Refusal::Unmeasured)? {
            let at = start.saturating_add(2).saturating_add(usize::from(entry).saturating_mul(12));
            let (Some(tag), Some(kind), Some(count)) = (word(at), word(at.saturating_add(2)), long(at.saturating_add(4))) else { return Err(Refusal::Unmeasured) };
            let value = at.saturating_add(8);
            match (tag, kind, count) {
                (0x0128, 3, 1) => self.unit = Some(word(value).ok_or(Refusal::Unmeasured)?),
                (0x0128, ..) => return Err(Refusal::Unmeasured),
                (0x011a | 0x011b, 5, 1) => {
                    let offset = long(value).and_then(|at| usize::try_from(at).ok()).ok_or(Refusal::Unmeasured)?;
                    let (Some(numerator), Some(denominator)) = (long(offset), long(offset.saturating_add(4))) else { return Err(Refusal::Unmeasured) };
                    let held = if tag == 0x011a { &mut self.across } else { &mut self.down };
                    // 分母が 0 の値は 1 (分子が 0 でも 0 の形と、前の値がある形は測っていない)。
                    *held = match numerator.checked_div(denominator) {
                        Some(whole) => Some(whole),
                        None if numerator != 0 && held.is_none() => Some(1),
                        None => return Err(Refusal::Unmeasured),
                    };
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// 持った値から解像度を決める。
    fn density(self) -> Density {
        let scale = match self.unit {
            Some(INCH) => 1.0,
            Some(CENTIMETER) => CENTIMETERS_PER_INCH,
            _ => return Density { stated: false, resolution: Resolution::Screen },
        };
        let [across, down] = [self.across, self.down].map(|value| Real::from_int(value.absent(Absent::Unset, 1).cast_signed()) * Real::of(scale));
        if self.across == Some(0) || self.down == Some(0) {
            return Density { stated: false, resolution: Resolution::Screen };
        }
        let screen = Real::of(96.0);
        let resolution = if across == screen && down == screen { Resolution::Screen } else { Resolution::Dots([across.bits(), down.bits()]) };
        Density { stated: true, resolution }
    }
}

/// JPEG のファイルの解像度。
pub(super) fn density(data: &[u8]) -> Result<Density, Refusal> {
    let mut fields = Fields::default();
    let (mut jfif, mut app1) = (false, false);
    for (kind, body) in segments(data) {
        match kind {
            0xe0 if !jfif && body.starts_with(b"JFIF\0") => {
                jfif = true;
                fields.jfif(body);
            }
            0xe1 if !app1 => {
                app1 = true;
                if let Some(tiff) = body.strip_prefix(b"Exif\0\0") {
                    fields.exif(tiff)?;
                }
            }
            _ => {}
        }
    }
    Ok(fields.density())
}
