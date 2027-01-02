//! x87 の命令の意味定義 (D8 から DF の番号と、FWAIT)。
//!
//! レジスタの番号 `i` は、スタックの先頭 ST(0) からの相対 (ST(i))。物理的なレジスタは
//! [`crate::fpu::Fpu`] がスタックの先頭 (TOP) から引く。

use sake_isa::{Fraction, QuietNan};
use crate::f80::{Function, Math};
use crate::inst::MemRef;
use crate::state::RegBits;

mod operand;
pub use self::operand::{PopCount, Real, Operand, Layout, Arith, Constant, MoveIf, Unary, StatusTo};
mod kinds;

/// 一つの x87 の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum X87 {
    /// FLD・FILD: 相手をスタックへ積む。
    Load(Operand),
    /// 定数を積む。
    Constant(Constant),
    /// FST・FSTP (ST(i) かメモリの浮動小数点数) と FIST・FISTP・FISTTP (メモリの整数)。`fraction` は
    /// 0 へ向けて丸める (FISTTP)。
    Store {
        /// 書く先 (`Operand::St`・`Real`・`Int`)。
        dst: Operand,
        /// 書いた後に下ろす。
        pop: bool,
        /// 制御語によらず 0 へ向けて丸める (FISTTP)。
        fraction: Fraction,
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
        quiet: QuietNan,
    },
    /// FCOMI・FCOMIP・FUCOMI・FUCOMIP: ST(0) と ST(i) を比べて ZF・PF・CF を書く。
    CompareFlags {
        /// i。
        src: RegBits,
        /// 下ろす。
        pop: bool,
        /// 静かな NaN を許す。
        quiet: QuietNan,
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
