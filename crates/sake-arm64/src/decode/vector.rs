//! SIMD の計算の命令の解読。
//!
//! 一つの要素だけの形 (ビット 28 が 1) は、並んだ要素の形と同じ欄を持ち、使える要素の幅だけが狭い。

use super::float::{immediate, vreg};
use super::reg;
use crate::bits::{field, flag};
use crate::inst::{Arrange, Inst, Lane, Shape};
use crate::state::Vreg;

mod crypto;
mod element;
mod float;
mod integer;
mod moves;
mod shift;

use self::integer::{three_same, three_different, two_misc, across};
use self::moves::{permute, extract, copy, modified};

/// 語の中の、多くの SIMD の命令に共通の欄。
#[derive(Clone, Copy)]
struct Fields {
    /// 一つの要素だけの形か。
    scalar: bool,
    /// 128 ビット全体を使うか (狭い側の上半分を使う命令では、上半分か)。
    full: bool,
    /// ビット 29。多くは符号なし。
    second: bool,
    /// 要素の幅。
    lane: Lane,
    rd: Vreg,
    rn: Vreg,
    rm: Vreg,
}

impl Fields {
    /// 語から読む。
    const fn new(word: u32) -> Fields {
        let lane = match field(word, 22, 2) {
            0 => Lane::B,
            1 => Lane::H,
            2 => Lane::S,
            _ => Lane::D,
        };
        Fields {
            scalar: flag(word, 28),
            full: flag(word, 30),
            second: flag(word, 29),
            lane,
            rd: vreg(word, 0),
            rn: vreg(word, 5),
            rm: vreg(word, 16),
        }
    }

    /// 幅 `lane` の要素で、レジスタの使う所を埋める形。
    const fn shape(self, lane: Lane) -> Option<Shape> {
        if self.scalar {
            return Some(Shape { lane, count: 1 });
        }
        let half = in_half(lane);
        match (self.full, lane) {
            (true, _) => Some(Shape { lane, count: half.wrapping_mul(2) }),
            (false, Lane::D) => None,
            (false, Lane::B | Lane::H | Lane::S) => Some(Shape { lane, count: half }),
        }
    }

    /// 狭い側の要素が 64 ビットを埋める形 (一つの形なら 1 個)。
    const fn narrow(self, lane: Lane) -> Shape {
        Shape { lane, count: if self.scalar { 1 } else { in_half(lane) } }
    }

    /// 狭い側のレジスタの上半分を使うか。
    const fn high(self) -> bool {
        self.full && !self.scalar
    }

    /// 要素が D か。
    const fn is_d(self) -> bool {
        matches!(self.lane, Lane::D)
    }
}

/// 64 ビットに入る要素の数。
#[flux_rs::spec(fn(Lane) -> u32{v: 1 <= v && v <= 8})]
const fn in_half(lane: Lane) -> u32 {
    match lane {
        Lane::B => 8,
        Lane::H => 4,
        Lane::S => 2,
        Lane::D => 1,
    }
}

/// SIMD の計算の命令。
pub(super) const fn decode(word: u32) -> Option<Inst> {
    if let Some(inst) = crypto::decode(word) {
        return Some(Inst::Crypto(inst));
    }
    let fields = Fields::new(word);
    if flag(word, 31) || (fields.scalar && !fields.full) {
        return None;
    }
    if flag(word, 24) {
        return match (flag(word, 10), flag(word, 23)) {
            (false, _) => element::decode(word, fields),
            (true, false) if field(word, 19, 4) != 0 => shift::decode(word, fields),
            (true, false) if !fields.scalar => modified(word, fields),
            _ => None,
        };
    }
    if flag(word, 21) {
        return match (field(word, 10, 2), field(word, 17, 4)) {
            (1 | 3, _) => three_same(word, fields),
            (0, _) => three_different(word, fields),
            (_, 0b0000) => two_misc(word, fields),
            (_, 0b1000) => across(word, fields),
            _ => None,
        };
    }
    if flag(word, 15) {
        return None;
    }
    let arrange = match (flag(word, 10), field(word, 22, 2)) {
        (true, 0) => copy(word, fields),
        _ if fields.scalar => None,
        (false, _) if flag(word, 11) && !fields.second => permute(word, fields),
        (false, 0) if fields.second => extract(word, fields),
        (false, 0) if !flag(word, 11) => Some(Arrange::Table {
            registers: field(word, 13, 2).wrapping_add(1),
            keep: flag(word, 12),
            shape: Shape { lane: Lane::B, count: if fields.full { 16 } else { 8 } },
            rd: fields.rd,
            rn: fields.rn,
            rm: fields.rm,
        }),
        _ => None,
    };
    match arrange {
        Some(arrange) => Some(Inst::Arrange(arrange)),
        None => None,
    }
}
