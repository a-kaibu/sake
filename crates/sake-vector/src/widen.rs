//! 図形の輪郭を線の太さだけ太らせて、縁の輪郭にする計算 (guest/d2dstroke.golden の trace.* と style.* の行)。

use sake_num::{Absent, OrAbsent as _};

use super::figure::{Contour, Kind, Outline, Piece, same};
use super::matrix::Matrix;
use super::pen::{Directed, Cap, LOOSE, Pen, Stretch, Way};
use super::rail::{Join, Rails, spot};
use super::smooth::divided;
use super::stroke::Stroke;
use crate::Refusal;
use crate::real::{Double, Real};

/// 直線を飛ばす長さの二乗。
pub const SHORT: Double = Double::exact(0.25 * 1e-4);
/// 曲線を飛ばす長さと、引く点の向きが無いと見る長さの二乗。
const TIGHT: Double = Double::exact(0.25 * 0.25 * 1e-4);
/// 曲線の終わりの側で、向きが無いと見る長さの二乗。
const TIGHTER: Double = Double::exact(0.25 * 0.25 * 1e-4 / 8.0);

/// 線の端と角。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// 始めと終わりの端。
    pub caps: [Cap; 2],
    /// 点線の点と、引かない線との境の端。
    pub dash: Cap,
    /// 角。
    pub join: Join,
}

impl Look {
    /// 書式の無い線。
    pub const PLAIN: Look = Look { caps: [Cap::Flat; 2], dash: Cap::Flat, join: Join::Miter(Double::exact(10.0)) };

    /// 書式 `stroke` の線。
    ///
    /// # 契約
    /// - 後: 番号の端と、尖りの限りを持つ角 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub fn of(stroke: &Stroke) -> Look {
        let limit = Double::of(stroke.miter);
        let join = match stroke.join {
            0 => Join::Miter(limit),
            1 => Join::Bevel,
            2 => Join::Round,
            _ => Join::MiterOrBevel(limit),
        };
        Look { caps: [stroke.start, stroke.end].map(Cap::known), dash: Cap::known(stroke.dash), join }
    }

    /// 前の線を飛ばした (`skipped`) 角。
    ///
    /// # 契約
    /// - 後: 丸くない角は、限りが 1 の尖り @test(sake::guests d2dstroke::the_default_host_matches_windows)
    #[must_use]
    pub fn after(join: Join, skipped: bool) -> Join {
        if skipped && join != Join::Round { Join::Miter(Double::ONE) } else { join }
    }
}

/// 点 `from` から `to` への直線が、飛ばすほど短いか。
///
/// # 契約
/// - 後: 長さの二乗が限りまでなら `true` @test(sake::guests d2dstroke::the_default_host_matches_windows)
#[must_use]
pub fn short(from: Way, to: Way) -> bool {
    let way = to - from;
    way.along(way).at_most(SHORT)
}

/// 点 `from` からの曲線 `points` が、飛ばすほど小さいか。
///
/// # 契約
/// - 後: どの点も始めの点から離れていなければ `true` @test(sake::guests d2dstroke::the_default_host_matches_windows)
#[must_use]
pub fn tiny(from: Way, points: [Way; 3]) -> bool {
    points.into_iter().all(|point| {
        let way = point - from;
        way.along(way).at_most(TIGHT)
    })
}

/// 点 `from` からの曲線の、始めと終わりの向き。
///
/// # 契約
/// - 後: 端の点から離れた、一番近い引く点への向き @test(sake::guests d2dstroke::the_default_host_matches_windows)
#[must_use]
pub fn tangents(from: Way, [first, second, to]: [Way; 3]) -> [Way; 2] {
    let pick = |ways: [Way; 3], least: Double| {
        let [_, _, last] = ways;
        ways.into_iter().find(|way| least.below(way.along(*way))).absent(Absent::NotFound, last)
    };
    [pick([first - from, second - from, to - from], TIGHT), pick([to - second, to - first, to - from], TIGHTER)]
}

/// 点 `from` からの曲線を分けた、続く (点、向き、曲線の終わりか) の並び。`end` は終わりの向き。
///
/// # 契約
/// - 後: 離れ方が四分の一画素に入る点と、終わりの点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
#[must_use]
pub fn stations(from: Way, [first, second, to]: [Way; 3], end: Way) -> Vec<(Way, Way, bool)> {
    let way = |[x, y]: [Double; 2]| Way { x, y };
    let curve = [from, first, second, to].map(|Way { x, y }| [x, y]);
    divided(curve, LOOSE).into_iter().map(|(at, tangent)| (way(at), way(tangent), false)).chain([(to, end, true)]).collect()
}

/// 塗る先の座標へ移した一本の線。
#[derive(Clone, Copy, Debug)]
struct Line {
    /// 線。
    stretch: Stretch,
    /// 飛ばすか。
    empty: bool,
    /// 前の線との角を丸めるか。
    round: bool,
}

/// 輪郭 `contour` の線を行列 `matrix` で移した並び。閉じる線も足す。
///
/// # 契約
/// - 後: 直線は [`Way::straight`]、曲線は [`Way::bent`] の点。丸い形の長さの無い直線は無い @test(sake::guests d2dstroke::the_default_host_matches_windows)
fn stretched(contour: &Contour, matrix: Matrix, round: bool) -> Vec<Line> {
    let (mut source, mut still) = (contour.start, false);
    let mut lines = Vec::new();
    for (index, piece) in contour.pieces.iter().enumerate() {
        let bends = contour.mark(index).round;
        match piece {
            Piece::Line(to) => {
                if !round || !same(source, *to) {
                    still = false;
                    lines.push(Line { stretch: Stretch::Line(Way::straight(matrix, *to)), empty: false, round: bends });
                }
            }
            Piece::Curve(points) => {
                still = points.iter().all(|point| same(*point, source));
                let ends = points.map(|point| Way::bent(matrix, point));
                let [_, _, end] = ends;
                lines.push(Line { stretch: Stretch::Curve(ends), empty: still && tiny(Way::straight(matrix, source), [end; 3]), round: bends });
            }
        }
        source = piece.last();
    }
    let start = Way::straight(matrix, contour.start);
    let apart = lines.iter().rfind(|line| !line.empty).is_some_and(|line| !line.stretch.end().meets(start));
    if contour.closed && (!(round || still) || !same(source, contour.start)) && apart {
        lines.push(Line { stretch: Stretch::Line(start), empty: false, round: contour.mark(contour.pieces.len()).round });
    }
    lines
}

/// 輪郭 `outline` を、行列 `matrix` の後で太さ `width` の線にした、縁の輪郭。
///
/// # 契約
/// - 拒む: ペンの大きさが有限でなければ `WideDrawing`
/// - 後: 塗らない輪郭も、巻き数が 0 でない所が線になる輪郭にする。長さの無い輪郭は端の形だけ。見えないほど細い線は空 @test(sake::guests d2dstroke::the_default_host_matches_windows)
pub fn widened(outline: &Outline, matrix: Matrix, width: Real, look: Look) -> Result<Vec<Contour>, Refusal> {
    let Some(pen) = Pen::new(matrix, width)? else { return Ok(Vec::new()) };
    let round = matches!(outline.kind, Kind::Round(..));
    let look = if round { Look { join: Join::Round, ..look } } else { look };
    Ok(outline.contours.iter().flat_map(Contour::joined).flat_map(|run| {
        let still = run.still(look.caps, look.dash);
        let ([start, finish], [begin, end]) = (run.rims, look.caps);
        let contour = run.contour;
        let look = Look { caps: [start.cap(begin, look.dash), finish.cap(end, look.dash)], ..look };
        let lines = stretched(&contour, matrix, round);
        if lines.is_empty() && contour.pieces.is_empty() {
            return Vec::new();
        }
        traced(&pen, &contour, (lines, matrix, outline.kind == Kind::Segment), look).absent_with(Absent::Declined, || {
            let tangent = Way { x: Double::of(matrix[0]), y: Double::of(matrix[1]) };
            vec![spot(&pen, Way::straight(matrix, contour.start), tangent, still)]
        })
    }).collect())
}

/// DrawLine の線の縁 `rails` の角の端を、別の点にせず端の点を伸ばして作る。残りの端の形を返す。
///
/// # 契約
/// - 後: 両端が平らか角なら、角の端の側を太さの半分だけ伸ばして平らな端にする。他の端の形があれば何も変えない (guest/d2dfixed.golden の斜めの線と一本の道の画素) @test(sake::guests d2dfixed::the_default_host_matches_windows)
fn lengthened(rails: &mut Rails, pen: &Pen, caps: [Cap; 2], first: Way) -> [Cap; 2] {
    if !caps.iter().all(|cap| matches!(cap, Cap::Flat | Cap::Square)) {
        return caps;
    }
    let [begin, finish] = caps;
    let back = -pen.ahead(pen.aim(first));
    let out = pen.ahead(rails.aim);
    let begin = if begin == Cap::Square && rails.square_start(back) { Cap::Flat } else { begin };
    let finish = if finish == Cap::Square && rails.square_end(out) { Cap::Flat } else { finish };
    [begin, finish]
}

/// 輪郭 `contour` を移した線 `lines` を、ペン `pen` でなぞった縁の輪郭。
///
/// # 契約
/// - 拒む: どの線も飛ばすほど短ければ `None`
/// - 後: 線を囲む輪郭と、平らでない始めの端があればその輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
fn traced(pen: &Pen, contour: &Contour, (lines, matrix, segment): (Vec<Line>, Matrix, bool), Look { caps: [begin, finish], join, .. }: Look) -> Option<Vec<Contour>> {
    let start = Way::straight(matrix, contour.start);
    let mut rails: Option<(Rails, Way, bool)> = None;
    let (mut at, mut heading) = (start, Way::NONE);
    let (mut skipped, mut skipped_first) = (false, false);
    for Line { stretch: line, empty, round } in lines {
        let ([into, out], small) = match line {
            Stretch::Line(to) => ([to - at; 2], short(at, to)),
            Stretch::Curve(points) => (tangents(at, points), tiny(at, points)),
        };
        if empty || small {
            skipped = true;
            skipped_first |= rails.is_none();
            continue;
        }
        let (mut held, first, turned) = if let Some((mut held, first, turned)) = rails.take() {
            held.corner(pen, [heading, into], Look::after(join.rounded(round), skipped));
            (held, first, turned)
        } else {
            (Rails::new(pen, at, pen.aim(into)), into, round)
        };
        skipped = false;
        match line {
            Stretch::Line(to) => held.straight(pen, to),
            Stretch::Curve(points) => {
                let mut from = [at, pen.ahead(held.aim)];
                for station in stations(at, points, out) {
                    from = [station.0, held.curve(pen, station, from)];
                }
            }
        }
        rails = Some((held, first, turned));
        (heading, at) = (out, line.end());
    }
    let (mut rails, first, round) = rails?;
    if contour.closed {
        rails.at = start;
        rails.corner(pen, [heading, first], Look::after(join.rounded(round), skipped || skipped_first));
    }
    let caps = if contour.closed { [Cap::Flat, Cap::Flat] } else { [begin, finish] };
    let [begin, finish] = if segment { lengthened(&mut rails, pen, caps, first) } else { caps };
    let [right, left] = rails.starts();
    let last = finish.lines(at, rails.ends(), pen.ahead(rails.aim));
    let body = rails.contour(&[Stretch::Line(left)], &last);
    if begin == Cap::Flat {
        return Some(vec![body]);
    }
    let cap = begin.lines(start, [right, left], -pen.ahead(pen.aim(first)));
    let pieces = cap.iter().chain(&[Stretch::Line(right)]).map(Stretch::piece).collect();
    Some(vec![body, Contour { start: right.point(), pieces, marks: Vec::new(), closed: false, filled: true }])
}

#[cfg(test)]
mod tests;
