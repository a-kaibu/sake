//! Arm64 (sake-arm64、EL0) のブロック: 値は 64 ビットの一語。
//!
//! 完了しない命令の扱いは 64 ビットの x86 ([`crate::x64`]) と同じで、その命令の前の状態で終わり、理由は呼び出し側が参照実行器で
//! 得る。違うのは次の所である。
//!
//! - 条件フラグは、システムレジスタ NZCV の形 (ビット 31 から 28) の一つの値にする。
//! - 排他の印 (LDXR がつけ、STXR が確かめて消す) も入口の状態と命令の後の状態の値にする。印が合うかは普通の式で決まるので、
//!   STXR は条件つきの書き込みになり、成否も値から分かる。
//! - 16 バイトの書き込み (STP など) は一つの作用で、全てを書くか何も書かない。16 バイトの読み出しは 8 バイトの読み出し二つにする
//!   (途中で失敗しても、読んだことは外から見えない)。
//! - FPSR の飽和の印は状態の値で、飽和する命令が足す。ブロックは飽和しても抜けない。

use core::array::IntoIter;
use core::iter::{Chain, FilterMap};
use core::ops::Range;

use alloc::format;
use alloc::string::String;

use sake_arm64::alu::{add_with_carry, logic_flags};
use sake_arm64::inst::MemSize;
use sake_arm64::fp::Status;
use sake_arm64::{Cpu, Gpr, Index, Nzcv, Reservation, Size, Span, Vreg};

use crate::build::Breadth;
use crate::ir::vector::{Datum, Packed};
use crate::ir::{EffectId, Kind, LazyKind, V128, Value};
use crate::isa::{Action, Entry, Isa, LazyFlags, Operands, Read, Seen, Statepoint};

mod arrange;
mod exec;
mod eval;
mod flags;
mod float;
mod lanes;
pub mod lift;
mod memory;
mod vector;
mod vector_memory;

/// Arm64。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arm64;

impl Isa for Arm64 {
    type Word = u64;
    type Input = Input;
    type State = State;
    type Effect = Effect;
    type LazyOp = LazyNzcv;
    type Lanes = Packed;
}

/// Arm64 のブロック。
pub type Block = crate::ir::Block<Arm64>;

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
    ///
    /// 篩型で絞らない: 番号はどの値でも (知らない番号は拒む)
    #[flux_rs::spec(fn(u8) -> Option<Input>)]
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
    ///
    /// 篩型で絞らない: 番号の表の値
    #[flux_rs::spec(fn(Self) -> u8)]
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
    ///
    /// 篩型で絞らない: 状態にはどの値も入りうる
    #[flux_rs::spec(fn(Self, &Cpu) -> Datum<u64>)]
    #[must_use]
    pub fn read(self, cpu: &Cpu) -> Datum<u64> {
        Datum::Word(match self {
            Input::X(index) => cpu.get(Gpr::X(index)),
            Input::Sp => cpu.sp,
            Input::Nzcv => cpu.nzcv.register(),
            Input::Tpidr => cpu.tpidr,
            Input::TpidrRo => cpu.tpidrro,
            Input::HeldAddr => cpu.reservation.map_or(0, |held| held.addr),
            Input::HeldBytes => cpu.reservation.map_or(0, |held| held.span.bytes()),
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
/// - 後: X・SP・NZCV・`TPIDR_EL0`・排他の印・FPSR・V が `value` の値で、他は `cpu` のままの状態 @test(arm64_states_round_trip_through_their_words)
///
/// 篩型で絞らない: 状態の値はどの値でも
#[flux_rs::spec(fn<F>(&Cpu, F) -> Option<Cpu>)]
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

/// 命令の後の状態 (statepoint)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    /// X0 から X30。
    pub x: [Value; 31],
    /// スタックポインタ。
    pub sp: Value,
    /// 条件フラグ。
    pub nzcv: Value,
    /// `TPIDR_EL0`。
    pub tpidr: Value,
    /// 排他の印の番地と大きさ ([`Input::HeldAddr`]・[`Input::HeldBytes`])。
    pub held: [Value; 2],
    /// FPSR。
    pub status: Value,
    /// 次の命令の番地。
    pub pc: Value,
    /// V0 から V31。
    pub v: [V128; 32],
}

/// 一語の状態の数。128 ビットの状態はその後に並ぶ。
const WORDS: usize = 38;

impl State {
    /// 入口の状態 `input` に当たる、命令の後の値。
    ///
    /// # 契約
    /// - 拒む: ブロックが変えない状態 (`TPIDRRO_EL0`・FPCR) なら `None`
    /// - 後: 命令の後の値 @test(arm64_blocks_and_their_rewrites_match_the_reference)
    #[must_use]
    pub fn of(&self, input: Input) -> Option<Value> {
        let [addr, bytes] = self.held;
        match input {
            Input::X(index) => self.x.get(index.get()).copied(),
            Input::Sp => Some(self.sp),
            Input::Nzcv => Some(self.nzcv),
            Input::Tpidr => Some(self.tpidr),
            Input::TpidrRo | Input::FloatControl => None,
            Input::HeldAddr => Some(addr),
            Input::HeldBytes => Some(bytes),
            Input::FloatStatus => Some(self.status),
            Input::V(reg) => self.v.get(reg.get()).map(|value| value.0),
        }
    }
}

impl Statepoint for State {
    type Values = Chain<Chain<IntoIter<Value, 31>, IntoIter<Value, 7>>, IntoIter<Value, 32>>;

    fn values(self) -> Self::Values {
        let [addr, bytes] = self.held;
        self.x.into_iter().chain([self.sp, self.nzcv, self.tpidr, addr, bytes, self.status, self.pc]).chain(self.v.map(|value| value.0))
    }

    fn flags(self) -> Value {
        self.nzcv
    }

    fn next(self) -> Value {
        self.pc
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> State {
        State { x: self.x.map(&mut map), sp: map(self.sp), nzcv: map(self.nzcv), tpidr: map(self.tpidr), held: self.held.map(&mut map), status: map(self.status), pc: map(self.pc), v: self.v.map(|value| value.map(&mut map)) }
    }

    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(usize) -> Kind)]
    fn operand(at: usize) -> Kind {
        if at < WORDS { Kind::Word } else { Kind::Vector }
    }
}

/// 一度に書く値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    /// 値の下位の、大きさの分。
    One(MemSize, Value),
    /// 続く 8 バイト二つ (番地の小さい側から)。
    Two([Value; 2]),
    /// 128 ビットの値。
    Vector(V128),
    /// 続く 128 ビットの値二つ (番地の小さい側から)。
    Pair([V128; 2]),
}

impl Data {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8・16・32 のどれか @flux @test(arm64_blocks_and_their_rewrites_match_the_reference)
    #[flux_rs::spec(fn(Self) -> u64{v: 1 <= v && v <= 32})]
    #[must_use]
    pub const fn bytes(self) -> u64 {
        match self {
            Data::One(size, _) => size.span().bytes(),
            Data::Two(_) | Data::Vector(_) => Span::B16.bytes(),
            Data::Pair(_) => 32,
        }
    }

    /// `other` と、値の種類と数と大きさが同じか。
    ///
    /// # 契約
    /// - 後: 使う値を除いて同じなら真
    fn same_kind(self, other: Data) -> bool {
        match (self, other) {
            (Data::One(a, _), Data::One(b, _)) => a == b,
            (Data::Two(_), Data::Two(_)) | (Data::Vector(_), Data::Vector(_)) | (Data::Pair(_), Data::Pair(_)) => true,
            (Data::One(..) | Data::Two(_) | Data::Vector(_) | Data::Pair(_), _) => false,
        }
    }
}

/// 作用。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 読み出し。値は 0 で広げる。
    Load {
        /// 大きさ。
        size: MemSize,
        /// 番地。
        addr: Value,
    },
    /// 16 バイトの読み出し。128 ビットの値を返す。
    LoadVector {
        /// 番地。
        addr: Value,
    },
    /// 書き込み。命令の最後の作用。
    Store {
        /// 番地。
        addr: Value,
        /// 値。
        data: Data,
        /// あれば、0 でないときだけ書く (書かないときは、書ける番地かも確かめない)。
        when: Option<Value>,
    },
    /// 条件が 0 でなければ、命令は完了しない (番地が揃っていない)。
    Leave {
        /// 0 でなければ完了しない。
        when: Value,
    },
}

impl Action for Effect {
    type Operands = Operands<4>;

    fn operands(self) -> Self::Operands {
        let used = match self {
            Effect::Load { size: _, addr } | Effect::LoadVector { addr } => [Some(addr), None, None, None],
            Effect::Store { addr, data: Data::One(_, value), when } => [Some(addr), Some(value), None, when],
            Effect::Store { addr, data: Data::Vector(value), when } => [Some(addr), Some(value.0), None, when],
            Effect::Store { addr, data: Data::Two([low, high]) | Data::Pair([V128(low), V128(high)]), when } => [Some(addr), Some(low), Some(high), when],
            Effect::Leave { when } => [Some(when), None, None, None],
        };
        used.into_iter().flatten()
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> Effect {
        match self {
            Effect::Load { size, addr } => Effect::Load { size, addr: map(addr) },
            Effect::LoadVector { addr } => Effect::LoadVector { addr: map(addr) },
            Effect::Store { addr, data, when } => {
                let addr = map(addr);
                let data = match data {
                    Data::One(size, value) => Data::One(size, map(value)),
                    Data::Two(values) => Data::Two(values.map(&mut map)),
                    Data::Vector(value) => Data::Vector(value.map(&mut map)),
                    Data::Pair(values) => Data::Pair(values.map(|value| value.map(&mut map))),
                };
                Effect::Store { addr, data, when: when.map(map) }
            }
            Effect::Leave { when } => Effect::Leave { when: map(when) },
        }
    }

    fn renumber(self, _map: impl FnOnce(EffectId) -> Option<EffectId>) -> Option<Effect> {
        Some(self)
    }

    fn yields(self) -> bool {
        matches!(self, Effect::Load { .. } | Effect::LoadVector { .. })
    }

    fn kind(self) -> Kind {
        match self {
            Effect::LoadVector { .. } => Kind::Vector,
            Effect::Load { .. } | Effect::Store { .. } | Effect::Leave { .. } => Kind::Word,
        }
    }

    ///
    /// 篩型で絞らない: 使う値の位置はどの値でも
    #[flux_rs::spec(fn(Self, usize) -> Kind)]
    fn operand(self, at: usize) -> Kind {
        match (self, at) {
            (Effect::Store { data: Data::Vector(_), .. }, 1) | (Effect::Store { data: Data::Pair(_), .. }, 1 | 2) => Kind::Vector,
            (Effect::Load { .. } | Effect::LoadVector { .. } | Effect::Store { .. } | Effect::Leave { .. }, _) => Kind::Word,
        }
    }

    fn writes_memory(self) -> bool {
        matches!(self, Effect::Store { .. })
    }

    fn read(self) -> Option<Read> {
        match self {
            Effect::Load { size, addr } => Some(Read { addr, bytes: size.bits().wrapping_shr(3) }),
            Effect::LoadVector { addr } => Some(Read { addr, bytes: 16 }),
            Effect::Store { .. } | Effect::Leave { .. } => None,
        }
    }

    fn same_kind(&self, other: &Effect) -> bool {
        match (*self, *other) {
            (Effect::Load { size: a, .. }, Effect::Load { size: b, .. }) => a == b,
            (Effect::Store { data: a, when: x, addr: _ }, Effect::Store { data: b, when: y, addr: _ }) => a.same_kind(b) && x.is_some() == y.is_some(),
            (Effect::LoadVector { .. }, Effect::LoadVector { .. }) | (Effect::Leave { .. }, Effect::Leave { .. }) => true,
            (Effect::Load { .. } | Effect::LoadVector { .. } | Effect::Store { .. } | Effect::Leave { .. }, _) => false,
        }
    }

    ///
    /// 篩型で絞らない: 読んだビットの数は大きさの表の値で、作用ごとの場合分けは一つの篩型に書けない
    #[flux_rs::spec(fn(Self) -> u32)]
    fn loaded_bits(self) -> u32 {
        match self {
            Effect::Load { size, addr: _ } => size.bits(),
            Effect::LoadVector { .. } => u128::BITS,
            Effect::Store { .. } | Effect::Leave { .. } => u64::BITS,
        }
    }

    ///
    /// 篩型で絞らない: 使う値の位置はどの値でも (外なら全てのビット)
    #[flux_rs::spec(fn(Self, usize) -> Seen)]
    fn seen(self, at: usize) -> Seen {
        match (self, at) {
            (Effect::Store { data: Data::One(size, _), .. }, 1) => Seen::Low(size.bits()),
            (Effect::Store { data: Data::Vector(_), .. }, 1) | (Effect::Store { data: Data::Pair(_), .. }, 1 | 2) => Seen::Low(u128::BITS),
            (Effect::Leave { .. }, _) | (Effect::Store { data: Data::One(..) | Data::Vector(_), .. }, 2) | (Effect::Store { data: Data::Two(_) | Data::Pair(_), .. }, 3) => Seen::NonZero,
            (Effect::Load { .. } | Effect::LoadVector { .. } | Effect::Store { .. }, _) => Seen::Low(u64::BITS),
        }
    }
}

impl Breadth for Size {
    ///
    /// 篩型で絞らない: 幅の表の値
    #[flux_rs::spec(fn(Self) -> u32)]
    fn bits(self) -> u32 {
        self.bits()
    }
}

impl Breadth for MemSize {
    ///
    /// 篩型で絞らない: 大きさの表の値
    #[flux_rs::spec(fn(Self) -> u32)]
    fn bits(self) -> u32 {
        match self {
            MemSize::B1 => 8,
            MemSize::B2 => 16,
            MemSize::B4 => 32,
            MemSize::B8 => 64,
        }
    }
}

/// 条件フラグの四つのビット (システムレジスタ NZCV の位置)。
pub(crate) const NZCV: u32 = 0xF000_0000;

/// 遅延した条件フラグの演算。どれも四つのフラグを全て決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LazyNzcv {
    /// 種類 (引き算の C は、借りの無いとき 1)。
    pub kind: LazyKind,
    /// 幅。
    pub size: Size,
}

impl LazyNzcv {
    /// 全ての演算 ([`LazyFlags::code`] の順)。
    pub const ALL: [LazyNzcv; 6] = [
        LazyNzcv { kind: LazyKind::Add, size: Size::W },
        LazyNzcv { kind: LazyKind::Add, size: Size::X },
        LazyNzcv { kind: LazyKind::Sub, size: Size::W },
        LazyNzcv { kind: LazyKind::Sub, size: Size::X },
        LazyNzcv { kind: LazyKind::Logic, size: Size::W },
        LazyNzcv { kind: LazyKind::Logic, size: Size::X },
    ];
}

impl LazyFlags for LazyNzcv {
    ///
    /// 篩型で絞らない: 上限は番号の表で決まる
    #[flux_rs::spec(fn(Self) -> u32{v: v >= 1})]
    fn code(self) -> u32 {
        match (self.kind, self.size) {
            (LazyKind::Add, Size::W) => 1,
            (LazyKind::Add, Size::X) => 2,
            (LazyKind::Sub, Size::W) => 3,
            (LazyKind::Sub, Size::X) => 4,
            (LazyKind::Logic, Size::W) => 5,
            (LazyKind::Logic, Size::X) => 6,
        }
    }

    ///
    /// 篩型で絞らない: 番号はどの値でも (知らない番号は拒む)
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    fn from_code(code: u32) -> Option<Self> {
        LazyNzcv::ALL.into_iter().find(|op| op.code() == code)
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self) -> u32)]
    fn defines(self) -> u32 {
        NZCV
    }

    ///
    /// 篩型で絞らない: ビットの並びはどの値でも意味を持つ
    #[flux_rs::spec(fn(Self, u64, u64, u32) -> u32)]
    fn flags(self, a: u64, b: u64, prior: u32) -> u32 {
        let flags = match self.kind {
            LazyKind::Add => add_with_carry(self.size, a, b, false).1,
            LazyKind::Sub => add_with_carry(self.size, a, !b, true).1,
            LazyKind::Logic => logic_flags(self.size, a),
        };
        (prior & !NZCV) | sake_arm64::bits::low32(flags.register())
    }

    fn keeps_some(self) -> bool {
        false
    }
}
