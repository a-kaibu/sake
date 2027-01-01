//! シェーダーを持つパスの定数とサンプラー (guest/d3dxfxconst.golden)。
//!
//! 装置に渡す順は、シェーダー、float の定数、整数の定数、BOOL の定数、サンプラー (レジスタの順)。float は、定数と前処理の
//! 出力を合わせた並びが切れ目なければ一度で渡し、切れていれば前処理を先に渡して、定数は切れ目なければ一度で、切れていれば
//! 一つずつ渡す。整数と BOOL は切れ目なければ一度で、切れていれば一つずつ。

use sake_num::{Absent, OrAbsent as _};

use super::calls::{Call, Constants};
use super::registers::Source as Packing;
use super::{Grouping, Planner, Refusal};
use crate::constants::{self, Constant, SAMPLER_SET, Set};
use crate::effect::expression::{self, Expression};
use crate::effect::values::{Kind, Shape, convert};
use crate::effect::{Parameter, State};

/// 頂点シェーダーの 0 番のサンプラーの段 (D3DVERTEXTEXTURESAMPLER0)。
const VERTEX_SAMPLERS: u32 = 257;

/// 続くレジスタの中身。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Span {
    start: u32,
    /// レジスタの数。
    count: u32,
    words: Vec<u32>,
}

impl Span {
    const fn end(&self) -> u32 {
        self.start.saturating_add(self.count)
    }

    /// 番号の順の `spans` が切れ目なければ一つにする。
    fn joined(spans: &[Self]) -> Option<Self> {
        let (first, rest) = spans.split_first()?;
        rest.iter().try_fold(first.clone(), |mut into, next| {
            (into.end() == next.start).then(|| {
                into.count = into.count.saturating_add(next.count);
                into.words.extend_from_slice(&next.words);
                into
            })
        })
    }
}

/// 切れ目なければ一度で、切れていれば一つずつ。
fn whole_or_each(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|span| span.start);
    match Span::joined(&spans) {
        Some(found) => vec![found],
        None => spans,
    }
}

/// ValidateTechnique の定数の並び。c0 から切れ目なく並べば一度で、他は一つずつ。
fn from_first(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|span| span.start);
    match Span::joined(&spans).filter(|found| found.start == 0) {
        Some(found) => vec![found],
        None => spans,
    }
}

/// float の定数を渡す並び。
fn floats(preshader: Option<Span>, mut constants: Vec<Span>) -> Vec<Span> {
    constants.sort_by_key(|span| span.start);
    let Some(preshader) = preshader else { return whole_or_each(constants) };
    let mut all = constants.clone();
    all.push(preshader.clone());
    all.sort_by_key(|span| span.start);
    if let Some(found) = Span::joined(&all) {
        return vec![found];
    }
    let mut found = vec![preshader];
    found.extend(whole_or_each(constants));
    found
}

/// 一つのシェーダーの定数の表と前処理。
struct Bound {
    vertex: bool,
    handle: u32,
    constants: Option<constants::Table>,
    names: Vec<u8>,
    preshader: Option<Expression>,
}

/// シェーダーの表の定数と、同じ名前の効果の引数。
struct Matched<'a> {
    at: usize,
    constant: &'a Constant,
    parameter: u32,
}

impl Planner<'_> {
    fn bound(&self, shader: u32) -> Result<Bound, Refusal> {
        let number = sake_num::host_len(shader);
        let compiled = self.table.shaders.get(number).ok_or(Refusal::Broken)?;
        let handle = *self.created.get(number).ok_or(Refusal::Broken)?;
        let found = expression::parse(&compiled.code).map_err(super::value::refused)?;
        let preshader = expression::preshader(&compiled.code).map_err(super::value::refused)?;
        Ok(Bound { vertex: compiled.vertex, handle, constants: found.inputs, names: found.names, preshader })
    }

    fn matched<'a>(&self, bound: &'a Bound) -> Result<Vec<Matched<'a>>, Refusal> {
        let Some(table) = &bound.constants else { return Ok(Vec::new()) };
        let mut found = Vec::new();
        for &at in &table.top {
            let constant = table.constants.get(at).ok_or(Refusal::Broken)?;
            let name = constants::name(&bound.names, constant.name).ok_or(Refusal::Broken)?;
            let parameter = self.table.by_name(None, name).ok_or(Refusal::Broken)?;
            found.push(Matched { at, constant, parameter });
        }
        found.sort_by_key(|one| one.constant.index);
        Ok(found)
    }

    fn parameter(&self, index: u32) -> Result<&Parameter, Refusal> {
        self.table.parameters.get(sake_num::host_len(index)).ok_or(Refusal::Broken)
    }

    /// 定数 `one` のレジスタの中身。
    fn span(&self, bound: &Bound, one: &Matched<'_>, set: Set) -> Result<Span, Refusal> {
        let Constant { index, registers, .. } = *one.constant;
        let words = match set {
            Set::Float => {
                let table = bound.constants.as_ref().ok_or(Refusal::Broken)?;
                let packing = Packing { table: self.table, values: self.values, constants: table };
                let mut found = Vec::new();
                packing.fill(one.at, one.parameter, &bound.names, &mut found).ok_or(Refusal::Unmeasured)?;
                found.into_iter().flat_map(|register| register.words).collect()
            }
            // 整数の定数は、値一つごとに (値, 0, 1, 0)。
            Set::Int => self.scalars(self.parameter(one.parameter)?, Kind::Int)?.into_iter().flat_map(|value| [value, 0, 1, 0]).collect(),
            Set::Bool => self.scalars(self.parameter(one.parameter)?, Kind::Bool)?,
        };
        Ok(Span { start: index, count: registers, words })
    }

    /// 種類 `set` の定数の中身。`only` があれば、その引数の定数だけ。
    fn spans(&self, bound: &Bound, matched: &[Matched<'_>], set: Set, only: Option<u32>) -> Result<Vec<Span>, Refusal> {
        let mut found = Vec::new();
        for one in matched {
            if Set::of(one.constant.set) == Some(set) && only.is_none_or(|wanted| wanted == one.parameter) {
                found.push(self.span(bound, one, set)?);
            }
        }
        Ok(found)
    }

    /// 整数と BOOL の定数の、値一つずつを型 `to` にした語。ベクトルと行列は、実機の BOOL が値の外の初期化していない語を
    /// 渡すので扱わない。
    fn scalars(&self, parameter: &Parameter, to: Kind) -> Result<Vec<u32>, Refusal> {
        let shape = Shape::of(parameter);
        if shape.rows > 1 || shape.columns > 1 {
            return Err(Refusal::Unmeasured);
        }
        let from = shape.kind.ok_or(Refusal::Unmeasured)?;
        Ok(self.held(parameter)?.iter().map(|&word| convert(word, from, to)).collect())
    }

    /// 前処理の出力の並び。
    fn prepared(&self, bound: &Bound) -> Result<Option<Span>, Refusal> {
        let Some(found) = &bound.preshader else { return Ok(None) };
        let outputs = self.outputs(found)?;
        let registers = outputs.keys().map(|at| at / 4);
        let (Some(first), Some(last)) = (registers.clone().min(), registers.max()) else { return Ok(None) };
        let count = last.checked_sub(first).and_then(|span| span.checked_add(1)).ok_or(Refusal::Broken)?;
        let start = first.checked_mul(4).ok_or(Refusal::Broken)?;
        let end = count.checked_mul(4).and_then(|words| start.checked_add(words)).ok_or(Refusal::Broken)?;
        let words = (start..end).map(|at| outputs.get(&at).map(|value| sake_raster::single::narrow(*value).to_bits()).absent(Absent::Omitted, 0)).collect();
        Ok(Some(Span { start: first, count, words }))
    }

    /// サンプラーの定数の、段ごとの状態 (レジスタの順)。
    fn samplers(&self, bound: &Bound) -> Result<Vec<State>, Refusal> {
        let mut found = Vec::new();
        for one in self.matched(bound)?.iter().filter(|one| one.constant.set == SAMPLER_SET) {
            let held = self.parameter(one.parameter)?;
            let base = if bound.vertex { VERTEX_SAMPLERS } else { 0 };
            // ValidateTechnique は、サンプラーの配列の初めの要素だけを置く。
            let placed = match self.grouping {
                Grouping::Passing => one.constant.registers,
                Grouping::Validating => one.constant.registers.min(1),
            };
            for number in 0..placed {
                let element = if held.children.is_empty() { one.parameter } else { *held.children.get(sake_num::host_len(number)).ok_or(Refusal::Broken)? };
                let stage = one.constant.index.checked_add(number).and_then(|at| at.checked_add(base)).ok_or(Refusal::Broken)?;
                self.sampler_states(element, stage, &mut found)?;
            }
        }
        Ok(found)
    }

    fn sent(bound: &Bound, set: Set, spans: Vec<Span>, calls: &mut Vec<Call>) {
        for Span { start, words, .. } in spans {
            let values = match set {
                Set::Float => Constants::Float(words),
                Set::Int => Constants::Int(words),
                Set::Bool => Constants::Bool(words),
            };
            calls.push(Call::Constant { vertex: bound.vertex, start, values });
        }
    }

    /// パスでシェーダー `shader` を置くときの呼び出し。
    ///
    /// @test(effect::apply::shader::tests::floats_join_when_nothing_separates_them)
    pub(super) fn shader_calls(&self, shader: u32) -> Result<Vec<Call>, Refusal> {
        let bound = self.bound(shader)?;
        let mut calls = vec![if bound.vertex { Call::VertexShader(bound.handle) } else { Call::PixelShader(bound.handle) }];
        let matched = self.matched(&bound)?;
        for set in [Set::Float, Set::Int, Set::Bool] {
            let spans = self.spans(&bound, &matched, set, None)?;
            let prepared = if set == Set::Float { self.prepared(&bound)? } else { None };
            let spans = match self.grouping {
                Grouping::Passing if set == Set::Float => floats(prepared, spans),
                Grouping::Passing => whole_or_each(spans),
                Grouping::Validating => prepared.into_iter().chain(from_first(spans)).collect(),
            };
            Self::sent(&bound, set, spans, &mut calls);
        }
        for state in self.samplers(&bound)? {
            calls.push(self.sampler_call(&state)?);
        }
        Ok(calls)
    }

    /// 引数 `written` を書いた後の CommitChanges で、シェーダー `shader` に送り直す呼び出し。
    ///
    /// @test(effect::apply::shader::tests::floats_join_when_nothing_separates_them)
    pub(super) fn shader_commit(&self, shader: u32, written: u32) -> Result<Vec<Call>, Refusal> {
        let bound = self.bound(shader)?;
        let mut calls = Vec::new();
        let matched = self.matched(&bound)?;
        for set in [Set::Float, Set::Int, Set::Bool] {
            if set == Set::Float
                && bound.preshader.as_ref().map(|found| self.reads(found, written)).transpose()?.absent(Absent::NotFound, false)
            {
                Self::sent(&bound, set, self.prepared(&bound)?.into_iter().collect(), &mut calls);
            }
            let spans = self.spans(&bound, &matched, set, Some(written))?;
            Self::sent(&bound, set, spans, &mut calls);
        }
        for state in self.samplers(&bound)? {
            if self.uses(&state, written)? {
                calls.push(self.sampler_call(&state)?);
            }
        }
        Ok(calls)
    }
}

#[cfg(test)]
mod tests;
