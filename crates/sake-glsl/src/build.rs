//! 組の HLSL を、Direct3D の翻訳器で実行する命令にする。

use sake_hlsl::{Entry, Order, Reader, compile};
use sake_raster::shading::program::{self, Recipe, reader};
use sake_save::Save;
use sake_shader::preprocess::{Naming, State, Verdict, sealed};

use crate::{Active, Backed, Linked, Refused, Uniform};

/// 実行できる頂点と画素の組。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Built {
    /// 頂点の段。
    pub vertex: Recipe,
    /// 画素の段。
    pub pixel: Recipe,
    /// 段を選ばず引く標本。[`Linked::implicit`] と同じ。
    pub implicit: Vec<Vec<u8>>,
    /// 一様変数。[`Linked::uniforms`] と同じ。
    pub uniforms: Vec<Uniform>,
    /// 頂点の入力。[`Linked::attributes`] と同じ。
    pub attributes: Vec<Vec<u8>>,
    /// 頂点の段が固定の位置 `gl_Vertex` を読むか。
    pub positioned: bool,
    /// 段の間の色を渡すか。[`Linked::fronted`] と同じ。
    pub fronted: bool,
    /// 裏の色の入力のレジスタ。[`Linked::backed`] と同じ。
    pub backed: Option<Backed>,
    /// `gl_FragCoord` のレジスタ。[`Linked::located`] と同じ。
    pub located: Option<usize>,
    /// `gl_FrontFacing` のレジスタ。[`Linked::sided`] と同じ。
    pub sided: Option<usize>,
    /// `gl_Turned` のレジスタ。[`Linked::turned`] と同じ。
    pub turned: Option<usize>,
    /// 有効な一覧。[`Linked::active`] と同じ。
    pub active: Option<Active>,
}

/// 入れ物の、命令の区画の語。
fn instructions(code: &[u8]) -> Option<Vec<u32>> {
    let word = |at: usize| code.get(at..at.checked_add(4)?).and_then(|four| four.try_into().ok()).map(u32::from_le_bytes);
    let count = usize::try_from(word(28)?).ok()?;
    let chunk = (0..count)
        .filter_map(|at| usize::try_from(word(at.checked_mul(4)?.checked_add(32)?)?).ok())
        .find(|&at| code.get(at..).is_some_and(|rest| rest.starts_with(b"SHDR") || rest.starts_with(b"SHEX")))?;
    let size = usize::try_from(word(chunk.checked_add(4)?)?).ok()?;
    (0..size / 4).map(|at| word(chunk.checked_add(8)?.checked_add(at.checked_mul(4)?)?)).collect()
}

/// 一つの段の HLSL を命令にする。
fn stage(source: &str, target: &[u8], stage: program::Stage) -> Result<Recipe, Refused> {
    let state = State::new(sealed(source.as_bytes()), b"glsl", Vec::new(), false);
    let order = Order { target, entry: Entry::Named(b"main"), flags: 0, effect: 0, torn: None, naming: Naming::Whole, defines: &[], reader: Reader::Machine };
    let Ok(outcome) = compile(state, order) else { return Err(Refused::Translation) };
    let Verdict::Made { code: Some(code), .. } = outcome.verdict else { return Err(Refused::Translation) };
    instructions(&code).and_then(|words| reader::parse(stage, &words)).ok_or(Refused::Translation)
}

impl Linked {
    /// 両方の段を命令にする。
    ///
    /// # 契約
    /// - 拒む: 翻訳器か命令の読み手が受けない組は [`Refused::Translation`]
    /// - 後: 同じ一様変数と入力を持つ命令の組 @test(the_shortest_pair_becomes_instructions)
    pub fn build(self) -> Result<Built, Refused> {
        let vertex = stage(&self.vertex, b"vs_4_0", program::Stage::Vertex)?;
        let pixel = stage(&self.pixel, b"ps_4_0", program::Stage::Pixel)?;
        Ok(Built { vertex, pixel, implicit: self.implicit, uniforms: self.uniforms, attributes: self.attributes, positioned: self.positioned, fronted: self.fronted, backed: self.backed, located: self.located, sided: self.sided, turned: self.turned, active: self.active })
    }
}
