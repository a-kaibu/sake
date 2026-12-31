//! パスとサンプラーの状態の読み方。状態は (操作, 添字, 値の型の場所, 値の場所) の 4 語。

use super::{CLASS_OBJECT, PIXEL_SHADER, Parser, Reader, Refusal, SAMPLERS, VERTEX_SHADER};
use crate::effect::{Source, State};

impl Parser<'_> {
    /// サンプラーの引数の状態を、引数の順に読む。
    pub(super) fn samplers(&mut self, mut found: Vec<u32>, reader: &mut Reader<'_>) -> Result<(), Refusal> {
        found.sort_unstable();
        for sampler in found {
            let count = reader.word()?;
            let mut states = Vec::new();
            for _ in 0..count {
                states.push(self.state(reader, Holder::Sampler)?);
            }
            self.parameters.get_mut(sake_num::host_len(sampler)).ok_or(Refusal::Broken)?.states = states;
        }
        Ok(())
    }

    /// 状態一つ。
    pub(super) fn state(&mut self, reader: &mut Reader<'_>, holder: Holder) -> Result<State, Refusal> {
        let (operation, index) = (reader.word()?, reader.word()?);
        let (definition, offset) = (reader.word()?, reader.word()?);
        let value = self.definition(definition, 0)?;
        let found = self.parameters.get(sake_num::host_len(value)).ok_or(Refusal::Broken)?;
        // サンプラーの状態の値がサンプラーだと、読み込みが終わらない。
        if holder == Holder::Sampler && found.class == CLASS_OBJECT && SAMPLERS.contains(&found.kind) {
            return Err(Refusal::Broken);
        }
        self.load(value, offset)?;
        Ok(State { operation, index, value, source: Source::Own })
    }

    /// シェーダーの状態なら、(頂点か画素か, オブジェクトの番号)。
    pub(super) fn shader(&self, state: &State) -> Result<Option<(u32, u32)>, Refusal> {
        let found = self.parameters.get(sake_num::host_len(state.value)).ok_or(Refusal::Broken)?;
        if found.class != CLASS_OBJECT || !(found.kind == PIXEL_SHADER || found.kind == VERTEX_SHADER) {
            return Ok(None);
        }
        let object = self.values.get(sake_num::host_len(found.at)).ok_or(Refusal::Broken)?;
        Ok(Some((found.kind, *object)))
    }
}

/// 状態を持つもの。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Holder {
    /// パス。
    Pass,
    /// サンプラー。
    Sampler,
}
