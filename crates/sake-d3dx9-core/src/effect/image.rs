//! ゲストに置くブロック (文字列とシェーダーのコード) と、問い合わせの答えの語。

use crate::effect::written::Values;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::lookup::PassAt;
use super::{CLASS_OBJECT, CLASS_STRUCT, Effect, Parameter, Pass, Shader, Table, Technique};

/// D3DXCreateEffect の作り手の名前。
const CREATOR: &[u8] = b"D3DX Effect Compiler";

/// ブロックの中の場所。空の文字列は `None` (NULL で答える)。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Offsets {
    /// 作り手の名前。
    pub creator: Option<u32>,
    /// 引数ごとの名前と意味の名前。
    pub parameters: Vec<[Option<u32>; 2]>,
    /// テクニックごとの名前。
    pub techniques: Vec<Option<u32>>,
    /// テクニックのパスごとの名前。
    pub passes: Vec<Vec<Option<u32>>>,
    /// シェーダーのコード。
    pub shaders: Vec<u32>,
    /// [`Table::texts`] の順の中身。
    pub texts: Vec<u32>,
}

/// 効果のために取ったゲストのブロック。
#[derive(Clone, Copy, Debug)]
pub struct Blocks {
    /// 文字列とシェーダーのコードのブロック。
    pub block: u32,
    /// ハンドルの番地を取るブロック。
    pub handles: u32,
}

/// ブロックが 4 GiB を超える。
struct Full;

/// 作っている途中のブロック。
struct Block(Vec<u8>);

impl Block {
    /// 次に置く場所。
    fn end(&self) -> Result<u32, Full> {
        sake_num::len32(self.0.len()).ok_or(Full)
    }

    fn text(&mut self, text: &[u8]) -> Result<Option<u32>, Full> {
        if text.is_empty() {
            return Ok(None);
        }
        let at = self.end()?;
        self.0.extend_from_slice(text);
        self.0.push(0);
        Ok(Some(at))
    }

    /// 空でも置く文字列。
    fn value(&mut self, text: &[u8]) -> Result<u32, Full> {
        let at = self.end()?;
        self.0.extend_from_slice(text);
        self.0.push(0);
        Ok(at)
    }

    fn code(&mut self, code: &[u8]) -> Result<u32, Full> {
        while !self.0.len().is_multiple_of(4) {
            self.0.push(0);
        }
        let at = self.end()?;
        self.0.extend_from_slice(code);
        Ok(at)
    }
}

/// `table` のブロックと中の場所。4 GiB を超えれば `None`。
///
/// @test(effect::tests::strings_are_where_the_offsets_say)
#[must_use]
pub fn build(table: &Table) -> Option<(Vec<u8>, Offsets)> {
    written(table).ok()
}

fn written(table: &Table) -> Result<(Vec<u8>, Offsets), Full> {
    let mut block = Block(Vec::new());
    let mut offsets = Offsets { creator: block.text(CREATOR)?, ..Offsets::default() };
    for parameter in &table.parameters {
        offsets.parameters.push([block.text(&parameter.name)?, block.text(&parameter.semantic)?]);
    }
    for technique in &table.techniques {
        offsets.techniques.push(block.text(&technique.name)?);
        let mut names = Vec::new();
        for pass in &technique.passes {
            names.push(block.text(&pass.name)?);
        }
        offsets.passes.push(names);
    }
    for (_, text) in &table.texts {
        offsets.texts.push(block.value(text)?);
    }
    for code in &table.shaders {
        offsets.shaders.push(block.code(&code.code)?);
    }
    block.end()?;
    Ok((block.0, offsets))
}

/// ブロックの番地 `base` と中の場所から番地。
fn address(base: u32, offset: Option<u32>) -> u32 {
    offset.map(|offset| base.wrapping_add(offset)).absent(Absent::Omitted, 0)
}

fn count(length: usize) -> u32 {
    // ブロックが 4 GiB を超える効果は作らないので、並びの長さは 32 ビットに収まる。
    sake_num::len32(length).absent(Absent::PastEnd, 0)
}

/// 複製が元の効果から引き継ぐ値の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inherited {
    /// 値の語の場所。
    pub word: u32,
    /// 値。
    pub value: u32,
}

impl Effect {
    /// ブロックとハンドルの番地を決めて、引数の値を初めの値にする。文字列はブロックの中身の番地、テクスチャは NULL。
    ///
    /// @test(sake::guests d3dxfxset::the_default_host_matches_windows)
    pub fn place(&mut self, Blocks { block, handles }: Blocks, inherited: &[Inherited]) {
        (self.block, self.handles) = (block, handles);
        let mut values = self.table.values.clone();
        for parameter in &self.table.parameters {
            if parameter.class == CLASS_OBJECT && parameter.elements == 0 && parameter.bytes == 4
                && let Some(value) = values.get_mut(sake_num::host_len(parameter.at))
            {
                *value = 0;
            }
        }
        for ((index, _), offset) in self.table.texts.iter().zip(&self.image.texts) {
            let at = self.table.parameters.get(sake_num::host_len(*index)).map(|found| sake_num::host_len(found.at));
            if let Some(value) = at.and_then(|at| values.get_mut(at)) {
                *value = block.wrapping_add(*offset);
            }
        }
        for &Inherited { word, value } in inherited {
            if let Some(held) = values.get_mut(sake_num::host_len(word)) {
                *held = value;
            }
        }
        self.values = Values::new(values);
    }

    /// D3DXEFFECT_DESC の語。
    ///
    /// @test(sake::guests d3dxfx::the_default_host_matches_windows)
    #[must_use]
    pub fn effect_desc(&self) -> [u32; 4] {
        [address(self.block, self.image.creator), count(self.table.top.len()), count(self.table.techniques.len()), 0]
    }

    /// 引数 `index` の D3DXPARAMETER_DESC の語。
    ///
    /// @test(effect::tests::lookups_agree_with_the_table)
    #[must_use]
    pub fn parameter_desc(&self, index: u32) -> Option<[u32; 11]> {
        let at = sake_num::host_len(index);
        let parameter: &Parameter = self.table.parameters.get(at)?;
        let [name, semantic] = *self.image.parameters.get(at)?;
        let members = if parameter.class == CLASS_STRUCT { parameter.members } else { 0 };
        let rows = if parameter.class == CLASS_STRUCT { 0 } else { parameter.rows };
        Some([
            address(self.block, name),
            address(self.block, semantic),
            parameter.class,
            parameter.kind,
            rows,
            parameter.columns,
            parameter.elements,
            count(parameter.annotations.len()),
            members,
            parameter.flags,
            parameter.bytes,
        ])
    }

    /// テクニック `index` の D3DXTECHNIQUE_DESC の語。
    ///
    /// @test(sake::guests d3dxfx::the_default_host_matches_windows)
    #[must_use]
    pub fn technique_desc(&self, index: u32) -> Option<[u32; 3]> {
        let at = sake_num::host_len(index);
        let technique: &Technique = self.table.techniques.get(at)?;
        let name = *self.image.techniques.get(at)?;
        Some([address(self.block, name), count(technique.passes.len()), count(technique.annotations.len())])
    }

    fn function(&self, shader: &Shader) -> Option<u32> {
        match shader {
            Shader::Null => Some(0),
            Shader::Code(index) => self.image.shaders.get(sake_num::host_len(*index)).map(|offset| self.block.wrapping_add(*offset)),
            Shader::Computed => None,
        }
    }

    /// パスの D3DXPASS_DESC の語。式で決まるシェーダーがあれば `None`。
    ///
    /// @test(sake::guests d3dxfx::the_default_host_matches_windows)
    #[must_use]
    pub fn pass_desc(&self, PassAt { technique, pass }: PassAt) -> Option<[u32; 4]> {
        let technique = sake_num::host_len(technique);
        let pass_at = sake_num::host_len(pass);
        let found: &Pass = self.table.techniques.get(technique)?.passes.get(pass_at)?;
        let name = *self.image.passes.get(technique)?.get(pass_at)?;
        Some([address(self.block, name), count(found.annotations.len()), self.function(&found.vertex)?, self.function(&found.pixel)?])
    }
}
