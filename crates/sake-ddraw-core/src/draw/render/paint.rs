//! 図形を順に面の画素へ描く。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::soft3d::paint::{Fill, Pipe, Shading, rasterize_line, rasterize_point, rasterize_polygon};
use sake_raster::soft3d::range::{self, Corner, Side};
use sake_raster::soft3d::{Beyond, clip::Screen};
use sake_raster::surface::plane::{Plane, Rect};

use crate::figures::Figures;
use crate::vertices::twice_area;

/// 図形の塗り方。
pub(super) struct Style {
    /// 色を頂点の間で混ぜる (そうでなければ第一の頂点の色)。
    pub(super) smooth: bool,
    /// カリング (レンダーステート 22)。
    pub(super) cull: u32,
    pub(super) fill: Fill,
    /// 線の終わりの画素を描く。
    pub(super) last: bool,
    pub(super) screen: Screen,
    /// 深度の範囲で切る。
    pub(super) cut: bool,
}

/// 図形を順に面へ描く。
pub(super) fn paint<T: Corner>(bytes: &mut [u8], plane: Plane, (figures, style): (Figures<T>, Style), shading: Shading, view: Rect, pipe: &mut Pipe<'_>) -> Result<(), Beyond> {
    let (Figures { points, segments, triangles }, Style { smooth, cull, fill, last, screen, cut }) = (figures, style);
    for point in points {
        if cut && !point.shown() {
            continue;
        }
        let Some(point) = point.placed(&screen) else { continue };
        rasterize_point(bytes, plane, (&point, shading), view, pipe)?;
    }
    for tips in segments {
        let tips = range::shaded(tips, smooth);
        let Some([first, second]) = (if cut { range::cut_line(tips) } else { Some(tips) }) else { continue };
        let (Some(first), Some(second)) = (first.placed(&screen), second.placed(&screen)) else { continue };
        rasterize_line(bytes, plane, ([first, second], shading), view, pipe, last)?;
    }
    for corners in triangles {
        let corners = range::shaded(corners, smooth);
        let parts = if cut { range::cut_triangle(&corners) } else { None };
        let whole = range::whole_triangle(&corners);
        let Some(sides) = parts.as_deref().absent(Absent::Declined, &whole).iter().map(|side| side.placed(&screen)).collect::<Option<Vec<Side>>>() else { continue };
        let points: Vec<[f32; 2]> = sides.iter().map(|side| side.vertex.at).collect();
        let Some(area) = twice_area(&points) else { continue };
        // 列挙の外のカリングは、ソフトウェアラスタライザではカリングしない (kikizake D3D7.STATES.OTHER)。
        let culled = match cull {
            2 => area > 0,
            3 => area < 0,
            _ => false,
        };
        // カリングは点には効かず、面積の無い三角形も点と辺は描く (kikizake D3D7.CULL)。
        if fill != Fill::Points && (culled || (fill == Fill::Solid && area == 0)) {
            continue;
        }
        rasterize_polygon(bytes, plane, (&sides, shading), view, pipe, (fill, last))?;
    }
    Ok(())
}
