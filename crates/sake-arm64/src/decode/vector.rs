//! SIMD の計算の命令の解読。
//!
//! 一つの要素だけの形 (ビット 28 が 1) は、並んだ要素の形と同じ欄を持ち、使える要素の幅だけが狭い。

use super::float::{immediate, vreg};
use super::reg;
use crate::bits::{field, flag, wide, wide128};
use crate::fp::Precision;
use crate::inst::{
    AddSub, Arrange, Inst, Lane, LaneOp, LaneUnary, LongOp, Permute, Saturate, Second, Shape, Vector, VectorLogic, ZeroTest,
};
use crate::simd::splat;
use crate::state::{Size, Vreg};

mod element;
mod float;
mod shift;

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
    ///
    /// # 契約
    /// - 後: 語の欄
    ///
    /// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
    #[flux_rs::spec(fn(u32) -> Self)]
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
    ///
    /// # 契約
    /// - 拒む: 64 ビットの半分のレジスタに D の要素を並べる形なら `None`
    /// - 後: 一つの形なら 1 個、でなければ 64 ビットか 128 ビットを埋める数の形
    #[flux_rs::spec(fn(Self, Lane) -> Option<Shape>)]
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
    ///
    /// # 契約
    /// - 後: 幅 `lane` の要素の形
    #[flux_rs::spec(fn(Self, Lane) -> Shape)]
    const fn narrow(self, lane: Lane) -> Shape {
        Shape { lane, count: if self.scalar { 1 } else { in_half(lane) } }
    }

    /// 狭い側のレジスタの上半分を使うか。
    ///
    /// # 契約
    /// - 後: 並んだ要素の形で、128 ビットのビットが立っていれば `true`
    #[flux_rs::spec(fn(Self) -> bool)]
    const fn high(self) -> bool {
        self.full && !self.scalar
    }

    /// 要素が D か。
    ///
    /// # 契約
    /// - 後: D なら `true`
    #[flux_rs::spec(fn(Self) -> bool)]
    const fn is_d(self) -> bool {
        matches!(self.lane, Lane::D)
    }
}

/// 64 ビットに入る要素の数。
///
/// # 契約
/// - 後: B から順に 8・4・2・1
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
///
/// # 契約
/// - 拒む: この CPU に無い命令なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32) -> Option<Inst>)]
pub(super) const fn decode(word: u32) -> Option<Inst> {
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

/// 要素の並べ替え (ZIP・UZP・TRN)。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Arrange>)]
const fn permute(word: u32, fields: Fields) -> Option<Arrange> {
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
///
/// # 契約
/// - 拒む: 64 ビットの形で、始めが 8 以上なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Arrange>)]
const fn extract(word: u32, fields: Fields) -> Option<Arrange> {
    let from = field(word, 11, 4);
    if !fields.full && from >= 8 {
        return None;
    }
    let shape = Shape { lane: Lane::B, count: if fields.full { 16 } else { 8 } };
    Some(Arrange::Extract { from, shape, rd: fields.rd, rn: fields.rn, rm: fields.rm })
}

/// 一つの要素の写し (DUP・INS・SMOV・UMOV)。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Arrange>)]
const fn copy(word: u32, fields: Fields) -> Option<Arrange> {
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
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
const fn modified(word: u32, fields: Fields) -> Option<Inst> {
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
///
/// # 契約
/// - 後: `bits` の `n` 番目のビットが、`n` 番目のバイトを埋めた値
///
/// 篩型で絞らない: ビットの並びで、下位 8 ビットだけを読む
#[flux_rs::spec(fn(u32) -> u64)]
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

/// 三つのレジスタの、同じ幅の要素の演算。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
const fn three_same(word: u32, fields: Fields) -> Option<Inst> {
    let (code, unsigned, d) = (field(word, 11, 5), fields.second, fields.is_d());
    let Fields { scalar, lane, rd, rn, rm, .. } = fields;
    if code >= 0b11000 {
        return float::three_same(word, fields);
    }
    if code == 0b00011 {
        return if scalar { None } else { Some(Inst::Vector(logic(word, fields))) };
    }
    // 飽和する演算は一つの形でも全ての幅を持ち、他の一つの形は D だけである。
    let (op, single, wide) = match (code, unsigned) {
        (0b00000, _) => (LaneOp::HalvingAdd { round: false }, false, false),
        (0b00001, _) => (LaneOp::SaturatingAdd, true, true),
        (0b00010, _) => (LaneOp::HalvingAdd { round: true }, false, false),
        (0b00100, _) => (LaneOp::HalvingSub, false, false),
        (0b00101, _) => (LaneOp::SaturatingSub, true, true),
        (0b00110, _) => (LaneOp::Greater, d, true),
        (0b00111, _) => (LaneOp::GreaterEqual, d, true),
        (0b01000, _) => (LaneOp::Shift { round: false, saturate: false }, d, true),
        (0b01001, _) => (LaneOp::Shift { round: false, saturate: true }, true, true),
        (0b01010, _) => (LaneOp::Shift { round: true, saturate: false }, d, true),
        (0b01011, _) => (LaneOp::Shift { round: true, saturate: true }, true, true),
        (0b01100 | 0b10100, _) => (LaneOp::Max, false, false),
        (0b01101 | 0b10101, _) => (LaneOp::Min, false, false),
        (0b01110, _) => (LaneOp::Difference, false, false),
        (0b01111, _) => (LaneOp::DifferenceAdd, false, false),
        (0b10000, false) => (LaneOp::Add, d, true),
        (0b10000, true) => (LaneOp::Sub, d, true),
        (0b10001, false) => (LaneOp::Test, d, true),
        (0b10001, true) => (LaneOp::Equal, d, true),
        (0b10010, false) => (LaneOp::MulAdd, false, false),
        (0b10010, true) => (LaneOp::MulSub, false, false),
        (0b10011, false) => (LaneOp::Mul, false, false),
        (0b10011, true) if matches!(lane, Lane::B) => (LaneOp::PolyMul, false, false),
        (0b10110, _) if matches!(lane, Lane::H | Lane::S) => (LaneOp::DoubleMulHigh { round: unsigned }, true, false),
        (0b10111, false) => (LaneOp::Add, false, true),
        _ => return None,
    };
    if (scalar && !single) || (d && !wide) {
        return None;
    }
    let signed = !unsigned || code == 0b10110;
    let Some(shape) = fields.shape(lane) else { return None };
    Some(Inst::Vector(if matches!(code, 0b10100 | 0b10101 | 0b10111) {
        Vector::Pairs { op, signed, shape, rd, rn, rm }
    } else {
        Vector::Lanes { op, signed, shape, rd, rn, rm: Second::All(rm) }
    }))
}

/// 三つのレジスタのビットごとの演算。
///
/// # 契約
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Vector)]
const fn logic(word: u32, fields: Fields) -> Vector {
    let op = match (fields.second, field(word, 22, 2)) {
        (false, 0) => VectorLogic::And,
        (false, 1) => VectorLogic::AndNot,
        (false, 2) => VectorLogic::Or,
        (false, _) => VectorLogic::OrNot,
        (true, 0) => VectorLogic::Xor,
        (true, 1) => VectorLogic::Select,
        (true, 2) => VectorLogic::InsertTrue,
        (true, _) => VectorLogic::InsertFalse,
    };
    let shape = Shape { lane: Lane::D, count: if fields.full { 2 } else { 1 } };
    Vector::Logic { op, shape, rd: fields.rd, rn: fields.rn, rm: fields.rm }
}

/// 三つのレジスタの、幅の違う要素の演算。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
const fn three_different(word: u32, fields: Fields) -> Option<Inst> {
    let (code, unsigned) = (field(word, 12, 4), fields.second);
    let (high, lane) = (fields.high(), fields.lane);
    let Fields { rd, rn, rm, .. } = fields;
    if fields.is_d() {
        return None;
    }
    let shape = fields.narrow(lane);
    let add_or_sub = if code & 0b0010 == 0 { AddSub::Add } else { AddSub::Sub };
    let doubles = !unsigned && matches!(lane, Lane::H | Lane::S);
    let op = match code {
        0b1001 | 0b1011 if doubles => LongOp::DoubleMulAccumulate(add_or_sub),
        0b1101 if doubles => LongOp::DoubleMul,
        _ if fields.scalar => return None,
        0b0001 | 0b0011 => {
            return Some(Inst::Vector(Vector::Wide { op: add_or_sub, signed: !unsigned, shape, high, rd, rn, rm }));
        }
        0b0100 | 0b0110 => {
            return Some(Inst::Vector(Vector::NarrowHigh { op: add_or_sub, round: unsigned, shape, high, rd, rn, rm }));
        }
        0b0000 | 0b0010 => LongOp::AddSub(add_or_sub),
        0b0101 => LongOp::DifferenceAdd,
        0b0111 => LongOp::Difference,
        0b1000 | 0b1010 => LongOp::MulAccumulate(add_or_sub),
        0b1100 => LongOp::Mul,
        0b1110 if !unsigned && matches!(lane, Lane::B) => LongOp::PolyMul,
        _ => return None,
    };
    Some(Inst::Vector(Vector::Long { op, signed: !unsigned, shape, high, rd, rn, rm: Second::All(rm) }))
}

/// 一つのレジスタの要素ごとの演算。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
const fn two_misc(word: u32, fields: Fields) -> Option<Inst> {
    let (code, second, d) = (field(word, 12, 5), fields.second, fields.is_d());
    let Fields { scalar, lane, rd, rn, .. } = fields;
    if matches!(code, 0b01100..=0b01111 | 0b10110..=0b11111) {
        return float::two_misc(word, fields);
    }
    let bytes = matches!(lane, Lane::B);
    if matches!(code, 0b10010..=0b10100) {
        return narrow_misc(word, fields);
    }
    // 一つの形で使えるか、D の要素を持つか。
    let (op, single, wide) = match (code, second) {
        (0b00000 | 0b00001, _) if !scalar => return reverse(word, fields),
        (0b00010 | 0b00110, _) if !scalar && !d => {
            let Some(shape) = fields.shape(lane) else { return None };
            return Some(Inst::Vector(Vector::PairsLong { signed: !second, accumulate: code == 0b00110, shape, rd, rn }));
        }
        (0b00011, _) => (LaneUnary::AddMixed { signed: !second }, true, true),
        (0b00100, false) => (LaneUnary::LeadingSigns, false, false),
        (0b00100, true) => (LaneUnary::LeadingZeros, false, false),
        (0b00101, false) if bytes => (LaneUnary::Ones, false, false),
        (0b00101, true) if bytes => (LaneUnary::Not, false, false),
        (0b00101, true) if matches!(lane, Lane::H) => (LaneUnary::ReverseBits, false, false),
        (0b00111, false) => (LaneUnary::Abs { saturate: true }, true, true),
        (0b00111, true) => (LaneUnary::Neg { saturate: true }, true, true),
        (0b01000, false) => (LaneUnary::Compare(ZeroTest::Greater), d, true),
        (0b01000, true) => (LaneUnary::Compare(ZeroTest::GreaterEqual), d, true),
        (0b01001, false) => (LaneUnary::Compare(ZeroTest::Equal), d, true),
        (0b01001, true) => (LaneUnary::Compare(ZeroTest::LessEqual), d, true),
        (0b01010, false) => (LaneUnary::Compare(ZeroTest::Less), d, true),
        (0b01011, false) => (LaneUnary::Abs { saturate: false }, d, true),
        (0b01011, true) => (LaneUnary::Neg { saturate: false }, d, true),
        _ => return None,
    };
    if (scalar && !single) || (d && !wide) {
        return None;
    }
    // RBIT は、幅の番号が 1 でも要素はバイトである。
    let lane = if matches!(op, LaneUnary::ReverseBits) { Lane::B } else { lane };
    match fields.shape(lane) {
        Some(shape) => Some(Inst::Vector(Vector::Unary { op, shape, rd, rn })),
        None => None,
    }
}

/// 塊の中の要素の並びを逆にする命令 (REV16・REV32・REV64)。
///
/// # 契約
/// - 拒む: 要素が塊より小さくなければ `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
const fn reverse(word: u32, fields: Fields) -> Option<Inst> {
    let within = match (flag(word, 12), fields.second) {
        (false, false) => Lane::D,
        (false, true) => Lane::S,
        (true, false) => Lane::H,
        (true, true) => return None,
    };
    match fields.shape(fields.lane) {
        Some(shape) if fields.lane.bits() < within.bits() => {
            Some(Inst::Arrange(Arrange::Reverse { within, shape, rd: fields.rd, rn: fields.rn }))
        }
        _ => None,
    }
}

/// 狭める命令 (XTN・SQXTN・SQXTUN・UQXTN) と、幅だけずらして広げる命令 (SHLL)。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
const fn narrow_misc(word: u32, fields: Fields) -> Option<Inst> {
    if fields.is_d() {
        return None;
    }
    let (shape, high) = (fields.narrow(fields.lane), fields.high());
    let Fields { scalar, rd, rn, lane, .. } = fields;
    let saturate = match (field(word, 12, 5), fields.second) {
        (0b10010, false) if !scalar => None,
        (0b10010, true) => Some(Saturate { from_signed: true, to_signed: false }),
        (0b10100, unsigned) => Some(Saturate { from_signed: !unsigned, to_signed: !unsigned }),
        (0b10011, true) if !scalar => {
            return Some(Inst::Vector(Vector::Widen { signed: false, amount: lane.bits(), shape, high, rd, rn }));
        }
        _ => return None,
    };
    Some(Inst::Vector(Vector::Narrow { saturate, round: false, amount: 0, shape, high, rd, rn }))
}

/// 全ての要素を一つにまとめる命令と、二つの要素を一つにする形。
///
/// # 契約
/// - 拒む: 無い組なら `None`
/// - 後: 語が表す命令
///
/// 篩型で絞らない: 語はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(u32, Fields) -> Option<Inst>)]
const fn across(word: u32, fields: Fields) -> Option<Inst> {
    let (code, signed) = (field(word, 12, 5), !fields.second);
    let Fields { scalar, full, lane, rd, rn, .. } = fields;
    if matches!(code, 0b01100 | 0b01101 | 0b01111) {
        return float::across(word, fields);
    }
    if scalar {
        let shape = Shape { lane: Lane::D, count: 2 };
        return if code == 0b11011 && signed && fields.is_d() {
            Some(Inst::Vector(Vector::Across { op: LaneOp::Add, signed, shape, rd, rn }))
        } else {
            None
        };
    }
    if !(matches!(lane, Lane::B | Lane::H) || (full && matches!(lane, Lane::S))) {
        return None;
    }
    let Some(shape) = fields.shape(lane) else { return None };
    let op = match code {
        0b00011 => return Some(Inst::Vector(Vector::AcrossLong { signed, shape, rd, rn })),
        0b01010 => LaneOp::Max,
        0b11010 => LaneOp::Min,
        0b11011 if signed => LaneOp::Add,
        _ => return None,
    };
    Some(Inst::Vector(Vector::Across { op, signed, shape, rd, rn }))
}
