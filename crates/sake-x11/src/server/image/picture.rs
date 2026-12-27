//! pixmap の画素と、画素を合わせる GC の属性。

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, OrAbsent as _};

use crate::region::Region;
use crate::server::{Fail, Unsupported};

/// 画素を持つ pixmap の大きさの上限 (16M 画素、64 MiB)。
const MOST: usize = 1 << 24;
/// 深さ 24 の画素の色の面。
const COLOURS: u32 = 0x00FF_FFFF;

/// GC の、画素の値を決める属性。
#[derive(Clone, Copy, Debug)]
pub(in crate::server) struct Paint {
    /// 画素の合わせ方の番号 (0 から 15)。
    pub(in crate::server) raster: u32,
    pub(in crate::server) planes: u32,
    pub(in crate::server) foreground: u32,
    /// 塗り方が前景の一色 (FillSolid)。
    pub(in crate::server) solid: bool,
    /// `CopyArea` の後で、写せなかった所を知らせる。
    pub(in crate::server) exposures: bool,
}

impl Default for Paint {
    fn default() -> Paint {
        // GXcopy。
        Paint { raster: 3, planes: u32::MAX, foreground: 0, solid: true, exposures: true }
    }
}

impl Paint {
    /// 下の画素 `below` に `over` を合わせた画素。番号の下位の 4 ビットは、(上, 下) が (1,1)・(1,0)・(0,1)・(0,0) のときの結果。
    pub(super) fn mix(self, over: u32, below: u32) -> u32 {
        let pick = |bit: u32, value: u32| if self.raster & bit != 0 { value } else { 0 };
        let result = pick(1, over & below) | pick(2, over & !below) | pick(4, !over & below) | pick(8, !over & !below);
        (result & self.planes) | (below & !self.planes)
    }

    /// 結果が下の画素の色に依らないか。
    pub(super) const fn hides_below(self) -> bool {
        // GXclear・GXcopy・GXcopyInverted・GXset。
        matches!(self.raster, 0 | 3 | 12 | 15) && self.planes & COLOURS == COLOURS
    }
}

/// 深さ 24 の pixmap の画素。
#[derive(Clone, Debug)]
pub(in crate::server) struct Picture {
    pub(super) size: Size<u16>,
    /// 一行ずつの画素。何も書いていなければ空で、全ての画素は 0。
    pub(super) pixels: Vec<u32>,
    /// sake が中身を計算できない所。
    pub(super) unknown: Region,
}

impl Picture {
    /// 中身を持たない深さ (1) の pixmap は、全体を計算できない所にする。
    pub(in crate::server) fn new(size: Size<u16>, depth: u8) -> Picture {
        let unknown = if depth == 24 { Region::default() } else { Region::new(bounds(size)) };
        Picture { size, pixels: Vec::new(), unknown }
    }

    pub(super) fn bounds(&self) -> Rect<i32> {
        bounds(self.size)
    }

    /// `at` の画素の、並びの中の位置。pixmap の外なら `None`。
    pub(super) fn index(&self, at: Point<i32>) -> Option<usize> {
        let x = usize::try_from(at.x).ok().filter(|x| *x < usize::from(self.size.width))?;
        let y = usize::try_from(at.y).ok().filter(|y| *y < usize::from(self.size.height))?;
        Some(y.saturating_mul(usize::from(self.size.width)).saturating_add(x))
    }

    pub(super) fn read(&self, at: Point<i32>) -> u32 {
        self.index(at).and_then(|index| self.pixels.get(index)).copied().absent(Absent::NotFound, 0)
    }

    /// `area` の pixmap の中の各点に `over` の画素を合わせる。
    pub(super) fn draw(&mut self, area: &Region, paint: Paint, over: impl Fn(Point<i32>) -> u32) -> Result<(), Fail> {
        let area = area.intersection(&Region::new(self.bounds()));
        if area.is_empty() {
            return Ok(());
        }
        if self.pixels.is_empty() {
            let count = usize::from(self.size.width).saturating_mul(usize::from(self.size.height));
            if count > MOST {
                return Err(Fail::Unsupported(Unsupported::Argument(53)));
            }
            self.pixels = vec![0; count];
        }
        if paint.hides_below() {
            self.unknown = self.unknown.subtract(&area);
        }
        for rect in area.rects() {
            for y in rect.top..rect.bottom {
                for x in rect.left..rect.right {
                    let at = Point { x, y };
                    let Some(index) = self.index(at) else { continue };
                    let Some(pixel) = self.pixels.get_mut(index) else { continue };
                    *pixel = paint.mix(over(at), *pixel);
                }
            }
        }
        Ok(())
    }

    /// `area` は中身を計算できない。
    pub(super) fn lose(&mut self, area: &Region) {
        self.unknown = self.unknown.union(&area.intersection(&Region::new(self.bounds())));
    }

    /// `area` の全ての点の中身が分かるか。
    pub(super) fn knows(&self, area: &Region) -> bool {
        self.unknown.intersection(area).is_empty()
    }
}

fn bounds(size: Size<u16>) -> Rect<i32> {
    Rect { left: 0, top: 0, right: i32::from(size.width), bottom: i32::from(size.height) }
}
