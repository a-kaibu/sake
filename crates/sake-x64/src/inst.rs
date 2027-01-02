//! 命令の意味定義: 解読した一つの命令を、幅・オペランド・作用が分かる形で表す。
//!
//! 32 ビットの x86 と意味が同じ小さな種類 (演算・条件・文字列の種類など) は sake-cpu のものを使う。

use sake_isa::Sign;
use sake_cpu::alu::{Cond, Shift};
use sake_cpu::inst::mmx::Mmx;
use sake_cpu::inst::x87::X87;
pub use sake_cpu::inst::{Alu, Atomicity, BitOp, Count, FlagOp, LoopKind, MulDiv, Rep, Seg, StrOp, Unary};

mod bmi;
mod effects;
mod far;
mod flow;
mod operand;
mod selector;
mod system;
pub mod sse;
pub mod avx;

pub use bmi::Bmi;
pub use effects::Inst;
pub use far::FarOp;
pub use flow::{Branch, Stack};
pub use selector::SelectorMove;
pub use system::{DescriptorQuery, SystemDestination, SystemOp, SystemRegister, TableRegister};
pub use operand::{AddrSize, Base, BitIndex, MemRef, Other, Place, Target, Trap, Value};

use self::sse::Sse;
use self::avx::Avx;

use crate::state::{Reg, RegRef, Width};

/// 命令の作用。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// 二項演算。
    Alu {
        /// 演算。
        op: Alu,
        /// 幅。
        width: Width,
        /// 読んで書く場所 (CMP は読むだけ)。
        dst: Place,
        /// もう一方の値。
        src: Value,
    },
    /// AND のフラグだけを求める (TEST)。
    Test {
        /// 幅。
        width: Width,
        /// 一方の値。
        a: Place,
        /// もう一方の値。
        b: Value,
    },
    /// 移動 (MOV・MOVNTI)。
    Mov {
        /// 幅。
        width: Width,
        /// 書く場所。
        dst: Place,
        /// 値。
        src: Value,
    },
    /// 広げる移動 (MOVZX・MOVSX・MOVSXD)。
    MovExtend {
        /// 符号拡張か。
        sign: Sign,
        /// 書く幅。
        width: Width,
        /// 読む幅。
        from: Width,
        /// 書くレジスタ。
        dst: Reg,
        /// 値。
        src: Place,
    },
    /// 実効アドレス (LEA)。
    Lea {
        /// 書く幅。
        width: Width,
        /// 書くレジスタ。
        dst: Reg,
        /// オペランド (セグメントの基底は足さない)。
        mem: MemRef,
    },
    /// 交換 (XCHG)。
    Xchg {
        /// 幅。
        width: Width,
        /// 一方。
        a: Place,
        /// もう一方。
        b: RegRef,
    },
    /// 単項演算。
    Unary {
        /// 演算。
        op: Unary,
        /// 幅。
        width: Width,
        /// 読んで書く場所。
        dst: Place,
    },
    /// 累算器との掛け算・割り算。
    MulDiv {
        /// 演算。
        op: MulDiv,
        /// 幅。
        width: Width,
        /// もう一方の値。
        src: Place,
    },
    /// 結果を幅で切る符号つきの掛け算 (IMUL の 2・3 オペランドの形)。
    Imul {
        /// 幅。
        width: Width,
        /// 書くレジスタ。
        dst: Reg,
        /// 一方の値。
        a: Place,
        /// 即値。無ければ書くレジスタの値。
        b: Option<u64>,
    },
    /// シフトと回転。
    Shift {
        /// 演算。
        op: Shift,
        /// 幅。
        width: Width,
        /// 読んで書く場所。
        dst: Place,
        /// 回数。
        count: Count,
    },
    /// 二つにまたがるシフト (SHLD・SHRD)。
    DoubleShift {
        /// 左 (SHLD) か。
        left: bool,
        /// 幅。
        width: Width,
        /// 読んで書く場所。
        dst: Place,
        /// 空いた所へ入る値。
        src: Reg,
        /// 回数。
        count: Count,
    },
    /// ビット検査 (BT・BTS・BTR・BTC)。
    Bit {
        /// 演算。
        op: BitOp,
        /// 幅。
        width: Width,
        /// 相手。
        base: Place,
        /// ビットの番号。
        index: BitIndex,
    },
    /// 立っているビットを探す (BSF・BSR)。
    BitScan {
        /// 上から探す (BSR) か。
        reverse: bool,
        /// 幅。
        width: Width,
        /// 書くレジスタ。
        dst: Reg,
        /// 値。
        src: Place,
    },
    /// BMI1・BMI2・LZCNT・POPCNT: 幅の値を読んで、レジスタに書く。
    Bits(Bmi, Width, Reg, Place),
    /// バイトの並びを逆にする (BSWAP)。
    Bswap {
        /// 幅 (32 か 64)。
        width: Width,
        /// レジスタ。
        reg: Reg,
    },
    /// 交換して足す (XADD)。
    Xadd {
        /// 幅。
        width: Width,
        /// 読んで書く場所。
        dst: Place,
        /// 足す値で、元の値が入るレジスタ。
        src: RegRef,
    },
    /// 比べて交換する (CMPXCHG)。
    Cmpxchg {
        /// 幅。
        width: Width,
        /// 読んで書く場所。
        dst: Place,
        /// 等しいときに書く値。
        src: RegRef,
    },
    /// 幅の 2 倍の値を比べて交換する (CMPXCHG8B・CMPXCHG16B)。
    CmpxchgPair {
        /// 半分の幅 (32 か 64)。
        half: Width,
        /// 読んで書くメモリ。
        mem: MemRef,
    },
    /// 条件を 0 か 1 で書く。
    Setcc {
        /// 条件。
        cond: Cond,
        /// 書く場所。
        dst: Place,
    },
    /// 条件つきの移動。
    Cmov {
        /// 条件。
        cond: Cond,
        /// 幅。
        width: Width,
        /// 書くレジスタ。
        dst: Reg,
        /// 値 (条件によらず読む)。
        src: Place,
    },
    /// 状態のフラグを AH へ移す。
    Lahf,
    /// AH を状態のフラグへ移す。
    Sahf,
    /// フラグを一つ変える。
    Flag(FlagOp),
    /// 累算器の下の半分を `width` へ符号拡張する (CBW・CWDE・CDQE)。
    Extend {
        /// 書く幅 (16・32・64)。
        width: Width,
    },
    /// 累算器の符号で DX・EDX・RDX を埋める (CWD・CDQ・CQO)。
    SignSplit {
        /// 幅 (16・32・64)。
        width: Width,
    },
    /// 表を引く (XLAT)。
    Xlat {
        /// 表のセグメント。
        seg: Seg,
        /// 番地の幅。
        addr: AddrSize,
    },
    /// 文字列命令。
    Str {
        /// 種類。
        op: StrOp,
        /// 要素の幅。
        width: Width,
        /// 繰り返し。
        rep: Rep,
        /// 読む側のセグメント。
        seg: Seg,
        /// 番地とカウンターの幅。
        addr: AddrSize,
    },
    /// 分岐・呼び出し・復帰。
    Branch(Branch),
    /// スタックの出し入れ。
    Stack(Stack),
    /// 何もしない (NOP・PAUSE・PREFETCH・ENDBR64)。
    Nop,
    /// SSE・SSE2 の命令。
    Sse(Sse),
    /// VEX の SIMD の命令。
    Avx(Avx),
    /// x87 の命令。
    X87 {
        /// 命令。メモリの相手は番地 0 にしてある (`X87::at_address`)。
        op: X87,
        /// 本当のメモリの相手。
        mem: Option<MemRef>,
    },
    /// MMX の命令と、SSE・SSE2 が MMX のレジスタに足した命令。
    Mmx {
        /// 命令。メモリの相手は番地 0 (`Mmx::at_address`)、汎用レジスタと XMM は番号の下の 3 ビットにしてある。
        op: Mmx,
        /// 本当のメモリの相手。
        mem: Option<MemRef>,
        /// MM でないレジスタの相手。
        other: Option<Other>,
    },
    /// 例外かソフトウェア割り込み。
    Trap(Trap),
    /// OS の呼び出し (SYSCALL)。
    Syscall,
    /// セレクタの MOV。
    Selector(SelectorMove),
    /// 記述子の表とシステムのレジスタを調べる命令。
    System(SystemOp),
    /// コードセグメントをまたいで移る命令。
    Far(FarOp),
    /// CPU の機能の表。
    Cpuid,
    /// 時刻のカウンター。
    Rdtsc,
}
