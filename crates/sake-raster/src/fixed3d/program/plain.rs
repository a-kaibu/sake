//! 画素ごとに命令を解読しなくてよいプログラム。

use super::*;

/// 掛け算の引数: 成分を広げず、修飾も無いレジスター。
const fn whole(register: Register) -> Operand {
    Operand { register, replicate: None, modifier: Modifier::Plain }
}

impl PixelProgram {
    /// テクスチャを一つ読んで頂点の色を掛けるだけのプログラム (`tex t#` と `mul r0, t#, v0`) なら、読む段。
    ///
    /// # 契約
    /// - 拒む: 他の命令があるか、段の番号と t# が違うか、修飾・倍率・成分の選び方があれば `None`
    /// - 後: 画素の色は、段の座標の標本と頂点の色の積を 0 から 1 で止めた値 @test(the_plain_forms_give_the_colors_of_the_program)
    pub(in crate::fixed3d) fn product(&self) -> Option<usize> {
        // Flux は欄を持つ列挙のスライスのパターンで内部エラーになるので、長さと先頭で読む。
        let (Some(&Fetch::Sample { to: Register::Texture(held), stage }), Some(&Issue { first, second: None })) = (self.fetches.first(), self.steps.first()) else { return None };
        let (texel, vertex) = (whole(Register::Texture(held)), whole(Register::Color(0)));
        let multiplies = first.operation == Operation::Multiply(texel, vertex) || first.operation == Operation::Multiply(vertex, texel);
        let plain = held == stage && multiplies && first.to == Register::Temp(0) && first.mask == 0xF && first.scale == Scale::One;
        (plain && self.fetches.len() == 1 && self.steps.len() == 1 && self.later == Phase::default()).then_some(stage)
    }
}
