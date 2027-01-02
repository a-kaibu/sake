//! 楕円と丸い角の矩形の、枠の無い塗りと領域 (guest/roundrgn.golden)。

use sake_geom::FillRule;
use super::arc::{self, ArcBox, Reach, Turn};
use super::bezier;
use super::region::{Area, Held, Region};
use super::scan;
use crate::geom::Size;

/// 閉じた折れ線 `line` (28.4) の塗る画素の領域。囲む矩形は点を囲む最も小さい矩形で、多角形の領域と違って下の空の行まで
/// 延びない (guest/roundrgn.golden の幅 3 高さ 700 の楕円は、下端が図形の下端 699 でなく画素のある 619)。
fn region(line: &[(i64, i64)]) -> Held {
    Region::of_rows(&scan::polygon_rows(&[line], FillRule::Alternate, i64::MIN..i64::MAX)).into()
}

/// 塗るだけの図形の箱。
fn filled(area: Area) -> ArcBox {
    ArcBox::new(Reach::Filled, [area.left, area.top, area.right, area.bottom], Turn::Counterclockwise)
}

/// CreateEllipticRgn の領域。
///
/// # 契約
/// - 後: 矩形に入る楕円の点。幅か高さが 0 なら、左か上へ一画素ずれた一画素の幅か高さの帯 @test(the_ellipses_match_windows_at_every_measured_size) @test(sake::guests roundrgn::the_default_host_matches_windows)
#[must_use]
pub fn elliptic(area: Area) -> Held {
    region(&bezier::chain(&arc::whole_ellipse(&filled(area))))
}

/// CreateRoundRectRgn の領域。`corner` は角の楕円の幅と高さで、符号はどちらでもよい。
///
/// # 契約
/// - 後: 角の丸い矩形の点。角のどちらかが 0 なら丸くなく、右と下が一画素内側の矩形 @test(sake::guests roundrgn::the_default_host_matches_windows)
#[must_use]
pub fn round_rect(area: Area, corner: Size<i32>) -> Held {
    let edges = [area.left, area.top, area.right, area.bottom].map(arc::wrap_i32);
    let corners = arc::round_corners(&filled(area), edges, corner);
    region(&corners.iter().flat_map(|corner| bezier::chain(corner)).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests;
