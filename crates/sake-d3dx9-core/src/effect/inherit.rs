//! CloneEffect の複製が元の効果から引き継ぐ値の語 (guest/d3dxfxclone.golden)。
//!
//! 実機は引数を定数のレジスターに並べた形の初めから、値の語の数だけを写す。数とベクトルは一つ 4 語、行列は一つ 16 語
//! (列ごとに 4 語) を取る。

#[cfg(test)]
mod tests;

use super::values::{CLASS_MATRICES, Sort};
use super::{Effect, Parameter, Shader, Table};
use crate::effect::image::Inherited;

/// ベクトル一つの語。
const REGISTER: u32 = 4;
/// 行列一つの語。
const MATRIX: u32 = 16;

/// 行の順に `columns` 列ある行列の `word` 番目の語の、列ごとにレジスターに置いた中の場所。
fn transposed(word: u32, columns: u32) -> Option<u32> {
    let (row, column) = (word.checked_div(columns)?, word.checked_rem(columns)?);
    Some(column.saturating_mul(REGISTER).saturating_add(row))
}

/// `start` から `leaf` を置き、値の語ごとの場所を `found` に足して、次に置く場所を返す。
fn place(leaf: &Parameter, start: u32, found: &mut Vec<u32>) -> Option<u32> {
    let matrix = CLASS_MATRICES.contains(&leaf.class);
    for word in 0..leaf.bytes / 4 {
        let offset = if matrix { transposed(word, leaf.columns)? } else { word };
        found.push(start.saturating_add(offset));
    }
    Some(start.saturating_add(if matrix { MATRIX } else { REGISTER }))
}

impl Table {
    /// 引数 `index` の値の語を持つもの (値の語の順)。
    fn leaves(&self, index: u32) -> Option<Vec<&Parameter>> {
        let mut found = Vec::new();
        let mut pending = vec![index];
        while let Some(at) = pending.pop() {
            let leaf = self.parameters.get(sake_num::host_len(at))?;
            if leaf.children.is_empty() {
                found.push(leaf);
            } else {
                pending.extend(leaf.children.iter().rev());
            }
        }
        Some(found)
    }

    /// 引数 `index` の値の語ごとの、レジスターに並べた形の中の場所 (値の語の順)。
    fn placed(&self, index: u32) -> Option<Vec<u32>> {
        let mut found = Vec::new();
        let mut next = 0_u32;
        for leaf in self.leaves(index)? {
            next = place(leaf, next, &mut found)?;
        }
        Some(found)
    }

    /// 引数 `index` の値の語 (引数の中の番号) のうち、レジスターに並べた形の初めの `total` 語に入るもの。
    fn carried(&self, index: u32, total: u32) -> Option<Vec<u32>> {
        let mut found = Vec::new();
        for (data, at) in (0_u32..).zip(self.placed(index)?) {
            if at < total {
                found.push(data);
            }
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
                Sort::Numbers => self.carried(index, parameter.bytes / 4),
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
