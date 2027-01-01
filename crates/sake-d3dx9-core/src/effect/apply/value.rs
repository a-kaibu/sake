//! 状態の値の語。引数の型から状態の型へ変える (guest/d3dxfxapply.golden の conversions)。

use sake_num::{Absent, OrAbsent as _};

use super::registers::Source as Packing;
use super::targets::target;
use super::{Planner, Refusal, Target};
use crate::effect::expression;
use crate::effect::values::{Kind, Shape, convert};
use crate::effect::{CLASS_OBJECT, Parameter, Source, State};

/// D3DSAMP_MIPMAPLODBIAS。単精度を受け取る。
const LOD_BIAS: u32 = 8;
/// D3DXPARAMETER_CLASS の列が先の行列。
const COLUMN_MATRIX: u32 = 3;

/// 式の結果。
struct Computed {
    words: Vec<u32>,
    /// 入力が列が先の行列。
    columns: bool,
}

const fn transposed(words: [u32; 16]) -> [u32; 16] {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = words;
    [a, e, i, m, b, f, j, n, c, g, k, o, d, h, l, p]
}

/// 状態の値を持つ引数の番号。
pub(crate) const fn named(state: &State) -> u32 {
    match state.source {
        Source::Parameter(named) => named,
        Source::Own | Source::Expression(_) | Source::Selector(_) => state.value,
    }
}

impl Planner<'_> {
    pub(super) fn held(&self, parameter: &Parameter) -> Result<&[u32], Refusal> {
        let start = sake_num::host_len(parameter.at);
        let end = start.checked_add(sake_num::host_len(parameter.bytes / 4)).ok_or(Refusal::Broken)?;
        self.values.get(start..end).ok_or(Refusal::Broken)
    }

    /// 状態の値の全ての語を `kind` の型にしたもの。
    fn converted(&self, state: &State, kind: Kind) -> Result<Vec<u32>, Refusal> {
        match &state.source {
            Source::Own | Source::Parameter(_) => {
                let parameter = self.table.parameters.get(sake_num::host_len(named(state))).ok_or(Refusal::Broken)?;
                let from = Shape::of(parameter).kind.ok_or(Refusal::Unmeasured)?;
                Ok(self.held(parameter)?.iter().map(|word| convert(*word, from, kind)).collect())
            }
            Source::Expression(blob) => Ok(self.computed(blob)?.words.into_iter().map(|word| convert(word, Kind::Float, kind)).collect()),
            Source::Selector(_) => Err(Refusal::Unmeasured),
        }
    }

    /// 式 `found` の出力の表の (語の位置, 値)。
    pub(super) fn outputs(&self, found: &expression::Expression) -> Result<sake_ordered::BTreeMap<u32, f64>, Refusal> {
        let mut inputs = sake_ordered::BTreeMap::new();
        if let Some(constants) = &found.inputs {
            let packing = Packing { table: self.table, values: self.values, constants };
            for &at in &constants.top {
                let name = crate::constants::name(&found.names, constants.constants.get(at).ok_or(Refusal::Broken)?.name).ok_or(Refusal::Broken)?;
                let parameter = self.table.by_name(None, name).ok_or(Refusal::Broken)?;
                let mut registers = Vec::new();
                packing.fill(at, parameter, &found.names, &mut registers).ok_or(Refusal::Unmeasured)?;
                for one in registers {
                    for (lane, word) in (0..).zip(one.words) {
                        let at = one.register.checked_mul(4).and_then(|at| at.checked_add(lane)).ok_or(Refusal::Broken)?;
                        inputs.insert(at, f64::from(f32::from_bits(word)));
                    }
                }
            }
        }
        found.evaluate(&inputs).map_err(refused)
    }

    /// 式 `found` の入力に引数 `written` があるか。
    pub(super) fn reads(&self, found: &expression::Expression, written: u32) -> Result<bool, Refusal> {
        let Some(constants) = &found.inputs else { return Ok(false) };
        for &at in &constants.top {
            let name = crate::constants::name(&found.names, constants.constants.get(at).ok_or(Refusal::Broken)?.name).ok_or(Refusal::Broken)?;
            if self.table.by_name(None, name).ok_or(Refusal::Broken)? == written {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 式の結果 (単精度の語)。
    fn computed(&self, blob: &[u8]) -> Result<Computed, Refusal> {
        let found = expression::parse(blob).map_err(refused)?;
        let outputs = self.outputs(&found)?;
        let columns = found.inputs.as_ref().is_some_and(|constants| constants.constants.iter().any(|one| one.shape.class == COLUMN_MATRIX));
        Ok(Computed { words: outputs.values().map(|value| sake_raster::single::narrow(*value).to_bits()).collect(), columns })
    }

    /// `count` 語の値。
    pub(super) fn words(&self, state: &State, kind: Kind, count: usize) -> Result<Vec<u32>, Refusal> {
        let mut words = self.converted(state, kind)?;
        if words.len() < count {
            return Err(Refusal::Unmeasured);
        }
        words.truncate(count);
        Ok(words)
    }

    /// 4 行 4 列の行列の値 (行の順)。列が先の行列を入力にする式の結果は列の順なので、並べ直す。
    pub(super) fn matrix(&self, state: &State) -> Result<[u32; 16], Refusal> {
        let words: [u32; 16] = self.words(state, Kind::Float, 16)?.try_into().map_err(|_| Refusal::Unmeasured)?;
        let columns = match &state.source {
            Source::Expression(blob) => self.computed(blob)?.columns,
            Source::Own | Source::Parameter(_) | Source::Selector(_) => false,
        };
        Ok(if columns { transposed(words) } else { words })
    }

    /// 一語の値。
    pub(super) fn word(&self, state: &State, kind: Kind) -> Result<u32, Refusal> {
        self.converted(state, kind)?.first().copied().ok_or(Refusal::Broken)
    }

    /// サンプラーの状態 `number` の値。
    pub(super) fn sampler_word(&self, state: &State, number: u32) -> Result<u32, Refusal> {
        self.word(state, if number == LOD_BIAS { Kind::Float } else { Kind::Int })
    }

    /// テクスチャの番地。
    pub(super) fn object(&self, state: &State) -> Result<u32, Refusal> {
        let parameter = self.table.parameters.get(sake_num::host_len(named(state))).ok_or(Refusal::Broken)?;
        if !matches!(state.source, Source::Own | Source::Parameter(_)) {
            return Err(Refusal::Unmeasured);
        }
        let held = self.held(parameter)?.first().copied().ok_or(Refusal::Broken)?;
        // 状態に NULL と書いた値は、整数の 0 になる。
        if parameter.class != CLASS_OBJECT && held != 0 {
            return Err(Refusal::Unmeasured);
        }
        Ok(held)
    }

    /// 定数の状態の、レジスタに並べた語。`columns` があれば、値の一列を一本にして `columns` 本。
    pub(super) fn registers(&self, state: &State, columns: Option<u32>) -> Result<Vec<u32>, Refusal> {
        let parameter = self.table.parameters.get(sake_num::host_len(named(state))).ok_or(Refusal::Broken)?;
        let kind = if matches!(target(state.operation), Some(Target::Constant { bank: super::Bank::Int, .. })) { Kind::Int } else { Kind::Float };
        let words = self.converted(state, kind)?;
        let width = sake_num::host_len(parameter.columns.max(1));
        let rows = sake_num::host_len(parameter.rows.max(1));
        let count = match columns {
            Some(columns) => sake_num::host_len(columns),
            None => words.len().div_ceil(4),
        };
        let mut found = Vec::new();
        for register in 0..count {
            for lane in 0..4 {
                let at = if columns.is_some() {
                    let inside = register < width && lane < rows;
                    lane.checked_mul(width).and_then(|at| at.checked_add(register)).filter(|_| inside)
                } else {
                    register.checked_mul(4).and_then(|at| at.checked_add(lane))
                };
                let word = at.and_then(|at| words.get(at)).copied();
                found.push(word.absent(Absent::PastEnd, 0));
            }
        }
        Ok(found)
    }
}

pub(crate) const fn refused(refusal: expression::Refusal) -> Refusal {
    match refusal {
        expression::Refusal::Broken => Refusal::Broken,
        expression::Refusal::Unmeasured => Refusal::Unmeasured,
    }
}
