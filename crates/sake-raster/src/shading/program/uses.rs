//! シェーダーが何を使うか。

use super::{Recipe, Step};

impl Recipe {
    /// 出力のレジスタ `register` を書くか (画素の段では、その番号の描く先を書くか)。
    ///
    /// # 契約
    /// - 後: 宣言した出力だけが真 @test(sake::guests d3d11mrt::the_default_host_matches_windows)
    #[must_use]
    pub fn writes(&self, register: usize) -> bool {
        u32::try_from(register).ok().and_then(|at| self.declared.checked_shr(at)).is_some_and(|rest| rest & 1 != 0)
    }

    /// テクスチャのテクセルを整数の番地で読むか。
    ///
    /// # 契約
    /// - 後: `ld` の命令があれば真 @test(only_a_texel_step_counts_as_a_load)
    #[must_use]
    pub fn loads(&self) -> bool {
        self.steps.iter().any(|step| matches!(step, Step::Texel(_)))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Recipe, Step};
    use crate::shading::Stage;
    use crate::shading::program::{Exit, Form, Read, TexelLoad, Value, Write};

    proptest! {
        #[test]
        fn only_a_texel_step_counts_as_a_load(before in 0usize..4, after in 0usize..4, loaded in any::<bool>(), view in 0usize..8) {
            let to = Write { place: None, moved: None, mask: [true; 4], saturate: false };
            let at = Read { value: Value::Literal([0; 4]), absolute: false, negative: false };
            let load = Step::Texel(TexelLoad { to, at, view, parts: [0, 1, 2, 3], offset: [0; 3], form: Form::Plane });
            let other = Step::Leave(Exit::Shader, None);
            let mut code = Recipe::nothing(Stage::Pixel);
            code.steps = std::iter::repeat_n(other, before).chain(loaded.then_some(load)).chain(std::iter::repeat_n(other, after)).collect();
            prop_assert_eq!(code.loads(), loaded);
        }
    }
}
