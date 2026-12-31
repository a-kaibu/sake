//! 状態の操作の番号から、装置のどこに何の型で渡すか (guest/d3dxfxapply.golden)。
//!
//! 番号は状態の名前ごとの並びで、D3DRS_* の番号と順が違う所がある (62 番は 156 で、63 から 71 番より後の値)。実機は CCW_StencilFail を D3DRS_STENCILFAIL に、
//! BlendOpAlpha を D3DRS_BLENDOP に渡す。

use crate::effect::values::Kind;

/// 0 から 102 の状態の D3DRS_*。
const RENDER: [u32; 103] = [
    7, 8, 9, 14, 15, 16, 19, 20, 22, 23, 24, 25, 26, 27, 28, 29, 34, 35, 36, 37, 38, 48, 52, 53, 54, 55, 56, 57, 58, 59,
    60, 128, 129, 130, 131, 132, 133, 134, 135, 198, 199, 200, 201, 202, 203, 204, 205, 136, 137, 139, 140, 141, 142, 143,
    145, 146, 147, 148, 151, 152, 154, 155, 166, 156, 157, 158, 159, 160, 161, 162, 163, 165, 167, 168, 170, 171, 172,
    173, 174, 175, 176, 178, 179, 180, 181, 182, 183, 184, 185, 53, 187, 188, 189, 190, 191, 192, 193, 194, 195, 206, 207,
    208, 171,
];
/// 103 から 120 の状態の D3DTSS_*。
const STAGE: [u32; 18] = [1, 26, 2, 3, 4, 27, 5, 6, 28, 7, 8, 9, 10, 11, 22, 23, 24, 32];
/// 単精度を受け取る D3DRS_*。
const FLOAT_RENDER: [u32; 18] = [36, 37, 38, 154, 155, 158, 159, 160, 166, 170, 175, 178, 179, 180, 181, 182, 183, 195];
/// 単精度を受け取る D3DTSS_*。
const FLOAT_STAGE: [u32; 6] = [7, 8, 9, 10, 22, 23];
/// 123 から 126 の状態の D3DTS_* (添字を足す)。射影、視点、世界、テクスチャの座標。
const TRANSFORMS: [u32; 4] = [3, 2, 256, 16];

/// 材質の欄の、D3DMATERIAL9 の中の語の場所と語の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// 初めの語。
    pub at: usize,
    /// 語の数。
    pub words: usize,
    /// 型。
    pub kind: Kind,
}

const fn field(at: usize, words: usize, kind: Kind) -> Field {
    Field { at, words, kind }
}

/// 127 から 131 の状態 (Diffuse、Ambient、Specular、Emissive、Power の順)。
const MATERIAL: [Field; 5] =
    [field(0, 4, Kind::Float), field(4, 4, Kind::Float), field(8, 4, Kind::Float), field(12, 4, Kind::Float), field(16, 1, Kind::Float)];
/// 132 から 144 の状態 (D3DLIGHT9 の欄の順)。
const LIGHT: [Field; 13] = [
    field(0, 1, Kind::Int),
    field(1, 4, Kind::Float),
    field(5, 4, Kind::Float),
    field(9, 4, Kind::Float),
    field(13, 3, Kind::Float),
    field(16, 3, Kind::Float),
    field(19, 1, Kind::Float),
    field(20, 1, Kind::Float),
    field(21, 1, Kind::Float),
    field(22, 1, Kind::Float),
    field(23, 1, Kind::Float),
    field(24, 1, Kind::Float),
    field(25, 1, Kind::Float),
];

/// シェーダーの定数の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    /// float4。
    Float,
    /// BOOL。
    Bool,
    /// int4。
    Int,
    /// 値の一列を一本にして `0` 本並べる (ShaderConstant1 から 4)。
    Columns(u32),
    /// 値の形のまま (ShaderConstant)。
    Shaped,
}

/// 状態一つの行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// SetRenderState。
    Render(u32, Kind),
    /// SetTextureStageState (段は状態の添字)。
    Stage(u32, Kind),
    /// SetNPatchMode。
    NPatch,
    /// SetFVF。
    Fvf,
    /// SetTransform (添字を足した番号)。
    Transform(u32),
    /// 材質の欄。
    Material(Field),
    /// ライトの欄 (ライトは状態の添字)。
    Light(Field),
    /// LightEnable。
    LightEnable,
    /// SetVertexShader。
    VertexShader,
    /// SetPixelShader。
    PixelShader,
    /// シェーダーの定数 (先頭のレジスタは状態の添字)。
    Constant {
        /// 頂点シェーダーのものか。
        vertex: bool,
        /// 置き場。
        bank: Bank,
    },
    /// SetTexture (段は状態の添字)。
    Texture,
    /// SetSamplerState (段は状態の添字)。
    Sampler(u32),
    /// サンプラーの引数の状態を、状態の添字の段に。
    SamplerObject,
}

fn render(number: usize) -> Option<Target> {
    let state = *RENDER.get(number)?;
    Some(Target::Render(state, if FLOAT_RENDER.contains(&state) { Kind::Float } else { Kind::Int }))
}

fn stage(number: usize) -> Option<Target> {
    let state = *STAGE.get(number)?;
    Some(Target::Stage(state, if FLOAT_STAGE.contains(&state) { Kind::Float } else { Kind::Int }))
}

const fn bank(number: u32) -> Bank {
    match number {
        0 => Bank::Float,
        1 => Bank::Bool,
        2 => Bank::Int,
        3 => Bank::Shaped,
        4 => Bank::Columns(1),
        5 => Bank::Columns(2),
        6 => Bank::Columns(3),
        _ => Bank::Columns(4),
    }
}

/// 操作 `operation` の行き先。
///
/// @test(effect::apply::targets::tests::the_measured_numbers_reach_their_states)
#[must_use]
pub fn target(operation: u32) -> Option<Target> {
    let within = |first: u32| sake_num::host_len(operation.wrapping_sub(first));
    Some(match operation {
        0..=102 => render(within(0))?,
        103..=120 => stage(within(103))?,
        121 => Target::NPatch,
        122 => Target::Fvf,
        123..=126 => Target::Transform(*TRANSFORMS.get(within(123))?),
        127..=131 => Target::Material(*MATERIAL.get(within(127))?),
        132..=144 => Target::Light(*LIGHT.get(within(132))?),
        145 => Target::LightEnable,
        146 => Target::VertexShader,
        147 => Target::PixelShader,
        148..=155 => Target::Constant { vertex: true, bank: bank(operation.checked_sub(148)?) },
        156..=163 => Target::Constant { vertex: false, bank: bank(operation.checked_sub(156)?) },
        164 => Target::Texture,
        165..=177 => Target::Sampler(operation.checked_sub(164)?),
        178 => Target::SamplerObject,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{Bank, Target, target};
    use crate::effect::values::Kind;

    #[test]
    fn the_measured_numbers_reach_their_states() {
        assert_eq!(target(0), Some(Target::Render(7, Kind::Int)));
        assert_eq!(target(18), Some(Target::Render(36, Kind::Float)));
        assert_eq!(target(89), Some(Target::Render(53, Kind::Int)));
        assert_eq!(target(102), Some(Target::Render(171, Kind::Int)));
        assert_eq!(target(112), Some(Target::Stage(7, Kind::Float)));
        assert_eq!(target(125), Some(Target::Transform(256)));
        assert_eq!(target(152), Some(Target::Constant { vertex: true, bank: Bank::Columns(1) }));
        assert_eq!(target(157), Some(Target::Constant { vertex: false, bank: Bank::Bool }));
        assert_eq!(target(165), Some(Target::Sampler(1)));
        assert_eq!(target(179), None);
    }
}
