//! シェーダーのコード (語の列) を読む D3DX 9 の関数の答え (guest/d3dxshader.golden)。
//!
//! コードは版の語から始まり、終わりの語までが一つ。2.0 からの命令は後ろの語の数を持ち、1.x の命令は最上位のビットの立つ語が引数
//! (定数を置く `def` だけは後ろが値の四語を含む五語)。注釈は下の半分が 0xFFFE の語で、上の半分が後ろの語の数。

use sake_num::host_len;

/// コードの終わりの語。
const END: u32 = 0x0000_FFFF;
/// 定数を置く命令。
const DEF: u32 = 81;
/// 入力や出力のレジスターを宣言する命令。
const DCL: u32 = 31;
/// 注釈の語の下の半分。
const COMMENT: u32 = 0xFFFE;
/// 引数の語に立つビット。
const OPERAND: u32 = 0x8000_0000;
/// 画素シェーダーの版の語の上の半分。
const PIXEL: u32 = 0xFFFF;
/// 頂点シェーダーの版の語の上の半分。
const VERTEX: u32 = 0xFFFE;
/// テクスチャのシェーダー (`TX`) の版の語の上の半分。
const TEXTURE: u32 = 0x5458;
/// 定数の表の注釈の目印。
pub const CONSTANT_TABLE: u32 = u32::from_le_bytes(*b"CTAB");

/// 版の語の上の半分。
const fn family(version: u32) -> u32 {
    version >> 16
}

/// 版の語の大きい番号。
const fn major(version: u32) -> u32 {
    (version >> 8) & 0xFF
}

/// シェーダーの版と命令の先頭の語。
#[derive(Clone, Copy, Debug)]
pub struct Instruction {
    /// 版。
    pub version: u32,
    /// 命令の語。
    pub token: u32,
}

/// 版の語 `version` のコードで、語 `token` の命令の後ろに決まって続く語の数。1.x の引数の語の数は前もって決まらないので `None`。
///
/// # 契約
/// - 後: 注釈は上の半分の 15 ビット、2.0 からの命令は 24 ビット目からの 4 ビット、1.x の `def` は 5、1.x の他の命令は `None` @test(every_instruction_is_walked) @kani(d3dx_shader_lengths)
#[must_use]
pub const fn tail(Instruction { version, token }: Instruction) -> Option<u32> {
    if token & 0xFFFF == COMMENT {
        Some((token >> 16) & 0x7FFF)
    } else if major(version) >= 2 {
        Some((token >> 24) & 0xF)
    } else if token & 0xFFFF == DEF {
        Some(5)
    } else {
        None
    }
}

/// 版の語から終わりの語までを `read` (語の番号から語) で集める。
///
/// # 契約
/// - 拒む: `read` の拒むときは、その拒み
/// - 後: 版の語で始まり、命令の並びの終わりの語で終わる列。語の番号が 32 ビットを越えるコードはそこまで @test(every_instruction_is_walked)
pub fn gather<E>(mut read: impl FnMut(u32) -> Result<u32, E>) -> Result<Vec<u32>, E> {
    let version = read(0)?;
    let mut words = vec![version];
    let mut at = 1u32;
    loop {
        let token = read(at)?;
        words.push(token);
        let Some(mut next) = at.checked_add(1) else { return Ok(words) };
        if token == END {
            return Ok(words);
        }
        match tail(Instruction { version, token }) {
            Some(length) => {
                for _ in 0..length {
                    words.push(read(next)?);
                    let Some(after) = next.checked_add(1) else { return Ok(words) };
                    next = after;
                }
            }
            None => loop {
                let operand = read(next)?;
                if operand & OPERAND == 0 {
                    break;
                }
                words.push(operand);
                let Some(after) = next.checked_add(1) else { return Ok(words) };
                next = after;
            },
        }
        at = next;
    }
}

/// 命令か注釈の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item<'a> {
    /// 初めの語の、コードの中の番号。
    pub at: usize,
    /// 初めの語。
    pub token: u32,
    /// 後ろの語。
    pub tail: &'a [u32],
}

/// [`gather`] の集めた列 `code` の、命令と注釈を並びの順に。
///
/// # 契約
/// - 後: 版の語と終わりの語の間を、隙間なく分けたもの @test(every_instruction_is_walked)
#[must_use]
pub fn items(code: &[u32]) -> Vec<Item<'_>> {
    let mut found = Vec::new();
    let Some((version, mut rest)) = code.split_first() else { return found };
    let mut at = 1usize;
    while let Some((token, after)) = rest.split_first() {
        if *token == END {
            break;
        }
        let length = match tail(Instruction { version: *version, token: *token }) {
            Some(length) => host_len(length),
            None => after.iter().take_while(|word| **word & OPERAND != 0).count(),
        };
        let Some((operands, next)) = after.split_at_checked(length) else { break };
        found.push(Item { at, token: *token, tail: operands });
        at = at.saturating_add(length).saturating_add(1);
        rest = next;
    }
    found
}

/// コードの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 版の語がシェーダーでない (D3DXERR_INVALIDDATA)。
    NotShader,
    /// 測っていないコード。
    Unmeasured,
}

/// `D3DXFindShaderComment` の探す目印 `four` の注釈の、本体の始まりのバイトの位置とバイト数。
///
/// # 契約
/// - 拒む: 版が頂点・画素・テクスチャのシェーダーでなければ [`Refusal::NotShader`]
/// - 後: 目印の後ろに一語より多く持つ初めの注釈の、目印の次の語の位置と長さ。無ければ `None` @test(comments_with_a_body_are_found) @test(sake::guests d3dxshader::the_default_host_matches_windows)
pub fn comment(code: &[u32], four: u32) -> Result<Option<(u32, u32)>, Refusal> {
    let version = code.first().copied().ok_or(Refusal::NotShader)?;
    if !matches!(family(version), VERTEX | PIXEL | TEXTURE) {
        return Err(Refusal::NotShader);
    }
    let found = items(code).into_iter().find_map(|item| {
        let (first, body) = item.tail.split_first()?;
        (item.token & 0xFFFF == COMMENT && *first == four && !body.is_empty()).then_some((item.at, body.len()))
    });
    Ok(found.and_then(|(at, words)| {
        let offset = u32::try_from(at.checked_add(2)?.checked_mul(4)?).ok()?;
        let size = u32::try_from(words.checked_mul(4)?).ok()?;
        Some((offset, size))
    }))
}

#[cfg(test)]
mod tests;

mod semantics;

pub use semantics::{Side, sampler_names, samplers, semantics};
