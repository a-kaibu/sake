//! 版ごとの検査の入口。

use super::*;

/// 検査している一つのシェーダー。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Program {
    /// 頂点シェーダー。
    Vertex(vertex::Vertex),
    /// 3.0。
    Three(sm3::Shader3),
    /// ps_1_1。
    Pixel11(pixel11::Pixel11),
    /// ps_2_0。
    Pixel20(pixel::Pixel20),
    /// vs_2_x と ps_2_x。
    Extended(extended::Shader2x),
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
            Model::Vertex2x => Program::Extended(extended::Shader2x::new(Stage::Vertex)),
            Model::Pixel2x => Program::Extended(extended::Shader2x::new(Stage::Pixel)),
            Model::Vertex30 => Program::Three(sm3::Shader3::new(Stage::Vertex)),
            Model::Pixel30 => Program::Three(sm3::Shader3::new(Stage::Pixel)),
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
                vertex::Edition::Extended => Model::Vertex2x,
            },
            Program::Three(shader) => match shader.stage() {
                Stage::Vertex => Model::Vertex30,
                Stage::Pixel => Model::Pixel30,
            },
            Program::Pixel11(_) => Model::Pixel11,
            Program::Pixel20(_) => Model::Pixel20,
            Program::Extended(shader) => match shader.stage() {
                Stage::Vertex => Model::Vertex2x,
                Stage::Pixel => Model::Pixel2x,
            },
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
            Program::Three(shader) => shader.instruction(head, given),
            Program::Pixel11(pixel) => pixel.instruction(opcode, given),
            Program::Pixel20(pixel) => pixel.instruction(opcode, given),
            Program::Extended(shader) => shader.instruction(head, given),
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
            Program::Three(shader) => shader.beyond_device(),
            Program::Extended(shader) => shader.beyond_device(),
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
            Program::Three(shader) => shader.finish(),
            Program::Pixel11(pixel) => pixel.finish(),
            Program::Pixel20(pixel) => pixel.finish(),
            Program::Extended(shader) => shader.finish(),
        }
    }
}
