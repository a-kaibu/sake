//! 命令の番号と、値の計算の命令。

use super::{Axis, PIXEL};
use crate::win::division::floor_div;

/// 命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Op {
    /// SVTCA: 射影と自由の向きを軸にする。
    Vectors(Axis),
    /// SRP0・SRP1・SRP2: 基準の点。
    Reference(usize),
    /// SZPS: 三つの区域の番号。
    Zones,
    /// ELSE。
    Else,
    /// DUP。
    Copy,
    /// POP。
    Drop,
    /// SWAP。
    Swap,
    /// LOOPCALL。
    Repeat,
    /// CALL。
    Call,
    /// FDEF。
    Define,
    /// ENDF。
    End,
    /// IUP: 触っていない点の補間。
    Untouched(Axis),
    /// SHC[1]: 輪郭を基準の点 1 と同じだけ動かす。
    ShiftContour,
    /// SHPIX。
    ShiftPixels,
    /// IP。
    Interpolate,
    /// 続くバイト (`wide` なら 16 ビットの語) を積む。`count` が無ければ次のバイトが数。
    Push {
        /// 数。
        count: Option<u8>,
        /// 16 ビットの語か。
        wide: bool,
    },
    /// WCVTP。
    WriteControl,
    /// RCVT。
    ReadControl,
    /// GC[0]: 今の座標。
    Coordinate,
    /// SCFS。
    SetCoordinate,
    /// MPPEM。
    PixelsPerEm,
    /// 二つの値の計算。
    Binary(Binary),
    /// 一つの値の計算。
    Unary(Unary),
    /// IF。
    If,
    /// EIF。
    EndIf,
    /// SCANCTRL。
    ScanControl,
    /// SCANTYPE。
    ScanType,
    /// INSTCTRL。
    InstructionControl,
    /// MDRP[00000]: 丸めも最小の距離も無く、基準の点 0 からの元の距離へ動かす。
    MoveDirect,
}

/// 二つの値の計算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Binary {
    /// LTEQ。
    AtMost,
    /// GTEQ。
    AtLeast,
    /// EQ。
    Equal,
    /// NEQ。
    Unequal,
    /// ADD。
    Add,
    /// SUB。
    Subtract,
}

/// 一つの値の計算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unary {
    /// NEG。
    Negate,
    /// FLOOR。
    Floor,
    /// CEILING。
    Ceiling,
}

impl Op {
    /// 命令の番号から。
    ///
    /// # 契約
    /// - 拒む: msgothic.ttc の使わない命令は `None`
    /// - 後: OpenType の仕様の番号の命令 @kani(gdi_bytecode_ops)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u8) -> Option<Self>)]
    pub(super) const fn of(byte: u8) -> Option<Op> {
        Some(match byte {
            0x00 => Op::Vectors(Axis::Y),
            0x01 => Op::Vectors(Axis::X),
            0x10 => Op::Reference(0),
            0x11 => Op::Reference(1),
            0x12 => Op::Reference(2),
            0x16 => Op::Zones,
            0x1B => Op::Else,
            0x20 => Op::Copy,
            0x21 => Op::Drop,
            0x23 => Op::Swap,
            0x2A => Op::Repeat,
            0x2B => Op::Call,
            0x2C => Op::Define,
            0x2D => Op::End,
            0x30 => Op::Untouched(Axis::Y),
            0x31 => Op::Untouched(Axis::X),
            0x35 => Op::ShiftContour,
            0x38 => Op::ShiftPixels,
            0x39 => Op::Interpolate,
            0x40 => Op::Push { count: None, wide: false },
            0x41 => Op::Push { count: None, wide: true },
            0x44 => Op::WriteControl,
            0x45 => Op::ReadControl,
            0x46 => Op::Coordinate,
            0x48 => Op::SetCoordinate,
            0x4B => Op::PixelsPerEm,
            0x51 => Op::Binary(Binary::AtMost),
            0x53 => Op::Binary(Binary::AtLeast),
            0x54 => Op::Binary(Binary::Equal),
            0x55 => Op::Binary(Binary::Unequal),
            0x58 => Op::If,
            0x59 => Op::EndIf,
            0x60 => Op::Binary(Binary::Add),
            0x61 => Op::Binary(Binary::Subtract),
            0x65 => Op::Unary(Unary::Negate),
            0x66 => Op::Unary(Unary::Floor),
            0x67 => Op::Unary(Unary::Ceiling),
            0x85 => Op::ScanControl,
            0x8D => Op::ScanType,
            0x8E => Op::InstructionControl,
            0xB0..=0xB7 => Op::Push { count: Some(byte.wrapping_sub(0xAF)), wide: false },
            0xB8..=0xBF => Op::Push { count: Some(byte.wrapping_sub(0xB7)), wide: true },
            0xC0 => Op::MoveDirect,
            _ => return None,
        })
    }
}

impl Binary {
    /// 先に積んだ `a` と後に積んだ `b` の計算。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 比べる命令は 1 か 0、他は和と差 (`a` - `b`) @kani(gdi_bytecode_values)
    ///
    /// 篩型で絞らない: 値はどの値でも (溢れは断る)
    #[flux_rs::spec(fn(Self, i64, i64) -> Option<i64>)]
    pub(super) const fn of(self, a: i64, b: i64) -> Option<i64> {
        let truth = match self {
            Binary::AtMost => a <= b,
            Binary::AtLeast => a >= b,
            Binary::Equal => a == b,
            Binary::Unequal => a != b,
            Binary::Add => return a.checked_add(b),
            Binary::Subtract => return a.checked_sub(b),
        };
        Some(if truth { 1 } else { 0 })
    }
}

impl Unary {
    /// 値 `a` の計算。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 符号の反対、`a` 以下の最大の画素の整数、`a` 以上の最小の画素の整数 @kani(gdi_bytecode_values)
    ///
    /// 篩型で絞らない: 値はどの値でも (溢れは断る)
    #[flux_rs::spec(fn(Self, i64) -> Option<i64>)]
    pub(super) fn of(self, a: i64) -> Option<i64> {
        match self {
            Unary::Negate => a.checked_neg(),
            Unary::Floor => floor_div(a, PIXEL).checked_mul(PIXEL),
            Unary::Ceiling => floor_div(a.checked_add(PIXEL.saturating_sub(1))?, PIXEL).checked_mul(PIXEL),
        }
    }
}
