//! テクニックが使う引数 (ID3DXEffect::IsParameterUsed、guest/d3dxfxvalid.golden)。
//!
//! パスの状態の値、式の入力、シェーダーの定数の表と前処理、サンプラーの状態が指す、一番上の引数を集める。欄と要素を指す
//! ハンドルは、指された配列や構造体が使われていても使われていないと答える。

use sake_ordered::BTreeSet;

use super::apply::Refusal;
use super::apply::targets::{Target, target};
use super::expression::{self, Expression};
use super::{Pass, Shader, Source, State, Table};
use crate::constants;

/// 引数 `index` を含む一番上の引数。状態が自分で持つ値は一番上に無い。
pub(super) fn owner(table: &Table, index: u32) -> Option<u32> {
    fn holds(table: &Table, from: u32, wanted: u32) -> bool {
        from == wanted
            || table
                .parameters
                .get(sake_num::host_len(from))
                .is_some_and(|found| found.children.iter().any(|&child| holds(table, child, wanted)))
    }
    table.top.iter().copied().find(|&top| holds(table, top, index))
}

/// 一つのテクニックの、使う引数を集める道具。
struct Gathering<'a> {
    table: &'a Table,
    found: BTreeSet<u32>,
}

impl Gathering<'_> {
    fn add(&mut self, index: u32) {
        if let Some(top) = owner(self.table, index) {
            self.found.insert(top);
        }
    }

    /// 式か前処理の入力の表の名前。
    fn expression(&mut self, found: &Expression) -> Result<(), Refusal> {
        self.constants(found.inputs.as_ref(), &found.names)
    }

    /// 定数の表の引数。サンプラーの引数は、その状態が指すものも使う。
    fn constants(&mut self, table: Option<&constants::Table>, names: &[u8]) -> Result<(), Refusal> {
        let Some(table) = table else { return Ok(()) };
        for &at in &table.top {
            let constant = table.constants.get(at).ok_or(Refusal::Broken)?;
            let name = constants::name(names, constant.name).ok_or(Refusal::Broken)?;
            let parameter = self.table.by_name(None, name).ok_or(Refusal::Broken)?;
            self.add(parameter);
            if constant.set == constants::SAMPLER_SET {
                self.sampler(parameter)?;
            }
        }
        Ok(())
    }

    /// サンプラーの引数 (配列なら全ての要素) の状態。
    fn sampler(&mut self, sampler: u32) -> Result<(), Refusal> {
        let table = self.table;
        let held = table.parameters.get(sake_num::host_len(sampler)).ok_or(Refusal::Broken)?;
        for &element in &held.children {
            self.sampler(element)?;
        }
        for state in &held.states {
            self.state(state)?;
        }
        Ok(())
    }

    /// 状態の値が指す引数。
    fn state(&mut self, state: &State) -> Result<(), Refusal> {
        match &state.source {
            Source::Own => Ok(()),
            Source::Parameter(named) => {
                self.add(*named);
                Ok(())
            }
            Source::Expression(blob) => {
                let found = expression::parse(blob).map_err(super::apply::value::refused)?;
                self.expression(&found)
            }
            // 添字で選ぶ配列の引数の使われ方は測っていない。
            Source::Selector(_) => Err(Refusal::Unmeasured),
        }
    }

    fn shader(&mut self, shader: &Shader) -> Result<(), Refusal> {
        let number = match shader {
            Shader::Null => return Ok(()),
            Shader::Code(number) => *number,
            Shader::Computed => return Err(Refusal::Unmeasured),
        };
        let code = &self.table.shaders.get(sake_num::host_len(number)).ok_or(Refusal::Broken)?.code;
        let found = expression::parse(code).map_err(super::apply::value::refused)?;
        self.expression(&found)?;
        if let Some(preshader) = expression::preshader(code).map_err(super::apply::value::refused)? {
            self.expression(&preshader)?;
        }
        Ok(())
    }

    fn pass(&mut self, pass: &Pass) -> Result<(), Refusal> {
        for state in &pass.states {
            let into = target(state.operation).ok_or(Refusal::Unmeasured)?;
            if into == Target::SamplerObject {
                let sampler = super::apply::value::named(state);
                self.add(sampler);
                self.sampler(sampler)?;
            } else if !matches!(into, Target::VertexShader | Target::PixelShader) {
                self.state(state)?;
            }
        }
        self.shader(&pass.vertex)?;
        self.shader(&pass.pixel)
    }
}

impl Table {
    /// `pass` の状態とシェーダーが指す一番上の引数 (シェーダーの引数を指す状態も含む)。
    ///
    /// # Errors
    ///
    /// 測っていない形の状態か、壊れた効果。
    ///
    /// @test(sake::guests d3dxfxmore::the_default_host_matches_windows)
    pub fn reached(&self, pass: &Pass) -> Result<BTreeSet<u32>, Refusal> {
        let mut gathering = Gathering { table: self, found: BTreeSet::new() };
        gathering.pass(pass)?;
        for state in &pass.states {
            if let Source::Parameter(named) = state.source {
                gathering.add(named);
            }
        }
        Ok(gathering.found)
    }

    /// テクニック `technique` の使う一番上の引数。
    ///
    /// # Errors
    ///
    /// 測っていない形の状態か、壊れた効果。
    ///
    /// @test(sake::guests d3dxfxvalid::the_default_host_matches_windows)
    pub fn used(&self, technique: u32) -> Result<BTreeSet<u32>, Refusal> {
        let mut gathering = Gathering { table: self, found: BTreeSet::new() };
        let passes = self.techniques.get(sake_num::host_len(technique)).ok_or(Refusal::Broken)?;
        for pass in &passes.passes {
            gathering.pass(pass)?;
        }
        Ok(gathering.found)
    }
}
