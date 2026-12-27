//! 合わせた画素を転送先の面へ書く。

use sake_geom::{Point, Size};
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{Bgra, Cells, Formula, Sample, channels, packed};
use crate::brushing::paint;
use crate::canvas::{Canvas, Target};
use crate::surface::Area;
use sake_core::end::Broken;

/// 合わせて書く転送元の矩形。
#[derive(Clone, Copy, Debug)]
pub struct Blended<'a> {
    /// 転送元の矩形の、行の順の画素 (青・緑・赤・上の 8 ビット)。
    pub pixels: &'a [[u8; 4]],
    /// 転送元の矩形の幅と高さ。
    pub size: Size<u32>,
    /// 合わせ方。
    pub formula: Formula,
}

impl Blended<'_> {
    /// 転送先の clip と `area` の重なる画素ごとに、対応する転送元の画素と転送先の画素を [`Formula::mixed`] で合わせて書く。
    /// `None` の画素は元の値のまま。
    ///
    /// # Errors
    ///
    /// 足りない転送元の画素、直接の色でない面、読み書きできない帯。
    pub fn draw(self, canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, area: Area) -> Result<(), Halt> {
        let broken = |what| Halt::Broken(Broken::State(what));
        let depth = target.pixels.layout().depth();
        let sample = Sample { area, source: self.size };
        for part in target.clip.intersect(area).areas() {
            let pixel = |x, y, old| {
                let index = sample.index(Point { x: i64::from(x), y: i64::from(y) }).ok_or(broken("転送元の画素の位置"))?;
                let source = *self.pixels.get(index).ok_or(broken("転送元の画素の位置"))?;
                let target = channels(old, depth).ok_or(broken("直接の色の画素"))?;
                match self.formula.mixed(Cells { source, target }) {
                    Some(mixed) => packed(Bgra(mixed), depth).ok_or(broken("直接の色の画素")),
                    None => Ok::<_, Halt>(old),
                }
            };
            paint(canvas, guest, &target.pixels, *part, pixel, |halt| halt)?;
        }
        Ok(())
    }
}
