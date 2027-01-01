//! 点を通る曲線 (cardinal spline) をベジエの点にする。GpPath::ConvertSplineToBezierPoints の式 (guest/gdipcrv.golden)。

use sake_vector::real::Real;

use super::{BEZIER, Path};
use crate::Point;
use crate::status::Status;

/// 通る点と張り。
#[derive(Clone, Copy, Debug)]
pub struct Spline<'a> {
    /// 通る点。
    pub points: &'a [Point],
    /// 張り。
    pub tension: Real,
}

/// 開いた曲線が引く区間。
#[derive(Clone, Copy, Debug)]
pub struct Stretch {
    /// 始めの点の番号。
    pub offset: i32,
    /// 区間の数。
    pub segments: i32,
}

impl Stretch {
    /// `points` 点の曲線の全ての区間。点が 2 より少なければ無い。
    ///
    /// # 契約
    /// - 後: 始めは 0 番、数は点より一つ少ない @proptest(sake_gdiplus_rules::path::tests::a_spline_passes_through_its_points)
    #[must_use]
    pub fn whole(points: usize) -> Option<Stretch> {
        let segments = i32::try_from(points.checked_sub(1)?).ok()?;
        (segments > 0).then_some(Stretch { offset: 0, segments })
    }
}

impl Spline<'_> {
    /// `at` 番の区間 (`at` 番の点から次の点まで) の制御点と終点。番号は `index` で点の並びへ移す。
    fn segment(&self, at: isize, index: impl Fn(isize) -> Option<usize>) -> Option<[Point; 3]> {
        let point = |step: isize| self.points.get(index(at.checked_add(step)?)?).copied();
        let (before, from, to, after) = (point(-1)?, point(0)?, point(1)?, point(2)?);
        let pull = self.tension / Real::from_int(3);
        let first = Point { x: (from.x - pull * before.x) + pull * to.x, y: (from.y - pull * before.y) + pull * to.y };
        let second = Point { x: (pull * from.x + to.x) - pull * after.x, y: (pull * from.y + to.y) - pull * after.y };
        Some([first, second, to])
    }

    /// 開いた曲線の `stretch` のベジエの点。点が 2 より少ないか、区間が点の外なら `None`。端の外の点は端の点。
    ///
    /// # 契約
    /// - 後: 区間の数の 3 倍と 1 の点で、始めと区間ごとの終点は通る点 @proptest(sake_gdiplus_rules::path::tests::a_spline_passes_through_its_points)
    #[must_use]
    pub fn open(&self, stretch: Stretch) -> Option<Vec<Point>> {
        let count = self.points.len();
        let (offset, segments) = (usize::try_from(stretch.offset).ok()?, usize::try_from(stretch.segments).ok()?);
        if count < 2 || offset >= count || segments < 1 || segments >= count.checked_sub(offset)? {
            return None;
        }
        let last = isize::try_from(count.checked_sub(1)?).ok()?;
        let clamped = move |at: isize| usize::try_from(at.clamp(0, last)).ok();
        let mut made = vec![*self.points.get(offset)?];
        for at in offset..offset.checked_add(segments)? {
            made.extend(self.segment(isize::try_from(at).ok()?, clamped)?);
        }
        Some(made)
    }

    /// 閉じた曲線のベジエの点。点が 3 より少なければ `None`。端の外の点は反対の端から回る。
    ///
    /// # 契約
    /// - 後: 点の数の 3 倍と 1 の点で、始めと終わりは 0 番の点 @proptest(sake_gdiplus_rules::path::tests::a_spline_passes_through_its_points)
    #[must_use]
    pub fn closed(&self) -> Option<Vec<Point>> {
        let count = self.points.len();
        if count < 3 {
            return None;
        }
        let around = isize::try_from(count).ok()?;
        let wrapped = move |at: isize| usize::try_from(at.checked_rem_euclid(around)?).ok();
        let mut made = vec![*self.points.first()?];
        for at in 0..around {
            made.extend(self.segment(at, wrapped)?);
        }
        Some(made)
    }
}

impl Path {
    /// 開いた曲線を続きに足す (GdipAddPathCurve)。
    ///
    /// # 契約
    /// - 後: [`Spline::open`] が `None` なら InvalidParameter で変わらず、他はベジエを足して Ok @test(sake::guests gdipcrv::the_default_host_matches_windows)
    #[must_use]
    pub fn add_curve(&mut self, spline: &Spline<'_>, stretch: Stretch) -> Status {
        let Some(points) = spline.open(stretch) else { return Status::InvalidParameter };
        self.join(&points, BEZIER);
        Status::Ok
    }

    /// 閉じた曲線の図形を足す (GdipAddPathClosedCurve)。
    ///
    /// # 契約
    /// - 後: 点が 3 より少なければ InvalidParameter で変わらず、他は閉じたベジエの図形を足して Ok @test(sake::guests gdipcrv::the_default_host_matches_windows)
    #[must_use]
    pub fn add_closed_curve(&mut self, spline: &Spline<'_>) -> Status {
        let Some(points) = spline.closed() else { return Status::InvalidParameter };
        self.add_figure(&points, BEZIER);
        Status::Ok
    }
}
