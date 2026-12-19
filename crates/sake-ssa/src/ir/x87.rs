//! x87 の作用の部品: 一つの x87 の命令の計算 ([`X87Step`])。
//!
//! メモリの相手の読み出しは他の作用 (読み出し・広い読み出しと欄) が行い、この作用は読んだ値を受け取る。メモリへ書く
//! 命令は、この作用が自ら書く (隠していない例外を起こした命令は書かないので、書くかどうかは計算が決める)。x87 の状態
//! (レジスタ・TOP・空きの印・状態語・制御語・FIP) の変更は、命令の最後の作用が終わったときに決まる (命令の中の後の
//! 作用が止まれば、x87 の状態は命令の前のまま)。

use sake_cpu::f80::Integer;
use sake_cpu::inst::x87::{Operand, Real, StatusTo, X87};

use super::Value;

/// 持ち上げる x87 の命令 ([`crate::lift::x87_lifted`] が真の命令だけ)。作るのは [`Lifted::new`] だけなので、
/// x87 の作用を受け取る側 (最適化の段) は持ち上げない命令を確かめなくてよい。
///
/// ```compile_fail
/// // 持ち上げない命令 (FNINIT) を、確かめずに包むことはできない。
/// let _ = sake_ssa::ir::Lifted(sake_cpu::inst::x87::X87::Init);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lifted(X87);

/// 命令がスタックに施すこと: 読む ST(i) (命令の前の TOP から)、積むか、書く ST(i) (積んだ後の TOP から)、下ろす回数。
/// 参照実行器の x87 の命令と同じ順 (読む、積む、書く、下ろす)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moves {
    /// 読む ST(i)。
    pub reads: [Option<u8>; 2],
    /// 積むか。
    pub push: bool,
    /// 書く ST(i)。
    pub writes: [Option<u8>; 2],
    /// 下ろす回数。
    pub pops: u8,
}

/// # 契約
/// - 拒む: メモリの相手なら `None`
/// - 後: 相手 `operand` が ST(i) なら i
const fn st(operand: Operand) -> Option<u8> {
    match operand {
        Operand::St(i) => Some(i),
        Operand::Real(..) | Operand::Int(..) | Operand::Bcd(_) => None,
    }
}

impl Lifted {
    /// 持ち上げる命令 `op` を包む。
    ///
    /// # 契約
    /// - 拒む: 持ち上げない命令 (`lift::x87_lifted` が偽) なら `None`
    /// - 後: `op` を包んだもの @test(support_matches_what_the_lifter_does)
    #[must_use]
    pub const fn new(op: X87) -> Option<Lifted> {
        if crate::lift::x87_lifted(op) { Some(Lifted(op)) } else { None }
    }

    /// 包んだ命令。
    ///
    /// # 契約
    /// - 後: new に渡した命令 @test(x87_moves_match_the_reference)
    #[must_use]
    pub const fn get(self) -> X87 {
        self.0
    }

    /// 命令がスタックに施すこと。
    ///
    /// # 契約
    /// - 後: 参照実行器が命令を行うと、読む欄か積む先のスタックの誤り (空きを読む・埋まった欄へ積む) のときだけ SF を立て、
    ///   そうでなければ TOP は (積めば −1、下ろせば +1)、埋まり方は積む先・書く欄が埋まり、下ろす欄が空き、値が変わるのは
    ///   積む先・書く欄だけ @test(x87_moves_match_the_reference)
    #[must_use]
    pub const fn moves(self) -> Moves {
        let none = Moves { reads: [None, None], push: false, writes: [None, None], pops: 0 };
        match self.0 {
            X87::Load(src) => Moves { reads: [st(src), None], push: true, ..none },
            X87::Constant(_) => Moves { push: true, ..none },
            X87::Store { dst, pop, truncate: _ } => Moves { reads: [Some(0), None], writes: [st(dst), None], pops: if pop { 1 } else { 0 }, ..none },
            X87::ArithTo { op: _, dst, pop } => Moves { reads: [Some(dst), Some(0)], writes: [Some(dst), None], pops: if pop { 1 } else { 0 }, ..none },
            X87::Arith { op: _, src } => Moves { reads: [Some(0), st(src)], writes: [Some(0), None], ..none },
            X87::Compare { src, pops, unordered: _ } => Moves { reads: [Some(0), st(src)], pops, ..none },
            X87::CompareFlags { src, pop, unordered: _ } => Moves { reads: [Some(0), Some(src)], pops: if pop { 1 } else { 0 }, ..none },
            X87::Test => Moves { reads: [Some(0), None], ..none },
            X87::Unary(_) => Moves { reads: [Some(0), None], writes: [Some(0), None], ..none },
            X87::Exchange(i) => Moves { reads: [Some(0), Some(i)], writes: [Some(0), Some(i)], ..none },
            X87::MoveIf { cond: _, src } => Moves { reads: [Some(0), Some(src)], writes: [Some(0), None], ..none },
            X87::StoreStatus(_) | X87::StoreControl(_) | X87::LoadControl(_) | X87::Wait | X87::Nop => none,
            // 持ち上げない命令 (new が包まない)。
            X87::StorePopQuiet(_) | X87::Examine | X87::Trig(_) | X87::Math(_) | X87::Scale | X87::Extract | X87::Remainder { .. } | X87::Free { .. } | X87::IncrementTop | X87::DecrementTop => none,
            X87::StoreEnv(..) | X87::LoadEnv(..) | X87::Save(..) | X87::Restore(..) | X87::Init | X87::ClearExceptions | X87::Legacy => none,
        }
    }
}

/// 一つの x87 の命令の計算 (参照実行器の x87 の命令と同じ意味)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X87Step {
    /// 命令 (メモリの相手の番地の式は使わない: 読む値は `src`、相手の実効アドレスは `offset`、書く番地は `addr`)。
    pub op: Lifted,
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
        match self.op.0 {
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
    /// - 後: stored_bits が Some なら真 @test(x87_blocks_match_the_reference)
    #[must_use]
    pub const fn writes(self) -> bool {
        self.stored_bits().is_some()
    }

    /// メモリへ書く命令の書くビット数 (持ち上げる命令は 80 ビットの値と BCD を書かない)。
    ///
    /// # 契約
    /// - 拒む: 書かない命令なら `None`
    /// - 後: FST・FIST の 32・64 ビットの浮動小数点数と 32・64 ビットの整数は 32・64、FIST の 16 ビットの整数と FNSTSW・FNSTCW のメモリの形は 16 @test(an_x87_store_writes_only_its_own_bytes)
    #[must_use]
    pub const fn stored_bits(self) -> Option<u32> {
        match self.op.0 {
            X87::Store { dst: Operand::Real(_, Real::F32) | Operand::Int(_, Integer::I32), .. } => Some(32),
            X87::Store { dst: Operand::Real(_, Real::F64) | Operand::Int(_, Integer::I64), .. } => Some(64),
            X87::Store { dst: Operand::Int(_, Integer::I16), .. } | X87::StoreStatus(StatusTo::Mem(_)) | X87::StoreControl(_) => Some(16),
            // ST(i) へ書く形と、持ち上げない形 (80 ビット・BCD。Lifted が包まない)。
            X87::Store { dst: Operand::St(_) | Operand::Real(_, Real::F80) | Operand::Bcd(_), .. } => None,
            X87::StoreStatus(StatusTo::Ax)
            | X87::Load(_)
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
            | X87::LoadControl(_)
            | X87::StoreEnv(..)
            | X87::LoadEnv(..)
            | X87::Save(..)
            | X87::Restore(..)
            | X87::Init
            | X87::ClearExceptions
            | X87::Wait
            | X87::Nop
            | X87::Legacy => None,
        }
    }

    /// 作用の値 (`Node::Load(作用の番号)`) を返すか: FCOMI の形は命令の後の EFLAGS の STATUS のビット、FNSTSW AX は
    /// 状態語。
    ///
    /// # 契約
    /// - 後: FCOMI・FCOMIP・FUCOMI・FUCOMIP と FNSTSW AX なら真 @test(x87_blocks_match_the_reference)
    #[must_use]
    pub const fn yields(self) -> bool {
        matches!(self.op.0, X87::CompareFlags { .. } | X87::StoreStatus(StatusTo::Ax))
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
