//! 筆が画素ごとに置く、不透明度を掛けた色。

use crate::paint::picture::Placed;
use sake_gdiplus_rules::bounds::PerUnit;
use crate::paint::Placed as _;
use sake_ordered::BTreeMap;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent as _};
use std::ops::Range;


use sake_winapi::step::Halt;
use sake_num::host_len;
use crate::cases::GdiplusCase;
use crate::image::leave::lost;
use crate::image::sheets::Sheets;
use sake_winapi::guest::Guest;
use sake_gdiplus_rules::brush::{Brush, Hatch, Texture};
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::matrix::Matrix;
use sake_gdiplus_rules::paint::gouraud::Gouraud;
use sake_gdiplus_rules::paint::radial::Radial;
use sake_gdiplus_rules::ramp::Ramp;
use sake_gdiplus_rules::warp::Warp;
use sake_gdiplus_rules::paint::brush::{Hatching, Picture, Tiling, covering, mesh, mesh_level, whole_shift};
use sake_vector::real::Real;

/// 整数だけ動かした絵の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tiles {
    /// 筆の持つ絵の画素。不透明度を掛けた 32 ビットの色。
    plane: Plane,
    /// 絵の大きさと並べ方。
    picture: Picture,
    /// 絵の左上の位置。
    corner: (i32, i32),
}

/// 回したり拡大したりした絵の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Turned {
    /// 筆の持つ絵の画素。不透明度を掛けた 32 ビットの色。
    plane: Plane,
    /// 絵の大きさと並べ方。
    picture: Picture,
    /// 描く先の画素から絵の中の位置への写し。
    warp: Warp,
}

/// 筆の色の決め方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Ink {
    /// 一色。
    Even(u32),
    /// 網かけ。
    Mesh {
        /// 形の 8 行 ([`MESHES`])。
        rows: [u16; 8],
        /// 濃さごとの色。
        shades: [u32; 4],
        /// 形の左上の位置。
        origin: Point<u32>,
    },
    /// 絵。
    Tiles(Tiles),
    /// 回した絵。
    Turned(Turned),
    /// 線のグラデーション。
    Ramp(Ramp),
    /// 描く絵。
    Image(Placed),
    /// 一色に囲まれた道のグラデーション。
    Radial(Radial),
    /// 点ごとに色の違う道のグラデーション。
    Gouraud(Gouraud),
    /// 色を決められない筆。塗りは GenericError で終わる。
    Void,
}

impl Ink {
    /// 筆 `brush` を、長さ 1 が `dots` 画素の面へ、原点 `origin` で塗る色。光の強さで混ぜるなら `gamma`。
    ///
    /// # 契約
    /// - 拒む: [`Radial::new`] の引けない道のグラデーションの筆は `PathGradientFill`、[`Warp::of`] の拒む行列の絵の筆は `TurnedTexture`、画素が表に無ければ内部の不変条件の違反
    /// - 後: 筆の色。行列を裏返せない線のグラデーションの筆は [`Ink::Void`] @test(sake::guests gdipgrad::the_default_host_matches_windows) @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows) @test(sake::guests gdipwarp::the_default_host_matches_windows)
    pub(super) fn of(sheets: &Sheets, brush: &Brush, (origin, gamma, dots): ([u32; 2], bool, Real)) -> Result<Ink, Halt> {
        match brush {
            Brush::Solid { color } => Ok(Ink::Even(covering(*color))),
            Brush::Hatch { hatch: Hatch { style, fore, back }, .. } => {
                let [left, top] = origin;
                Ok(Ink::Mesh { rows: mesh(*style), shades: Hatching { fore: *fore, back: *back }.shades(gamma), origin: Point { x: left, y: top } })
            }
            Brush::Texture(Texture { image, wrap, matrix }) => {
                let once = *wrap == 4;
                let (across, down) = (Tiling { folded: matches!(wrap, 1 | 3), once }, Tiling { folded: matches!(wrap, 2 | 3), once });
                let Some(found) = sheets.held.get(&image.sheet) else { return Err(Halt::Broken(lost())) };
                let plane = found.plane;
                let picture = Picture { size: Size { width: plane.width, height: plane.height }, across, down };
                if let Some(corner) = whole_shift(matrix).filter(|_| dots.equals(Real::ONE) && matches!(wrap, 0 | 4)) {
                    return Ok(Ink::Tiles(Tiles { plane, picture, corner }));
                }
                let placed = Matrix::of(PerUnit(dots).scaled(matrix.elements()));
                let Some(warp) = Warp::of(&placed) else { return Err(Halt::Refused(GdiplusCase::TurnedTexture.into())) };
                Ok(Ink::Turned(Turned { plane, picture, warp }))
            }
            Brush::Line(line) => Ok(Ramp::of(line, dots).map(Ink::Ramp).absent(Absent::Declined, Ink::Void)),
            Brush::PathGradient(gradient) => {
                let found = Radial::new(gradient).map(Ink::Radial).or_else(|| Gouraud::new(gradient).map(Ink::Gouraud));
                match found {
                    Some(ink) if !gamma && dots.equals(Real::ONE) => Ok(ink),
                    _ => Err(Halt::Refused(GdiplusCase::PathGradientFill.into())),
                }
            }
        }
    }

    /// 行 `y` の画素 `columns` の色。
    ///
    /// # 契約
    /// - 拒む: 絵の筆の画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの、不透明度を掛けた色。並べない所と [`Ink::Void`] は 0 @test(sake::guests gdipfill::the_default_host_matches_windows) @test(sake::guests gdiptile::the_default_host_matches_windows)
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Guest, u32, Range<u32>) -> Result<Vec<u32>, Halt>)]
    pub(super) fn row(&self, memory: &mut Guest<'_>, y: u32, columns: Range<u32>) -> Result<Vec<u32>, Halt> {
        match self {
            Ink::Even(color) => Ok(columns.map(|_| *color).collect()),
            Ink::Mesh { rows, shades, origin } => {
                let shade = |x: u32| shades.get(usize::from(mesh_level(rows, *origin, Point { x, y }))).copied().absent(Absent::PastEnd, 0);
                Ok(columns.map(shade).collect())
            }
            Ink::Tiles(tiles) => tiles.line(memory, y, columns),
            Ink::Turned(turned) => turned.line(memory, y, columns),
            Ink::Ramp(ramp) => Ok(ramp.line(y, columns)),
            Ink::Image(placed) => placed.line(memory, y, columns),
            Ink::Radial(radial) => Ok(columns.map(|x| radial.at(Point { x, y })).collect()),
            Ink::Gouraud(gouraud) => Ok(gouraud.row(y, columns)),
            Ink::Void => Ok(columns.map(|_| 0).collect()),
        }
    }
}

impl Tiles {
    /// 行 `y` の画素 `columns` の色。
    ///
    /// # 契約
    /// - 拒む: 画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの絵の色。繰り返さない絵の外は 0 @test(sake::guests gdiptile::the_default_host_matches_windows)
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Guest, u32, Range<u32>) -> Result<Vec<u32>, Halt>)]
    fn line(&self, memory: &mut Guest<'_>, y: u32, columns: Range<u32>) -> Result<Vec<u32>, Halt> {
        let mut pixels = vec![0; self.plane.span(self.plane.width)];
        let Some(line) = self.picture.row(y, self.corner.1) else {
            return Ok(columns.map(|_| 0).collect());
        };
        memory.read_into(self.plane.place(Point { x: 0, y: line }).0, &mut pixels)?;
        let (cells, _) = pixels.as_chunks::<4>();
        let color = |x: u32| {
            let at = self.picture.column(x, self.corner.0);
            at.and_then(|at| cells.get(host_len(at))).map(|cell| u32::from_le_bytes(*cell)).absent(Absent::PastEnd, 0)
        };
        Ok(columns.map(color).collect())
    }
}

impl Turned {
    /// 行 `y` の画素 `columns` の色。
    ///
    /// # 契約
    /// - 拒む: 画素に触れられなければ `MemFault`
    /// - 後: 画素ごとの、周りの 4 画素を混ぜた色。繰り返さない絵の外の画素は 0 として混ぜる @test(sake::guests gdipwarp::the_default_host_matches_windows)
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Guest, u32, Range<u32>) -> Result<Vec<u32>, Halt>)]
    fn line(&self, memory: &mut Guest<'_>, y: u32, columns: Range<u32>) -> Result<Vec<u32>, Halt> {
        let mut colors = Vec::new();
        // 読んだ絵の行。一本の走査線は、同じ行の画素を何度も拾う。
        let mut lines: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        for x in columns {
            let color = self.picture.warped(&self.warp, Point { x, y }, |at| {
                let pixels = lines.entry(at.y).or_try_insert_with(|| {
                    let mut pixels = vec![0; self.plane.span(self.plane.width)];
                    memory.read_into(self.plane.place(Point { x: 0, y: at.y }).0, &mut pixels).map(|()| pixels)
                })?;
                let (cells, _) = pixels.as_chunks::<4>();
                Ok::<u32, Halt>(cells.get(host_len(at.x)).map(|cell| u32::from_le_bytes(*cell)).absent(Absent::PastEnd, 0))
            })?;
            colors.push(color);
        }
        Ok(colors)
    }
}
