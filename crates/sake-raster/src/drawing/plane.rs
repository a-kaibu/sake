//! 画素の位置の一次式で変わる値の平面。計算の順は [`super::sample`] の冒頭の規則の内。

/// 値 `values` を位置 `places` に持つ三頂点の平面。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Plane {
    /// 位置 0 の値。
    constant: f32,
    /// 右へ 1 画素の変化。
    across: f32,
    /// 下へ 1 画素の変化。
    down: f32,
}

impl Plane {
    /// 画素の角を整数とする位置 `places` に値 `values` を持つ三頂点の平面。初めの頂点の値を元にする。
    ///
    /// # 契約
    /// - 前: `twice` は三頂点の面積の 2 倍で、0 でない @caller
    /// - 後: 冒頭の規則の順に単精度で求めた平面 @test(sake::guests d3d9coord::the_default_host_matches_windows) @test(sake::guests d3d9turn::the_default_host_matches_windows)
    pub(crate) fn new(places: [[f32; 2]; 3], twice: f32, values: [f32; 3]) -> Self {
        let [[px, py], [qx, qy], [rx, ry]] = places;
        let [p, q, r] = values;
        let (dx1, dy1, dx2, dy2) = (qx - px, qy - py, rx - px, ry - py);
        let (a, b) = (q - p, r - p);
        let scale = 1.0 / twice;
        let across = (a * dy2 - b * dy1) * scale;
        let down = (b * dx1 - a * dx2) * scale;
        Plane { constant: (p - px * across) - py * down, across, down }
    }

    /// 位置 0 の値、右へ 1 画素の変化、下へ 1 画素の変化の語。
    ///
    /// # 契約
    /// - 後: [`Plane::at`] の使う三つの値 @test(cases_run_on_the_cpu)
    pub(crate) const fn words(&self) -> [u32; 3] {
        [self.constant.to_bits(), self.across.to_bits(), self.down.to_bits()]
    }

    /// 右と下の 1 画素での変化。
    ///
    /// # 契約
    /// - 後: 平面の傾き @test(sake::guests d3d11bias::the_default_host_matches_windows)
    pub(crate) const fn steps(&self) -> [f32; 2] {
        [self.across, self.down]
    }

    /// 全ての位置の値に `amount` を足す。
    ///
    /// # 契約
    /// - 後: 元にする値だけが `amount` 増える @test(sake::guests d3d11bias::the_default_host_matches_windows)
    pub(crate) fn lift(&mut self, amount: f32) {
        self.constant += amount;
    }

    /// 画素 (`x`, `y`) の値。
    ///
    /// # 契約
    /// - 後: 画素の中心の 0.5 を足した位置の値 @test(sake::guests d3d9coord::the_default_host_matches_windows)
    pub(crate) fn at(&self, x: u16, y: u16) -> f32 {
        (self.constant + (f32::from(y) + 0.5) * self.down) + (f32::from(x) + 0.5) * self.across
    }
}

impl Plane {
    /// 縦の位置に依らない平面なら、列 `x` の値。
    ///
    /// # 契約
    /// - 拒む: 行ごとに値の変わる平面なら `None`
    /// - 後: どの行でも同じ [`Plane::at`] の値 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    pub(super) fn column(&self, x: u16) -> Option<f32> {
        (self.down == 0.0).then(|| self.at(x, 0))
    }

    /// 横の位置に依らない平面なら、行 `y` の値。
    ///
    /// # 契約
    /// - 拒む: 列ごとに値の変わる平面なら `None`
    /// - 後: どの列でも同じ [`Plane::at`] の値 @test(sake::guests d3d9frame::the_default_host_matches_windows)
    pub(super) fn row(&self, y: u16) -> Option<f32> {
        (self.across == 0.0).then(|| self.at(0, y))
    }
}
