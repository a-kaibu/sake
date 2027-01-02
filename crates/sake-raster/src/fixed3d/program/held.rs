//! 描画の間は変わらない、命令の読む定数。画素ごとに作り直さないように、描画の前に一度だけ作る。

use super::{CONSTANTS, PixelProgram, Rgba};

/// 命令の読む定数: 呼ぶ側の定数をプログラムの def で上書きし、-1 から 1 で止めた値。[`PixelProgram::held`] だけが作る。
#[derive(Clone, Copy, Debug)]
pub(in crate::fixed3d) struct Held(pub(super) [Rgba; CONSTANTS]);

impl PixelProgram {
    /// 呼ぶ側の定数 `constants` での、命令の読む定数。
    ///
    /// # 契約
    /// - 後: def の番号は def の値、他は `constants` の値で、どれも -1 から 1 @test(the_held_constants_are_the_defined_ones_over_the_given_ones_bounded)
    pub(in crate::fixed3d) fn held(&self, constants: &[Rgba; CONSTANTS]) -> Held {
        let mut held = *constants;
        for (index, value) in &self.defined {
            if let Some(slot) = held.get_mut(*index) {
                *slot = *value;
            }
        }
        // 一時の値は止めない。
        for part in held.as_flattened_mut() {
            *part = part.clamp(-1.0, 1.0);
        }
        Held(held)
    }
}
