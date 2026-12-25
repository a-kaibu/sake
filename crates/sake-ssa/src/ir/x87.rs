//! x87 の作用の部品: 一つの x87 の命令の計算 ([`X87Step`])。
//!
//! メモリの相手の読み出しは他の作用 (読み出し・広い読み出しと欄) が行い、この作用は読んだ値を受け取る。メモリへ書く
//! 命令は、この作用が自ら書く (隠していない例外を起こした命令は書かないので、書くかどうかは計算が決める)。x87 の状態
//! (レジスタ・TOP・空きの印・状態語・制御語・FIP) の変更は、命令の最後の作用が終わったときに決まる (命令の中の後の
//! 作用が止まれば、x87 の状態は命令の前のまま)。

use sake_cpu::f80::{Function, Integer, Math};
use sake_cpu::inst::x87::{Constant, Operand, Real, StatusTo, X87};

use super::mmx::LiftedMmx;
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
///
/// 篩型で絞らない: 欄の番号は相手の値をそのまま返すだけ
#[flux_rs::spec(fn(Operand) -> Option<u8>)]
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

    /// 値を 80 ビットのまま持つ形の翻訳でしか計算できない命令か: 結果か相手が倍精度に収まらない (80 ビットの読み書き、
    /// 1 と 0 の他の定数、三角関数・対数・べき乗、FSCALE・FXTRACT・余り) か、倍精度の形が前提にする PE を下ろす (FNCLEX) か、
    /// 値の種類を見る (FXAM)。
    ///
    /// # 契約
    /// - 後: 上の命令なら真 @test(blocks_with_wide_instructions_take_the_extended_form)
    #[must_use]
    pub const fn wide(self) -> bool {
        match self.0 {
            X87::Load(operand) | X87::Store { dst: operand, .. } => matches!(operand, Operand::Real(_, Real::F80)),
            X87::Constant(which) => !matches!(which, Constant::One | Constant::Zero),
            X87::Examine | X87::Trig(_) | X87::Math(_) | X87::Scale | X87::Extract | X87::Remainder { .. } | X87::ClearExceptions => true,
            X87::StorePopQuiet(_)
            | X87::Arith { .. }
            | X87::ArithTo { .. }
            | X87::Compare { .. }
            | X87::CompareFlags { .. }
            | X87::Test
            | X87::Unary(_)
            | X87::Exchange(_)
            | X87::Free { .. }
            | X87::IncrementTop
            | X87::DecrementTop
            | X87::MoveIf { .. }
            | X87::StoreStatus(_)
            | X87::StoreControl(_)
            | X87::LoadControl(_)
            | X87::StoreEnv(..)
            | X87::LoadEnv(..)
            | X87::Save(..)
            | X87::Restore(..)
            | X87::Init
            | X87::Wait
            | X87::Nop
            | X87::Legacy => false,
        }
    }

    /// 命令がスタックに施すこと。
    ///
    /// # 契約
    /// - 後: 参照実行器が命令を行うと、読む欄か積む先のスタックの誤り (空きを読む・埋まった欄へ積む) のときだけ SF を立て (FXAM は空きを読んでも立てない)、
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
            X87::Test | X87::Examine => Moves { reads: [Some(0), None], ..none },
            X87::Trig(Function::SinCos | Function::Tan) | X87::Extract => Moves { reads: [Some(0), None], push: true, writes: [Some(1), None], pops: 0 },
            X87::Scale | X87::Remainder { .. } => Moves { reads: [Some(0), Some(1)], writes: [Some(0), None], ..none },
            X87::Math(Math::Log2 | Math::Log2Plus1 | Math::Atan) => Moves { reads: [Some(0), Some(1)], writes: [Some(1), None], pops: 1, ..none },
            X87::Unary(_) | X87::Trig(Function::Sin | Function::Cos) | X87::Math(Math::Exp2Minus1) => Moves { reads: [Some(0), None], writes: [Some(0), None], ..none },
            X87::Exchange(i) => Moves { reads: [Some(0), Some(i)], writes: [Some(0), Some(i)], ..none },
            X87::MoveIf { cond: _, src } => Moves { reads: [Some(0), Some(src)], writes: [Some(0), None], ..none },
            // スタックを動かさない命令と、持ち上げない命令 (new が包まない)。
            X87::StoreStatus(_)
            | X87::StoreControl(_)
            | X87::LoadControl(_)
            | X87::Wait
            | X87::Nop
            | X87::ClearExceptions
            | X87::StorePopQuiet(_)
            | X87::Free { .. }
            | X87::IncrementTop
            | X87::DecrementTop
            | X87::StoreEnv(..)
            | X87::LoadEnv(..)
            | X87::Save(..)
            | X87::Restore(..)
            | X87::Init
            | X87::Legacy => none,
        }
    }
}

/// x87 の状態の上で動く命令: x87 の命令か、x87 のレジスタに重なる MM レジスタの MMX の命令。一つのブロックの中では
/// 片方だけ ([`super::Block::well_formed`]): 最適化の段は x87 のレジスタを f64、MM レジスタを v128 の局所変数で持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// x87 の命令。
    X87(Lifted),
    /// MMX の命令。
    Mmx(LiftedMmx),
}

/// 一つの x87 か MMX の命令の計算 (参照実行器の命令と同じ意味)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct X87Step {
    /// 命令 (メモリの相手の番地の式は使わない: 読む値は `src`、相手の実効アドレスは `offset`、書く番地は `addr`)。
    pub op: Unit,
    /// 命令の番地 (x87 の命令なら FIP に入る)。
    pub at: u32,
    /// 命令のバイト数。
    pub len: u8,
    /// 読んだメモリの相手の 32 ビットの欄 (下位から。2・4 バイトなら一つ目、8 バイトなら二つ、10 バイトなら三つを使う。読まない命令は使わない)。
    pub src: [Value; 3],
    /// メモリの相手の実効アドレス (セグメントの基底を足す前。隠していない例外で FDP に入る。メモリの相手が無ければ使わない)。
    pub offset: Value,
    /// 書くメモリの番地 (セグメントの基底を足した後。書かない命令は使わない)。
    pub addr: Value,
    /// 命令の前の EFLAGS (FCMOVcc が読む)。
    pub flags: Value,
}

impl X87Step {
    /// メモリへ書く命令か (この作用が `addr` へ書く。命令の最後の作用)。
    ///
    /// # 契約
    /// - 後: stored_bits が Some なら真 @test(x87_blocks_match_the_reference)
    #[must_use]
    pub const fn writes(self) -> bool {
        self.stored_bits().is_some()
    }

    /// メモリへ書く命令の書くビット数 (持ち上げる命令は BCD を書かない)。
    ///
    /// # 契約
    /// - 拒む: 書かない命令なら `None`
    /// - 後: FST・FIST の 32・64 ビットの浮動小数点数と 32・64 ビットの整数は 32・64、FSTP の 80 ビットの値は 80、FIST の 16 ビットの整数と FNSTSW・FNSTCW のメモリの形は 16、MMX の命令は LiftedMmx::stored_bits @test(an_x87_store_writes_only_its_own_bytes)
    ///
    /// 篩型で絞らない: ビット数は形ごとの定数
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
    pub const fn stored_bits(self) -> Option<u32> {
        let op = match self.op {
            Unit::X87(op) => op.0,
            Unit::Mmx(op) => return op.stored_bits(),
        };
        match op {
            X87::Store { dst: Operand::Real(_, Real::F32) | Operand::Int(_, Integer::I32), .. } => Some(32),
            X87::Store { dst: Operand::Real(_, Real::F64) | Operand::Int(_, Integer::I64), .. } => Some(64),
            X87::Store { dst: Operand::Real(_, Real::F80), .. } => Some(80),
            X87::Store { dst: Operand::Int(_, Integer::I16), .. } | X87::StoreStatus(StatusTo::Mem(_)) | X87::StoreControl(_) => Some(16),
            // ST(i) へ書く形と、持ち上げない形 (BCD。Lifted が包まない) と、メモリへ書かない命令。
            X87::Store { dst: Operand::St(_) | Operand::Bcd(_), .. }
            | X87::StoreStatus(StatusTo::Ax)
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
    /// 状態語、32 ビットのレジスタへ書く MMX の命令はその値。
    ///
    /// # 契約
    /// - 後: FCOMI・FCOMIP・FUCOMI・FUCOMIP と FNSTSW AX、レジスタへ書く MMX の命令 (LiftedMmx::target) なら真 @test(x87_blocks_match_the_reference) @test(mmx_blocks_match_the_reference)
    #[must_use]
    pub const fn yields(self) -> bool {
        match self.op {
            Unit::X87(op) => matches!(op.0, X87::CompareFlags { .. } | X87::StoreStatus(StatusTo::Ax)),
            Unit::Mmx(op) => op.target().is_some(),
        }
    }

    /// 使う値 (`src` の三つ、実効アドレス、書く番地、EFLAGS)。
    ///
    /// # 契約
    /// - 後: src の三つ、offset、addr、flags @test(simplify_is_equivalent_on_random_blocks)
    ///
    /// 篩型で絞らない: 値の番号はどの値でも (入れ物の中身を並べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> [Value; 6])]
    pub const fn values(self) -> [Value; 6] {
        let [low, high, top] = self.src;
        [low, high, top, self.offset, self.addr, self.flags]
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
