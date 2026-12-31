//! 版ごとの検査の入口。

use super::*;

/// 検査している一つのシェーダー。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Program {
    /// 頂点シェーダー。
    Vertex(vertex::Vertex),
    /// vs_3_0。
    Vertex3(vertex3::Vertex3),
    /// ps_1_1。
    Pixel11(pixel11::Pixel11),
    /// ps_2_0。
    Pixel20(pixel::Pixel20),
}

impl Program {
    /// 版 `model` の、まだ命令の無いシェーダー。
    ///
    /// # 契約
    /// - 後: 何も書いても宣言してもいない @test(sake::guests d3d9perf::the_default_host_matches_windows)
    #[must_use]
    pub fn new(model: Model) -> Program {
        match model {
            Model::Vertex11 => Program::Vertex(vertex::Vertex::new(vertex::Edition::One)),
            Model::Vertex20 => Program::Vertex(vertex::Vertex::new(vertex::Edition::Two)),
            Model::Vertex30 => Program::Vertex3(vertex3::Vertex3::new()),
            Model::Pixel11 => Program::Pixel11(pixel11::Pixel11::default()),
            Model::Pixel20 => Program::Pixel20(pixel::Pixel20::default()),
        }
    }

    /// 版。
    ///
    /// # 契約
    /// - 後: [`Program::new`] に渡した版 @test(the_operand_counts_follow_the_version)
    pub(super) const fn model(&self) -> Model {
        match self {
            Program::Vertex(vertex) => match vertex.edition {
                vertex::Edition::One => Model::Vertex11,
                vertex::Edition::Two => Model::Vertex20,
            },
            Program::Vertex3(_) => Model::Vertex30,
            Program::Pixel11(_) => Model::Pixel11,
            Program::Pixel20(_) => Model::Pixel20,
        }
    }

    /// 版の語と終わりの語でない一つの命令 `words` を検査して覚える。
    ///
    /// # 契約
    /// - 後: 決まりに合えば空の `Go`、測った誤りなら報告、どちらでもなければ `Unmeasured` @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub fn instruction(&mut self, words: &[u32]) -> Step {
        let Some((&head, given)) = words.split_first() else {
            return Step::Unmeasured;
        };
        if operands(self.model(), head).map(usize::try_from) != Some(Ok(given.len())) {
            return Step::Unmeasured;
        }
        if head & 0xFFFF == COMMENT {
            return Step::fits(true);
        }
        let opcode = head & 0xFFFF;
        match self {
            Program::Vertex(vertex) => vertex.instruction(opcode, given),
            Program::Vertex3(vertex) => vertex.instruction(opcode, given),
            Program::Pixel11(pixel) => pixel.instruction(opcode, given),
            Program::Pixel20(pixel) => pixel.instruction(opcode, given),
        }
    }

    /// 検査は何も報告しないのに、装置が作らないシェーダーか。
    ///
    /// # 契約
    /// - 後: c255 を超える定数を、相対の番地でなく読む頂点シェーダーなら真 @test(sake::guests d3d9make::the_default_host_matches_windows)
    #[must_use]
    pub const fn beyond_device(&self) -> bool {
        match self {
            Program::Vertex(vertex) => vertex.beyond,
            Program::Vertex3(vertex) => vertex.beyond_device(),
            Program::Pixel11(_) | Program::Pixel20(_) => false,
        }
    }

    /// 終わりの語を受けたシェーダーの答え。
    ///
    /// # 契約
    /// - 後: 出力と命令の枠の決まりに合えば空の `Go`、測った誤りなら報告、他は `Unmeasured` @test(sake::guests d3d9rule::the_default_host_matches_windows)
    #[must_use]
    pub fn finish(&self) -> Step {
        match self {
            Program::Vertex(vertex) => vertex.finish(),
            Program::Vertex3(vertex) => vertex.finish(),
            Program::Pixel11(pixel) => pixel.finish(),
            Program::Pixel20(pixel) => pixel.finish(),
        }
    }
}
