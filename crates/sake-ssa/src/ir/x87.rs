//! x87 の作用の部品: 一つの x87 の命令の計算 ([`X87Step`])。
//!
//! メモリの相手の読み出しは他の作用 (読み出し・広い読み出しと欄) が行い、この作用は読んだ値を受け取る。メモリへ書く
//! 命令は、この作用が自ら書く (隠していない例外を起こした命令は書かないので、書くかどうかは計算が決める)。x87 の状態
//! (レジスタ・TOP・空きの印・状態語・制御語・FIP) の変更は、命令の最後の作用が終わったときに決まる (命令の中の後の
//! 作用が止まれば、x87 の状態は命令の前のまま)。

use sake_cpu::inst::x87::{Operand, StatusTo, X87};

use super::Value;

/// 一つの x87 の命令の計算 (参照実行器の x87 の命令と同じ意味)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X87Step {
    /// 命令 (メモリの相手の番地の式は使わない: 読む値は `src`、相手の実効アドレスは `offset`、書く番地は `addr`)。
    pub op: X87,
    /// 命令の番地 (FIP に入る)。
    pub at: u32,
    /// 命令のバイト数。
    pub len: u8,
    /// 読んだメモリの相手の 32 ビットの欄 (下位から。2・4 バイトなら二つ目は使わない。読まない命令は使わない)。
    pub src: [Value; 2],
    /// メモリの相手の実効アドレス (セグメントの基底を足す前。隠していない例外で FDP に入る。メモリの相手が無ければ使わない)。
    pub offset: Value,
    /// 書くメモリの番地 (セグメントの基底を足した後。書かない命令は使わない)。
    pub addr: Value,
    /// 命令の前の EFLAGS (FCMOVcc が読む)。
    pub flags: Value,
}

impl X87Step {
    /// メモリの相手を読む命令か (読む値を `src` に受け取る)。
    ///
    /// # 契約
    /// - 後: FLD・FILD・算術・比べる命令のメモリの相手と FLDCW なら真 @test(x87_blocks_match_the_reference)
    #[must_use]
    pub const fn reads(self) -> bool {
        match self.op {
            X87::Load(src) | X87::Arith { src, op: _ } | X87::Compare { src, pops: _, unordered: _ } => !matches!(src, Operand::St(_)),
            X87::LoadControl(_) => true,
            X87::Constant(_)
            | X87::Store { .. }
            | X87::StorePopQuiet(_)
            | X87::ArithTo { .. }
            | X87::CompareFlags { .. }
            | X87::Test
            | X87::Examine
            | X87::Unary(_)
            | X87::Trig(_)
            | X87::Math(_)
            | X87::Scale
            | X87::Extract
            | X87::Remainder { .. }
            | X87::Exchange(_)
            | X87::Free { .. }
            | X87::IncrementTop
            | X87::DecrementTop
            | X87::MoveIf { .. }
            | X87::StoreStatus(_)
            | X87::StoreControl(_)
            | X87::StoreEnv(..)
            | X87::LoadEnv(..)
            | X87::Save(..)
            | X87::Restore(..)
            | X87::Init
            | X87::ClearExceptions
            | X87::Wait
            | X87::Nop
            | X87::Legacy => false,
        }
    }

    /// メモリへ書く命令か (この作用が `addr` へ書く。命令の最後の作用)。
    ///
    /// # 契約
    /// - 後: FST・FIST のメモリの相手と FNSTSW・FNSTCW のメモリの形なら真 @test(x87_blocks_match_the_reference)
    #[must_use]
    pub const fn writes(self) -> bool {
        match self.op {
            X87::Store { dst, pop: _, truncate: _ } => !matches!(dst, Operand::St(_)),
            X87::StoreStatus(StatusTo::Mem(_)) | X87::StoreControl(_) => true,
            X87::Load(_)
            | X87::Constant(_)
            | X87::StorePopQuiet(_)
            | X87::Arith { .. }
            | X87::ArithTo { .. }
            | X87::Compare { .. }
            | X87::CompareFlags { .. }
            | X87::Test
            | X87::Examine
            | X87::Unary(_)
            | X87::Trig(_)
            | X87::Math(_)
            | X87::Scale
            | X87::Extract
            | X87::Remainder { .. }
            | X87::Exchange(_)
            | X87::Free { .. }
            | X87::IncrementTop
            | X87::DecrementTop
            | X87::MoveIf { .. }
            | X87::StoreStatus(StatusTo::Ax)
            | X87::LoadControl(_)
            | X87::StoreEnv(..)
            | X87::LoadEnv(..)
            | X87::Save(..)
            | X87::Restore(..)
            | X87::Init
            | X87::ClearExceptions
            | X87::Wait
            | X87::Nop
            | X87::Legacy => false,
        }
    }

    /// 作用の値 (`Node::Load(作用の番号)`) を返すか: FCOMI の形は命令の後の EFLAGS の STATUS のビット、FNSTSW AX は
    /// 状態語。
    ///
    /// # 契約
    /// - 後: FCOMI・FCOMIP・FUCOMI・FUCOMIP と FNSTSW AX なら真 @test(x87_blocks_match_the_reference)
    #[must_use]
    pub const fn yields(self) -> bool {
        matches!(self.op, X87::CompareFlags { .. } | X87::StoreStatus(StatusTo::Ax))
    }

    /// 使う値 (`src` の二つ、実効アドレス、書く番地、EFLAGS)。
    ///
    /// # 契約
    /// - 後: src の二つ、offset、addr、flags @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub const fn values(self) -> [Value; 5] {
        let [low, high] = self.src;
        [low, high, self.offset, self.addr, self.flags]
    }

    /// 値を `map` で置き換えたもの。
    ///
    /// # 契約
    /// - 後: src・offset・addr・flags を `map` で置き換えた作用 @test(simplify_is_equivalent_on_random_blocks)
    #[must_use]
    pub fn map(self, mut map: impl FnMut(Value) -> Value) -> X87Step {
        X87Step { src: self.src.map(&mut map), offset: map(self.offset), addr: map(self.addr), flags: map(self.flags), ..self }
    }
}
