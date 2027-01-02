//! CloneEffect の複製が元の効果から引き継ぐ値の語 (guest/d3dxfxclone.golden)。
//!
//! 実機は引数を定数のレジスターに並べた形の初めから、値の語の数だけを写す。数とベクトルは一つ 4 語、行列は一つ 16 語
//! (列ごとに 4 語) を取る。

#[cfg(test)]
mod tests;

use super::values::{CLASS_MATRICES, Sort};
use super::{Effect, Shader, Table};
use crate::effect::image::Inherited;

/// ベクトル一つの語。
const REGISTER: u32 = 4;

impl Table {
    /// 引数 `index` の値の語ごとの、レジスターに並べた形の中の場所 (値の語の順)。
    fn placed(&self, index: u32) -> Option<Vec<u32>> {
        let mut found = Vec::new();
        let mut next = 0_u32;
        let mut pending = vec![index];
        while let Some(at) = pending.pop() {
            let leaf = self.parameters.get(sake_num::host_len(at))?;
            if !leaf.children.is_empty() {
                pending.extend(leaf.children.iter().rev());
                continue;
            }
            let words = leaf.bytes / 4;
            let matrix = CLASS_MATRICES.contains(&leaf.class);
            for word in 0..words {
                let offset = if matrix {
                    let (row, column) = (word.checked_div(leaf.columns)?, word.checked_rem(leaf.columns)?);
                    column.saturating_mul(REGISTER).saturating_add(row)
                } else {
                    word
                };
                found.push(next.saturating_add(offset));
            }
            next = next.saturating_add(if matrix { REGISTER * REGISTER } else { REGISTER });
        }
        Some(found)
    }

    /// 複製が元のシェーダーを分け合う時に AddRef する順の、[`Self::shaders`] の中の番号。パスが指すもの (テクニック、
    /// パス、頂点、ピクセルの順) の後に、残り。
    ///
    /// @test(effect::inherit::tests::every_shader_is_referenced_once)
    #[must_use]
    pub fn referenced(&self) -> Vec<u32> {
        let passes = self.techniques.iter().flat_map(|technique| &technique.passes);
        let pointed = passes.flat_map(|pass| [&pass.vertex, &pass.pixel]).filter_map(|shader| match *shader {
            Shader::Code(number) => Some(number),
            Shader::Null | Shader::Computed => None,
        });
        let mut taken = sake_ordered::BTreeSet::new();
        pointed.chain((0..).zip(&self.shaders).map(|(number, _)| number)).filter(|number| taken.insert(*number)).collect()
    }

    /// 複製が `held` (元の値の語) から引き継ぐ語。残りは効果の初めの値になる。
    ///
    /// @test(effect::inherit::tests::the_copy_is_the_front_of_the_register_image)
    #[must_use]
    pub fn inherited(&self, held: &[u32]) -> Vec<Inherited> {
        let mut found = Vec::new();
        for &index in &self.top {
            let Some(parameter) = self.parameters.get(sake_num::host_len(index)) else { continue };
            let words = match self.sort(index) {
                Sort::Numbers => self.placed(index).map(|placed| {
                    let total = parameter.bytes / 4;
                    (0..).zip(placed).filter(|&(_, place)| place < total).map(|(word, _)| word).collect::<Vec<u32>>()
                }),
                Sort::Texture => Some(vec![0]),
                Sort::Text | Sort::Other => None,
            };
            for word in words.into_iter().flatten() {
                let word = parameter.at.saturating_add(word);
                if let Some(&value) = held.get(sake_num::host_len(word)) {
                    found.push(Inherited { word, value });
                }
            }
        }
        found
    }
}

impl Effect {
    /// この効果の複製が引き継ぐ語。
    pub(crate) fn bequeathed(&self) -> Vec<Inherited> {
        self.table.inherited(self.values.all())
    }
}
