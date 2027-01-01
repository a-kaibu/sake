//! compact unwind の符号の一つ分を戻る。

use crate::{RBP, RBX, RSP, Registers};

/// 符号の種類。
const MODE: u32 = 0x0F00_0000;
const FRAME: u32 = 0x0100_0000;
const IMMEDIATE: u32 = 0x0200_0000;
const INDIRECT: u32 = 0x0300_0000;

/// 保存したレジスタの番号 (1 = rbx, 2..5 = r12..r15, 6 = rbp) の DWARF の番号。
const fn dwarf(register: u32) -> Option<usize> {
    match register {
        1 => Some(RBX),
        2 => Some(12),
        3 => Some(13),
        4 => Some(14),
        5 => Some(15),
        6 => Some(RBP),
        _ => None,
    }
}

/// 保存したレジスタの数と、その並びの番号。
#[derive(Clone, Copy, Debug)]
pub struct Order {
    /// 保存したレジスタの数。
    pub count: u32,
    /// 順列の番号。
    pub encoded: u32,
}

/// `count` 個の保存したレジスタの並びを、順列の番号 `encoded` から求める (各要素は 1..=6)。
///
/// # 契約
/// - 拒む: 数が 6 を超えるか、番号が並びの数以上なら `None`
/// - 後: 異なるレジスタの並びで、番号が違えば並びも違う @test(permutations_are_orderings)
#[must_use]
pub fn permutation(Order { count, encoded }: Order) -> Option<Vec<u32>> {
    // (i 番目は残りの 6 - i 個から選ぶ。後ろの選び方の数が、i 番目の桁の重み)
    let choices = |at: u32| 6u32.checked_sub(at);
    let mut weights = Vec::new();
    let mut weight: u32 = 1;
    // (6 個のときの最後の一つは残りの一つ)
    for at in (0..count).rev() {
        weights.push(weight);
        if at > 0 {
            weight = weight.checked_mul(choices(at)?)?;
        }
    }
    weights.reverse();
    let mut left = encoded;
    let mut unused = vec![1, 2, 3, 4, 5, 6];
    let mut chosen = Vec::new();
    for weight in weights {
        let digit = usize::try_from(left.checked_div(weight)?).ok()?;
        left = left.checked_rem(weight)?;
        if digit >= unused.len() {
            return None;
        }
        chosen.push(unused.remove(digit));
    }
    Some(chosen)
}

/// 関数の符号と始まりの番地。
#[derive(Clone, Copy, Debug)]
pub struct Function {
    /// 巻き戻しの符号。
    pub encoding: u32,
    /// 始まりの番地。
    pub start: u64,
}

/// `function` の中に居るフレーム `registers` の、呼んだ側のレジスタ。`read` はゲストの番地の 8 バイトを読む。
/// DWARF の符号と、符号の無い関数は `None`。
///
/// # 契約
/// - 拒む: 読めない番地と、形に合わない符号なら `None`
/// - 後: 保存したレジスタ・rsp・命令の番地が呼んだ側のもの、他は変わらない @test(frames_are_unwound_as_they_were_built)
pub fn stepped<R: FnMut(u64) -> Option<u64>>(function: Function, registers: &Registers, mut read: R) -> Option<Registers> {
    let encoding = function.encoding;
    let mut caller = *registers;
    match encoding & MODE {
        FRAME => {
            let frame = registers.get(RBP);
            let saved = frame.wrapping_sub(u64::from((encoding >> 16) & 0xFF).wrapping_mul(8));
            for slot in 0..5u32 {
                let register = (encoding >> slot.saturating_mul(3)) & 7;
                if register != 0 {
                    caller.set(dwarf(register)?, read(saved.wrapping_add(u64::from(slot).wrapping_mul(8)))?);
                }
            }
            caller.set(RBP, read(frame)?);
            caller.set(RSP, frame.wrapping_add(16));
            caller.ip = read(frame.wrapping_add(8))?;
        }
        IMMEDIATE | INDIRECT => {
            let field = (encoding >> 16) & 0xFF;
            let bytes = if encoding & MODE == IMMEDIATE {
                u64::from(field).wrapping_mul(8)
            } else {
                // (大きな枠は、プロローグの `sub rsp, imm32` の即値を読む)
                let immediate = read(function.start.wrapping_add(u64::from(field)))? & 0xFFFF_FFFF;
                immediate.wrapping_add(u64::from((encoding >> 13) & 7).wrapping_mul(8))
            };
            let count = (encoding >> 10) & 7;
            let order = permutation(Order { count, encoded: encoding & 0x3FF })?;
            let top = registers.get(RSP).wrapping_add(bytes);
            let mut at = top.wrapping_sub(8).wrapping_sub(u64::from(count).wrapping_mul(8));
            for register in order {
                caller.set(dwarf(register)?, read(at)?);
                at = at.wrapping_add(8);
            }
            caller.ip = read(top.wrapping_sub(8))?;
            caller.set(RSP, top);
        }
        _ => return None,
    }
    Some(caller)
}

#[cfg(test)]
mod tests;
