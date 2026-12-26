//! 頂点の宣言 (D3DVSD) と、シェーダーのコード (vs_1_x・ps_1_x) の語を読む。状態を持たない。
//!
//! 実機 (guest/d3d8state.golden) が拒む物: 版の違うコード、oPos を書かない頂点シェーダー、宣言に無い入力を読む頂点シェーダー、流れを
//! 選ぶ前か定数を置いた後の入力、空の宣言。

use crate::d3d8::cases::D3d8Case;
use sake_d3d9_core::common::shader::input::Format;
use sake_d3d9_core::common::shader::vs::Program;
use sake_d3d9_core::common::shader;
use std::collections::BTreeMap;

/// 宣言の終わり (D3DVSD_END)。
pub(super) const DECLARATION_END: u32 = 0xFFFF_FFFF;
/// コードの終わり (D3DSIO_END)。
pub(super) const CODE_END: u32 = 0x0000_FFFF;
/// 定数を置く命令 (D3DSIO_DEF)。後ろの浮動小数点の四語は引数の印を持たない。
const DEF: u32 = 81;
/// 注釈 (D3DSIO_COMMENT)。
const COMMENT: u32 = 0xFFFE;
/// 命令の引数の印。
const OPERAND: u32 = 0x8000_0000;
/// 入力のレジスターの数。
const INPUTS: u32 = 16;
/// 頂点シェーダーの定数の数。
pub(super) const VERTEX_CONSTANTS: u32 = 96;

/// 読めないか拒む理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fault {
    /// 実機が D3DERR_INVALIDCALL を返す。
    Invalid,
    /// 測っていない語。
    Unmeasured(D3d8Case),
}

/// 測っていない語の理由。
const UNKNOWN: Fault = Fault::Unmeasured(D3d8Case::ShaderToken);

/// 頂点の宣言から取り出した物。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Declaration {
    /// 流れから読む入力のレジスターの集まり (番号の桁)。
    pub(super) inputs: u32,
    /// 頂点シェーダーを据えるときに置く定数。
    pub(super) constants: Vec<(u32, [u32; 4])>,
    /// 流れから読む入力の場所。
    pub(super) elements: Vec<Element>,
}

/// 流れから一つの入力のレジスターを読む場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Element {
    /// 流れの番号。
    pub(super) stream: u32,
    /// 入力のレジスター。
    pub(super) register: u32,
    /// 値の形。
    pub(super) format: Format,
    /// 頂点の先頭からのバイト数。
    pub(super) offset: u32,
}

/// 宣言の語 `token` の後ろに続く、値だけの語の数。
///
/// # 契約
/// - 後: 定数の語なら定数の数の 4 倍、他は 0 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_token_lengths)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
pub(super) const fn declaration_tail(token: u32) -> u32 {
    if token >> 29 == 4 { ((token >> 25) & 0xF).saturating_mul(4) } else { 0 }
}

/// コードの語 `token` の後ろに続く、命令でない語の数。
///
/// # 契約
/// - 後: 注釈ならその長さ、定数を置く命令なら 5、他は 0 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_token_lengths)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
pub(super) const fn code_tail(token: u32) -> u32 {
    match (token & OPERAND, token & 0xFFFF) {
        (0, COMMENT) => (token >> 16) & 0x7FFF,
        (0, DEF) => 5,
        _ => 0,
    }
}

/// 頂点の宣言を読む。
///
/// # 契約
/// - 前: 語は終わりの語で終わる @caller
/// - 拒む: 実機が拒む宣言なら [`Fault::Invalid`]、測っていない語なら [`Fault::Unmeasured`]
/// - 後: 入力のレジスターの集まりと、置く定数 @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
pub(super) fn parse_declaration(words: &[u32]) -> Result<Declaration, Fault> {
    let mut declared = Declaration::default();
    let mut streaming = None;
    let mut offsets = BTreeMap::new();
    let mut rest = words;
    loop {
        let (token, after) = rest.split_first().ok_or(Fault::Invalid)?;
        rest = after;
        match (token >> 29, *token) {
            (_, DECLARATION_END) => break,
            (0, 0) => {}
            (1, token) if token & 0x1FFF_FFF0 == 0 => streaming = Some(token & 0xF),
            (2, token) if token & 0x1000_0000 == 0 => {
                let (kind, register) = ((token >> 16) & 0xF, token & 0x1F);
                let (Some(stream), Some(format), true) = (streaming, Format::of(kind), register < INPUTS) else {
                    return Err(Fault::Invalid);
                };
                declared.inputs |= 1 << register;
                let offset = offsets.entry(stream).or_insert(0_u32);
                declared.elements.push(Element { stream, register, format, offset: *offset });
                *offset = offset.saturating_add(format.size());
            }
            // D3DVSD_SKIP は続く語を飛ばす。
            (2, token) if streaming.is_some() => {
                let offset = offsets.entry(streaming.unwrap_or(0)).or_insert(0_u32);
                *offset = offset.saturating_add(((token >> 16) & 0xF).saturating_mul(4));
            }
            (4, token) => {
                let tail = usize::try_from(declaration_tail(token)).or(Err(UNKNOWN))?;
                let (values, after) = rest.split_at_checked(tail).ok_or(Fault::Invalid)?;
                rest = after;
                for (value, register) in values.as_chunks::<4>().0.iter().zip(token & 0x7F..) {
                    if register >= VERTEX_CONSTANTS {
                        return Err(UNKNOWN);
                    }
                    declared.constants.push((register, *value));
                }
                streaming = None;
            }
            (7, _) => return Err(Fault::Invalid),
            _ => return Err(UNKNOWN),
        }
    }
    if declared.inputs == 0 { Err(Fault::Invalid) } else { Ok(declared) }
}

/// 画素シェーダー (`minor` は版の下の数) の命令 `code` の引数の数。
///
/// # 契約
/// - 拒む: ps_1_x に無いか測っていない命令なら `None`
/// - 後: 書く先を含む引数の数 @test(sake::guests d3d8state::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
const fn pixel_operands(code: u32, minor: u32) -> Option<usize> {
    match (code, minor) {
        (0 | 0xFFFD, _) => Some(0),
        (65 | 87, _) | (64 | 66, 0..=3) => Some(1),
        (1 | 64 | 66, _) | (67..=74 | 77 | 82..=86, 0..=3) => Some(2),
        (2 | 3 | 5 | 8 | 9 | 89, _) | (76, 0..=3) => Some(3),
        (4 | 18 | 80 | 88, _) => Some(4),
        _ => None,
    }
}

/// 一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Instruction<'a> {
    /// 命令の番号 (D3DSIO_*)。
    code: u32,
    /// 引数の語。
    operands: &'a [u32],
}

/// コードの版の語の後ろの命令。注釈と定数を置く命令は除く。
///
/// # 契約
/// - 拒む: 終わりの語が無ければ [`Fault::Invalid`]
/// - 後: 命令と引数の語の並び @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
fn instructions(words: &[u32]) -> Result<Vec<Instruction<'_>>, Fault> {
    let mut found = Vec::new();
    let mut rest = words;
    loop {
        let (token, after) = rest.split_first().ok_or(Fault::Invalid)?;
        if *token == CODE_END {
            return Ok(found);
        }
        let tail = code_tail(*token);
        if tail > 0 {
            rest = after.get(usize::try_from(tail).or(Err(UNKNOWN))?..).ok_or(Fault::Invalid)?;
            continue;
        }
        let count = after.iter().take_while(|word| **word & OPERAND != 0).count();
        let (operands, next) = after.split_at_checked(count).ok_or(Fault::Invalid)?;
        found.push(Instruction { code: token & 0xFFFF, operands });
        rest = next;
    }
}

/// 頂点シェーダーのコードを確かめて読む。`inputs` は宣言の入力の集まり。
///
/// # 契約
/// - 拒む: 実機が拒むコードなら [`Fault::Invalid`]、測っていない命令なら [`Fault::Unmeasured`]
/// - 後: 読んだ命令の列 @test(sake::guests d3d8state::the_default_host_matches_windows) @test(sake::guests d3d8vs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
pub(super) fn parse_vertex_code(words: &[u32], inputs: u32) -> Result<Program, Fault> {
    Program::parse(words, inputs).map_err(|fault| match fault {
        shader::Fault::Invalid => Fault::Invalid,
        shader::Fault::Unmeasured => UNKNOWN,
    })
}

/// 画素シェーダーのコードを確かめる。
///
/// # 契約
/// - 拒む: 実機が拒む版なら [`Fault::Invalid`]、測っていない命令なら [`Fault::Unmeasured`]
/// - 後: ps_1_0 から ps_1_4 で、知られた命令だけを持つ @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (収まらなければ拒む)
pub(super) fn check_pixel_code(words: &[u32]) -> Result<(), Fault> {
    let (version @ 0xFFFF_0100..=0xFFFF_0104, body) = words.split_first().ok_or(Fault::Invalid)? else {
        return Err(Fault::Invalid);
    };
    for instruction in instructions(body)? {
        if pixel_operands(instruction.code, version & 0xFF) != Some(instruction.operands.len()) {
            return Err(UNKNOWN);
        }
    }
    Ok(())
}
