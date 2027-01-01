//! ビットマップのブラシの引き方: ビットマップの画素を、ブラシの変換と描画先の変換で移して引く。

use super::{Drawing, Picture, Route, Slant};
use crate::Refusal;
use crate::matrix::{Matrix, inverse, product};
use crate::paint::{Canvas, Placed};
use crate::real::Real;

impl Drawing {
    /// ブラシの変換 `transform` で置いたビットマップで、`canvas` の `placed` を塗るときの引き方。
    ///
    /// # 契約
    /// - 拒む: 16.16 で歩けない位置は `WideSampling`、描画先の変換とブラシの変換が共に傾けるなら `CompoundShear`、色を 1 バイトずつ持たない形式は `UnpaintedFormat`
    /// - 後: 描く先の画素をビットマップの画素へ戻す引き方。長方形を向きを保つか入れ替える行列で塗るときは横と縦を別々に歩き、他は画素ごとに移す。横と縦を混ぜる行列で混ぜるとき、描画先の変換が傾けるのでなければ横から混ぜる。逆の行列が無ければ `None` @test(sake::guests d2dbbrushfill::the_default_host_matches_windows)
    pub fn brushed(self, canvas: &Canvas, placed: &Placed, transform: Matrix) -> Result<Option<Picture>, Refusal> {
        if self.image.format().read_order().is_none() {
            return Err(Refusal::UnpaintedFormat);
        }
        let ([across, down], [wide, tall]) = (self.scale, self.image.pixels());
        let dips = [Real::ONE / across, Real::ZERO, Real::ZERO, Real::ONE / down, Real::ZERO, Real::ZERO];
        let ahead = product(product(dips, transform), canvas.matrix);
        let Some(back) = inverse(ahead) else { return Ok(None) };
        let [xu, xv, yu, yv, ..] = back;
        let turned = !(xv.is_zero() && yu.is_zero());
        let mixes = turned && !(xu.is_zero() && yv.is_zero());
        if mixes || !placed.upright() {
            let single = Slant::Single { back, tall: tall.is_power_of_two() };
            let slant = if wide.is_power_of_two() { single } else { Slant::Double(ahead) };
            let [xx, xy, yx, yy, ..] = canvas.matrix;
            let world_shears = !(xy.is_zero() && yx.is_zero() || xx.is_zero() && yy.is_zero());
            // 二つの変換が共に傾けると、画素の境の上の引き方が実機と違う画素が出る (guest/d2dbbrushfill.c で外した組)。
            let [xx, xy, yx, yy, ..] = transform;
            if world_shears && !(xy.is_zero() && yx.is_zero() || xx.is_zero() && yy.is_zero()) {
                return Err(Refusal::CompoundShear);
            }
            return Ok(Some(Picture { drawing: self, route: Route::Slanted { slant, rows: mixes && !world_shears } }));
        }
        self.walked(placed, back).map(Some)
    }
}
