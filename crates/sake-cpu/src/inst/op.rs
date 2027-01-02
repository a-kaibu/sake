//! 解読した一つの命令の形と、その大きさの上限。

use sake_isa::Sign;
use crate::alu::{Cond, Shift};
use crate::state::{Reg, RegRef, Width};
use crate::inst::mmx;
use crate::inst::sse;
use crate::inst::x87;
use super::{SelectorMove, StackOp, AddrSize, Alu, BitIndex, BitOp, Count, FlagOp, LoopKind, MemRef, MulDiv, Place, Rep, Seg, StrOp, Target, Trap, Unary, Value};

/// 解読した命令の大きさの上限 (バイト)。解読と実行は命令ごとに `Op` を写すので、どの形を足しても
/// これを超えない (SSE の移す命令に二つの `Xmm` を持たせて 28 から 32 になり、参照実行器が 7% 遅くなった)。
pub const OP_BYTES: usize = 28;

const _: () = assert!(core::mem::size_of::<Op>() <= OP_BYTES);

/// 一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// 二項演算。`Cmp` は結果を書かない。
    Alu {
        /// 演算。
        op: Alu,
        /// 幅。
        width: Width,
        /// 左辺と結果の場所。
        dst: Place,
        /// 右辺。
        src: Value,
    },
    /// 論理積のフラグだけを求める。
    Test {
        /// 幅。
        width: Width,
        /// 左辺。
        a: Place,
        /// 右辺。
        b: Value,
    },
    /// 代入。
    Mov {
        /// 幅。
        width: Width,
        /// 宛先。
        dst: Place,
        /// 値。
        src: Value,
    },
    /// 狭い値を広げて代入する。
    MovExtend {
        /// 符号拡張か (そうでなければ 0 拡張)。
        sign: Sign,
        /// 宛先の幅。
        width: Width,
        /// 値の幅。
        from: Width,
        /// 宛先。
        dst: RegRef,
        /// 値。
        src: Place,
    },
    /// 実効アドレス (セグメントの基底は足さない) を代入する。
    Lea {
        /// 宛先。
        dst: RegRef,
        /// アドレスの式。
        mem: MemRef,
    },
    /// 交換。
    Xchg {
        /// 幅。
        width: Width,
        /// 一方。
        a: Place,
        /// 他方。
        b: RegRef,
    },
    /// 単項演算。
    Unary {
        /// 演算。
        op: Unary,
        /// 幅。
        width: Width,
        /// 場所。
        dst: Place,
    },
    /// 累算器を使う掛け算・割り算。
    MulDiv {
        /// 演算。
        op: MulDiv,
        /// 幅。
        width: Width,
        /// 掛ける数、または割る数。
        src: Place,
    },
    /// 切り詰める符号つきの掛け算: `dst = a * b` (`b` が無ければ `dst * a`)。
    Imul {
        /// 幅。
        width: Width,
        /// 宛先。
        dst: RegRef,
        /// 掛けられる数。
        a: Place,
        /// 即値の掛ける数。
        b: Option<u32>,
    },
    /// シフト・回転。
    Shift {
        /// 種類。
        op: Shift,
        /// 幅。
        width: Width,
        /// 場所。
        dst: Place,
        /// 回数。
        count: Count,
    },
    /// 二つの値をつないだシフト。
    DoubleShift {
        /// 左か。
        left: bool,
        /// 幅。
        width: Width,
        /// 場所。
        dst: Place,
        /// 空いたビットを埋める値。
        src: RegRef,
        /// 回数。
        count: Count,
    },
    /// ビット検査。
    Bit {
        /// 検査の後の操作。
        op: BitOp,
        /// 幅。
        width: Width,
        /// ビット列。
        base: Place,
        /// ビット番号。
        index: BitIndex,
    },
    /// 最も下 (上) の 1 のビットを探す。
    BitScan {
        /// 上から探すか。
        reverse: bool,
        /// 幅。
        width: Width,
        /// 宛先。
        dst: RegRef,
        /// 調べる値。
        src: Place,
    },
    /// バイトの並びを反転する。
    Bswap {
        /// レジスタ。
        reg: Reg,
    },
    /// 交換して加算。
    Xadd {
        /// 幅。
        width: Width,
        /// 和の場所。
        dst: Place,
        /// 元の値を受け取るレジスタ。
        src: RegRef,
    },
    /// 比較して交換。
    Cmpxchg {
        /// 幅。
        width: Width,
        /// 比べる場所。
        dst: Place,
        /// 等しいときに書く値。
        src: RegRef,
    },
    /// EDX:EAX と 64 ビットの場所を比べ、等しければ ECX:EBX を書いて ZF を立て、違えば場所の値を EDX:EAX へ読んで ZF を下ろす (場所へは
    /// どちらでも書く)。
    Cmpxchg8b {
        /// 比べる場所。
        mem: MemRef,
    },
    /// 条件を 0 か 1 として書く。
    Setcc {
        /// 条件。
        cond: Cond,
        /// 宛先 (8 ビット)。
        dst: Place,
    },
    /// 条件が成り立てば代入する。値は成り立たなくても読む。
    Cmov {
        /// 条件。
        cond: Cond,
        /// 幅。
        width: Width,
        /// 宛先。
        dst: RegRef,
        /// 値。
        src: Place,
    },
    /// スタックへの積み下ろし。
    Stack(StackOp),
    /// AH へフラグの下位 8 ビットを入れる。
    Lahf,
    /// AH からフラグの下位 8 ビットを入れる。
    Sahf,
    /// フラグを直接変える。
    Flag(FlagOp),
    /// 累算器の下位半分を符号拡張する (CWDE。`narrow` なら AL を AX へ広げる CBW)。
    Extend {
        /// 16 ビットの形か。
        narrow: bool,
    },
    /// 累算器の符号を上位のレジスタへ広げる (CDQ。`narrow` なら AX から DX への CWD)。
    SignSplit {
        /// 16 ビットの形か。
        narrow: bool,
    },
    /// `AL = seg:[EBX + AL]`
    Xlat {
        /// セグメント。
        seg: Seg,
        /// 番地の幅 (16 ビットなら BX + AL を 2^16 で回す)。
        addr: AddrSize,
    },
    /// 呼び出し。
    Call {
        /// 呼び出し先。
        target: Target,
    },
    /// 分岐。
    Jmp {
        /// 分岐先。
        target: Target,
    },
    /// 条件つき分岐。
    Jcc {
        /// 条件。
        cond: Cond,
        /// 分岐先。
        target: u32,
    },
    /// ECX を数える分岐。
    Loop {
        /// 種類。
        kind: LoopKind,
        /// 分岐先。
        target: u32,
        /// 番地の幅 (16 ビットなら ECX でなく CX を数える)。
        addr: AddrSize,
    },
    /// 復帰。その後 `pop` バイトの引数を捨てる。
    Ret {
        /// 捨てるバイト数。
        pop: u16,
    },
    /// `ESP = EBP` の後に EBP を下ろす。
    Leave,
    /// 文字列命令。
    Str {
        /// 種類。
        op: StrOp,
        /// 幅。
        width: Width,
        /// 繰り返し。
        rep: Rep,
        /// 読む側 (`[ESI]`) のセグメント。
        seg: Seg,
        /// 番地の幅 (16 ビットなら ESI・EDI・ECX でなく SI・DI・CX を使う)。
        addr: AddrSize,
    },
    /// 何もしない。
    Nop,
    /// 必ず例外・割り込みになる命令。
    Trap(Trap),
    /// OF = 1 なら [`Trap::Overflow`]。
    Into,
    /// x87 の命令。
    X87(x87::X87),
    /// SSE・SSE2 の命令。
    Sse(sse::Sse),
    /// MMX の命令 (MM レジスタを読み書きする命令と EMMS)。
    Mmx(mmx::Mmx),
    /// CPUID: EAX の番号の CPU の機能の表を EAX・EBX・ECX・EDX へ書く (sake-cpu の決まった表)。
    Cpuid,
    /// RDTSC: 時刻の刻みの数を EDX:EAX へ書く。時計は実行器の外にあるので、参照実行器は命令の前の状態のまま
    /// [`crate::exec::Exit::TimeStamp`] で止まり、実行の統括が書いて次の命令へ進める。
    Rdtsc,
    /// セグメントレジスタのセレクタの読み書き。
    Selector(SelectorMove),
}
