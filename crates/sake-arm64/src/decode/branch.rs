//! 分岐・例外の解読 (システムの命令は [`super::system`])。

use super::{Refusal, cond, reg, size, system};
use crate::bits::{field, flag, signed_field};
use crate::inst::{Branch, Inst, JumpKind};

/// 分岐・例外・システムの命令。
///
/// # 契約
/// - 拒む: この CPU に無いか、EL0 で使えない命令なら `Undefined`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Result<Inst, Refusal>)]
pub(super) const fn decode(word: u32) -> Result<Inst, Refusal> {
    let branch = match field(word, 24, 8) {
        0x14..=0x17 | 0x94..=0x97 => Branch::Always { link: flag(word, 31), offset: words(word, 0, 26) },
        0x34 | 0x35 | 0xB4 | 0xB5 => Branch::Compare {
            nonzero: flag(word, 24),
            size: size(word),
            rt: reg(word, 0),
            offset: words(word, 5, 19),
        },
        0x36 | 0x37 | 0xB6 | 0xB7 => Branch::Test {
            nonzero: flag(word, 24),
            rt: reg(word, 0),
            bit: field(word, 31, 1).wrapping_mul(32) | field(word, 19, 5),
            offset: words(word, 5, 14),
        },
        0x54 if !flag(word, 4) => Branch::If { cond: cond(field(word, 0, 4)), offset: words(word, 5, 19) },
        0xD4 => return exception(word),
        0xD5 => return system::decode(word),
        0xD6 => match register(word) {
            Some(branch) => branch,
            None => return Err(Refusal::Undefined),
        },
        _ => return Err(Refusal::Undefined),
    };
    Ok(Inst::Branch(branch))
}

/// ビット `low` から `count` ビットの、命令の数で書いた距離をバイトで返す。
///
/// # 契約
/// - 前: `count` は 1 から 64 @flux
/// - 後: 欄の符号つきの値の 4 倍 (2 の補数)
///
/// 篩型で絞らない: 距離は 2 の補数のビットの並びで、どの値もありうる
#[flux_rs::spec(fn(word: u32, low: u32, count: u32{1 <= count && count <= 64}) -> u64)]
const fn words(word: u32, low: u32, count: u32) -> u64 {
    signed_field(word, low, count).wrapping_shl(2)
}

/// SVC と BRK。HLT・HVC・SMC・DCPS は EL0 では未定義である。
///
/// # 契約
/// - 拒む: SVC でも BRK でもなければ `Undefined`
/// - 後: 番号つきの命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Result<Inst, Refusal>)]
const fn exception(word: u32) -> Result<Inst, Refusal> {
    let [low, high, _, _] = field(word, 5, 16).to_le_bytes();
    let number = u16::from_le_bytes([low, high]);
    match (field(word, 21, 3), field(word, 0, 5)) {
        (0, 1) => Ok(Inst::SupervisorCall(number)),
        (1, 0) => Ok(Inst::Breakpoint(number)),
        _ => Err(Refusal::Undefined),
    }
}

/// BR・BLR・RET。ERET と DRPS は EL0 では未定義である。
///
/// # 契約
/// - 拒む: 三つのどれでもなければ `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Branch>)]
const fn register(word: u32) -> Option<Branch> {
    if field(word, 10, 11) != 0b111_1100_0000 || field(word, 0, 5) != 0 {
        return None;
    }
    let kind = match field(word, 21, 4) {
        0 => JumpKind::Jump,
        1 => JumpKind::Call,
        2 => JumpKind::Return,
        _ => return None,
    };
    Some(Branch::Register { kind, rn: reg(word, 5) })
}
