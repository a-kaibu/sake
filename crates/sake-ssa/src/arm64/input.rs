//! ブロックの入力になる CPU の状態の番号と、その値の読み書き。

use core::iter::FilterMap;
use core::ops::Range;
use alloc::format;
use alloc::string::String;
use sake_arm64::fp::{Control, Status};
use sake_arm64::{Cpu, Gpr, Index, Nzcv, Reservation, Size, Span, Vreg};
use sake_num::{Absent, OrAbsent as _};
use crate::ir::vector::Datum;
use crate::ir::Kind;
use crate::isa::Entry;

/// ブロックの入口の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Input {
    /// X0 から X30。
    X(Index),
    /// スタックポインタ。
    Sp,
    /// 条件フラグ (システムレジスタ NZCV の値)。
    Nzcv,
    /// `TPIDR_EL0`。
    Tpidr,
    /// `TPIDRRO_EL0`。
    TpidrRo,
    /// 排他の印の番地 (印が無ければどの値でも)。
    HeldAddr,
    /// 排他の印の大きさ (バイト数、印が無ければ 0)。
    HeldBytes,
    /// FPSR。
    FloatStatus,
    /// FPCR。
    FloatControl,
    /// V0 から V31。
    V(Vreg),
}

/// 入口の状態の数。
pub const INPUTS: u8 = VECTORS + 32;

/// V0 の番号。前の番号は一語の状態。
pub const VECTORS: u8 = 39;

impl Input {
    /// 番号 `number` の入口の状態: 0 から 30 が X、続けて [`Input`] の順で、最後の 32 個が V。
    ///
    /// # 契約
    /// - 拒む: [`INPUTS`] 以上なら `None`
    /// - 後: 番号ごとに違う入口の状態 @test(arm64_inputs_are_numbered_once)
    #[must_use]
    pub const fn numbered(number: u8) -> Option<Input> {
        if let Some(index) = Index::new(number) {
            return Some(Input::X(index));
        }
        match number {
            31 => Some(Input::Sp),
            32 => Some(Input::Nzcv),
            33 => Some(Input::Tpidr),
            34 => Some(Input::TpidrRo),
            35 => Some(Input::HeldAddr),
            36 => Some(Input::HeldBytes),
            37 => Some(Input::FloatStatus),
            38 => Some(Input::FloatControl),
            VECTORS..INPUTS => Some(Input::V(Vreg::new(number.wrapping_sub(VECTORS)))),
            _ => None,
        }
    }

    /// [`Input::numbered`] の番号。
    ///
    /// # 契約
    /// - 後: [`Input::numbered`] の逆 @test(arm64_inputs_are_numbered_once)
    #[must_use]
    pub const fn number(self) -> u8 {
        match self {
            Input::X(index) => index.number(),
            Input::Sp => 31,
            Input::Nzcv => 32,
            Input::Tpidr => 33,
            Input::TpidrRo => 34,
            Input::HeldAddr => 35,
            Input::HeldBytes => 36,
            Input::FloatStatus => 37,
            Input::FloatControl => 38,
            Input::V(reg) => VECTORS.wrapping_add(reg.number()),
        }
    }

    /// `cpu` のこの状態の値。
    ///
    /// # 契約
    /// - 後: 状態の値。印が無ければ、印の番地と大きさは 0 @test(arm64_states_round_trip_through_their_words)
    #[must_use]
    pub fn read(self, cpu: &Cpu) -> Datum<u64> {
        Datum::Word(match self {
            Input::X(index) => cpu.get(Gpr::X(index)),
            Input::Sp => cpu.sp,
            Input::Nzcv => cpu.nzcv.register(),
            Input::Tpidr => cpu.tpidr,
            Input::TpidrRo => cpu.tpidrro,
            Input::HeldAddr => cpu.reservation.map(|held| held.addr).absent(Absent::Omitted, 0),
            Input::HeldBytes => cpu.reservation.map(|held| held.span.bytes()).absent(Absent::Omitted, 0),
            Input::FloatStatus => cpu.status.register(),
            Input::FloatControl => cpu.control.register(),
            Input::V(reg) => return Datum::Vector(cpu.vector(reg)),
        })
    }
}

/// `cpu` の、ブロックが変えうる状態 (PC の他) を、入口の状態ごとの値 `value` に置き換えた状態。
///
/// # 契約
/// - 拒む: `value` が種類の合う値を返さないか、印の大きさが知らない値なら `None`
/// - 後: X・SP・NZCV・`TPIDR_EL0`・排他の印・FPSR・FPCR・V が `value` の値で、他は `cpu` のままの状態 @test(arm64_states_round_trip_through_their_words)
pub fn with_values<F: Fn(Input) -> Option<Datum<u64>>>(cpu: &Cpu, value: F) -> Option<Cpu> {
    let word = |input| match value(input)? {
        Datum::Word(word) => Some(word),
        Datum::Vector(_) => None,
    };
    let mut next = *cpu;
    for index in (0..=30).filter_map(Index::new) {
        next.set(Gpr::X(index), Size::X, word(Input::X(index))?);
    }
    for reg in (0..32).map(Vreg::new) {
        match value(Input::V(reg))? {
            Datum::Vector(vector) => next.set_vector(reg, vector),
            Datum::Word(_) => return None,
        }
    }
    next.sp = word(Input::Sp)?;
    next.nzcv = Nzcv::from_register(word(Input::Nzcv)?);
    next.tpidr = word(Input::Tpidr)?;
    next.status = Status::from_register(word(Input::FloatStatus)?);
    next.control = Control::from_register(word(Input::FloatControl)?);
    let addr = word(Input::HeldAddr)?;
    next.reservation = match word(Input::HeldBytes)? {
        0 => None,
        bytes => Some(Reservation { addr, span: [Span::B1, Span::B2, Span::B4, Span::B8, Span::B16].into_iter().find(|span| span.bytes() == bytes)? }),
    };
    Some(next)
}

impl Entry for Input {
    const FLAGS: Input = Input::Nzcv;
    type All = FilterMap<Range<u8>, fn(u8) -> Option<Input>>;

    fn all() -> Self::All {
        let numbered: fn(u8) -> Option<Input> = Input::numbered;
        (0..INPUTS).filter_map(numbered)
    }

    fn name(self) -> String {
        format!("i{}", self.number())
    }

    fn kind(self) -> Kind {
        if matches!(self, Input::V(_)) { Kind::Vector } else { Kind::Word }
    }
}
