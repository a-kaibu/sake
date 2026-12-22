//! x87 の命令の意味定義 (D8 から DF の番号と、FWAIT)。
//!
//! レジスタの番号 `i` は、スタックの先頭 ST(0) からの相対 (ST(i))。物理的なレジスタは
//! [`crate::fpu::Fpu`] がスタックの先頭 (TOP) から引く。

use crate::f80::{Function, Integer, Math};
use crate::inst::MemRef;
use crate::state::RegBits;

/// FCOM 系の命令がスタックから下ろす回数 (0 から 2)。
#[flux_rs::alias(type PopCount = u8{v: v <= 2})]
pub type PopCount = u8;

/// メモリの浮動小数点数の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Real {
    /// 単精度 (m32real)。
    F32,
    /// 倍精度 (m64real)。
    F64,
    /// 拡張精度 (m80real)。
    F80,
}

/// 演算の相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    /// ST(i)。
    St(RegBits),
    /// メモリの浮動小数点数。
    Real(MemRef, Real),
    /// メモリの符号つき整数。
    Int(MemRef, Integer),
    /// メモリの 18 桁の詰めた 10 進数 (10 バイト、FBLD・FBSTP)。
    Bcd(MemRef),
}

/// FNSTENV・FLDENV・FNSAVE・FRSTOR の環境の形 (Intel SDM 1 巻の図 8-9 から 8-12)。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// 32 ビットの形 (環境 28 バイト、FNSAVE は 108 バイト)。
    Bits32,
    /// 16 ビットの形 (0x66 つき。環境 14 バイト、FNSAVE は 94 バイト)。
    Bits16,
    /// 実モードの 32 ビットの形 (28 バイト・108 バイト)。命令とデータの番地は線形番地で、語に分けて持つ。
    Real32,
    /// 実モードの 16 ビットの形 (14 バイト・94 バイト)。命令とデータの番地は線形番地の下位 20 ビットで、FOP もある。
    Real16,
}

impl Layout {
    /// 実モードの同じ幅の形。
    ///
    /// # 契約
    /// - 後: 同じ幅の、実モードの形 @test(real_mode_environments_hold_linear_addresses)
    #[must_use]
    pub const fn real(self) -> Layout {
        match self {
            Layout::Bits32 | Layout::Real32 => Layout::Real32,
            Layout::Bits16 | Layout::Real16 => Layout::Real16,
        }
    }
}

/// 四則。`SubR`・`DivR` は相手から引く・相手を割る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arith {
    /// 足し算。
    Add,
    /// 掛け算。
    Mul,
    /// 引き算 (`dst - src`)。
    Sub,
    /// 逆の引き算 (`src - dst`)。
    SubR,
    /// 割り算 (`dst / src`)。
    Div,
    /// 逆の割り算 (`src / dst`)。
    DivR,
}

impl Arith {
    /// 命令の中の 3 ビットの番号 (0 足し算、1 掛け算、4 引き算、5 逆の引き算、6 割り算、7 逆の割り算)。
    /// 2・3 (比べる) なら `None`。
    ///
    /// # 契約
    /// - 拒む: 番号 `bits & 7` が 2・3 (比べる) なら `None`
    /// - 後: 番号 `bits & 7` の演算 (0 足し算、1 掛け算、4 引き算、5 逆の引き算、6 割り算、7 逆の割り算) @test(sake-cpu::iced any_bytes_agree_with_iced)
    ///
    /// 篩型で絞らない: 命令の生の番号なので、どのバイトも受け取って下位 3 ビットを読む
    #[must_use]
    #[flux_rs::spec(fn(u8) -> Option<Arith>)]
    pub const fn from_bits(bits: u8) -> Option<Arith> {
        match bits & 7 {
            0 => Some(Arith::Add),
            1 => Some(Arith::Mul),
            4 => Some(Arith::Sub),
            5 => Some(Arith::SubR),
            6 => Some(Arith::Div),
            7 => Some(Arith::DivR),
            _ => None,
        }
    }

    /// 向きを入れ替えた演算 (`ST(i) op ST(0)` の形で、ST(i) を左に置く)。
    ///
    /// # 契約
    /// - 後: 向きを入れ替えた演算 (足し算・掛け算はそのまま、引き算と割り算は逆の形と入れ替える) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub const fn reversed(self) -> Arith {
        match self {
            Arith::Add => Arith::Add,
            Arith::Mul => Arith::Mul,
            Arith::Sub => Arith::SubR,
            Arith::SubR => Arith::Sub,
            Arith::Div => Arith::DivR,
            Arith::DivR => Arith::Div,
        }
    }
}

/// 読み込む定数 (FLD1・FLDL2T・FLDL2E・FLDPI・FLDLG2・FLDLN2・FLDZ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Constant {
    /// 1。
    One,
    /// log2(10)。
    Log2Ten,
    /// log2(e)。
    Log2E,
    /// π。
    Pi,
    /// log10(2)。
    Log10Two,
    /// ln(2)。
    Ln2,
    /// +0。
    Zero,
}

/// FCMOVcc の条件 (EFLAGS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveIf {
    /// CF = 1。
    Below,
    /// ZF = 1。
    Equal,
    /// CF = 1 か ZF = 1。
    BelowEqual,
    /// PF = 1。
    Unordered,
    /// CF = 0。
    NotBelow,
    /// ZF = 0。
    NotEqual,
    /// CF = 0 かつ ZF = 0。
    NotBelowEqual,
    /// PF = 0。
    NotUnordered,
}

/// ST(0) だけの演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    /// FCHS。
    Negate,
    /// FABS。
    Abs,
    /// FSQRT。
    Sqrt,
    /// FRNDINT。
    Round,
}

/// 状態語を書く先 (FNSTSW)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTo {
    /// AX。
    Ax,
    /// メモリの 16 ビット。
    Mem(MemRef),
}

/// 一つの x87 の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum X87 {
    /// FLD・FILD: 相手をスタックへ積む。
    Load(Operand),
    /// 定数を積む。
    Constant(Constant),
    /// FST・FSTP (ST(i) かメモリの浮動小数点数) と FIST・FISTP・FISTTP (メモリの整数)。`truncate` は
    /// 0 へ向けて丸める (FISTTP)。
    Store {
        /// 書く先 (`Operand::St`・`Real`・`Int`)。
        dst: Operand,
        /// 書いた後に下ろす。
        pop: bool,
        /// 制御語によらず 0 へ向けて丸める (FISTTP)。
        truncate: bool,
    },
    /// D9 D8+i (FSTPNCE): FSTP ST(i) と同じだが、ST(0) が空きなら下位桁あふれにせず、ST(i) を変えずに
    /// 下ろす (実機で確かめた。checks/x86-oracle)。
    StorePopQuiet(RegBits),
    /// `ST(0) = ST(0) op src`。
    Arith {
        /// 演算。
        op: Arith,
        /// 相手。
        src: Operand,
    },
    /// `ST(i) = ST(i) op ST(0)`、`pop` なら下ろす (FADDP など)。
    ArithTo {
        /// 演算 (ST(i) が左)。
        op: Arith,
        /// i。
        dst: RegBits,
        /// 下ろす。
        pop: bool,
    },
    /// FCOM・FCOMP・FCOMPP・FUCOM*・FICOM*: ST(0) と比べて C0・C2・C3 を書き、`pops` 回下ろす。
    /// `unordered` なら静かな NaN は無効な演算にしない。
    Compare {
        /// 相手。
        src: Operand,
        /// 下ろす回数 (0 から 2)。
        pops: PopCount,
        /// 静かな NaN を許す (FUCOM)。
        unordered: bool,
    },
    /// FCOMI・FCOMIP・FUCOMI・FUCOMIP: ST(0) と ST(i) を比べて ZF・PF・CF を書く。
    CompareFlags {
        /// i。
        src: RegBits,
        /// 下ろす。
        pop: bool,
        /// 静かな NaN を許す。
        unordered: bool,
    },
    /// FTST: ST(0) と 0 を比べる。
    Test,
    /// FXAM: ST(0) の種類を C0・C2・C3 に、符号を C1 に。
    Examine,
    /// ST(0) だけの演算。
    Unary(Unary),
    /// FSIN・FCOS・FSINCOS・FPTAN: |ST(0)| < 2^63 なら ST(0) を結果にし (FSINCOS は cos、FPTAN は 1 を積む)、
    /// 範囲の外なら C2 = 1 で何も変えない。
    Trig(Function),
    /// F2XM1・FYL2X・FYL2XP1・FPATAN。二つの値の命令は ST(1) を結果にして下ろす。
    Math(Math),
    /// FSCALE: ST(0) に 2 の、0 へ向けて丸めた ST(1) 乗を掛ける。
    Scale,
    /// FXTRACT: ST(0) を指数にし、仮数を積む。
    Extract,
    /// FPREM (`nearest` なら FPREM1): ST(0) を ST(1) で割った余りにし、商の下位 3 ビットを C0・C3・C1 に、
    /// 簡約が終わっていなければ C2 = 1。
    Remainder {
        /// 商を最も近い偶数へ丸める (FPREM1)。
        nearest: bool,
    },
    /// FXCH ST(i)。
    Exchange(RegBits),
    /// FFREE ST(i) (`pop` なら FFREEP: その後 ST(0) も空きにして下ろす。実機で確かめた)。
    Free {
        /// i。
        reg: RegBits,
        /// 下ろす。
        pop: bool,
    },
    /// FINCSTP。
    IncrementTop,
    /// FDECSTP。
    DecrementTop,
    /// FCMOVcc ST(0), ST(i)。
    MoveIf {
        /// 条件。
        cond: MoveIf,
        /// i。
        src: RegBits,
    },
    /// FNSTSW。
    StoreStatus(StatusTo),
    /// FNSTCW。
    StoreControl(MemRef),
    /// FLDCW。
    LoadControl(MemRef),
    /// FNSTENV。書いた後、全ての例外を隠す。
    StoreEnv(MemRef, Layout),
    /// FLDENV。
    LoadEnv(MemRef, Layout),
    /// FNSAVE: 環境と 8 つのレジスタ (ST(0) から) を書き、FNINIT する。
    Save(MemRef, Layout),
    /// FRSTOR: 環境と 8 つのレジスタを読む。
    Restore(MemRef, Layout),
    /// FNINIT。
    Init,
    /// FNCLEX。
    ClearExceptions,
    /// FWAIT: 隠していない例外が待っていれば #MF。
    Wait,
    /// FNOP (待つ)。
    Nop,
    /// 387 以後は何もしない FNENI・FNDISI・FNSETPM (待たない)。
    Legacy,
}

impl Operand {
    /// メモリの相手を番地 `addr` そのもの ([`MemRef::absolute`]) にした相手 (ST(i) はそのまま)。
    ///
    /// 篩型で絞らない: 番地は 32 ビットの全ての値をとる
    ///
    /// # 契約
    /// - 後: メモリの相手なら同じ形で番地が `addr` の相手、ST(i) ならそのまま @test(x87_blocks_match_the_reference)
    #[must_use]
    #[flux_rs::sig(fn(Operand, u32) -> Operand)]
    pub const fn at_address(self, addr: u32) -> Operand {
        let mem = MemRef::absolute(addr);
        match self {
            Operand::St(i) => Operand::St(i),
            Operand::Real(_, real) => Operand::Real(mem, real),
            Operand::Int(_, integer) => Operand::Int(mem, integer),
            Operand::Bcd(_) => Operand::Bcd(mem),
        }
    }
}

impl X87 {
    /// メモリの相手を番地 `addr` そのもの ([`MemRef::absolute`]) にした命令。Guest SSA は番地を値として持ち、ブロックの
    /// 実行 (sake-ssa の eval) はこの命令を参照実行器で行う。
    ///
    /// 篩型で絞らない: 番地は 32 ビットの全ての値をとる
    ///
    /// # 契約
    /// - 後: メモリの相手の番地だけを `addr` にした同じ命令 (メモリの相手が無ければそのまま) @test(x87_blocks_match_the_reference)
    #[must_use]
    #[flux_rs::sig(fn(X87, u32) -> X87)]
    pub const fn at_address(self, addr: u32) -> X87 {
        let mem = MemRef::absolute(addr);
        match self {
            X87::Load(src) => X87::Load(src.at_address(addr)),
            X87::Store { dst, pop, truncate } => X87::Store { dst: dst.at_address(addr), pop, truncate },
            X87::Arith { op, src } => X87::Arith { op, src: src.at_address(addr) },
            X87::Compare { src, pops, unordered } => X87::Compare { src: src.at_address(addr), pops, unordered },
            X87::StoreStatus(StatusTo::Mem(_)) => X87::StoreStatus(StatusTo::Mem(mem)),
            X87::StoreControl(_) => X87::StoreControl(mem),
            X87::LoadControl(_) => X87::LoadControl(mem),
            X87::StoreEnv(_, layout) => X87::StoreEnv(mem, layout),
            X87::LoadEnv(_, layout) => X87::LoadEnv(mem, layout),
            X87::Save(_, layout) => X87::Save(mem, layout),
            X87::Restore(_, layout) => X87::Restore(mem, layout),
            X87::StoreStatus(StatusTo::Ax)
            | X87::Constant(_)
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
            | X87::Init
            | X87::ClearExceptions
            | X87::Wait
            | X87::Nop
            | X87::Legacy => self,
        }
    }

    /// 待つ命令か (始める前に、隠していない例外が待っていれば #MF を起こす)。FN* の制御の命令は待たない。
    ///
    /// # 契約
    /// - 後: 始める前に隠していない例外の待ちを見る命令か (FN* の制御の命令と 387 以後の何もしない命令は見ない) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub const fn waits(self) -> bool {
        match self {
            X87::StoreStatus(_) | X87::StoreControl(_) | X87::StoreEnv(..) | X87::Save(..) | X87::Init | X87::ClearExceptions | X87::Legacy => false,
            X87::Load(_)
            | X87::Constant(_)
            | X87::Store { .. }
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
            | X87::LoadEnv(..)
            | X87::Restore(..)
            | X87::Wait
            | X87::Nop => true,
        }
    }

    /// 制御の命令か (最後の命令の場所 = FIP を書き換えない)。
    ///
    /// # 契約
    /// - 後: 制御の命令か (FIP を書き換えない: 状態語・制御語・環境と状態の出し入れ、FNINIT・FNCLEX・FWAIT・何もしない旧い命令) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub const fn control(self) -> bool {
        match self {
            X87::StoreStatus(_)
            | X87::StoreControl(_)
            | X87::LoadControl(_)
            | X87::StoreEnv(..)
            | X87::LoadEnv(..)
            | X87::Save(..)
            | X87::Restore(..)
            | X87::Init
            | X87::ClearExceptions
            | X87::Wait
            | X87::Legacy => true,
            X87::Load(_)
            | X87::Constant(_)
            | X87::Store { .. }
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
            | X87::Nop => false,
        }
    }

    /// 環境の形を実モードのものにする。
    ///
    /// # 契約
    /// - 後: 環境を出し入れする命令なら形を [`Layout::real`] にしたもの、他は同じ命令 @test(real_mode_environments_hold_linear_addresses)
    #[must_use]
    pub const fn in_real_mode(self) -> X87 {
        match self {
            X87::StoreEnv(mem, layout) => X87::StoreEnv(mem, layout.real()),
            X87::LoadEnv(mem, layout) => X87::LoadEnv(mem, layout.real()),
            X87::Save(mem, layout) => X87::Save(mem, layout.real()),
            X87::Restore(mem, layout) => X87::Restore(mem, layout.real()),
            X87::Load(_)
            | X87::Store { .. }
            | X87::Arith { .. }
            | X87::Compare { .. }
            | X87::Constant(_)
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
            | X87::LoadControl(_)
            | X87::Init
            | X87::ClearExceptions
            | X87::Wait
            | X87::Nop
            | X87::Legacy => self,
        }
    }
}
