//! 点を装置と論理の座標の間で写す。

use super::*;

impl Mapping {
    /// 世界の変換と伸幅と原点を合わせた単精度の行列 (GDI.XFORM.WORLDPOINT)。
    pub(super) fn device_matrix(&self) -> Option<Matrix> {
        let extent = self.for_points();
        if self.window_ext.0 == 0 || self.window_ext.1 == 0 {
            return None;
        }
        let (across, down) = (single(extent.0) / single(self.window_ext.0), single(extent.1) / single(self.window_ext.1));
        let [a, b, c, d, x, y] = self.world;
        let left = single(self.viewport_org.0) - single(self.window_org.0) * across;
        let top = single(self.viewport_org.1) - single(self.window_org.1) * down;
        Some([a * across, b * down, c * across, d * down, x * across + left, y * down + top])
    }

    /// 次の点を切り捨てるか。
    pub(super) fn truncates(&self, bits: Bits) -> bool {
        self.warm && bits == Bits::Narrow
    }

    /// 伸縮も回転もない写像なら、原点の分の 28.4 のずれ。
    pub(super) fn slide(&self) -> Option<(i32, i32)> {
        let [a, b, c, d, x, y] = self.device_matrix()?;
        ([a, b, c, d] == [1.0, 0.0, 0.0, 1.0]).then(|| (fixed(x * 16.0), fixed(y * 16.0)))
    }

    /// 論理の点の装置の点 (LPtoDP)。32 ビットに入らない分は折り返す。
    ///
    /// # 契約
    /// - 後: [`Mapping::to_fixed`] の点を、中央を上へ画素にする。伸縮も回転もなければ、点に画素のずれを足す @test(points_follow_the_measured_rounding) @test(sake::guests mapbig::the_default_host_matches_windows)
    #[must_use]
    pub fn to_device(&self, point: Point<i32>, bits: Bits) -> Point<i32> {
        let pixel = |fixed: i32| fixed.wrapping_add(8).div_euclid(16);
        if let Some((across, down)) = self.slide() {
            return Point { x: point.x.wrapping_add(pixel(across)), y: point.y.wrapping_add(pixel(down)) };
        }
        let (x, y) = self.sixteenths(point, bits);
        Point { x: pixel(x), y: pixel(y) }
    }

    /// 論理の点の、28.4 の装置の点。
    ///
    /// # 契約
    /// - 後: 単精度の行列を掛けた点と原点の分を、それぞれ 28.4 に丸めて 32 ビットで足す @test(points_follow_the_measured_rounding) @test(sake::guests mapbig::the_default_host_matches_windows)
    #[must_use]
    pub fn to_fixed(&self, point: Point<i32>, bits: Bits) -> (i64, i64) {
        let (x, y) = self.sixteenths(point, bits);
        (i64::from(x), i64::from(y))
    }

    /// [`Mapping::to_fixed`] の点。
    pub(super) fn sixteenths(&self, point: Point<i32>, bits: Bits) -> (i32, i32) {
        if let Some((across, down)) = self.slide() {
            return (point.x.wrapping_mul(16).wrapping_add(across), point.y.wrapping_mul(16).wrapping_add(down));
        }
        let Some([a, b, c, d, x, y]) = self.device_matrix() else {
            return (0, 0);
        };
        let (across, down) = (single(point.x), single(point.y));
        let truncated = self.truncates(bits);
        let axis = |first: f32, second: f32, offset: f32| {
            let scaled = across * (first * 16.0) + down * (second * 16.0);
            fixed(if truncated { scaled.trunc() } else { scaled }).wrapping_add(fixed(offset * 16.0))
        };
        (axis(a, c, x), axis(b, d, y))
    }

    /// 装置の点の論理の点 (DPtoLP)。写像が戻せなければ `None`。
    ///
    /// # 契約
    /// - 後: 28.4 で折り返した点に単精度の逆行列を掛け、点の分と原点の分をそれぞれ中央を 0 から遠い側へ丸めて足す (GDI.MAP.DPROUND・
    ///   GDI.XFORM.WORLDINV) @test(points_follow_the_measured_rounding)
    /// - 後: 伸縮も回転もなければ、28.4 のずれを画素へ切り下げて引く @test(sake::guests mapmove::the_default_host_matches_windows)
    #[must_use]
    pub fn to_logical(&self, point: Point<i32>) -> Option<Point<i32>> {
        if let Some((across, down)) = self.slide() {
            return Some(Point { x: point.x.wrapping_sub(across.div_euclid(16)), y: point.y.wrapping_sub(down.div_euclid(16)) });
        }
        let (px, py) = (single(point.x.wrapping_mul(16)), single(point.y.wrapping_mul(16)));
        if self.worldly() {
            return self.through_matrix((px, py));
        }
        let extent = self.for_points();
        if extent.0 == 0 || extent.1 == 0 || self.window_ext.0 == 0 || self.window_ext.1 == 0 {
            return None;
        }
        let across = single(extent.0) / single(self.window_ext.0);
        let down = single(extent.1) / single(self.window_ext.1);
        let determinant = across * down;
        let axis = |value: f32, inverse: f32, window: i32, viewport: i32| {
            let scaled = fixed(value * (inverse / 16.0));
            // MM_ISOTROPIC は原点の分を倍精度で求める (GDI.MAP.ISOPOINTS)。
            let offset = if self.mode == Mode::Isotropic {
                whole((f64::from(window) - f64::from(viewport) * f64::from(inverse)).round())
            } else {
                fixed(single(window) - single(viewport) * inverse)
            };
            scaled.wrapping_add(offset)
        };
        Some(Point {
            x: axis(px, down / determinant, self.window_org.0, self.viewport_org.0),
            y: axis(py, across / determinant, self.window_org.1, self.viewport_org.1),
        })
    }

    /// 28.4 の装置の点の論理の点 (GetPath)。写像が戻せなければ `None`。
    ///
    /// # 契約
    /// - 後: 写像の種類によらず、世界の変換と伸幅と原点を合わせた単精度の行列の逆行列で戻す @test(sixteenths_return_through_the_map) @test(sake::guests widenpath::the_default_host_matches_windows)
    /// - 後: 伸縮も回転もなければ、最も近い画素の [`Mapping::to_logical`] @test(sake::guests mapmove::the_default_host_matches_windows)
    #[must_use]
    pub fn fixed_to_logical(&self, point: super::super::figure::Sixteenths) -> Option<Point<i32>> {
        if self.slide().is_some() {
            let Point { x, y } = super::super::path::nearest(point);
            return self.to_logical(Point { x: i32::clamped(x), y: i32::clamped(y) });
        }
        self.through_matrix((single(point.0.x), single(point.0.y)))
    }

    /// 28.4 の装置の点を、合わせた単精度の行列の逆行列で論理の点へ戻す。
    pub(super) fn through_matrix(&self, (px, py): (f32, f32)) -> Option<Point<i32>> {
        let [a, b, c, d, x, y] = self.device_matrix()?;
        let determinant = a * d - b * c;
        if determinant == 0.0 {
            return None;
        }
        let [e, f, g, h] = [d / determinant, -b / determinant, -c / determinant, a / determinant];
        let (left, top) = (-(x * e + y * g), -(x * f + y * h));
        let axis = |first: f32, second: f32, offset: f32| fixed(px * (first / 16.0) + py * (second / 16.0)).wrapping_add(fixed(offset));
        Some(Point { x: axis(e, g, left), y: axis(f, h, top) })
    }
}
