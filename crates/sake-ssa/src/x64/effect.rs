//! ブロックの外に見える効果。

use sake_x64::Width;
use crate::build::Breadth;
use crate::ir::{EffectId, Kind, Value, V128};
use crate::isa::{Action, Operands, Read, Seen};
use super::{VECTOR_BYTES};

/// 作用。番地はセグメントの基底を足した後の 64 ビットの値で、正準でない番地や頁の無い番地のアクセスはできず、命令は完了しない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 読み出し。値は 0 で広げる。
    Load {
        /// 幅。
        width: Width,
        /// 番地。
        addr: Value,
    },
    /// 書き込み。命令の最後の作用。
    Store {
        /// 幅。
        width: Width,
        /// 番地。
        addr: Value,
        /// 値 (幅に切り詰めて書く)。
        value: Value,
    },
    /// 16 バイトの読み出し (128 ビットの値)。
    LoadVector {
        /// 番地。
        addr: Value,
    },
    /// 16 バイトの書き込み。命令の最後の作用。
    StoreVector {
        /// 番地。
        addr: Value,
        /// 値。
        value: V128,
    },
    /// 条件が 0 でなければ、命令は完了しない (割り算の例外、正準でない分岐先、揃っていない番地)。
    Leave {
        /// 0 でなければ完了しない。
        when: Value,
    },
}

impl Action for Effect {
    type Operands = Operands<2>;

    fn operands(self) -> Self::Operands {
        let used = match self {
            Effect::Load { width: _, addr } | Effect::LoadVector { addr } => [Some(addr), None],
            Effect::StoreVector { addr, value } => [Some(addr), Some(value.0)],
            Effect::Store { width: _, addr, value } => [Some(addr), Some(value)],
            Effect::Leave { when } => [Some(when), None],
        };
        used.into_iter().flatten()
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> Effect {
        match self {
            Effect::Load { width, addr } => Effect::Load { width, addr: map(addr) },
            Effect::Store { width, addr, value } => Effect::Store { width, addr: map(addr), value: map(value) },
            Effect::LoadVector { addr } => Effect::LoadVector { addr: map(addr) },
            Effect::StoreVector { addr, value } => Effect::StoreVector { addr: map(addr), value: value.map(map) },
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
            Effect::Load { .. } | Effect::Store { .. } | Effect::StoreVector { .. } | Effect::Leave { .. } => Kind::Word,
        }
    }

    fn operand(self, at: usize) -> Kind {
        match (self, at) {
            (Effect::StoreVector { .. }, 1) => Kind::Vector,
            (Effect::Load { .. } | Effect::LoadVector { .. } | Effect::Store { .. } | Effect::StoreVector { .. } | Effect::Leave { .. }, _) => Kind::Word,
        }
    }

    fn writes_memory(self) -> bool {
        matches!(self, Effect::Store { .. } | Effect::StoreVector { .. })
    }

    fn read(self) -> Option<Read> {
        match self {
            Effect::Load { width, addr } => Some(Read { addr, bytes: u32::from(width.bytes()) }),
            Effect::LoadVector { addr } => Some(Read { addr, bytes: VECTOR_BYTES }),
            Effect::Store { .. } | Effect::StoreVector { .. } | Effect::Leave { .. } => None,
        }
    }

    fn same_kind(&self, other: &Effect) -> bool {
        match (*self, *other) {
            (Effect::Load { width: a, .. }, Effect::Load { width: b, .. }) | (Effect::Store { width: a, .. }, Effect::Store { width: b, .. }) => a == b,
            (Effect::Leave { .. }, Effect::Leave { .. }) | (Effect::LoadVector { .. }, Effect::LoadVector { .. }) | (Effect::StoreVector { .. }, Effect::StoreVector { .. }) => true,
            (Effect::Load { .. } | Effect::Store { .. } | Effect::LoadVector { .. } | Effect::StoreVector { .. } | Effect::Leave { .. }, _) => false,
        }
    }

    fn loaded_bits(self) -> u32 {
        match self {
            Effect::Load { width, addr: _ } => width.bits(),
            Effect::LoadVector { .. } => u128::BITS,
            Effect::Store { .. } | Effect::StoreVector { .. } | Effect::Leave { .. } => Width::W64.bits(),
        }
    }

    fn seen(self, at: usize) -> Seen {
        match (self, at) {
            (Effect::Store { width, addr: _, value: _ }, 1) => Seen::Low(width.bits()),
            (Effect::Leave { when: _ }, _) => Seen::NonZero,
            (Effect::StoreVector { .. }, 1) => Seen::Low(u128::BITS),
            (Effect::Load { .. } | Effect::LoadVector { .. } | Effect::Store { .. } | Effect::StoreVector { .. }, _) => Seen::Low(Width::W64.bits()),
        }
    }
}

impl Breadth for Width {
    fn bits(self) -> u32 {
        self.bits()
    }
}
