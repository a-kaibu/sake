//! 伸縮の転送 (StretchBlt・StretchDIBits): 転送先の画素ごとに転送元を選び、ROP を適用する。

use sake_geom::{Point, Size};
use sake_raster::gdi::halftone;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{broken, refused, replace};
use crate::brushing::{Pattern, paint};
use crate::canvas::{Canvas, Target};
use crate::cases::Gdi32Case;
use crate::rows::Rows;
use crate::stretch::Stretch;
use crate::surface::{Area, Depth, Operands, SRCCOPY, rop3};
use crate::tile::Reading;
use crate::transfer::halftone_fits;

/// COLORONCOLOR。
const COLORONCOLOR: u32 = 3;
/// HALFTONE。
const HALFTONE: u32 = 4;

/// 伸縮の転送の注文。
#[derive(Clone, Copy)]
pub struct Scaled<'a> {
    /// 転送元の画素 (上の行から、幅は転送元の幅)。
    pub pixels: &'a [u32],
    /// 転送元と転送先の大きさ、位置、モード。
    pub stretch: Stretch,
    /// 転送元の画素の形式 (`pixels` に変える前)。
    pub source: Depth,
    /// ROP の番号。
    pub code: u8,
}

impl Scaled<'_> {
    /// 転送元の矩形の画素を HALFTONE で転送先の大きさに伸縮した画素。規則は [`halftone`]。上の 8 ビットは 0。
    ///
    /// # Errors
    ///
    /// 24・32 ビットでない面、大きすぎる先、大きな元の拡大。
    fn halftoned(&self, target: &Target) -> Result<Vec<u32>, Halt> {
        let byte_depth = |depth| matches!(depth, Depth::Rgb24 | Depth::Rgb32);
        if !byte_depth(self.source) || !byte_depth(target.pixels.layout().depth()) {
            return Err(refused(Gdi32Case::HalftoneDepth));
        }
        let size = |n: i64| usize::try_from(n).map_err(|_| broken("伸縮の大きさ"));
        let (dw, dh) = (size(self.stretch.target.width)?, size(self.stretch.target.height)?);
        if !halftone_fits(Size { width: dw, height: dh }) {
            return Err(refused(Gdi32Case::HalftoneTooLarge));
        }
        if self.pixels.is_empty() || dw == 0 || dh == 0 {
            return Ok(Vec::new());
        }
        let colors = self.pixels.iter().map(|raw| {
            let [blue, green, red, _] = raw.to_le_bytes();
            [blue, green, red]
        });
        let source = halftone::Picture::new(size(self.stretch.source.width)?, colors.collect()).ok_or(broken("転送元の画素の並び"))?;
        let stretched = halftone::stretched(&source, sake_raster::geom::Size { width: dw, height: dh }).ok_or(refused(Gdi32Case::HalftoneLargeSource))?;
        Ok(stretched.pixels().iter().map(|&[blue, green, red]| u32::from_le_bytes([blue, green, red, 0])).collect())
    }

    /// 転送先の clip と `area` の重なる画素を書く。行ごと置き換えた画素の数を返す (SRCCOPY の速い道だけを数える)。
    ///
    /// SRCCOPY の HALFTONE は、伸縮した絵全体を先に作り、それを等倍で写す (どの画素も周りの画素で決まる)。SRCCOPY でない ROP の
    /// HALFTONE は中央の画素を一つ選ぶ。
    ///
    /// # Errors
    ///
    /// [`Scaled::halftoned`] の誤り、足りない転送元の画素、読み書きできない帯。
    pub fn draw(self, canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, area: Area, pat: &Pattern) -> Result<u64, Halt> {
        if self.stretch.mode == HALFTONE && self.code == SRCCOPY {
            let pixels = self.halftoned(target)?;
            let stretch = Stretch { source: self.stretch.target, mode: COLORONCOLOR, ..self.stretch };
            return Scaled { pixels: &pixels, stretch, ..self }.draw(canvas, guest, target, area, pat);
        }
        let code = self.code;
        let mut copied = 0u64;
        for part in target.clip.intersect(area).areas() {
            let part = *part;
            if code == SRCCOPY && let Some(rows) = Rows::scaled(self.pixels, &self.stretch, part) {
                copied = copied.saturating_add(replace(canvas, guest, &target.pixels, part, &rows)?);
                continue;
            }
            let pat = pat.laid(part, Reading::of_rop3(code))?;
            let pixel = |x, y, old| {
                let source = self.stretch.pixel(self.pixels, Point { x: i64::from(x), y: i64::from(y) }).ok_or(broken("伸縮の転送元の画素"))?;
                Ok::<_, Halt>(rop3(code, Operands { pattern: pat.at(sake_raster::geom::Point { x, y }), source, destination: old }))
            };
            paint(canvas, guest, &target.pixels, part, pixel, |halt| halt)?;
        }
        Ok(copied)
    }
}
