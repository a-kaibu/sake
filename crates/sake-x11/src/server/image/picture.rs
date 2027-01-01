//! pixmap の画素と、画素を合わせる GC の属性。

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, OrAbsent as _};

use crate::region::Region;
use crate::server::{Fail, Unsupported};

/// 画素を持つ pixmap の大きさの上限 (16M 画素、64 MiB)。
const MOST: usize = 1 << 24;
/// 深さ 24 の画素の色の面。
const COLOURS: u32 = 0x00FF_FFFF;
/// 深さ 1 の画素の面。
const BIT: u32 = 1;

/// GC の、画素の値を決める属性。
#[derive(Clone, Copy, Debug)]
pub(in crate::server) struct Paint {
    /// 画素の合わせ方の番号 (0 から 15)。
    pub(in crate::server) raster: u32,
    pub(in crate::server) planes: u32,
    pub(in crate::server) foreground: u32,
    /// 深さ 1 の画像 (Bitmap) の 0 のビットに置く画素。
    pub(in crate::server) background: u32,
    /// 塗り方が前景の一色 (FillSolid)。
    pub(in crate::server) solid: bool,
    /// `CopyArea` の後で、写せなかった所を知らせる。
    pub(in crate::server) exposures: bool,
}

impl Default for Paint {
    fn default() -> Paint {
        // GXcopy。
        Paint { raster: 3, planes: u32::MAX, foreground: 0, background: 1, solid: true, exposures: true }
    }
}

impl Paint {
    /// 下の画素 `below` に `over` を合わせた画素。番号の下位の 4 ビットは、(上, 下) が (1,1)・(1,0)・(0,1)・(0,0) のときの結果。
    pub(super) fn mix(self, over: u32, below: u32) -> u32 {
        let pick = |bit: u32, value: u32| if self.raster & bit != 0 { value } else { 0 };
        let result = pick(1, over & below) | pick(2, over & !below) | pick(4, !over & below) | pick(8, !over & !below);
        (result & self.planes) | (below & !self.planes)
    }

    /// 結果が下の画素の `colours` の面に依らないか。
    pub(super) const fn hides_below(self, colours: u32) -> bool {
        // GXclear・GXcopy・GXcopyInverted・GXset。
        matches!(self.raster, 0 | 3 | 12 | 15) && self.planes & colours == colours
    }
}

/// pixmap の画素。
#[derive(Clone, Debug)]
pub(in crate::server) struct Picture {
    pub(super) size: Size<u16>,
    /// 深さの分の、画素の面。
    colours: u32,
    /// 一行ずつの画素。何も書いていなければ空で、全ての画素は 0。
    pub(super) pixels: Vec<u32>,
    /// sake が中身を計算できない所。
    pub(super) unknown: Region,
}

impl Picture {
    /// 全ての画素が 0 の pixmap。`depth` は 1 か 24。
    pub(in crate::server) fn new(size: Size<u16>, depth: u8) -> Picture {
        let colours = if depth == 1 { BIT } else { u32::MAX };
        Picture { size, colours, pixels: Vec::new(), unknown: Region::default() }
    }

    pub(in crate::server) fn bounds(&self) -> Rect<i32> {
        bounds(self.size)
    }

    /// `at` の画素の、並びの中の位置。pixmap の外なら `None`。
    pub(super) fn index(&self, at: Point<i32>) -> Option<usize> {
        let x = usize::try_from(at.x).ok().filter(|x| *x < usize::from(self.size.width))?;
        let y = usize::try_from(at.y).ok().filter(|y| *y < usize::from(self.size.height))?;
        Some(y.saturating_mul(usize::from(self.size.width)).saturating_add(x))
    }

    pub(in crate::server) fn read(&self, at: Point<i32>) -> u32 {
        self.index(at).and_then(|index| self.pixels.get(index)).copied().absent(Absent::NotFound, 0)
    }

    /// この画素の `origin` から大きさ `size` の所を、左上を原点にして切り出す。`area` (切り出した中の座標) の外は写さない。
    pub(in crate::server) fn cut(&self, origin: Point<i32>, size: Size<u16>, area: &Region) -> Result<Picture, Fail> {
        let mut part = Picture::new(size, 24);
        part.draw(area, Paint::default(), |at| self.read(Point { x: at.x.saturating_add(origin.x), y: at.y.saturating_add(origin.y) }))?;
        part.lose(&self.unknown.moved(Point { x: origin.x.saturating_neg(), y: origin.y.saturating_neg() }).intersection(area));
        Ok(part)
    }

    /// `area` の pixmap の中の各点に `over` の画素を合わせる。
    pub(in crate::server) fn draw(&mut self, area: &Region, paint: Paint, over: impl Fn(Point<i32>) -> u32) -> Result<(), Fail> {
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
        if paint.hides_below(self.colours & COLOURS) {
            self.unknown = self.unknown.subtract(&area);
        }
        let colours = self.colours;
        for rect in area.rects() {
            for y in rect.top..rect.bottom {
                for x in rect.left..rect.right {
                    let at = Point { x, y };
                    let Some(index) = self.index(at) else { continue };
                    let Some(pixel) = self.pixels.get_mut(index) else { continue };
                    *pixel = paint.mix(over(at), *pixel) & colours;
                }
            }
        }
        Ok(())
    }

    /// `area` は中身を計算できない。
    pub(in crate::server) fn lose(&mut self, area: &Region) {
        self.unknown = self.unknown.union(&area.intersection(&Region::new(self.bounds())));
    }

    /// `area` の全ての点の中身が分かるか。
    pub(in crate::server) fn knows(&self, area: &Region) -> bool {
        self.unknown.intersection(area).is_empty()
    }
}

fn bounds(size: Size<u16>) -> Rect<i32> {
    Rect { left: 0, top: 0, right: i32::from(size.width), bottom: i32::from(size.height) }
}
