//! 見た目だけの持ち物: 部品の層と背景の色。動きは macOS の記録 (kikizake `mac/objc/golden/appkit-layers.stdout`)。

use super::Screen;

/// 部品と、持たせる層。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layering {
    /// 部品。
    pub view: u64,
    /// 層のオブジェクト。
    pub layer: u64,
}

impl Screen {
    /// 部品 `at` の `layer`。`setWantsLayer:` の前の、窓に入っていない部品は nil (0)。
    ///
    /// # 契約
    /// - 拒む: 部品でないものと、窓の中の層を持たせていない部品 (測っていない) は `None`
    /// - 後: 持たせた層はその層 @test(sake-mac-core appkit::views::decor::tests::a_layer_is_the_one_given)
    #[must_use]
    pub fn layer(&self, at: u64) -> Option<u64> {
        let view = self.views.get(&at)?;
        match view.layer {
            Some(layer) => Some(layer),
            None => (!self.windows.values().any(|window| self.holds(window.content, at))).then_some(0),
        }
    }

    /// 部品に層を持たせる。部品でないか、もう持っていれば `false`。
    ///
    /// # 契約
    /// - 後: 層は一つ @test(sake-mac-core appkit::views::decor::tests::a_layer_is_the_one_given)
    pub fn give_layer(&mut self, layering: Layering) -> bool {
        let Layering { view: at, layer } = layering;
        match self.views.get_mut(&at) {
            Some(view) if view.layer.is_none() => {
                view.layer = Some(layer);
                true
            }
            Some(_) | None => false,
        }
    }
}

#[cfg(test)]
mod tests;
