//! 0x0F で始まる SSE・SSE2 の命令 (XMM の形)。
//!
//! 命令は番号と、欠かせない接頭辞 (F2・F3 のうち最後のもの、無ければ 0x66、それも無ければ無し) で決まる。
//! MMX のレジスタを読み書きする形 (接頭辞の無い 0x60 から 0x7F、0xD0 から 0xFE など) は [`super::mmx`] が解読する。
//! SSE3 以降の命令は扱わない。

use crate::ieee::Size;
use crate::inst::sse::{Binary, Bits, Convert, Count, Float, Half, Int, Lane, Lanes, Mix, Predicate, Shift, Shuffle, Sse, Way, Xmm};
use crate::inst::{MemRef, Op, Rep};
use crate::state::{Reg, RegBits, RegRef, Width};

use super::{Cursor, DecodeError, Prefixes, Rm, modrm};

/// 欠かせない接頭辞。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mandatory {
    /// 無し。
    None,
    /// 0x66。
    Op,
    /// 0xF3。
    Rep,
    /// 0xF2。
    Repne,
}

impl Mandatory {
    /// # 契約
    /// - 後: F2・F3 の最後のもの `rep` があればそれ、無ければ 0x66 があれば (`size_prefix`) Op、どれも無ければ None @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[must_use]
    pub const fn of(rep: Rep, size_prefix: bool) -> Mandatory {
        match rep {
            Rep::Rep => Mandatory::Rep,
            Rep::Repne => Mandatory::Repne,
            Rep::None if size_prefix => Mandatory::Op,
            Rep::None => Mandatory::None,
        }
    }

    /// 浮動小数点の欄の並び (無しは PS、0x66 は PD、F3 は SS、F2 は SD)。
    ///
    /// # 契約
    /// - 後: 接頭辞の欄の並び
    const fn lanes(self) -> Lanes {
        match self {
            Mandatory::None => Lanes::Ps,
            Mandatory::Op => Lanes::Pd,
            Mandatory::Rep => Lanes::Ss,
            Mandatory::Repne => Lanes::Sd,
        }
    }
}

impl Rm {
    /// # 契約
    /// - 後: レジスタなら XMM の番号、メモリならそのメモリ
    pub(super) const fn xmm(self) -> Xmm {
        match self {
            Rm::Reg(reg) => Xmm::Reg(reg),
            Rm::Mem(mem) => Xmm::Mem(mem),
        }
    }

    /// # 契約
    /// - 拒む: レジスタの形なら `Invalid` (#UD)
    /// - 後: メモリ
    pub(super) const fn mem(self) -> Result<MemRef, DecodeError> {
        match self {
            Rm::Mem(mem) => Ok(mem),
            Rm::Reg(_) => Err(DecodeError::Invalid),
        }
    }

    /// # 契約
    /// - 拒む: メモリの形なら `Invalid` (#UD)
    /// - 後: レジスタの番号
    pub(super) const fn reg(self) -> Result<RegBits, DecodeError> {
        match self {
            Rm::Reg(reg) => Ok(reg),
            Rm::Mem(_) => Err(DecodeError::Invalid),
        }
    }
}

/// 0x0F の後の番号 `opcode` と接頭辞 `prefix` が、二つの 128 ビットの値から一つを作る命令 ([`Binary`]) なら、その演算。
/// 一つ目のオペランドは ModRM の reg、二つ目は r/m で、ModRM は使い手が先に読む (番地の作り方が CPU の幅で違う)。
///
/// # 契約
/// - 前: `cur` は ModRM と変位を読み終えた位置 @caller
/// - 拒む: 即値を読めなければ `u8` と同じ誤り
/// - 後: 演算なら `Some` (CMPPS・SHUFPS・PSHUFD などは即値を読む)、他の番号と接頭辞の組なら `None` (何も読まない) @test(sake-cpu::iced any_bytes_agree_with_iced) @test(sake-x64::iced any_bytes_agree_with_iced)
/// - 変える: cur.at
/// - 失敗: 何も変えない @test(sake-cpu::iced any_bytes_agree_with_iced)
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefix: Mandatory, opcode: u8) -> Result<Option<Binary>, DecodeError> ensures cur: Cursor[len, #out], at <= out)]
pub fn binary(cur: &mut Cursor<'_>, prefix: Mandatory, opcode: u8) -> Result<Option<Binary>, DecodeError> {
    let lanes = prefix.lanes();
    let packed = matches!(prefix, Mandatory::None | Mandatory::Op);
    if prefix == Mandatory::Op
        && let Some(kind) = Lanewise::of(opcode)
    {
        return Ok(Some(match kind {
            Lanewise::Int(op, lane) => Binary::Int(op, lane),
            Lanewise::Mix(op) => Binary::Mix(op),
            Lanewise::Bits(op) => Binary::Bits(op),
            Lanewise::Shift(op, lane) => Binary::Shift(op, lane),
        }));
    }
    Ok(Some(match (opcode, prefix) {
        (0x14 | 0x15, _) if packed => {
            let lane = if prefix == Mandatory::Op { Lane::Q } else { Lane::D };
            Binary::Mix(if opcode == 0x14 { Mix::UnpackLow(lane) } else { Mix::UnpackHigh(lane) })
        }
        (0x51, _) => Binary::Float(Float::Sqrt, lanes),
        (0x52, Mandatory::None | Mandatory::Rep) => Binary::Float(Float::Rsqrt, lanes),
        (0x53, Mandatory::None | Mandatory::Rep) => Binary::Float(Float::Rcp, lanes),
        (0x54, _) if packed => Binary::Bits(Bits::And),
        (0x55, _) if packed => Binary::Bits(Bits::AndNot),
        (0x56, _) if packed => Binary::Bits(Bits::Or),
        (0x57, _) if packed => Binary::Bits(Bits::Xor),
        (0x58, _) => Binary::Float(Float::Add, lanes),
        (0x59, _) => Binary::Float(Float::Mul, lanes),
        (0x5A, Mandatory::None) => Binary::Convert(Convert::Packed(Size::Single)),
        (0x5A, Mandatory::Op) => Binary::Convert(Convert::Packed(Size::Double)),
        (0x5A, Mandatory::Rep) => Binary::Resize(Size::Single),
        (0x5A, Mandatory::Repne) => Binary::Resize(Size::Double),
        (0x5B, Mandatory::None) => Binary::Convert(Convert::IntsToSingles),
        (0x5B, Mandatory::Op) => Binary::Convert(Convert::SinglesToInts(false)),
        (0x5B, Mandatory::Rep) => Binary::Convert(Convert::SinglesToInts(true)),
        (0x5C, _) => Binary::Float(Float::Sub, lanes),
        (0x5D, _) => Binary::Float(Float::Min, lanes),
        (0x5E, _) => Binary::Float(Float::Div, lanes),
        (0x5F, _) => Binary::Float(Float::Max, lanes),
        (0x70, Mandatory::Op) => Binary::Shuffle(Shuffle::Dwords, cur.u8()?),
        (0x70, Mandatory::Rep) => Binary::Shuffle(Shuffle::HighWords, cur.u8()?),
        (0x70, Mandatory::Repne) => Binary::Shuffle(Shuffle::LowWords, cur.u8()?),
        (0xC2, _) => Binary::Float(Float::Compare(Predicate::from_imm(cur.u8()?)), lanes),
        (0xC6, Mandatory::None) => Binary::Shuffle(Shuffle::Singles, cur.u8()?),
        (0xC6, Mandatory::Op) => Binary::Shuffle(Shuffle::Doubles, cur.u8()?),
        (0xE6, Mandatory::Op) => Binary::Convert(Convert::DoublesToInts(true)),
        (0xE6, Mandatory::Rep) => Binary::Convert(Convert::IntsToDoubles),
        (0xE6, Mandatory::Repne) => Binary::Convert(Convert::DoublesToInts(false)),
        _ => return Ok(None),
    }))
}

/// PSRLW などの即値のシフト (0x0F の後の番号 0x71 から 0x73。0x66 の XMM の形と、接頭辞の無い MMX の形で同じ) の意味。
///
/// # 契約
/// - 拒む: なし
/// - 後: 番号 `opcode` と ModRM の reg の 3 ビット `field` のシフト。PSLLDQ・PSRLDQ と空きは `None` @test(sake-cpu::iced any_bytes_agree_with_iced)
///
/// 篩型で絞らない: 番号は全ての値を受け付け、戻り値は命令の意味
#[must_use]
#[flux_rs::spec(fn(u8, u8) -> Option<(Shift, Lane)>)]
pub const fn shift_group(opcode: u8, field: u8) -> Option<(Shift, Lane)> {
    Some(match (opcode, field) {
        (0x71, 2) => (Shift::Right, Lane::W),
        (0x71, 4) => (Shift::Arithmetic, Lane::W),
        (0x71, 6) => (Shift::Left, Lane::W),
        (0x72, 2) => (Shift::Right, Lane::D),
        (0x72, 4) => (Shift::Arithmetic, Lane::D),
        (0x72, 6) => (Shift::Left, Lane::D),
        (0x73, 2) => (Shift::Right, Lane::Q),
        (0x73, 6) => (Shift::Left, Lane::Q),
        _ => return None,
    })
}

/// 0x0F の後の番号 `opcode` が SSE・SSE2 の命令なら、その命令。
///
/// # 契約
/// - 前: `cur` は接頭辞と 0x0F と番号 `opcode` を読み終えた位置 @caller
/// - 拒む: 続きを読めなければ `u8` と同じ誤り、扱わない形 (SSE3 以降・接頭辞の合わない形) は `Unsupported`、レジスタとメモリの形が合わなければ `Invalid`、MMX の番号の空きは `Invalid`
/// - 後: SSE・SSE2 の命令なら `Op::Sse`、MM レジスタを読み書きする命令なら `Op::Mmx` の `Some`、他の 2 バイトの命令の番号なら `None` (何も読まない) @test(sse_instructions_match_the_cpu) @test(sake-cpu::iced any_bytes_agree_with_iced)
/// - 変える: cur.at, cur.stack_based
/// - 失敗: 変えうる cur.at, cur.stack_based — 読めた分だけ進む。誤りのとき解読は位置を使わずに捨てる
#[inline(never)]
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, opcode: u8) -> Result<Option<Op>, DecodeError>
    ensures cur: Cursor[len, #out], at <= out)]
pub(super) fn sse(cur: &mut Cursor<'_>, prefixes: &Prefixes, opcode: u8) -> Result<Option<Op>, DecodeError> {
    let prefix = Mandatory::of(prefixes.rep, prefixes.size_prefix);
    let integer = prefix == Mandatory::Op;
    if let Some(mmx) = super::mmx::mmx(cur, prefixes, prefix, opcode)? {
        return Ok(Some(Op::Mmx(mmx)));
    }
    let op = match opcode {
        0x10 | 0x11 | 0x28 | 0x29 | 0x2A | 0x2B | 0x2C | 0x2D | 0x2E | 0x2F | 0x12..=0x17 | 0x50..=0x5F | 0xC2 | 0xC6 => float_op(cur, prefixes, prefix, opcode)?,
        0x18 => {
            let _ = modrm(cur, prefixes)?;
            Sse::Hint
        }
        0x60..=0x6F | 0x70..=0x76 | 0x7E | 0x7F | 0xC4 | 0xC5 | 0xD1..=0xFE if integer || matches!((prefix, opcode), (Mandatory::Rep, 0x6F | 0x70 | 0x7E | 0x7F | 0xE6) | (Mandatory::Repne, 0x70 | 0xE6)) => {
            integer_op(cur, prefixes, prefix, opcode)?
        }
        0xAE if prefix == Mandatory::None => {
            let (reg, rm) = modrm(cur, prefixes)?;
            match (reg, rm) {
                (0, Rm::Mem(mem)) => Sse::SaveAll(mem),
                (1, Rm::Mem(mem)) => Sse::RestoreAll(mem),
                (2, Rm::Mem(mem)) => Sse::LoadControl(mem),
                (3, Rm::Mem(mem)) => Sse::StoreControl(mem),
                (7, Rm::Mem(mem)) => Sse::Flush(mem),
                (5..=7, Rm::Reg(_)) => Sse::Hint,
                _ => return Err(DecodeError::Unsupported),
            }
        }
        0xC3 if prefix == Mandatory::None => {
            let (reg, rm) = modrm(cur, prefixes)?;
            Sse::StoreInt { dst: rm.mem()?, src: RegRef::full(Reg::from_bits(reg)) }
        }
        _ => return Ok(None),
    };
    Ok(Some(Op::Sse(op)))
}

/// 浮動小数点と、その動かし・変換の命令。
///
/// # 契約
/// - 前: `opcode` は [`sse`] が浮動小数点の命令に振り分けた番号 @caller
/// - 拒む: 続きを読めなければ `u8` と同じ誤り、扱わない形は `Unsupported`、レジスタとメモリの形が合わなければ `Invalid`
/// - 後: 番号と接頭辞の命令
/// - 変える: cur.at, cur.stack_based
/// - 失敗: 変えうる cur.at, cur.stack_based — 読めた分だけ進む
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, prefix: Mandatory, opcode: u8) -> Result<Sse, DecodeError>[#ok]
    ensures cur: Cursor[len, #out], at <= out, ok => at < out)]
fn float_op(cur: &mut Cursor<'_>, prefixes: &Prefixes, prefix: Mandatory, opcode: u8) -> Result<Sse, DecodeError> {
    let (reg, rm) = modrm(cur, prefixes)?;
    if let Some(op) = binary(cur, prefix, opcode)? {
        return Ok(op.at(reg, rm.xmm()));
    }
    let lanes = prefix.lanes();
    let packed = matches!(prefix, Mandatory::None | Mandatory::Op);
    let scalar_size = match prefix {
        Mandatory::Repne => Size::Double,
        Mandatory::Rep | Mandatory::None | Mandatory::Op => Size::Single,
    };
    Ok(match opcode {
        0x10 if packed => Sse::Move { aligned: false, way: Way::Load, xmm: reg, other: rm.xmm() },
        0x10 => Sse::MoveScalar { size: scalar_size, way: Way::Load, xmm: reg, other: rm.xmm() },
        0x11 if packed => Sse::Move { aligned: false, way: Way::Store, xmm: reg, other: rm.xmm() },
        0x11 => Sse::MoveScalar { size: scalar_size, way: Way::Store, xmm: reg, other: rm.xmm() },
        0x12 | 0x16 if packed => {
            let half = if opcode == 0x12 { Half::LoadLow } else { Half::LoadHigh };
            // 0x66 の形 (MOVLPD・MOVHPD) はメモリだけ。接頭辞の無いレジスタの形は MOVHLPS・MOVLHPS。
            if prefix == Mandatory::Op {
                rm.mem()?;
            }
            Sse::MoveHalf { half, xmm: reg, other: rm.xmm() }
        }
        0x13 | 0x17 if packed => Sse::MoveHalf { half: if opcode == 0x13 { Half::StoreLow } else { Half::StoreHigh }, xmm: reg, other: Xmm::Mem(rm.mem()?) },
        0x28 if packed => Sse::Move { aligned: true, way: Way::Load, xmm: reg, other: rm.xmm() },
        0x29 if packed => Sse::Move { aligned: true, way: Way::Store, xmm: reg, other: rm.xmm() },
        0x2B if packed => Sse::Move { aligned: true, way: Way::Store, xmm: reg, other: Xmm::Mem(rm.mem()?) },
        0x2A if !packed => Sse::ConvertFromInt { size: scalar_size, dst: reg, src: rm.place(Width::W32) },
        0x2C | 0x2D if !packed => Sse::ConvertToInt { size: scalar_size, truncate: opcode == 0x2C, dst: RegRef::full(Reg::from_bits(reg)), src: rm.xmm() },
        0x2E | 0x2F if packed => Sse::CompareFlags { size: lanes.size(), signaling: opcode == 0x2F, a: reg, b: rm.xmm() },
        0x50 if packed => Sse::MoveMask { lane: if prefix == Mandatory::Op { Lane::Q } else { Lane::D }, dst: RegRef::full(Reg::from_bits(reg)), src: rm.reg()? },
        _ => return Err(DecodeError::Unsupported),
    })
}

/// 欄ごとの演算の命令の番号の意味 (0x66 の XMM の形と、接頭辞の無い MMX の形で同じ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lanewise {
    /// 欄ごとの整数の演算。
    Int(Int, Lane),
    /// 並べ替え・混ぜ・詰め。
    Mix(Mix),
    /// ビットの演算。
    Bits(Bits),
    /// レジスタかメモリの量でのシフト。
    Shift(Shift, Lane),
}

impl Lanewise {
    /// 0x0F の後の番号 `opcode` が欄ごとの演算の命令なら、その意味 (PUNPCKLQDQ・PUNPCKHQDQ の 0x6C・0x6D も含む。
    /// MMX の形に無いことは使い手が調べる)。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 0x60 から 0x6D、0x74 から 0x76、0xD1 から 0xD5、0xD8 から 0xEF (0xE6・0xE7 を除く)、0xF1 から 0xF6、0xF8 から 0xFE なら `Some`、他は `None` @test(sse_instructions_match_the_cpu) @test(mmx_instructions_match_the_cpu)
    ///
    /// 篩型で絞らない: 番号は全てのバイトを受け付け (欄ごとの演算でなければ `None`)、戻り値は命令の意味
    #[flux_rs::spec(fn(u8) -> Option<Lanewise>)]
    pub(super) const fn of(opcode: u8) -> Option<Lanewise> {
        use Lanewise::{Bits as B, Int as I, Mix as M, Shift as S};
        Some(match opcode {
            0x60 => M(Mix::UnpackLow(Lane::B)),
            0x61 => M(Mix::UnpackLow(Lane::W)),
            0x62 => M(Mix::UnpackLow(Lane::D)),
            0x63 => M(Mix::PackSigned(Lane::W)),
            0x64 => I(Int::Greater, Lane::B),
            0x65 => I(Int::Greater, Lane::W),
            0x66 => I(Int::Greater, Lane::D),
            0x67 => M(Mix::PackUnsigned),
            0x68 => M(Mix::UnpackHigh(Lane::B)),
            0x69 => M(Mix::UnpackHigh(Lane::W)),
            0x6A => M(Mix::UnpackHigh(Lane::D)),
            0x6B => M(Mix::PackSigned(Lane::D)),
            0x6C => M(Mix::UnpackLow(Lane::Q)),
            0x6D => M(Mix::UnpackHigh(Lane::Q)),
            0x74 => I(Int::Equal, Lane::B),
            0x75 => I(Int::Equal, Lane::W),
            0x76 => I(Int::Equal, Lane::D),
            0xD1 => S(Shift::Right, Lane::W),
            0xD2 => S(Shift::Right, Lane::D),
            0xD3 => S(Shift::Right, Lane::Q),
            0xD4 => I(Int::Add, Lane::Q),
            0xD5 => I(Int::MulLow, Lane::W),
            0xD8 => I(Int::SubUnsigned, Lane::B),
            0xD9 => I(Int::SubUnsigned, Lane::W),
            0xDA => I(Int::MinUnsigned, Lane::B),
            0xDB => B(Bits::And),
            0xDC => I(Int::AddUnsigned, Lane::B),
            0xDD => I(Int::AddUnsigned, Lane::W),
            0xDE => I(Int::MaxUnsigned, Lane::B),
            0xDF => B(Bits::AndNot),
            0xE0 => I(Int::Average, Lane::B),
            0xE1 => S(Shift::Arithmetic, Lane::W),
            0xE2 => S(Shift::Arithmetic, Lane::D),
            0xE3 => I(Int::Average, Lane::W),
            0xE4 => I(Int::MulHighUnsigned, Lane::W),
            0xE5 => I(Int::MulHigh, Lane::W),
            0xE8 => I(Int::SubSigned, Lane::B),
            0xE9 => I(Int::SubSigned, Lane::W),
            0xEA => I(Int::MinSigned, Lane::W),
            0xEB => B(Bits::Or),
            0xEC => I(Int::AddSigned, Lane::B),
            0xED => I(Int::AddSigned, Lane::W),
            0xEE => I(Int::MaxSigned, Lane::W),
            0xEF => B(Bits::Xor),
            0xF1 => S(Shift::Left, Lane::W),
            0xF2 => S(Shift::Left, Lane::D),
            0xF3 => S(Shift::Left, Lane::Q),
            0xF4 => M(Mix::MulWide),
            0xF5 => M(Mix::MulAdd),
            0xF6 => M(Mix::SumAbsDiff),
            0xF8 => I(Int::Sub, Lane::B),
            0xF9 => I(Int::Sub, Lane::W),
            0xFA => I(Int::Sub, Lane::D),
            0xFB => I(Int::Sub, Lane::Q),
            0xFC => I(Int::Add, Lane::B),
            0xFD => I(Int::Add, Lane::W),
            0xFE => I(Int::Add, Lane::D),
            _ => return None,
        })
    }
}

/// 整数の SSE2 の命令 (0x66 の形と、F3・F2 の MOVDQU・MOVQ・PSHUFHW・PSHUFLW・CVTDQ2PD・CVTPD2DQ)。
///
/// # 契約
/// - 前: `opcode` は [`sse`] が整数の命令に振り分けた番号と接頭辞 @caller
/// - 拒む: 続きを読めなければ `u8` と同じ誤り、扱わない形は `Unsupported`、レジスタとメモリの形が合わなければ `Invalid`
/// - 後: 番号と接頭辞の命令
/// - 変える: cur.at, cur.stack_based
/// - 失敗: 変えうる cur.at, cur.stack_based — 読めた分だけ進む
#[flux_rs::spec(fn(cur: &mut Cursor[@len, @at], prefixes: &Prefixes, prefix: Mandatory, opcode: u8) -> Result<Sse, DecodeError>[#ok]
    ensures cur: Cursor[len, #out], at <= out, ok => at < out)]
fn integer_op(cur: &mut Cursor<'_>, prefixes: &Prefixes, prefix: Mandatory, opcode: u8) -> Result<Sse, DecodeError> {
    let (reg, rm) = modrm(cur, prefixes)?;
    let src = rm.xmm();
    if let Some(op) = binary(cur, prefix, opcode)? {
        return Ok(op.at(reg, src));
    }
    Ok(match (prefix, opcode) {
        (Mandatory::Op, 0x6E) => Sse::MoveToXmm { xmm: reg, src: rm.place(Width::W32) },
        (Mandatory::Op, 0x6F) => Sse::Move { aligned: true, way: Way::Load, xmm: reg, other: src },
        (Mandatory::Rep, 0x6F) => Sse::Move { aligned: false, way: Way::Load, xmm: reg, other: src },
        (Mandatory::Op, 0x71..=0x73) => {
            let target = rm.reg()?;
            let count = cur.u8()?;
            if let (0x73, 3 | 7) = (opcode, reg) {
                return Ok(Sse::ShiftBytes { left: reg == 7, dst: target, count });
            }
            let (op, lane) = shift_group(opcode, reg).ok_or(DecodeError::Unsupported)?;
            Sse::Shift { op, lane, dst: target, count: Count::Imm(count) }
        }
        (Mandatory::Op, 0x7E) => Sse::MoveFromXmm { dst: rm.place(Width::W32), xmm: reg },
        (Mandatory::Rep, 0x7E) => Sse::MoveQuad { way: Way::Load, xmm: reg, other: src },
        (Mandatory::Op, 0x7F) => Sse::Move { aligned: true, way: Way::Store, xmm: reg, other: src },
        (Mandatory::Rep, 0x7F) => Sse::Move { aligned: false, way: Way::Store, xmm: reg, other: src },
        (Mandatory::Op, 0xC4) => Sse::InsertWord { dst: reg, src: rm.place(Width::W16), index: cur.u8()? },
        (Mandatory::Op, 0xC5) => Sse::ExtractWord { dst: RegRef::full(Reg::from_bits(reg)), src: rm.reg()?, index: cur.u8()? },
        (Mandatory::Op, 0xD6) => Sse::MoveQuad { way: Way::Store, xmm: reg, other: src },
        (Mandatory::Op, 0xD7) => Sse::MoveMask { lane: Lane::B, dst: RegRef::full(Reg::from_bits(reg)), src: rm.reg()? },
        (Mandatory::Op, 0xE7) => Sse::Move { aligned: true, way: Way::Store, xmm: reg, other: Xmm::Mem(rm.mem()?) },
        (Mandatory::Op, 0xF7) => {
            let mask = rm.reg()?;
            let at = MemRef { seg: prefixes.seg, base: Some(Reg::Edi), index: None, disp: 0, addr: prefixes.addr };
            Sse::MaskedStore { src: reg, mask, at }
        }
        _ => return Err(DecodeError::Unsupported),
    })
}
