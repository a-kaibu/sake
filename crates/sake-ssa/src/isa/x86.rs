//! 32 ビットの x86 のブロック。

use core::array::IntoIter;
use core::iter::{Chain, Map};

use alloc::format;
use alloc::string::String;

use sake_cpu::{Reg, Width};

use sake_num::{Absent, OrAbsent as _};
use crate::ir::{Effect, EffectId, Float, Input, LazyOp, NoVector, Span, State, Unit, Value};

use crate::smt::float_code;

use super::{Action, Entry, Isa, LazyFlags, Operands, Read, Seen, Statepoint, Wide, Word, Written};

/// 32 ビットの x86。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X86;

impl Isa for X86 {
    type Word = u32;
    type Input = Input;
    type State = State;
    type Effect = Effect;
    type LazyOp = LazyOp;
    type Lanes = NoVector;
}

impl Entry for Input {
    const FLAGS: Input = Input::Flags;
    type All = Chain<Map<IntoIter<Reg, 8>, fn(Reg) -> Input>, IntoIter<Input, 3>>;

    fn all() -> Self::All {
        let named: fn(Reg) -> Input = Input::Reg;
        Reg::ALL.into_iter().map(named).chain([Input::Flags, Input::FsBase, Input::GsBase])
    }

    fn name(self) -> String {
        match self {
            Input::Reg(reg) => format!("{reg:?}").to_ascii_lowercase(),
            Input::Flags => String::from("flags"),
            Input::FsBase => String::from("fs"),
            Input::GsBase => String::from("gs"),
        }
    }
}

impl Action for Effect {
    type Operands = Operands<6>;

    fn operands(self) -> Self::Operands {
        self.operands()
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> Effect {
        match self {
            Effect::Load { width, addr } => Effect::Load { width, addr: map(addr) },
            Effect::Store { width, addr, value } => Effect::Store { width, addr: map(addr), value: map(value) },
            Effect::LoadWide { addr, span } => Effect::LoadWide { addr: map(addr), span },
            Effect::LoadLane { of, lane } => Effect::LoadLane { of, lane },
            Effect::StoreWide { addr, chunk } => Effect::StoreWide { addr: map(addr), chunk: chunk.map(&mut map) },
            Effect::Trap { when, trap } => Effect::Trap { when: map(when), trap },
            Effect::XmmLoad { xmm, lane } => Effect::XmmLoad { xmm, lane },
            Effect::XmmStore { xmm, lane, value } => Effect::XmmStore { xmm, lane, value: map(value) },
            Effect::Float(Float::Scalar { op, size, dst, low, high }) => Effect::Float(Float::Scalar { op, size, dst, low: map(low), high: map(high) }),
            Effect::Mxcsr => Effect::Mxcsr,
            Effect::Float(Float::FromInts { dst, values }) => Effect::Float(Float::FromInts { dst, values: values.map(map) }),
            Effect::Float(Float::FromInt { size, dst, value }) => Effect::Float(Float::FromInt { size, dst, value: map(value) }),
            Effect::Float(Float::ToIntPair { truncate, values, upper }) => Effect::Float(Float::ToIntPair { truncate, values: values.map(map), upper }),
            Effect::Float(Float::ToInt { size, truncate, low, high }) => Effect::Float(Float::ToInt { size, truncate, low: map(low), high: map(high) }),
            Effect::Float(Float::CompareFlags { size, signaling, a, low, high }) => Effect::Float(Float::CompareFlags { size, signaling, a, low: map(low), high: map(high) }),
            Effect::Float(Float::Resize { from, dst, low, high }) => Effect::Float(Float::Resize { from, dst, low: map(low), high: map(high) }),
            Effect::Float(Float::Vector { op, dst, src }) => Effect::Float(Float::Vector { op, dst, src: src.map(map) }),
            Effect::Float(Float::Shift { op, lane, dst, count }) => Effect::Float(Float::Shift { op, lane, dst, count: count.map(map) }),
            Effect::Float(Float::Packed { op, size, dst, src }) => Effect::Float(Float::Packed { op, size, dst, src: src.map(map) }),
            Effect::X87Wait => Effect::X87Wait,
            Effect::X87(step) => Effect::X87(step.map(map)),
        }
    }

    fn renumber(self, map: impl FnOnce(EffectId) -> Option<EffectId>) -> Option<Effect> {
        Some(match self {
            Effect::LoadLane { of, lane } => Effect::LoadLane { of: map(of)?, lane },
            other @ (Effect::Load { .. } | Effect::Store { .. } | Effect::Trap { .. } | Effect::LoadWide { .. } | Effect::StoreWide { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait | Effect::X87(_)) => other,
        })
    }

    fn yields(self) -> bool {
        self.yields()
    }

    fn writes_memory(self) -> bool {
        self.writes_memory()
    }

    fn read(self) -> Option<Read> {
        match self {
            Effect::Load { width, addr } => Some(Read { addr, bytes: width.bytes() }),
            // 広い読み出しは除かない (欄の読み出しが続く)。
            Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) => None,
        }
    }

    fn written(self) -> Option<Written> {
        match self {
            Effect::Store { width, addr, value } => Some(Written { addr, bytes: width.bytes(), lanes: [value, Value(0), Value(0), Value(0)] }),
            Effect::StoreWide { addr, chunk } => {
                let mut lanes = [Value(0); 4];
                for (slot, value) in lanes.iter_mut().zip(chunk.lanes()) {
                    *slot = *value;
                }
                Some(Written { addr, bytes: chunk.span().bytes(), lanes })
            }
            // x87 の命令の書き込みは、書く値が命令の計算の後で決まるので転送に使えない。
            Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) => None,
        }
    }

    fn wide_read(self) -> Option<Wide> {
        match self {
            Effect::LoadWide { addr, span } => Some(Wide::Load { addr, bytes: span.bytes() }),
            Effect::LoadLane { of, lane } => Some(Wide::Lane { of, lane }),
            Effect::Load { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) => None,
        }
    }

    fn ordered<'a, I: Iterator<Item = &'a [Effect]>>(all: &'a [Effect], instructions: I) -> bool {
        // x87 の命令と MMX の命令は一つのブロックに混ざらない (同じレジスタを違う形で持つ: Unit)。
        let holds = |mmx: bool| all.iter().any(|effect| matches!(effect, Effect::X87(step) if matches!(step.op, Unit::Mmx(_)) == mmx));
        if holds(true) && holds(false) {
            return false;
        }
        // 欄の読み出しは、すぐ前の広い読み出し (間には欄の読み出しだけ) の欄の数の中を読む。
        let mut wide: Option<(EffectId, Span)> = None;
        for (k, effect) in all.iter().enumerate() {
            match *effect {
                Effect::LoadWide { addr: _, span } => wide = EffectId::at(k).map(|k| (k, span)),
                Effect::LoadLane { of, lane } => {
                    if !wide.is_some_and(|(at, span)| at == of && lane < span.lanes()) {
                        return false;
                    }
                }
                Effect::Load { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait | Effect::X87(_) => wide = None,
            }
        }
        for effects in instructions {
            // 書いた後に置けるのは XMM の欄の書き込みだけで、メモリへの書き込みは最後の作用。
            let committed = effects.iter().position(|effect| effect.commits()).map(|at| effects.get(at.saturating_add(1)..).absent(Absent::PastEnd, &[])).absent(Absent::NotFound, &[][..]);
            if committed.iter().any(|effect| !matches!(effect, Effect::XmmStore { .. })) {
                return false;
            }
            if effects.iter().rev().skip(1).any(|effect| effect.writes_memory()) {
                return false;
            }
        }
        true
    }

    fn same_kind(&self, other: &Effect) -> bool {
        match (*self, *other) {
            (Effect::Load { width: a, .. }, Effect::Load { width: b, .. }) | (Effect::Store { width: a, .. }, Effect::Store { width: b, .. }) => a == b,
            (Effect::StoreWide { chunk: a, .. }, Effect::StoreWide { chunk: b, .. }) => a.span() == b.span(),
            (Effect::LoadWide { span: a, .. }, Effect::LoadWide { span: b, .. }) => a == b,
            (Effect::LoadLane { of: a, lane: i }, Effect::LoadLane { of: b, lane: j }) => (a, i) == (b, j),
            (Effect::Trap { trap: a, .. }, Effect::Trap { trap: b, .. }) => a == b,
            (Effect::XmmLoad { xmm: a, lane: i }, Effect::XmmLoad { xmm: b, lane: j }) | (Effect::XmmStore { xmm: a, lane: i, .. }, Effect::XmmStore { xmm: b, lane: j, .. }) => (a, i) == (b, j),
            (Effect::Float(a), Effect::Float(b)) => (float_code(a), a.register()) == (float_code(b), b.register()),
            (Effect::X87Wait, Effect::X87Wait) | (Effect::Mxcsr, Effect::Mxcsr) => true,
            (Effect::X87(a), Effect::X87(b)) => (a.op, a.at, a.len) == (b.op, b.at, b.len),
            (Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::Trap { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait | Effect::X87(_), _) => false,
        }
    }

    fn loaded_bits(self) -> u32 {
        self.access().map(|(_, width)| width).absent(Absent::Omitted, Width::W32).bits()
    }

    fn seen(self, at: usize) -> Seen {
        match (self, at) {
            // 書く値は幅の中だけを比べる。
            (Effect::Store { width, addr: _, value: _ }, 1) => Seen::Low(width.bits()),
            // 例外は起きるかどうかを比べる。
            (Effect::Trap { when: _, trap: _ }, _) => Seen::NonZero,
            (Effect::Load { .. } | Effect::LoadWide { .. } | Effect::LoadLane { .. } | Effect::Store { .. } | Effect::StoreWide { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait | Effect::X87(_), _) => Seen::Low(Width::W32.bits()),
        }
    }
}

impl Statepoint for State {
    const FLAG_INDEX: usize = 8;
    const FLAG_LAYOUT: crate::isa::FlagLayout = crate::isa::FlagLayout::X86;
    type Values = Chain<IntoIter<Value, 8>, IntoIter<Value, 2>>;

    fn values(self) -> Self::Values {
        self.regs.into_iter().chain([self.flags, self.eip])
    }

    fn flags(self) -> Value {
        self.flags
    }

    fn next(self) -> Value {
        self.eip
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> State {
        State { regs: self.regs.map(&mut map), flags: map(self.flags), eip: map(self.eip) }
    }
}

impl LazyFlags for LazyOp {
    fn recipe(self) -> crate::isa::FlagRecipe {
        crate::isa::FlagRecipe::X86(self.kind, self.width.bits())
    }

    #[flux_rs::spec(fn(Self) -> u32{v: v >= 1})]
    fn code(self) -> u32 {
        LazyOp::code(self)
    }

    fn from_code(code: u32) -> Option<Self> {
        LazyOp::from_code(code)
    }

    fn defines(self) -> u32 {
        LazyOp::defines(self)
    }

    fn flags(self, sake_isa::Operands { a, b }: sake_isa::Operands<u64>, prior: u32) -> u32 {
        self.apply(sake_isa::Operands { a: Word::low(a), b: Word::low(b) }, prior)
    }

    fn keeps_some(self) -> bool {
        self.keeps_carry
    }
}
