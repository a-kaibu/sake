//! パスの状態を装置の呼び出しにする (guest/d3dxfxapply.golden)。呼ぶ順は状態の宣言の順で、材質とライトは欄を貯めて、
//! そのパスで最後に書く欄の位置で一度だけ渡す。

pub mod calls;
pub mod registers;
pub mod targets;
mod value;
#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::effect::values::Kind;
use crate::effect::written::Values;
use crate::effect::{Pass, Shader, State, Table};
use calls::{Call, Constants};
use value::named;
use targets::{Bank, Field, Target, target};

/// Begin から End まで貯める、材質とライトの欄。
#[derive(Debug, Default, Save)]
pub struct Lighting {
    material: [u32; 17],
    lights: BTreeMap<u32, [u32; 26]>,
}

/// 測っていない状態か、壊れた効果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 表か値の外を指す。
    Broken,
    /// 測っていない形の状態。
    Unmeasured,
}

/// 呼び出しを作る元。
#[derive(Clone, Copy)]
pub struct Planner<'a> {
    /// 効果。
    pub table: &'a Table,
    /// 引数の今の値。
    pub values: &'a Values,
    /// 装置が作ったシェーダー。
    pub created: &'a [u32],
}

/// まとめて渡す欄の行き先。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Gathered {
    Material,
    Light(u32),
}

fn gathered(state: &State) -> Option<Gathered> {
    let found = target(state.operation)?;
    if let Target::Material(_) = found {
        return Some(Gathered::Material);
    }
    matches!(found, Target::Light(_)).then_some(Gathered::Light(state.index))
}

fn place<const N: usize>(into: &mut [u32; N], Field { at, words, .. }: Field, from: &[u32]) -> Result<(), Refusal> {
    let slots = at.checked_add(words).and_then(|end| into.get_mut(at..end)).ok_or(Refusal::Broken)?;
    for (slot, word) in slots.iter_mut().zip(from) {
        *slot = *word;
    }
    Ok(())
}

impl Planner<'_> {
    /// パス `pass` の全ての状態を渡す呼び出し。
    ///
    /// # Errors
    ///
    /// 測っていない状態か、壊れた効果。
    ///
    /// @test(effect::apply::tests::material_and_lights_go_out_at_their_last_state)
    pub fn pass(&self, pass: &Pass, lighting: &mut Lighting) -> Result<Vec<Call>, Refusal> {
        let mut last = BTreeMap::new();
        for (at, state) in pass.states.iter().enumerate() {
            if let Some(into) = gathered(state) {
                last.insert(into, at);
            }
        }
        let mut calls = Vec::new();
        for (at, state) in pass.states.iter().enumerate() {
            self.state(pass, state, lighting, &mut calls)?;
            let Some(into) = gathered(state) else { continue };
            if last.get(&into) == Some(&at) {
                calls.push(match into {
                    Gathered::Material => Call::Material(lighting.material),
                    Gathered::Light(index) => Call::Light(index, *lighting.lights.get(&index).ok_or(Refusal::Broken)?),
                });
            }
        }
        Ok(calls)
    }

    fn state(&self, pass: &Pass, state: &State, lighting: &mut Lighting, calls: &mut Vec<Call>) -> Result<(), Refusal> {
        let index = state.index;
        let found = target(state.operation).ok_or(Refusal::Unmeasured)?;
        match found {
            Target::Material(field) => {
                let words = self.words(state, field.kind, field.words)?;
                place(&mut lighting.material, field, &words)?;
            }
            Target::Light(field) => {
                let words = self.words(state, field.kind, field.words)?;
                let light = match lighting.lights.get(&index) {
                    Some(light) => *light,
                    None => [0; 26],
                };
                let mut light = light;
                place(&mut light, field, &words)?;
                lighting.lights.insert(index, light);
            }
            Target::Render(number, kind) => calls.push(Call::Render(number, self.word(state, kind)?)),
            Target::Stage(number, kind) => calls.push(Call::Stage(index, number, self.word(state, kind)?)),
            Target::Sampler(number) => calls.push(Call::Sampler(index, number, self.sampler_word(state, number)?)),
            Target::NPatch => calls.push(Call::NPatch(self.word(state, Kind::Float)?)),
            Target::Fvf => calls.push(Call::Fvf(self.word(state, Kind::Int)?)),
            Target::LightEnable => calls.push(Call::LightEnable(index, self.word(state, Kind::Int)?)),
            Target::Texture => calls.push(Call::Texture(index, self.object(state)?)),
            Target::Transform(base) => {
                let number = base.checked_add(index).ok_or(Refusal::Broken)?;
                let matrix = self.words(state, Kind::Float, 16)?.try_into().map_err(|_| Refusal::Unmeasured)?;
                calls.push(Call::Transform(number, matrix));
            }
            Target::VertexShader => calls.push(Call::VertexShader(Self::shader(&pass.vertex)?)),
            Target::PixelShader => calls.push(Call::PixelShader(Self::shader(&pass.pixel)?)),
            Target::Constant { vertex, bank } => calls.push(self.constant(state, vertex, bank)?),
            Target::SamplerObject => self.sampler(state, calls)?,
        }
        Ok(())
    }

    const fn shader(shader: &Shader) -> Result<u32, Refusal> {
        match shader {
            Shader::Null => Ok(0),
            // 定数を持つシェーダーの適用は測っていない。
            Shader::Code(_) | Shader::Computed => Err(Refusal::Unmeasured),
        }
    }

    fn sampler(&self, state: &State, calls: &mut Vec<Call>) -> Result<(), Refusal> {
        let sampler = self.table.parameters.get(sake_num::host_len(named(state))).ok_or(Refusal::Broken)?;
        for inner in &sampler.states {
            let found = target(inner.operation).ok_or(Refusal::Unmeasured)?;
            if let Target::Sampler(number) = found {
                calls.push(Call::Sampler(state.index, number, self.sampler_word(inner, number)?));
            } else if found == Target::Texture {
                calls.push(Call::Texture(state.index, self.object(inner)?));
            } else {
                return Err(Refusal::Unmeasured);
            }
        }
        Ok(())
    }

    fn constant(&self, state: &State, vertex: bool, bank: Bank) -> Result<Call, Refusal> {
        let values = match bank {
            Bank::Float => Constants::Float(self.registers(state, None)?),
            Bank::Int => Constants::Int(self.registers(state, None)?),
            Bank::Bool => Constants::Bool(vec![self.word(state, Kind::Bool)?]),
            Bank::Rows(count) => Constants::Float(self.registers(state, Some(count))?),
            Bank::Shaped => Constants::Float(self.registers(state, Some(1))?),
        };
        Ok(Call::Constant { vertex, start: state.index, values })
    }
}
