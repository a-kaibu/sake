//! ブラシの色の、面の形式での模様。

use sake_num::{Absent, OrAbsent};
use sake_raster::geom::{Point, Size};
use sake_winapi::step::Halt;

use super::{Inks, broken, ink, refused, solid_raw, hatch_raw, tile_cells};
use crate::canvas::{Canvas, Target};
use crate::cases::Gdi32Case;
use crate::paint::{Along, cell_step, dither_index, hatch_line, tile_row};
use crate::surface::{Area, Depth, Rgb, to_raw};
use crate::tile::{Axis, Reading, Run, Step, lead, pixel};
use crate::tools::Brush;

/// ブラシの模様: 一色か、白黒のビットマップへの単色のブラシの 8x8 の白黒か、
/// 網かけのブラシ (8 ごとの並び。ブラシの原点だけずれる)。
#[derive(Clone)]
pub enum Pattern {
    /// 一色。
    Solid(u32),
    /// 白黒のビットマップへの 8x8 の網かけ。
    Dither(Box<[u32; 64]>),
    /// 前景・背景・形 (0..=5)・ブラシの原点。
    Hatch {
        /// 線の色。
        fore: u32,
        /// 背景の色。
        back: u32,
        /// 形。
        style: u32,
        /// ブラシの原点。
        origin: [i32; 2],
    },
    /// ビットマップの模様 (上の行からの生の値・幅と高さ・ブラシの原点・塗る面の形式)。
    Tile {
        /// 上の行からの生の値。
        cells: Vec<u32>,
        /// 幅と高さ。
        size: [u32; 2],
        /// ブラシの原点。
        origin: [i32; 2],
        /// 塗る面の形式。
        depth: Depth,
    },
}

/// 塗る矩形の左の端と混ぜ方に合わせた模様。ビットマップの模様の並びはその二つで変わるので、画素の値はここからだけ読む。
pub struct Laid<'a> {
    pattern: &'a Pattern,
    /// 矩形の左の端。
    left: u32,
    /// 左の端の画素の、模様の行の中のバイトの位置 (ビットマップの模様だけ)。
    lead: u32,
}

impl Pattern {
    /// 装置の座標の矩形 `area` を `reading` の混ぜ方で塗る模様。
    ///
    /// # 契約
    /// - 拒む: 左の端が面の外なら `End` (内部の不変条件の違反)
    /// - 後: 左の端から [`lead`] の位置で始まる模様 @test(sake::guests patphase::the_default_host_matches_windows) @test(sake::guests patmix::the_default_host_matches_windows) @test(sake::guests patshape::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 面の外の左の端。
    pub fn laid(&self, area: Area, reading: Reading) -> Result<Laid<'_>, Halt> {
        let left = u32::try_from(area.left).map_err(|_| broken("面の外の画素"))?;
        let lead = match self {
            Pattern::Tile { size: [width, _], origin: [from, _], depth, .. } => {
                // 8 ビットより浅い面では、混ぜ方によらず一つの読み方になる (guest/patshape.golden の indexed4)。
                let reading = if depth.bits() < 8 { Reading::Mixed } else { reading };
                lead(left, Axis { origin: *from, size: *width }, Step(cell_step(*depth)), reading)
            }
            Pattern::Solid(_) | Pattern::Dither(_) | Pattern::Hatch { .. } => 0,
        };
        Ok(Laid { pattern: self, left, lead })
    }
}

impl Laid<'_> {
    /// 装置の座標 `spot` が網かけの線の間か。透明の背景の図形の塗りは、この画素を残す。
    ///
    /// # 契約
    /// - 後: 網かけの模様の線でない画素だけが真 @test(sake::guests hatchmode::the_default_host_matches_windows)
    pub(crate) const fn gap(&self, spot: Point<u32>) -> bool {
        match self.pattern {
            Pattern::Hatch { style, origin, .. } => !hatch_line(*style, spot, Point { x: origin[0], y: origin[1] }),
            Pattern::Solid(_) | Pattern::Dither(_) | Pattern::Tile { .. } => false,
        }
    }

    /// # 契約
    /// - 後: 装置の座標 `spot` の画素の模様の値 @test(sake::guests patphase::the_default_host_matches_windows)
    #[must_use]
    pub fn at(&self, spot: Point<u32>) -> u32 {
        let Point { x, y } = spot;
        match self.pattern {
            Pattern::Solid(value) => *value,
            Pattern::Dither(cells) => cells.get(dither_index(Point { x, y })).copied().absent(Absent::PastEnd, 0),
            Pattern::Hatch { fore, back, style, origin } => {
                if hatch_line(*style, Point { x, y }, Point { x: origin[0], y: origin[1] }) { *fore } else { *back }
            }
            Pattern::Tile { cells, size: [width, height], origin: [_, top], depth } => {
                let step = cell_step(*depth);
                let row = tile_row(y, *top, Size { width: *width, height: *height });
                let at = Along { lead: self.lead, left: self.left, step }.at(x);
                pixel(cells.get(row..).absent_default(Absent::PastEnd), at, Run { size: *width, step: Step(step) })
            }
        }
    }
}

/// ブラシの色の、DIB の形式での模様。中空のブラシなら `None` (何も描かない。Windows 実機 guest/hollowfill.golden)。
///
/// # Errors
///
/// 測っていない色と面、無い模様。
pub fn pattern(canvas: &dyn Canvas, brush: Brush, target: &Target) -> Result<Option<Pattern>, Halt> {
    let attributes = &target.dc.attributes;
    let inks = Inks::of(&target.pixels);
    let raw = |color: Rgb| to_raw(color, Depth::Rgb32, &[]).ok_or(broken("32 ビットの色"));
    let empty = refused(Gdi32Case::DibEmptyColorTable);
    Ok(Some(match brush {
        Brush::Solid(color) => {
            let color = ink(canvas, target, color)?;
            if inks.mono {
                let mut cells = Box::new([0; 64]);
                for (cell, shade) in cells.iter_mut().zip(crate::mono::brush(color)) {
                    *cell = raw(shade)?;
                }
                Pattern::Dither(cells)
            } else {
                Pattern::Solid(solid_raw(color, inks.depth, inks.palette).ok_or(empty)?)
            }
        }
        Brush::Hollow => return Ok(None),
        Brush::Hatch(color, style) => {
            // 実機 (guest/gdihatch.golden): TRANSPARENT でも PatBlt では背景を塗る。
            let back = ink(canvas, target, attributes.background())?;
            let [fore, back] = hatch_raw(ink(canvas, target, color)?, back, inks.depth, inks.palette).ok_or(empty)?;
            Pattern::Hatch { fore: inks.stored(fore), back: inks.stored(back), style, origin: attributes.brush_origin().used() }
        }
        Brush::Tile(handle) => {
            let tile = canvas.tile(handle).ok_or(broken("ブラシの模様が無い"))?;
            Pattern::Tile { cells: tile_cells(canvas, tile, &inks, target)?, size: [tile.width, tile.height], origin: attributes.brush_origin().used(), depth: inks.depth }
        }
    }))
}

