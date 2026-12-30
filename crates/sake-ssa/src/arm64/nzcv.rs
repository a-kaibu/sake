//! 後で求める条件の旗 NZCV。

use sake_arm64::alu::{add_with_carry, logic_flags};
use sake_arm64::Size;
use crate::ir::LazyKind;
use crate::isa::LazyFlags;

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
    fn recipe(self) -> crate::isa::FlagRecipe {
        crate::isa::FlagRecipe::Arm64(self.kind, self.size.bits())
    }

    #[flux_rs::spec(fn(Self) -> u32{v: v >= 1})]
    fn code(self) -> u32 {
        match (self.kind, self.size) {
            // arm64 の昇格は ADC・SBB・シフトを遅延しない (x86 の専用)。型の上では作れるので、対応する演算の番号に寄せる。
            (LazyKind::Add | LazyKind::Adc, Size::W) => 1,
            (LazyKind::Add | LazyKind::Adc, Size::X) => 2,
            (LazyKind::Sub | LazyKind::Sbb, Size::W) => 3,
            (LazyKind::Sub | LazyKind::Sbb, Size::X) => 4,
            (LazyKind::Logic | LazyKind::Shl | LazyKind::Shr | LazyKind::Sar, Size::W) => 5,
            (LazyKind::Logic | LazyKind::Shl | LazyKind::Shr | LazyKind::Sar, Size::X) => 6,
        }
    }

    fn from_code(code: u32) -> Option<Self> {
        LazyNzcv::ALL.into_iter().find(|op| op.code() == code)
    }

    fn defines(self) -> u32 {
        NZCV
    }

    fn flags(self, a: u64, b: u64, prior: u32) -> u32 {
        let flags = match self.kind {
            LazyKind::Add => add_with_carry(self.size, sake_isa::Operands { a, b }, false).1,
            LazyKind::Sub => add_with_carry(self.size, sake_isa::Operands { a, b: !b }, true).1,
            // ADC・SBB は x86 の持ち上げだけが作る。arm64 の昇格では使わないが、意味は carry つきの加減算。
            LazyKind::Adc => add_with_carry(self.size, sake_isa::Operands { a, b }, prior & 1 != 0).1,
            LazyKind::Sbb => add_with_carry(self.size, sake_isa::Operands { a, b: !b }, prior & 1 == 0).1,
            // シフトも x86 だけ。arm64 のシフトは条件フラグを書かないので、遅延の形にはならない。
            LazyKind::Logic | LazyKind::Shl | LazyKind::Shr | LazyKind::Sar => logic_flags(self.size, a),
        };
        (prior & !NZCV) | sake_arm64::bits::low32(flags.register())
    }

    fn keeps_some(self) -> bool {
        false
    }
}
