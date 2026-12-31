//! CommitChanges。書いた順の引数ごとに、その引数を使う状態を宣言の逆の順に渡し、続けて頂点と画素のシェーダーの定数を送り直す
//! (guest/d3dxfxapply.golden の commit、guest/d3dxfxconst.golden)。

use super::calls::Call;
use super::targets::{Target, target};
use super::value::named;
use super::{Lighting, Place, Planner, Refusal};
use crate::effect::expression;
use crate::effect::{Pass, Shader, Source, State};

impl Planner<'_> {
    /// パス `pass` の、書いた引数を使う状態を渡す呼び出し。
    ///
    /// # Errors
    ///
    /// 測っていない状態か、壊れた効果。
    ///
    /// @test(effect::apply::tests::commit_goes_parameter_by_parameter_in_reverse)
    pub fn commit(&self, pass: &Pass, lighting: &mut Lighting) -> Result<Vec<Call>, Refusal> {
        let states = self.flat(pass)?;
        let mut calls = Vec::new();
        for written in self.written_parameters()? {
            let mut used = Vec::new();
            for state in states.iter().rev() {
                let shader = matches!(target(state.operation), Some(Target::VertexShader | Target::PixelShader));
                if !shader && self.uses(state, written)? {
                    used.push(state.clone());
                }
            }
            calls.extend(self.emit(pass, &used, lighting, Place::First)?);
            for shader in [&pass.vertex, &pass.pixel] {
                if let Shader::Code(number) = shader {
                    calls.extend(self.shader_commit(*number, written)?);
                }
            }
        }
        Ok(calls)
    }

    /// 書いた一番上の引数の番号 (書いた順)。
    fn written_parameters(&self) -> Result<Vec<u32>, Refusal> {
        let mut found = Vec::new();
        for written in self.values.written() {
            for &index in &self.table.top {
                if self.words_of(index)?.contains(&written.start) && !found.contains(&index) {
                    found.push(index);
                }
            }
        }
        Ok(found)
    }

    /// 引数 `index` の値の語の場所。
    fn words_of(&self, index: u32) -> Result<core::ops::Range<usize>, Refusal> {
        let parameter = self.table.parameters.get(sake_num::host_len(index)).ok_or(Refusal::Broken)?;
        let start = sake_num::host_len(parameter.at);
        let end = start.checked_add(sake_num::host_len(parameter.bytes / 4)).ok_or(Refusal::Broken)?;
        Ok(start..end)
    }

    /// 状態の値が引数 `written` に依るか。
    pub(super) fn uses(&self, state: &State, written: u32) -> Result<bool, Refusal> {
        let words = self.words_of(written)?;
        let within = |index: u32| Ok(words.contains(&self.words_of(index)?.start));
        match &state.source {
            Source::Own | Source::Parameter(_) => within(named(state)),
            Source::Expression(blob) | Source::Selector(blob) => {
                let found = expression::parse(blob).map_err(|_| Refusal::Unmeasured)?;
                let Some(constants) = &found.inputs else { return Ok(false) };
                for &at in &constants.top {
                    let name = crate::constants::name(&found.names, constants.constants.get(at).ok_or(Refusal::Broken)?.name).ok_or(Refusal::Broken)?;
                    if within(self.table.by_name(None, name).ok_or(Refusal::Broken)?)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }
}
