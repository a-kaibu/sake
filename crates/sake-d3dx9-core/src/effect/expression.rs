//! 効果の式と、シェーダーの前処理の FXLC の読み方と計算 (guest/d3dxfxpass.golden)。
//!
//! 中身は版の語と、CTAB (入力の定数の表)、CLIT (定数の倍精度)、FXLC (命令) の注釈。命令の被演算子は表の番号と、
//! 語の位置で数える。実機の結果に出た命令だけを計算し、ほかは拒む。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::constants;
use crate::shader;

#[cfg(test)]
mod tests;

/// 定数の表 1、入力の表 2、出力の表 4、作業の表 7。
const LITERALS: u32 = 1;
/// 入力の表。
const INPUTS: u32 = 2;
/// 出力の表。
const OUTPUTS: u32 = 4;
/// 作業の表。
const TEMPORARIES: u32 = 7;
/// 注釈の命令。
const COMMENT: u32 = 0xFFFE;
/// 一つの表の語の数の上限 (float4 の定数 256 本)。
const WORDS: u32 = 4 * 256;

/// 読めないか、測っていない式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 途中で切れているか、場所が外を指す。
    Broken,
    /// 測っていない命令か被演算子。
    Unmeasured,
}

/// 命令の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Move,
    Add,
    Multiply,
    Fraction,
    Sine,
    /// 左が右より小さければ 1、そうでなければ 0。
    Less,
}

impl Operation {
    const fn of(code: u32, inputs: u32) -> Option<Self> {
        Some(match (code, inputs) {
            (0x100, 1) => Self::Move,
            (0x104, 1) => Self::Fraction,
            (0x108, 1) => Self::Sine,
            (0x202, 2) => Self::Less,
            (0x204, 2) => Self::Add,
            (0x205, 2) => Self::Multiply,
            _ => return None,
        })
    }
}

/// 表の中の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Operand {
    table: u32,
    at: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Instruction {
    operation: Operation,
    /// 語の数。
    width: u32,
    /// 初めの入力が一つの値か。
    scalar: bool,
    sources: Vec<Operand>,
    target: Operand,
}

/// 読んだ式。
#[derive(Clone, Debug, PartialEq)]
pub struct Expression {
    /// 入力の定数の表。
    pub inputs: Option<constants::Table>,
    /// 表の名前を指す、CTAB の本体。
    pub names: Vec<u8>,
    literals: Vec<f64>,
    code: Vec<Instruction>,
}

/// `words` の FXLC の命令。
fn instructions(words: &[u32]) -> Result<Vec<Instruction>, Refusal> {
    let mut rest = words.iter().copied();
    let mut word = move || rest.next().ok_or(Refusal::Broken);
    let count = word()?;
    let mut code = Vec::new();
    for _ in 0..count {
        let (token, inputs) = (word()?, word()?);
        let operation = Operation::of((token >> 20) & 0x7ff, inputs).ok_or(Refusal::Unmeasured)?;
        let mut operands = Vec::new();
        for _ in 0..=inputs {
            // 添字で選ぶ被演算子は測っていない。
            if word()? != 0 {
                return Err(Refusal::Unmeasured);
            }
            operands.push(Operand { table: word()?, at: word()? });
        }
        let target = operands.pop().ok_or(Refusal::Broken)?;
        code.push(Instruction { operation, width: token & 0xffff, scalar: token & 0x8000_0000 != 0, sources: operands, target });
    }
    Ok(code)
}

/// `words` の CLIT の倍精度。
fn literals(words: &[u32]) -> Result<Vec<f64>, Refusal> {
    let (count, rest) = words.split_first().ok_or(Refusal::Broken)?;
    let pairs = rest.as_chunks::<2>().0.iter().take(sake_num::host_len(*count)).map(|&[low, high]| f64::from_bits(u64::from(low) | (u64::from(high) << 32)));
    let found: Vec<f64> = pairs.collect();
    (sake_num::len32(found.len()) == Some(*count)).then_some(found).ok_or(Refusal::Broken)
}

/// 式の中身 `blob` を読む。
///
/// # Errors
///
/// 切れているか、測っていない命令。
///
/// @test(effect::expression::tests::any_bytes_are_read_or_refused)
pub fn parse(blob: &[u8]) -> Result<Expression, Refusal> {
    let words: Vec<u32> = blob.as_chunks::<4>().0.iter().map(|four| u32::from_le_bytes(*four)).collect();
    let mut found = Expression { inputs: None, names: Vec::new(), literals: Vec::new(), code: Vec::new() };
    for item in shader::items(&words) {
        if item.token & 0xFFFF != COMMENT {
            continue;
        }
        let Some((&name, body)) = item.tail.split_first() else { continue };
        match &name.to_le_bytes() {
            b"CTAB" => {
                let bytes: Vec<u8> = body.iter().flat_map(|word| word.to_le_bytes()).collect();
                found.inputs = Some(constants::read(&bytes).map_err(|_| Refusal::Broken)?);
                found.names = bytes;
            }
            b"CLIT" => found.literals = literals(body)?,
            b"FXLC" => found.code = instructions(body)?,
            _ => {}
        }
    }
    Ok(found)
}

/// 前処理の注釈 (`PRES`) の目印。
const PRESHADER: u32 = u32::from_le_bytes(*b"PRES");

/// シェーダーのコード `code` の前処理。無ければ `None`。
///
/// # Errors
///
/// 切れているか、測っていない命令。
///
/// @test(effect::expression::tests::any_bytes_are_read_or_refused)
pub fn preshader(code: &[u8]) -> Result<Option<Expression>, Refusal> {
    let words: Vec<u32> = code.as_chunks::<4>().0.iter().map(|four| u32::from_le_bytes(*four)).collect();
    for item in shader::items(&words) {
        if item.token & 0xFFFF != COMMENT {
            continue;
        }
        let Some((&PRESHADER, body)) = item.tail.split_first() else { continue };
        let bytes: Vec<u8> = body.iter().flat_map(|word| word.to_le_bytes()).collect();
        return parse(&bytes).map(Some);
    }
    Ok(None)
}

impl Expression {
    /// 入力の表の語 `inputs` で計算し、出力の表の (語の位置, 値) を返す。
    ///
    /// # Errors
    ///
    /// 被演算子が表の外か、測っていない表。
    ///
    /// @test(effect::expression::tests::the_measured_state_expressions_compute)
    pub fn evaluate(&self, inputs: &BTreeMap<u32, f64>) -> Result<BTreeMap<u32, f64>, Refusal> {
        let mut temporaries = BTreeMap::new();
        let mut outputs = BTreeMap::new();
        for one in &self.code {
            let mut results = Vec::new();
            for lane in 0..one.width.min(WORDS) {
                let mut values = Vec::new();
                for (number, source) in (0_u32..).zip(&one.sources) {
                    let lane = if one.scalar && number == 0 && one.sources.len() > 1 { 0 } else { lane };
                    let at = source.at.checked_add(lane).ok_or(Refusal::Broken)?;
                    let value = match source.table {
                        LITERALS => self.literals.get(sake_num::host_len(at)).copied().ok_or(Refusal::Broken)?,
                        // 表の定数が使わない語は 0。
                        INPUTS => inputs.get(&at).copied().absent(Absent::Omitted, 0.0),
                        OUTPUTS => outputs.get(&at).copied().absent(Absent::Omitted, 0.0),
                        TEMPORARIES => temporaries.get(&at).copied().absent(Absent::Omitted, 0.0),
                        _ => return Err(Refusal::Unmeasured),
                    };
                    values.push(value);
                }
                let result = match (one.operation, values.as_slice()) {
                    (Operation::Move, [value]) => *value,
                    (Operation::Add, [left, right]) => left + right,
                    (Operation::Multiply, [left, right]) => left * right,
                    (Operation::Fraction, [value]) => value - libm::floor(*value),
                    (Operation::Sine, [value]) => libm::sin(*value),
                    (Operation::Less, [left, right]) => f64::from(u8::from(left < right)),
                    _ => return Err(Refusal::Broken),
                };
                results.push(result);
            }
            for (lane, result) in (0_u32..).zip(results) {
                let at = one.target.at.checked_add(lane).filter(|at| *at < WORDS).ok_or(Refusal::Broken)?;
                match one.target.table {
                    OUTPUTS => outputs.insert(at, result),
                    TEMPORARIES => temporaries.insert(at, result),
                    _ => return Err(Refusal::Unmeasured),
                };
            }
        }
        Ok(outputs)
    }
}
