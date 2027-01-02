//! 効果が装置に呼ぶもの一つと、その IDirect3DDevice9 の方法 (guest/d3dxfxapply.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use crate::sprite::operation::{Given, Method};

/// シェーダーの定数の置き場ごとの語。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Constants {
    /// float4 の並び。
    Float(Vec<u32>),
    /// int4 の並び。
    Int(Vec<u32>),
    /// BOOL の並び。
    Bool(Vec<u32>),
}

/// 装置への呼び出し一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Call {
    /// SetRenderState(状態, 値)。
    Render(u32, u32),
    /// SetTextureStageState(段, 状態, 値)。
    Stage(u32, u32, u32),
    /// SetSamplerState(サンプラー, 状態, 値)。
    Sampler(u32, u32, u32),
    /// SetTexture(段, テクスチャ)。
    Texture(u32, u32),
    /// SetTransform(状態, 行列)。
    Transform(u32, [u32; 16]),
    /// SetMaterial(D3DMATERIAL9)。
    Material([u32; 17]),
    /// SetLight(番号, D3DLIGHT9)。
    Light(u32, [u32; 26]),
    /// LightEnable(番号, 値)。
    LightEnable(u32, u32),
    /// SetNPatchMode(分割の数)。
    NPatch(u32),
    /// SetFVF(形)。
    Fvf(u32),
    /// SetVertexShader(シェーダー)。
    VertexShader(u32),
    /// SetPixelShader(シェーダー)。
    PixelShader(u32),
    /// Set*ShaderConstant*(初めのレジスタ, 中身, 本数)。
    Constant {
        /// 頂点シェーダーのものか。
        vertex: bool,
        /// 初めのレジスタ。
        start: u32,
        /// 中身。
        values: Constants,
    },
}

fn bytes(words: &[u32]) -> Given {
    Given::Block(words.iter().flat_map(|word| word.to_le_bytes()).collect())
}

impl Call {
    /// 状態マネージャー `manager` の方法。引数は装置のものと同じ (d3dx9effect.h の ID3DXEffectStateManager)。
    ///
    /// @test(effect::apply::calls::tests::each_call_names_its_device_method)
    #[must_use]
    pub fn managed(&self, manager: u32) -> Method {
        let slot = match self {
            Self::Transform(..) => 3,
            Self::Material(_) => 4,
            Self::Light(..) => 5,
            Self::LightEnable(..) => 6,
            Self::Render(..) => 7,
            Self::Texture(..) => 8,
            Self::Stage(..) => 9,
            Self::Sampler(..) => 10,
            Self::NPatch(_) => 11,
            Self::Fvf(_) => 12,
            Self::VertexShader(_) => 13,
            Self::Constant { vertex, values, .. } => {
                let (vertex_slot, pixel_slot) = match values {
                    Constants::Float(_) => (14, 18),
                    Constants::Int(_) => (15, 19),
                    Constants::Bool(_) => (16, 20),
                };
                if *vertex { vertex_slot } else { pixel_slot }
            }
            Self::PixelShader(_) => 17,
        };
        Method { slot, ..self.method(manager) }
    }

    /// 装置 `device` の方法。
    ///
    /// @test(effect::apply::calls::tests::each_call_names_its_device_method)
    #[must_use]
    pub fn method(&self, device: u32) -> Method {
        let (slot, args) = match self {
            Self::Render(state, word) => (57, vec![Given::Value(*state), Given::Value(*word)]),
            Self::Stage(stage, state, word) => (67, vec![Given::Value(*stage), Given::Value(*state), Given::Value(*word)]),
            Self::Sampler(stage, state, word) => (69, vec![Given::Value(*stage), Given::Value(*state), Given::Value(*word)]),
            Self::Texture(stage, texture) => (65, vec![Given::Value(*stage), Given::Value(*texture)]),
            Self::Transform(state, matrix) => (44, vec![Given::Value(*state), bytes(matrix)]),
            Self::Material(material) => (49, vec![bytes(material)]),
            Self::Light(index, light) => (51, vec![Given::Value(*index), bytes(light)]),
            Self::LightEnable(index, on) => (53, vec![Given::Value(*index), Given::Value(*on)]),
            Self::NPatch(segments) => (79, vec![Given::Value(*segments)]),
            Self::Fvf(format) => (89, vec![Given::Value(*format)]),
            Self::VertexShader(shader) => (92, vec![Given::Value(*shader)]),
            Self::PixelShader(shader) => (107, vec![Given::Value(*shader)]),
            Self::Constant { vertex, start, values } => {
                let (at, words, per) = match values {
                    Constants::Float(words) => (if *vertex { 94 } else { 109 }, words, 4),
                    Constants::Int(words) => (if *vertex { 96 } else { 111 }, words, 4),
                    Constants::Bool(words) => (if *vertex { 98 } else { 113 }, words, 1),
                };
                let count = sake_num::len32(words.chunks(per).count()).absent(Absent::OutOfRange, u32::MAX);
                (at, vec![Given::Value(*start), bytes(words), Given::Value(count)])
            }
        };
        Method { object: device, slot, args, frees: None }
    }
}

#[cfg(test)]
mod tests {
    use super::{Call, Constants};

    #[test]
    fn each_call_names_its_device_method() {
        let slot = |call: Call| call.method(1).slot;
        assert_eq!(slot(Call::Render(7, 1)), 57);
        assert_eq!(slot(Call::Material([0; 17])), 49);
        assert_eq!(slot(Call::Constant { vertex: false, start: 0, values: Constants::Bool(vec![1]) }), 113);
        let managed = |call: Call| call.managed(1).slot;
        assert_eq!(managed(Call::Render(7, 1)), 7);
        assert_eq!(managed(Call::Constant { vertex: true, start: 0, values: Constants::Int(vec![0; 4]) }), 15);
        assert_eq!(managed(Call::Constant { vertex: false, start: 0, values: Constants::Bool(vec![1]) }), 20);
    }

    proptest::proptest! {
        #[test]
        fn a_managed_call_keeps_the_arguments_of_the_device_call(state in proptest::num::u32::ANY, value in proptest::num::u32::ANY, manager in 1_u32..u32::MAX) {
            let call = Call::Render(state, value);
            let (managed, direct) = (call.managed(manager), call.method(manager));
            proptest::prop_assert_eq!((managed.object, managed.args.len()), (direct.object, direct.args.len()));
        }
    }
}
