//! 画素の転送: 転送元の画素を転送先の形式にして読み、ROP で書く。

mod conversion;
mod dib;
mod gradient;
#[cfg(kani)]
mod proofs;
mod replace;
mod scaled;
mod shaped;
mod source;
mod scanned;
#[cfg(test)]
mod tests;

pub use conversion::Conversion;
pub use dib::{DibForm, INFO_HEADER, MemoryDib, Scans, dib_form};
pub use gradient::{Figures, Gradient};
pub use replace::{replace, replace_color_device};
pub use scaled::Scaled;
pub use shaped::{Masked, parallelogram};
pub use source::{mix_of, source_pixels, source_pixels_into};
pub use scanned::Scanned;

use sake_core::end::Broken;
use sake_geom::Point;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::brushing::{Pattern, paint};
use crate::canvas::{Canvas, Pixels, Target};
use crate::cases::Gdi32Case;
use crate::rows::Rows;
use crate::surface::{Area, Operands, SRCCOPY, rop3};
use crate::tile::Reading;
use crate::transfer::{Reach, row_len};

/// 転送元と転送先の面の、白黒と色の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mix {
    /// どちらも白黒か、どちらも色。
    Same,
    /// 白黒から色: 1 の画素は `back` (転送先の DC の背景の色)、0 の画素は `text` (文字の色) の、転送先の形式の値。
    Painted {
        /// 0 の画素の値。
        text: u32,
        /// 1 の画素の値。
        back: u32,
    },
    /// 色から白黒: 値がこれ (転送元の DC の背景の色の、転送元の形式の値) と等しい画素だけが白。
    Matched(u32),
}

impl Mix {
    /// 転送元の画素の値 `raw` の、転送先の値。`Painted` は白 (0x00FFFFFF) を背景の色、他を文字の色にし、`Matched` は
    /// 等しい値を白、他を黒 (0) にする。
    #[must_use]
    pub const fn apply(self, raw: u32) -> u32 {
        match self {
            Mix::Same => raw,
            Mix::Painted { text, back } => if raw == 0x00FF_FFFF { back } else { text },
            Mix::Matched(back) => if raw == back { 0x00FF_FFFF } else { 0 },
        }
    }
}

/// 転送元の画素を転送先へ置く置き方。直の色から 8 ビットの面への番号の選び方が違う (guest/dibnear.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placing {
    /// 同じ大きさで写す。番号は [`crate::brushing::transferred`] の規則。
    Copied,
    /// 大きさを変えて写す。番号は最も近い色。
    Stretched,
}

impl Placing {
    /// 転送元と転送先の矩形の大きさが違えば (`scaled`) `Stretched`、同じなら `Copied`。
    #[must_use]
    pub const fn of_scaled(scaled: bool) -> Placing {
        if scaled { Placing::Stretched } else { Placing::Copied }
    }
}

/// 転送元: 画素と、白黒と色の組と、転送先の座標から転送元の座標へのずれ。
#[derive(Clone, Copy)]
pub struct Source<'a> {
    /// 転送元の画素。
    pub pixels: &'a Pixels,
    /// 白黒と色の組。
    pub mix: Mix,
    /// 転送先の座標に足すと転送元の座標になるずれ。
    pub shift: (i64, i64),
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 内部の不変条件の違反。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 矩形ごとの画素の並び。矩形一つ (clip が一つ) なら並びの置き場を確保しない。
pub type Parts = smallvec::SmallVec<[(Area, Vec<u32>); 1]>;

/// 転送先 `target` の clip と `area` が重なる矩形ごとに、転送元の画素を全て読んだ並び (書くのは呼び手)。
///
/// # Errors
///
/// 転送元のビットマップの外に写る矩形と、[`source_pixels`] の誤り。
pub fn read_parts(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, area: Area, source: Source<'_>, spare: &mut Vec<u32>) -> Result<Parts, Halt> {
    let Source { pixels, mix, shift: (dx, dy) } = source;
    let mut parts = Parts::new();
    for part in target.clip.intersect(area).areas() {
        let from = part.shift(Point { x: dx, y: dy });
        if from.intersect(pixels.layout().bounds()) != from {
            return Err(refused(Gdi32Case::BltOutsideSourceBitmap));
        }
        parts.push((*part, source_pixels_into(canvas, guest, pixels, from, (&target.pixels, mix, Placing::Copied), std::mem::take(spare))?));
    }
    Ok(parts)
}

/// 転送元の画素を ROP の番号 `code` と模様 `pat` で、転送先の clip と重なる矩形へ写す。
///
/// 転送元のビットマップの外に写る画素は描かない (guest/bmpmake.golden の copied)。転送元の全ての部分を読んでから書くので、
/// 同じ面で重なっても読んだ値を使う。書いた画素の数を返す (SRCCOPY のときだけ数え、他は 0)。
///
/// # Errors
///
/// [`read_parts`] の誤りと、読み書きできない帯。
pub fn blit(canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, area: Area, source: Source<'_>, (code, pat): (u8, &Pattern)) -> Result<u64, Halt> {
    let (dx, dy) = source.shift;
    let within = Reach { area, bounds: source.pixels.layout().bounds() }.within(Point { x: dx, y: dy });
    if code == SRCCOPY && let Some(count) = replace::copy_dib(canvas, guest, target, within, source)? {
        return Ok(count);
    }
    let mut copied = 0u64;
    // 読んだ画素の置き場は、次の転送に残す (一つ目の矩形が使う)。
    let mut spare = std::mem::take(&mut canvas.scanned().pixels);
    for (part, pixels) in read_parts(canvas, guest, target, within, source, &mut spare)? {
        if code == SRCCOPY {
            let width = row_len(part).ok_or(broken("転送元の画素の数"))?;
            copied = copied.saturating_add(replace(canvas, guest, &target.pixels, part, &Rows::packed(&pixels, width))?);
            spare = pixels;
            continue;
        }
        let mut next = pixels.iter().copied();
        let pat = pat.laid(part, Reading::of_rop3(code))?;
        let pixel = |x, y, old| {
            let source = next.next().ok_or(broken("転送元の画素の数"))?;
            Ok::<_, Halt>(rop3(code, Operands { pattern: pat.at(sake_raster::geom::Point { x, y }), source, destination: old }))
        };
        paint(canvas, guest, &target.pixels, part, pixel, |halt| halt)?;
        spare = pixels;
    }
    canvas.scanned().pixels = spare;
    Ok(copied)
}
