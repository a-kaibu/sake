//! 三角形の覆う画素を、段の並びの形ごとに分けた繰り返しで描く。
//!
//! 段の並びと標本の取り方は描画の間は変わらないので、三角形の前に一度だけ選ぶ。画素の値と試験と書き込みは、どの繰り返しも
//! [`Output::put`](super::pixel::Output::put) の同じ計算。

use super::color::Rgba;
use super::cover::Cover;
use super::draw::Brush;
use super::pixel::Target;
use super::plane::{Slopes, Spot};
use super::program::Shade;
use super::stage::{Modulated, Plain, Varied};
use super::texture::Single;

impl Brush<'_> {
    /// `cover` の画素を、値の元 `surface` の色で描く。
    ///
    /// # 契約
    /// - 後: ビューポートの中の覆う画素が、段の手順の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, &Cover, &Slopes))]
    pub(super) fn cover(&self, target: &mut Target<'_>, cover: &Cover, surface: &Slopes) {
        match self.chain.plain() {
            Some(Plain::Vertex(shaded)) => self.paint(target, cover, surface, |spot| shaded.color(spot.diffuse())),
            Some(Plain::Modulated(modulated)) => self.textured(target, cover, surface, modulated),
            None => self.general(target, cover, surface),
        }
    }

    /// 画素ごとに段の並びを解読して描く。
    ///
    /// # 契約
    /// - 後: 覆う画素が [`Brush::dot`] の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, &Cover, &Slopes))]
    fn general(&self, target: &mut Target<'_>, cover: &Cover, surface: &Slopes) {
        let [columns, rows] = self.window.clone();
        for row in cover.rows(rows) {
            for column in cover.span(row, columns.clone()) {
                self.dot(target, [column, row], &surface.spot([column, row], self.base));
            }
        }
    }

    /// テクスチャの色に頂点の色を掛ける三角形を、標本の取り方ごとの繰り返しで描く。
    ///
    /// # 契約
    /// - 後: [`Chain::color`](super::stage::Chain::color) の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, &Cover, &Slopes, Modulated))]
    fn textured(&self, target: &mut Target<'_>, cover: &Cover, surface: &Slopes, modulated: Modulated<'_>) {
        let (stage, texture) = modulated.texture();
        let sums = modulated.sums();
        match texture.single() {
            Some(Single::Point) => self.paint(target, cover, surface, |spot| modulated.color(texture.point_sample(spot.coordinates(stage), sums), spot.diffuse())),
            Some(Single::Linear) => self.paint(target, cover, surface, |spot| modulated.color(texture.linear_sample(spot.coordinates(stage), sums), spot.diffuse())),
            None => self.general(target, cover, surface),
        }
    }

    /// `cover` の画素に、画素を捨てず奥行を書かない色の作り方 `shade` で描く。
    ///
    /// # 契約
    /// - 後: 覆う画素が、試験と混ぜを通した `shade` の色 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, &Cover, &Slopes, F))]
    fn paint<F: Fn(&Spot<'_>) -> Rgba>(&self, target: &mut Target<'_>, cover: &Cover, surface: &Slopes, shade: F) {
        let [columns, rows] = self.window.clone();
        let [left, top] = self.base;
        for row in cover.rows(rows) {
            for column in cover.span(row, columns.clone()) {
                let spot = surface.spot([column, row], self.base);
                let pixel = [column.saturating_add(left), row.saturating_add(top)];
                self.pipeline.output.put(target, pixel, &spot, false, || Some(Shade { color: shade(&spot), depth: None }));
            }
        }
    }
}
