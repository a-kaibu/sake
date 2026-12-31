//! 重ねるテクスチャ。

use super::*;

impl<'a> Pen<'a> {
    /// [`Pen::cloth`] の色に順に重ねるテクスチャを持たせる。
    ///
    /// # 契約
    /// - 後: 平面は [`Pen::lay`] するまで (0, 0) @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn cover(&mut self, over: impl Iterator<Item = Cloth<'a>>) {
        self.over = over.map(|cloth| (cloth, Sheeted::default())).collect();
    }

    /// 重ねるテクスチャの、次に描く形の座標の平面を決める。`plane` は単位の番号を受ける。
    ///
    /// # 契約
    /// - 後: 持たせたテクスチャの平面だけが変わる @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn lay(&mut self, mut plane: impl FnMut(usize) -> Sheeted) {
        for (cloth, held) in &mut self.over {
            *held = plane(cloth.unit);
        }
    }

    /// 重ねるテクスチャ。
    ///
    /// # 契約
    /// - 後: 持たせたもの @test(sake-gl texture::cloth::tests::a_second_cloth_goes_over_the_first)
    pub(crate) fn over(&self) -> impl Iterator<Item = &Cloth<'a>> {
        self.over.iter().map(|(cloth, _)| cloth)
    }
}
