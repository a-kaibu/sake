//! 命令の境界に残す CPU の状態。

use core::array::IntoIter;
use core::iter::Chain;
use crate::ir::{Kind, V128, Value};
use crate::isa::Statepoint;
use super::{Input};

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
    /// FPCR。
    pub control: Value,
    /// 次の命令の番地。
    pub pc: Value,
    /// V0 から V31。
    pub v: [V128; 32],
}

/// 一語の状態の数。128 ビットの状態はその後に並ぶ。
pub(super) const WORDS: usize = 39;

impl State {
    /// 入口の状態 `input` に当たる、命令の後の値。
    ///
    /// # 契約
    /// - 拒む: ブロックが変えない状態 (`TPIDRRO_EL0`) なら `None`
    /// - 後: 命令の後の値 @test(arm64_blocks_and_their_rewrites_match_the_reference)
    #[must_use]
    pub fn of(&self, input: Input) -> Option<Value> {
        let [addr, bytes] = self.held;
        match input {
            Input::X(index) => self.x.get(index.get()).copied(),
            Input::Sp => Some(self.sp),
            Input::Nzcv => Some(self.nzcv),
            Input::Tpidr => Some(self.tpidr),
            Input::TpidrRo => None,
            Input::FloatControl => Some(self.control),
            Input::HeldAddr => Some(addr),
            Input::HeldBytes => Some(bytes),
            Input::FloatStatus => Some(self.status),
            Input::V(reg) => self.v.get(reg.get()).map(|value| value.0),
        }
    }
}

impl Statepoint for State {
    const FLAG_INDEX: usize = 32;
    const FLAG_LAYOUT: crate::isa::FlagLayout = crate::isa::FlagLayout::Arm64;
    type Values = Chain<Chain<IntoIter<Value, 31>, IntoIter<Value, 8>>, IntoIter<Value, 32>>;

    fn values(self) -> Self::Values {
        let [addr, bytes] = self.held;
        self.x.into_iter().chain([self.sp, self.nzcv, self.tpidr, addr, bytes, self.status, self.control, self.pc]).chain(self.v.map(|value| value.0))
    }

    fn flags(self) -> Value {
        self.nzcv
    }

    fn next(self) -> Value {
        self.pc
    }

    fn map(self, mut map: impl FnMut(Value) -> Value) -> State {
        State { x: self.x.map(&mut map), sp: map(self.sp), nzcv: map(self.nzcv), tpidr: map(self.tpidr), held: self.held.map(&mut map), status: map(self.status), control: map(self.control), pc: map(self.pc), v: self.v.map(|value| value.map(&mut map)) }
    }

    fn operand(at: usize) -> Kind {
        if at < WORDS { Kind::Word } else { Kind::Vector }
    }
}
