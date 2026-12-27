//! グラデーションの矩形と三角形の塗り (GradientFill)。
//!
//! 色の歩みは [`gradient`]、16 ビットの面の並びは [`Ink`] の規則。

use sake_raster::gdi::colormap::Colormap;
use sake_raster::gdi::gradient::{self, Corner, Dither, Ink, Ramp, Shade, Span};
use sake_raster::geom::Point;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::refused;
use crate::brushing::paint;
use crate::canvas::{Canvas, Pixels, Target};
use crate::cases::Gdi32Case;
use crate::state::Format;
use crate::surface::{Area, Depth, Region};

/// 塗る図形。番号は頂点の並びの中の位置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Figures {
    /// 頂点の番号の組の三角形。
    Triangles(Vec<[u32; 3]>),
    /// 頂点の番号の組の矩形。`vertical` なら色は y だけで変わる。頂点の数と等しい番号の組は何も描かない。
    Rectangles {
        /// 左上と右下の番号の組。
        pairs: Vec<[u32; 2]>,
        /// 縦 (GRADIENT_FILL_RECT_V) か。
        vertical: bool,
    },
}

/// 一回の GradientFill の図形。
#[derive(Clone, Debug)]
pub struct Gradient {
    /// 装置の座標の頂点。
    pub corners: Vec<Corner>,
    /// 図形。
    pub figures: Figures,
    /// 全ての図形を囲む矩形。
    pub extent: Area,
    /// DC のパレットが中間調のパレットか (8 ビットの面の混ぜ方が変わる)。
    pub halftone_palette: bool,
}

/// 面の色表の逆引きの表。直の色の面は `None`。
fn colormap_of(pixels: &Pixels) -> Option<Colormap> {
    pixels.layout().depth().masks().is_none().then(|| {
        let colors: Vec<[u8; 3]> = pixels.palette().iter().map(|quad| quad.rgb()).map(|color| [color.red, color.green, color.blue]).collect();
        Colormap::new(&colors)
    })
}

/// グラデーションを塗る面の画素の形式。`map` は [`colormap_of`] の表。白黒のビットマップには何も描かれないので `None`
/// (GradientFill は TRUE を返して画素を変えない。guest/gradpal.golden)。
fn ink_of<'a>(pixels: &Pixels, map: Option<&'a Colormap>, halftone: bool) -> Option<Ink<'a>> {
    if matches!(pixels, Pixels::Device { format: Format::Mono, .. }) {
        return None;
    }
    match pixels.layout().depth() {
        Depth::Indexed1 => map.map(|map| Ink::Indexed(map, Dither::Bilevel)),
        Depth::Indexed4 => map.map(|map| Ink::Indexed(map, Dither::Cube3)),
        Depth::Indexed8 => map.map(|map| Ink::Indexed(map, if halftone { Dither::Cube6 } else { Dither::Cube3 })),
        Depth::Rgb555 => Some(Ink::Rgb555),
        Depth::Rgb565 => Some(Ink::Rgb565),
        Depth::Rgb24 => Some(Ink::Bgr24),
        Depth::Rgb32 => Some(Ink::Bgra32),
    }
}

/// 塗る先。
struct Brushwork<'c, 'g, 'm> {
    canvas: &'c mut dyn Canvas,
    guest: &'c mut Guest<'g>,
    target: &'c Target,
    ink: Option<Ink<'m>>,
}

impl Brushwork<'_, '_, '_> {
    /// 一行の区間の `part` の中の画素を [`Span::at`] の色にする。
    fn span(&mut self, part: Area, y: i64, span: &Span) -> Result<(), Halt> {
        let row = Area { left: span.left.max(part.left), top: y, right: span.right.min(part.right), bottom: y.saturating_add(1) };
        let Some(ink) = self.ink.filter(|_| row.left < row.right) else { return Ok(()) };
        let pixel = |x, y, _| ink.encode(span.at(i64::from(x)), Point { x: i64::from(x), y: i64::from(y) }).ok_or(refused(Gdi32Case::GradientColorOffTable));
        paint(self.canvas, self.guest, &self.target.pixels, row, pixel, |halt| halt)
    }

    /// 三角形の `clip` の中の画素を塗る。
    fn triangle(&mut self, clip: &Region, shade: &Shade) -> Result<(), Halt> {
        let (top, bottom) = shade.rows();
        for part in clip.areas() {
            for y in top.max(part.top)..bottom.min(part.bottom) {
                let Some(span) = shade.span(y) else { continue };
                self.span(*part, y, &span)?;
            }
        }
        Ok(())
    }

    /// 矩形の `clip` の中の画素を [`Ramp::span`] の色にする。
    fn rectangle(&mut self, clip: &Region, ramp: &Ramp) -> Result<(), Halt> {
        for part in clip.intersect(ramp.area()).areas() {
            for y in part.top..part.bottom {
                self.span(*part, y, &ramp.span(y))?;
            }
        }
        Ok(())
    }
}

impl Gradient {
    /// 図形を順に `clip` (外接の矩形 `bounds`) の中へ塗る。矩形は真、三角形は最後に掛かった三角形に面積があれば真。
    ///
    /// # Errors
    ///
    /// 読み書きできない帯と、番号の色の面で逆引きの表に書かれないますの色。
    pub fn draw(self, canvas: &mut dyn Canvas, guest: &mut Guest<'_>, target: &Target, clip: &Region, bounds: Area) -> Result<bool, Halt> {
        let map = colormap_of(&target.pixels);
        let ink = ink_of(&target.pixels, map.as_ref(), self.halftone_palette);
        let mut work = Brushwork { canvas, guest, target, ink };
        match self.figures {
            Figures::Triangles(mesh) => {
                let (shades, drawn) = gradient::triangles(self.corners, &mesh, self.extent, bounds);
                for shade in &shades {
                    work.triangle(clip, shade)?;
                }
                Ok(drawn)
            }
            Figures::Rectangles { pairs, vertical } => {
                let corner = |index: u32| usize::try_from(index).ok().and_then(|index| self.corners.get(index).copied());
                for [first, second] in pairs {
                    let (Some(first), Some(second)) = (corner(first), corner(second)) else { continue };
                    work.rectangle(clip, &gradient::rectangle([first, second], vertical))?;
                }
                Ok(true)
            }
        }
    }
}
