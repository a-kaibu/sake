//! ブロックの外に見える効果。

use sake_arm64::inst::MemSize;
use sake_arm64::{Size, Span};
use crate::build::Breadth;
use crate::ir::{EffectId, Kind, V128, Value};
use crate::isa::{Action, Operands, Read, Seen};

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
    /// 0 を 64 バイト (DC ZVA の塊)。番地は 64 の倍数。
    Zeros,
}

impl Data {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8・16・32・64 のどれか @flux @test(arm64_blocks_and_their_rewrites_match_the_reference)
    #[flux_rs::spec(fn(Self) -> u64{v: 1 <= v && v <= 64})]
    #[must_use]
    pub const fn bytes(self) -> u64 {
        match self {
            Data::One(size, _) => size.span().bytes(),
            Data::Two(_) | Data::Vector(_) => Span::B16.bytes(),
            Data::Pair(_) => 32,
            Data::Zeros => sake_arm64::exec::LINE,
        }
    }

    /// `other` と、値の種類と数と大きさが同じか。
    pub(super) fn same_kind(self, other: Data) -> bool {
        match (self, other) {
            (Data::One(a, _), Data::One(b, _)) => a == b,
            (Data::Two(_), Data::Two(_)) | (Data::Vector(_), Data::Vector(_)) | (Data::Pair(_), Data::Pair(_)) | (Data::Zeros, Data::Zeros) => true,
            (Data::One(..) | Data::Two(_) | Data::Vector(_) | Data::Pair(_) | Data::Zeros, _) => false,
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
            Effect::Store { addr, data: Data::Zeros, when } => [Some(addr), None, None, when],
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
                    Data::Zeros => Data::Zeros,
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

    fn loaded_bits(self) -> u32 {
        match self {
            Effect::Load { size, addr: _ } => size.bits(),
            Effect::LoadVector { .. } => u128::BITS,
            Effect::Store { .. } | Effect::Leave { .. } => u64::BITS,
        }
    }

    fn seen(self, at: usize) -> Seen {
        match (self, at) {
            (Effect::Store { data: Data::One(size, _), .. }, 1) => Seen::Low(size.bits()),
            (Effect::Store { data: Data::Vector(_), .. }, 1) | (Effect::Store { data: Data::Pair(_), .. }, 1 | 2) => Seen::Low(u128::BITS),
            (Effect::Leave { .. }, _) | (Effect::Store { data: Data::Zeros, .. }, 1) | (Effect::Store { data: Data::One(..) | Data::Vector(_), .. }, 2) | (Effect::Store { data: Data::Two(_) | Data::Pair(_), .. }, 3) => Seen::NonZero,
            (Effect::Load { .. } | Effect::LoadVector { .. } | Effect::Store { .. }, _) => Seen::Low(u64::BITS),
        }
    }
}

impl Breadth for Size {
    fn bits(self) -> u32 {
        self.bits()
    }
}

impl Breadth for MemSize {
    fn bits(self) -> u32 {
        match self {
            MemSize::B1 => 8,
            MemSize::B2 => 16,
            MemSize::B4 => 32,
            MemSize::B8 => 64,
        }
    }
}
