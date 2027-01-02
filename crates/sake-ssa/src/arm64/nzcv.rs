//! 後で求める条件の旗 NZCV。

use sake_arm64::alu::{add_with_carry, logic_flags};
use sake_arm64::Size;
use crate::ir::LazyKind;
use crate::isa::LazyFlags;

/// 条件フラグの四つのビット (システムレジスタ NZCV の位置)。
pub(crate) const NZCV: u32 = 0xF000_0000;

/// Arm64 で遅延できる条件フラグの演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LazyNzcvKind {
    /// 桁上がり入力のない加算。
    Add,
    /// 借り入力のない減算。
    Sub,
    /// 論理演算の結果。
    Logic,
}

/// 遅延した条件フラグの演算。どれも四つのフラグを全て決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LazyNzcv {
    /// 種類 (引き算の C は、借りの無いとき 1)。
    pub kind: LazyNzcvKind,
    /// 幅。
    pub size: Size,
}

impl LazyNzcv {
    /// 全ての演算 ([`LazyFlags::code`] の順)。
    pub const ALL: [LazyNzcv; 6] = [
        LazyNzcv { kind: LazyNzcvKind::Add, size: Size::W },
        LazyNzcv { kind: LazyNzcvKind::Add, size: Size::X },
        LazyNzcv { kind: LazyNzcvKind::Sub, size: Size::W },
        LazyNzcv { kind: LazyNzcvKind::Sub, size: Size::X },
        LazyNzcv { kind: LazyNzcvKind::Logic, size: Size::W },
        LazyNzcv { kind: LazyNzcvKind::Logic, size: Size::X },
    ];
}

impl LazyFlags for LazyNzcv {
    fn recipe(self) -> crate::isa::FlagRecipe {
        let kind = match self.kind {
            LazyNzcvKind::Add => LazyKind::Add,
            LazyNzcvKind::Sub => LazyKind::Sub,
            LazyNzcvKind::Logic => LazyKind::Logic,
        };
        crate::isa::FlagRecipe::Arm64(kind, self.size.bits())
    }

    #[flux_rs::spec(fn(Self) -> u32{v: v >= 1})]
    fn code(self) -> u32 {
        match (self.kind, self.size) {
            (LazyNzcvKind::Add, Size::W) => 1,
            (LazyNzcvKind::Add, Size::X) => 2,
            (LazyNzcvKind::Sub, Size::W) => 3,
            (LazyNzcvKind::Sub, Size::X) => 4,
            (LazyNzcvKind::Logic, Size::W) => 5,
            (LazyNzcvKind::Logic, Size::X) => 6,
        }
    }

    fn from_code(code: u32) -> Option<Self> {
        LazyNzcv::ALL.into_iter().find(|op| op.code() == code)
    }

    fn defines(self) -> u32 {
        NZCV
    }

    fn flags(self, sake_isa::Operands { a, b }: sake_isa::Operands<u64>, prior: u32) -> u32 {
        let flags = match self.kind {
            LazyNzcvKind::Add => add_with_carry(self.size, sake_isa::Operands { a, b }, false).1,
            LazyNzcvKind::Sub => add_with_carry(self.size, sake_isa::Operands { a, b: !b }, true).1,
            LazyNzcvKind::Logic => logic_flags(self.size, a),
        };
        (prior & !NZCV) | sake_arm64::bits::low32(flags.register())
    }

    fn keeps_some(self) -> bool {
        false
    }
}
