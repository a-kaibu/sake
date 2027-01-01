//! パスの状態を装置の呼び出しにする (guest/d3dxfxapply.golden)。呼ぶ順は状態の宣言の順で、材質とライトは欄を貯めて、
//! そのパスで最後に書く欄の位置で一度だけ渡す。

pub mod calls;
mod commit;
pub mod registers;
mod shader;
pub mod targets;
pub(crate) mod value;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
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

/// まとめて渡す欄を、どの状態の位置で渡すか。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// そのパスで最後に書く状態。
    Last,
    /// 並びで最初に書く状態 (CommitChanges は逆の順に並べる)。
    First,
}

/// 定数を渡す呼び出しへのまとめ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grouping {
    /// BeginPass と CommitChanges。前処理の出力と定数を、切れ目なければ一度で渡す。
    Passing,
    /// ValidateTechnique。前処理の出力を先に渡し、定数は c0 から切れ目なく並ぶときだけ一度で、他は一つずつ渡す。サンプラーの
    /// 配列は初めの要素だけを置く。
    Validating,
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
    /// 定数のまとめ方。
    pub grouping: Grouping,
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

fn set<const N: usize>(into: &mut [u32; N], Field { at, words, .. }: Field, from: &[u32]) -> Result<(), Refusal> {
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
        let states = self.flat(pass)?;
        self.emit(pass, &states, lighting, Place::Last)
    }

    /// パスの状態の並び。サンプラーの状態は、その引数の状態を段に置いたものにする。
    pub(super) fn flat(&self, pass: &Pass) -> Result<Vec<State>, Refusal> {
        let mut found = Vec::new();
        for state in &pass.states {
            if target(state.operation).ok_or(Refusal::Unmeasured)? != Target::SamplerObject {
                found.push(state.clone());
                continue;
            }
            self.sampler_states(named(state), state.index, &mut found)?;
        }
        Ok(found)
    }

    /// パスの状態のうち、定数とサンプラーとテクスチャを書く呼び出し。
    ///
    /// # Errors
    ///
    /// 測っていない状態か、壊れた効果。
    ///
    /// @test(effect::apply::tests::only_constants_and_textures_are_stated)
    pub fn stated(&self, pass: &Pass) -> Result<Vec<Call>, Refusal> {
        let mut calls = Vec::new();
        for state in self.flat(pass)? {
            let found = target(state.operation).ok_or(Refusal::Unmeasured)?;
            if matches!(found, Target::Constant { .. } | Target::Sampler(_) | Target::Texture) {
                calls.push(self.call(&state)?);
            }
        }
        Ok(calls)
    }

    /// サンプラーの引数 `sampler` の状態を、段 `stage` に置いて `found` に足す。
    pub(super) fn sampler_states(&self, sampler: u32, stage: u32, found: &mut Vec<State>) -> Result<(), Refusal> {
        for inner in &self.table.parameters.get(sake_num::host_len(sampler)).ok_or(Refusal::Broken)?.states {
            let into = target(inner.operation).ok_or(Refusal::Unmeasured)?;
            if !matches!(into, Target::Sampler(_) | Target::Texture) {
                return Err(Refusal::Unmeasured);
            }
            found.push(State { index: stage, ..inner.clone() });
        }
        Ok(())
    }

    /// `states` の順に呼び出しを作る。材質とライトは全ての欄を貯めてから、`place` の位置で一度だけ渡す。
    pub(super) fn emit(&self, pass: &Pass, states: &[State], lighting: &mut Lighting, place: Place) -> Result<Vec<Call>, Refusal> {
        let mut chosen = BTreeMap::new();
        for (at, state) in states.iter().enumerate() {
            self.gather(state, lighting)?;
            let Some(into) = gathered(state) else { continue };
            if place == Place::Last || !chosen.contains_key(&into) {
                chosen.insert(into, at);
            }
        }
        let mut calls = Vec::new();
        for (at, state) in states.iter().enumerate() {
            let Some(into) = gathered(state) else {
                let found = target(state.operation).ok_or(Refusal::Unmeasured)?;
                if found == Target::VertexShader {
                    calls.extend(self.placed(&pass.vertex, Call::VertexShader(0))?);
                } else if found == Target::PixelShader {
                    calls.extend(self.placed(&pass.pixel, Call::PixelShader(0))?);
                } else {
                    calls.push(self.call(state)?);
                }
                continue;
            };
            if chosen.get(&into) == Some(&at) {
                calls.push(match into {
                    Gathered::Material => Call::Material(lighting.material),
                    Gathered::Light(index) => Call::Light(index, *lighting.lights.get(&index).ok_or(Refusal::Broken)?),
                });
            }
        }
        Ok(calls)
    }

    /// 材質かライトの欄なら貯める。
    fn gather(&self, state: &State, lighting: &mut Lighting) -> Result<(), Refusal> {
        let found = target(state.operation).ok_or(Refusal::Unmeasured)?;
        if let Target::Material(field) = found {
            let words = self.words(state, field.kind, field.words)?;
            set(&mut lighting.material, field, &words)?;
        } else if let Target::Light(field) = found {
            let words = self.words(state, field.kind, field.words)?;
            let mut light = lighting.lights.get(&state.index).copied().absent(Absent::Unset, [0; 26]);
            set(&mut light, field, &words)?;
            lighting.lights.insert(state.index, light);
        }
        Ok(())
    }

    /// まとめない状態一つの呼び出し。
    fn call(&self, state: &State) -> Result<Call, Refusal> {
        let index = state.index;
        Ok(match target(state.operation).ok_or(Refusal::Unmeasured)? {
            Target::Render(number, kind) => Call::Render(number, self.word(state, kind)?),
            Target::Stage(number, kind) => Call::Stage(index, number, self.word(state, kind)?),
            Target::Sampler(_) | Target::Texture => self.sampler_call(state)?,
            Target::NPatch => Call::NPatch(self.word(state, Kind::Float)?),
            Target::Fvf => Call::Fvf(self.word(state, Kind::Int)?),
            Target::LightEnable => Call::LightEnable(index, self.word(state, Kind::Int)?),
            Target::Transform(base) => {
                let number = base.checked_add(index).ok_or(Refusal::Broken)?;
                Call::Transform(number, self.matrix(state)?)
            }
            Target::Constant { vertex, bank } => self.constant(state, vertex, bank)?,
            // 欄は [`Self::gather`] が貯め、サンプラーは [`Self::flat`] が開き、シェーダーは [`Self::placed`] が置く。
            Target::Material(_) | Target::Light(_) | Target::SamplerObject | Target::VertexShader | Target::PixelShader => return Err(Refusal::Broken),
        })
    }

    /// サンプラーの状態かテクスチャの状態の呼び出し。
    fn sampler_call(&self, state: &State) -> Result<Call, Refusal> {
        let found = target(state.operation).ok_or(Refusal::Unmeasured)?;
        if let Target::Sampler(number) = found {
            return Ok(Call::Sampler(state.index, number, self.sampler_word(state, number)?));
        }
        if found != Target::Texture {
            return Err(Refusal::Broken);
        }
        Ok(Call::Texture(state.index, self.object(state)?))
    }

    /// パスのシェーダーを置く呼び出し。`empty` はシェーダーの無いときの呼び出し。
    fn placed(&self, shader: &Shader, empty: Call) -> Result<Vec<Call>, Refusal> {
        match shader {
            Shader::Null => Ok(vec![empty]),
            Shader::Code(number) => self.shader_calls(*number),
            // 式や添字で決まるシェーダーの適用は測っていない。
            Shader::Computed => Err(Refusal::Unmeasured),
        }
    }

    fn constant(&self, state: &State, vertex: bool, bank: Bank) -> Result<Call, Refusal> {
        let values = match bank {
            Bank::Float => Constants::Float(self.registers(state, None)?),
            Bank::Int => Constants::Int(self.registers(state, None)?),
            Bank::Bool => Constants::Bool(vec![self.word(state, Kind::Bool)?]),
            Bank::Columns(count) => Constants::Float(self.registers(state, Some(count))?),
            Bank::Shaped => Constants::Float(self.registers(state, Some(1))?),
        };
        Ok(Call::Constant { vertex, start: state.index, values })
    }
}
