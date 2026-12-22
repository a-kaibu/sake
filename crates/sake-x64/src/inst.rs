//! 命令の意味定義: 解読した一つの命令を、幅・オペランド・作用が分かる形で表す。
//!
//! 32 ビットの x86 と意味が同じ小さな種類 (演算・条件・文字列の種類など) は sake-cpu のものを使う。

use sake_cpu::alu::{Cond, DivideError, Shift};
use sake_cpu::f80::Exceptions;
use sake_cpu::fpu::FloatPending;
use sake_cpu::inst::mmx::Mmx;
use sake_cpu::inst::x87::X87;
pub use sake_cpu::inst::{Alu, Atomicity, BitOp, Count, FlagOp, LoopKind, MulDiv, Rep, Seg, StrOp, Unary};

use sake_isa::{Addr64, MemFault};

pub mod sse;

use self::sse::Sse;

use crate::state::{Reg, RegRef, Width, XmmReg};

/// MMX の命令の、MM でないレジスタの相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Other {
    /// 汎用レジスタ。[`Mmx::FromXmm`] と [`Mmx::ToXmm`] では、XMM の下の 64 ビットの代わりになる (REX.W つきの MOVQ)。
    Gpr(Reg),
    /// XMM レジスタ。
    Xmm(XmmReg),
}

/// 番地の幅 (0x67 の接頭辞で 32 ビットになる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddrSize {
    /// 64 ビット。
    A64,
    /// 32 ビット。計算した番地の上の 32 ビットは 0。
    A32,
}

impl AddrSize {
    /// 番地とカウンターのレジスタを読み書きする幅。
    ///
    /// # 契約
    /// - 後: 64 ビットなら W64、32 ビットなら W32 @test(random_instructions_match_the_cpu)
    #[must_use]
    pub const fn width(self) -> Width {
        match self {
            AddrSize::A64 => Width::W64,
            AddrSize::A32 => Width::W32,
        }
    }
}

/// メモリのオペランドの基準。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    /// 無し (変位だけか、添字と変位)。
    None,
    /// レジスタ。
    Reg(Reg),
    /// 次の命令の番地 (RIP 相対)。
    Rip,
}

/// メモリのオペランド: 基準 + 添字 × 2^scale + 変位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemRef {
    /// 足すセグメントの基底。CS・DS・ES・SS の接頭辞は 64 ビットモードでは働かない。
    pub seg: Seg,
    /// 基準。
    pub base: Base,
    /// 添字のレジスタと、倍率の 2 の冪 (0 から 3)。
    pub index: Option<(Reg, u8)>,
    /// 変位 (64 ビットへ符号拡張したもの)。
    pub disp: u64,
    /// 番地の幅。
    pub addr: AddrSize,
}

/// 値を読み書きする場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// レジスタ。
    Reg(RegRef),
    /// メモリ。
    Mem(MemRef),
}

/// 読むだけのオペランド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// 場所の値。
    Place(Place),
    /// 即値 (64 ビットへ符号拡張したもの。命令の幅の分だけ使う)。
    Imm(u64),
}

/// ビット検査のビットの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitIndex {
    /// レジスタの値 (メモリが相手なら、符号つきで離れた語まで指す)。
    Reg(RegRef),
    /// 即値 (幅の中で回る)。
    Imm(u8),
}

/// 分岐先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 決まった番地。
    Direct(u64),
    /// 場所の 64 ビットの値。
    Indirect(Place),
}

/// CPU の例外とソフトウェア割り込み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    /// 割り算の誤り (#DE)。
    DivideError(DivideError),
    /// 定義されていない命令 (#UD)。
    InvalidOpcode,
    /// 利用者のコードに許されない命令 (#GP)。
    Privileged,
    /// 15 バイトを超える命令 (#GP)。
    TooLong,
    /// 正準でない番地、CMPXCHG16B・MOVAPS などの揃っていない番地、MXCSR の予約のビット (#GP)。
    Protection,
    /// 正準でないスタックの番地 (#SS)。RSP・RBP を基準にするオペランドと、スタックの操作で起きる。
    Stack,
    /// 隠していない SSE の浮動小数点の例外 (#XM)。値は起きた例外で、MXCSR のフラグは立っている。
    SimdError(Exceptions),
    /// 隠していない x87 の浮動小数点の例外が待っているときに、待つ命令を始めようとした (#MF)。
    FloatError(FloatPending),
    /// INT3 (#BP)。命令は完了している。
    Breakpoint,
    /// INT n。命令は完了している。
    Interrupt(u8),
    /// 一命令ごとのトラップ (#DB)。命令は完了している。
    SingleStep,
}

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
        signed: bool,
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
    /// 立っているビットを数える (POPCNT)。
    Popcnt {
        /// 幅。
        width: Width,
        /// 書くレジスタ。
        dst: Reg,
        /// 値。
        src: Place,
    },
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
    /// 積む。
    Push {
        /// 幅 (16 か 64)。
        width: Width,
        /// 値。
        src: Value,
    },
    /// 下ろす。
    Pop {
        /// 幅 (16 か 64)。
        width: Width,
        /// 書く場所。
        dst: Place,
    },
    /// フラグを積む (PUSHFQ・PUSHFW)。
    Pushf {
        /// 幅 (16 か 64)。
        width: Width,
    },
    /// フラグを下ろす (POPFQ・POPFW)。
    Popf {
        /// 幅 (16 か 64)。
        width: Width,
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
    /// 呼び出し。
    Call {
        /// 分岐先。
        target: Target,
    },
    /// 分岐。
    Jmp {
        /// 分岐先。
        target: Target,
    },
    /// 条件つきの分岐。
    Jcc {
        /// 条件。
        cond: Cond,
        /// 分岐先。
        target: u64,
    },
    /// RCX (ECX) を使う分岐。
    Loop {
        /// 種類。
        kind: LoopKind,
        /// 分岐先。
        target: u64,
        /// カウンターの幅。
        addr: AddrSize,
    },
    /// 復帰。
    Ret {
        /// 戻り先を下ろした後に、さらに進めるバイト数。
        pop: u16,
    },
    /// スタックの枠を畳む (LEAVE)。
    Leave {
        /// 幅 (16 か 64)。
        width: Width,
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
    /// 何もしない (NOP・PAUSE・PREFETCH・ENDBR64)。
    Nop,
    /// SSE・SSE2 の命令。
    Sse(Sse),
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
    /// CPU の機能の表。
    Cpuid,
    /// 時刻のカウンター。
    Rdtsc,
}

impl Op {
    /// メモリのオペランドを読んで同じ場所へ書き戻す命令か。CPU はこの命令の読み出しの失敗も書き込みの失敗として報せる。
    ///
    /// # 契約
    /// - 後: 演算の宛先 (CMP を除く)・単項・シフト・二重シフト・BTS・BTR・BTC・XCHG・XADD・CMPXCHG・CMPXCHG16B がメモリなら `true` @test(random_instructions_match_the_cpu)
    #[must_use]
    pub const fn writes_back_memory(self) -> bool {
        let place = match self {
            Op::Alu { op: Alu::Add | Alu::Or | Alu::Adc | Alu::Sbb | Alu::And | Alu::Sub | Alu::Xor, dst, .. }
            | Op::Unary { dst, .. }
            | Op::Shift { dst, .. }
            | Op::DoubleShift { dst, .. }
            | Op::Xadd { dst, .. }
            | Op::Cmpxchg { dst, .. } => dst,
            Op::Xchg { a, .. } => a,
            Op::Bit { op: BitOp::Set | BitOp::Reset | BitOp::Complement, base, .. } => base,
            Op::CmpxchgPair { mem, .. } => Place::Mem(mem),
            Op::Alu { op: Alu::Cmp, .. }
            | Op::Bit { op: BitOp::Test, .. }
            | Op::Test { .. }
            | Op::Mov { .. }
            | Op::MovExtend { .. }
            | Op::Lea { .. }
            | Op::MulDiv { .. }
            | Op::Imul { .. }
            | Op::BitScan { .. }
            | Op::Popcnt { .. }
            | Op::Bswap { .. }
            | Op::Setcc { .. }
            | Op::Cmov { .. }
            | Op::Push { .. }
            | Op::Pop { .. }
            | Op::Pushf { .. }
            | Op::Popf { .. }
            | Op::Lahf
            | Op::Sahf
            | Op::Flag(_)
            | Op::Extend { .. }
            | Op::SignSplit { .. }
            | Op::Xlat { .. }
            | Op::Call { .. }
            | Op::Jmp { .. }
            | Op::Jcc { .. }
            | Op::Loop { .. }
            | Op::Ret { .. }
            | Op::Leave { .. }
            | Op::Str { .. }
            | Op::Nop
            | Op::Sse(_)
            | Op::X87 { .. }
            | Op::Mmx { .. }
            | Op::Trap(_)
            | Op::Syscall
            | Op::Cpuid
            | Op::Rdtsc => return false,
        };
        matches!(place, Place::Mem(_))
    }

    /// LOCK の接頭辞を付けられる命令か (書き戻す命令のうち、シフトの他)。
    ///
    /// # 契約
    /// - 後: 演算・単項・BTS・BTR・BTC・XCHG・XADD・CMPXCHG・CMPXCHG16B でメモリへ書き戻すなら `true` @test(sake-x64::iced any_bytes_agree_with_iced)
    #[must_use]
    pub const fn lockable(self) -> bool {
        self.writes_back_memory() && !matches!(self, Op::Shift { .. } | Op::DoubleShift { .. })
    }

    /// この命令の実行で起きたメモリアクセスの失敗 `fault` を報せる形。書き戻す命令の読み出しの失敗は書き込みの失敗にする。
    ///
    /// # 契約
    /// - 後: 書き戻す命令で読み出しの失敗なら書き込みの失敗、他はそのまま @test(random_instructions_match_the_cpu)
    #[must_use]
    pub fn reported(self, fault: MemFault<Addr64>) -> MemFault<Addr64> {
        if self.writes_back_memory() { fault.of_update() } else { fault }
    }
}

/// 解読した命令。
#[flux_rs::refined_by(len: int)]
#[flux_rs::invariant(1 <= len && len <= 15)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inst {
    /// 長さ (1 から 15 バイト)。
    #[flux_rs::field(u8[len])]
    pub len: u8,
    /// 作用。
    pub op: Op,
    /// 不可分か。
    pub atomicity: Atomicity,
}
