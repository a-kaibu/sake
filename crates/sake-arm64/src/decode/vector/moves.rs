//! 要素を動かす命令と、即値を置く命令の解読。

use super::{Fields, immediate, reg};
use crate::bits::{field, flag, wide, wide128};
use crate::fp::Precision;
use crate::inst::{Arrange, Inst, Lane, Permute, Shape};
use crate::simd::splat;
use crate::state::Size;

/// 要素の並べ替え (ZIP・UZP・TRN)。
pub(super) const fn permute(word: u32, fields: Fields) -> Option<Arrange> {
    let later = flag(word, 14);
    let op = match field(word, 12, 2) {
        1 => Permute::Unzip { odd: later },
        2 => Permute::Transpose { odd: later },
        3 => Permute::Zip { high: later },
        _ => return None,
    };
    match fields.shape(fields.lane) {
        Some(shape) => Some(Arrange::Permute { op, shape, rd: fields.rd, rn: fields.rn, rm: fields.rm }),
        None => None,
    }
}

/// つないだバイトの並びからの取り出し (EXT)。
pub(super) const fn extract(word: u32, fields: Fields) -> Option<Arrange> {
    let from = field(word, 11, 4);
    if !fields.full && from >= 8 {
        return None;
    }
    let shape = Shape { lane: Lane::B, count: if fields.full { 16 } else { 8 } };
    Some(Arrange::Extract { from, shape, rd: fields.rd, rn: fields.rn, rm: fields.rm })
}

/// 一つの要素の写し (DUP・INS・SMOV・UMOV)。
pub(super) const fn copy(word: u32, fields: Fields) -> Option<Arrange> {
    let (place, op) = (field(word, 16, 5), field(word, 11, 4));
    // 一番下の 1 のビットが幅を、その上が番号を表す。
    let lane = match place.trailing_zeros() {
        0 => Lane::B,
        1 => Lane::H,
        2 => Lane::S,
        3 => Lane::D,
        _ => return None,
    };
    let (rd, rn) = (fields.rd, fields.rn);
    let index = place.wrapping_shr(place.trailing_zeros().wrapping_add(1));
    if fields.second {
        if fields.scalar || !fields.full {
            return None;
        }
        return Some(Arrange::InsertLane { lane, index, rd, rn, from: op.wrapping_shr(place.trailing_zeros()) });
    }
    if fields.scalar && op != 0 {
        return None;
    }
    let gpr = reg(word, 5);
    match (op, fields.shape(lane), fields.full, lane) {
        (0, Some(shape), _, _) => Some(Arrange::Duplicate { shape, rd, rn, index }),
        (1, Some(shape), _, _) => Some(Arrange::FromGpr { shape, rd, rn: gpr }),
        (3, _, true, _) => Some(Arrange::InsertGpr { lane, index, rd, rn: gpr }),
        (5, _, full, Lane::B | Lane::H) => Some(Arrange::ToGpr { sign: Some(Size::from_sf(full)), lane, index, rd: reg(word, 0), rn }),
        (5, _, true, Lane::S) => Some(Arrange::ToGpr { sign: Some(Size::X), lane, index, rd: reg(word, 0), rn }),
        (7, _, false, Lane::B | Lane::H | Lane::S) | (7, _, true, Lane::D) => {
            Some(Arrange::ToGpr { sign: None, lane, index, rd: reg(word, 0), rn })
        }
        _ => None,
    }
}

/// 広げた即値の命令 (MOVI・MVNI・FMOV・ORR・BIC)。
pub(super) const fn modified(word: u32, fields: Fields) -> Option<Inst> {
    if flag(word, 11) {
        return None;
    }
    let (mode, narrow) = (field(word, 12, 4), field(word, 16, 3).wrapping_shl(5) | field(word, 5, 5));
    let bits = wide(narrow);
    let shift = field(word, 13, 2).wrapping_mul(8);
    let shape = Shape { lane: Lane::D, count: if fields.full { 2 } else { 1 } };
    let (lane, element) = match mode {
        0..=7 => (Lane::S, bits.wrapping_shl(shift)),
        8..=11 => (Lane::H, bits.wrapping_shl(shift % 16)),
        12 => (Lane::S, bits.wrapping_shl(8) | 0xFF),
        13 => (Lane::S, bits.wrapping_shl(16) | 0xFFFF),
        14 if fields.second => (Lane::D, spread(narrow)),
        14 => (Lane::B, bits),
        _ if !fields.second => (Lane::S, immediate(Precision::Single, narrow)),
        _ if fields.full => (Lane::D, immediate(Precision::Double, narrow)),
        _ => return None,
    };
    let whole = splat(lane, element);
    let rd = fields.rd;
    if mode < 12 && mode % 2 == 1 {
        return Some(Inst::Arrange(Arrange::LogicImmediate { clear: fields.second, value: whole, shape, rd }));
    }
    let whole = if fields.second && mode < 14 { !whole } else { whole };
    let value = if fields.full { whole } else { whole & wide128(u64::MAX) };
    Some(Inst::Arrange(Arrange::Immediate { value, rd }))
}

/// 8 ビットの一つずつを、8 ビットの 0 か全て 1 に広げる。
const fn spread(bits: u32) -> u64 {
    let (mut value, mut at) = (0, 0);
    while at < 8 {
        if flag(bits, at) {
            value |= 0xFF_u64.wrapping_shl(at.wrapping_mul(8));
        }
        at = at.wrapping_add(1);
    }
    value
}
