//! 道 (GpPath) の点と種類の規則 (ゲストのメモリに触れない純な関数)。
//!
//! 規則は Windows 実機の格子 (guest/gdippath.c の出力 guest/gdippath.golden) から決めた。式の順序と括弧は、丸めた後のビットが
//! 全ての行で Windows と同じになる形で、入れ替えると下の桁が変わる。

use crate::win::gdiplus::objects::Point;
use crate::win::gdiplus::real::Real;
use crate::win::gdiplus::status::Status;

/// 点の種類 (`PathPointType` の下の 3 ビット) の部分。
const KIND: u8 = 0x07;
/// 図形を始める点 (PathPointTypeStart)。
const START: u8 = 0;
/// 直線の終わりの点 (PathPointTypeLine)。
const LINE: u8 = 1;
/// 三次のベジエの点 (PathPointTypeBezier)。
const BEZIER: u8 = 3;
/// 図形を閉じる印 (PathPointTypeCloseSubpath)。
const CLOSE: u8 = 0x80;

/// これ以下の幅か高さの長方形は、道に何も足さない (2^-23)。
const THIN: Real = Real::from_bits(0x3400_0000);
/// 四分の一の円を近づけるベジエの、腕の長さ (単精度の 4 (√2 - 1) / 3)。
const ARM: Real = Real::from_bits(0x3f0d_6288);

/// 道の点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Node {
    /// 位置。
    pub(super) at: Point,
    /// 種類のバイト (`PathPointType`)。
    pub(super) kind: u8,
}

/// 塗りの決まりと点の並び。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::win) struct Path {
    /// 塗りの決まりの番号 (`GpFillMode`)。GdipCreatePath と GdipSetPathFillMode は番号を確かめずに持つ。
    pub(super) fill: u32,
    /// 点。
    pub(super) nodes: Vec<Node>,
}

/// 点の種類の並び `types` を道として受け取るか。
///
/// 図形は、始まりの点 (種類は問わない。3 なら次の点も 3) と、直線の点か三つ組のベジエの点の一つ以上の並び。閉じる印は、直線の点か三つ組の
/// 最後の点にあるときだけ図形を終わらせ、次の点が次の図形を始める。
///
/// # 契約
/// - 後: 一点だけの道か、全体が図形の並びなら真 @test(the_types_match_the_windows_grid) @kani(gdiplus_path_types)
///
/// 篩型で絞らない: 種類のバイトはゲストの値でどの値でも
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(super) fn admits(types: &[u8]) -> bool {
    if types.len() == 1 {
        return true;
    }
    let mut rest = types;
    // 今の図形に始まりの点の他の点があるか。`None` なら次の点が図形を始める。
    let mut drawn = None;
    while let Some((&first, after)) = rest.split_first() {
        let next = after.first().map(|kind| kind & KIND);
        let Some(more) = drawn else {
            if first & KIND == BEZIER && next.is_some_and(|kind| kind != BEZIER) {
                return false;
            }
            drawn = Some(false);
            rest = after;
            continue;
        };
        let last = match first & KIND {
            START if more => {
                drawn = None;
                continue;
            }
            LINE => {
                rest = after;
                first
            }
            BEZIER => {
                let Some((&[second, third], after)) = after.split_first_chunk::<2>() else { return false };
                if second & KIND != BEZIER || third & KIND != BEZIER {
                    return false;
                }
                rest = after;
                third
            }
            _ => return false,
        };
        drawn = if last & CLOSE == 0 { Some(true) } else { None };
        if drawn.is_none() && rest.is_empty() {
            return true;
        }
    }
    drawn == Some(true)
}

impl Path {
    /// 塗りの決まり `fill` の空の道。
    ///
    /// # 契約
    /// - 後: 点の無い道
    ///
    /// 篩型で絞らない: 番号はゲストの値でどの値でも
    #[flux_rs::spec(fn(u32) -> Self)]
    pub(super) const fn new(fill: u32) -> Path {
        Path { fill, nodes: Vec::new() }
    }

    /// 点 `points` と種類 `types` の道 (GdipCreatePath2)。
    ///
    /// # 契約
    /// - 後: 種類の並びが図形の並び ([`admits`]) なら、始めの種類を 0 に直した点を持つ道、他は点の無い道 @test(sake::guests gdippath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号と種類はゲストの値でどの値でも
    #[flux_rs::spec(fn(u32, &[Point], &[u8]) -> Self)]
    pub(super) fn of(fill: u32, points: &[Point], types: &[u8]) -> Path {
        let mut path = Path::new(fill);
        if admits(types) {
            for (at, kind) in points.iter().zip(types) {
                path.nodes.push(Node { at: *at, kind: *kind });
            }
            if let Some(first) = path.nodes.first_mut() {
                first.kind = START;
            }
        }
        path
    }

    /// 点の位置の並び。
    ///
    /// # 契約
    /// - 後: 点の順の位置
    pub(in crate::win::gdiplus) fn points(&self) -> Vec<Point> {
        self.nodes.iter().map(|node| node.at).collect()
    }

    /// 終わりの点が図形を閉じるか。
    ///
    /// # 契約
    /// - 後: 終わりの点に閉じる印があれば真。点が無ければ偽
    pub(in crate::win::gdiplus) fn is_closed(&self) -> bool {
        self.nodes.last().is_some_and(|node| node.kind & CLOSE != 0)
    }

    /// 新しい図形を足して閉じる。始めの点の他は種類 `kind`。
    ///
    /// # 契約
    /// - 後: `points` の点が増え、始めの点は図形を始め、終わりの点は閉じる印を持つ @test(the_shapes_match_the_windows_grid)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, &[Point], u8))]
    fn add_figure(&mut self, points: &[Point], kind: u8) {
        let mut next = START;
        for at in points {
            self.nodes.push(Node { at: *at, kind: next });
            next = kind;
        }
        if let Some(last) = self.nodes.last_mut() {
            last.kind |= CLOSE;
        }
    }

    /// 多角形を足す (GdipAddPathPolygon)。
    ///
    /// # 契約
    /// - 後: 三点より少なければ InvalidParameter で変わらない。他は、四点以上で終わりの点が始めの点と数として等しければ終わりを一つ落とした多角形を足して Ok @test(sake::guests gdippath::the_default_host_matches_windows)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, &[Point]) -> Status)]
    pub(super) fn add_polygon(&mut self, points: &[Point]) -> Status {
        let [first, .., last] = points else { return Status::InvalidParameter };
        if points.len() < 3 {
            return Status::InvalidParameter;
        }
        let around = points.len() > 3 && last.x.equals(first.x) && last.y.equals(first.y);
        let kept = if around { points.split_last().map_or(points, |(_, kept)| kept) } else { points };
        self.add_figure(kept, LINE);
        Status::Ok
    }

    /// 長方形を足す (GdipAddPathRectangle)。
    ///
    /// # 契約
    /// - 後: 幅か高さが [`THIN`] 以下なら変わらない (NaN は足す)。他は左上・右上・右下・左下の多角形 ([`Path::add_polygon`]) を足す @test(the_shapes_match_the_windows_grid)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, [Real; 4]) -> Status)]
    pub(super) fn add_rectangle(&mut self, [x, y, width, height]: [Real; 4]) -> Status {
        if width.at_most(THIN) || height.at_most(THIN) {
            return Status::Ok;
        }
        let (right, bottom) = (x + width, y + height);
        self.add_polygon(&[Point { x, y }, Point { x: right, y }, Point { x: right, y: bottom }, Point { x, y: bottom }])
    }

    /// 長方形に内接する楕円を足す (GdipAddPathEllipse)。
    ///
    /// # 契約
    /// - 後: 右の端から下へ回る四つのベジエの 13 点を足して Ok。幅と高さは 0 でも負でも NaN でも足す @test(the_shapes_match_the_windows_grid)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はゲストの値でどの値でも
    #[flux_rs::spec(fn(&mut Self, [Real; 4]) -> Status)]
    pub(super) fn add_ellipse(&mut self, [x, y, width, height]: [Real; 4]) -> Status {
        const O: Real = Real::ZERO;
        const I: Real = Real::ONE;
        const UNIT: [(Real, Real); 13] =
            [(I, O), (I, ARM), (ARM, I), (O, I), (ARM.minus(), I), (I.minus(), ARM), (I.minus(), O), (I.minus(), ARM.minus()), (ARM.minus(), I.minus()), (O, I.minus()), (ARM, I.minus()), (I, ARM.minus()), (I, O)];
        let (across, down) = (width * Real::HALF, height * Real::HALF);
        let (middle_x, middle_y) = (across + x, down + y);
        self.add_figure(&UNIT.map(|(u, v)| Point { x: across * u + middle_x, y: down * v + middle_y }), BEZIER);
        Status::Ok
    }
}
