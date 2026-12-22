//! 命令の意味定義: 解読した一つの命令を、幅・オペランド・作用が分かる形で表す。
//!
//! 参照実行器 ([`crate::exec`]) とコンパイラは、どちらもこの表現から出発する。

use crate::alu::{Cond, Shift};
use crate::segmented::SegReg;
use crate::state::{Reg, RegRef, Width};
use sake_isa::MemFault;

pub mod mmx;
pub mod sse;
pub mod x87;

/// メモリのオペランドに足すセグメントの基底。CS・DS・ES・SS の基底は 0 で、区別しない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seg {
    /// 基底 0。
    Flat,
    /// FS。
    Fs,
    /// GS。
    Gs,
}

/// 番地の幅 (0x67 の接頭辞で 16 ビット)。メモリのオペランドの実効アドレスと、文字列命令・LOOP・JCXZ・
/// XLAT の使う ESI・EDI・ECX・EBX の幅を決める。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddrSize {
    /// 32 ビット (接頭辞なし)。
    A32,
    /// 16 ビット (0x67)。実効アドレスは 2^16 で回り、文字列命令は SI・DI・CX を使う。
    A16,
}

impl AddrSize {
    /// 実効アドレスに掛けるマスク。
    ///
    /// # 契約
    /// - 後: 32 ビットなら 0xFFFF_FFFF、16 ビットなら 0xFFFF @test(sake::guests addr16::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self[@a]) -> u32[if a == AddrSize::A32 { 4294967295 } else { 65535 }])]
    pub const fn mask(self) -> u32 {
        match self {
            AddrSize::A32 => 0xFFFF_FFFF,
            AddrSize::A16 => 0xFFFF,
        }
    }

    /// 番地を数えるレジスタ (ESI・EDI・ECX・EBX) のこの幅の部分。
    ///
    /// # 契約
    /// - 後: 32 ビットなら `reg` の全体、16 ビットなら下位 16 ビット @test(sake::guests addr16::the_default_host_matches_windows)
    #[must_use]
    pub const fn reg(self, reg: Reg) -> RegRef {
        match self {
            AddrSize::A32 => RegRef::full(reg),
            AddrSize::A16 => RegRef::low(Width::W16, reg),
        }
    }
}

/// SIB の指標に掛ける倍率の 2 の指数 (0 から 3)。
#[flux_rs::alias(type ScaleBits = u8{v: v < 4})]
pub type ScaleBits = u8;

/// メモリのオペランド: `seg:[(base + index * scale + disp) & addr.mask()]`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemRef {
    /// セグメント。
    pub seg: Seg,
    /// 基底のレジスタ。
    pub base: Option<Reg>,
    /// 指標のレジスタと、掛ける数の 2 の指数 (0 から 3)。
    pub index: Option<(Reg, ScaleBits)>,
    /// 変位。
    pub disp: u32,
    /// 番地の幅。16 ビットなら基底・指標・変位の和を 2^16 で回す。
    pub addr: AddrSize,
}

impl MemRef {
    /// 番地 `addr` そのもの (平らなセグメント、基底・指標なし、32 ビットの番地) を指す相手。
    ///
    /// 篩型で絞らない: 番地は 32 ビットの全ての値をとる
    ///
    /// # 契約
    /// - 後: どのレジスタの値でも、セグメントの基底を足した後の番地が `addr` になる相手 @test(x87_blocks_match_the_reference)
    #[must_use]
    #[flux_rs::sig(fn(u32) -> MemRef)]
    pub const fn absolute(addr: u32) -> MemRef {
        MemRef { seg: Seg::Flat, base: None, index: None, disp: addr, addr: AddrSize::A32 }
    }
}

/// 読み書きできる場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// レジスタ。
    Reg(RegRef),
    /// メモリ。
    Mem(MemRef),
}

/// 読む値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// 場所の内容。
    Place(Place),
    /// 即値 (命令の幅へ符号拡張・切り詰め済み)。
    Imm(u32),
}

/// 二項の算術・論理演算。命令の中の 3 ビットの番号の順。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alu {
    /// 加算。
    Add,
    /// 論理和。
    Or,
    /// キャリーつき加算。
    Adc,
    /// ボローつき減算。
    Sbb,
    /// 論理積。
    And,
    /// 減算。
    Sub,
    /// 排他的論理和。
    Xor,
    /// 比較 (減算のフラグだけ)。
    Cmp,
}

impl Alu {
    /// 命令の中の 3 ビットの番号から決める。
    ///
    /// # 契約
    /// - 後: 3 ビットの番号 `bits & 7` の演算 (0 ADD、1 OR、2 ADC、3 SBB、4 AND、5 SUB、6 XOR、7 CMP) @test(sake-cpu::iced any_bytes_agree_with_iced)
    #[must_use]
    #[flux_rs::spec(fn(bits: u8[@b]) -> Alu[
        if b % 8 == 0 { Alu::Add } else if b % 8 == 1 { Alu::Or } else if b % 8 == 2 { Alu::Adc } else if b % 8 == 3 { Alu::Sbb }
        else if b % 8 == 4 { Alu::And } else if b % 8 == 5 { Alu::Sub } else if b % 8 == 6 { Alu::Xor } else { Alu::Cmp }
    ])]
    pub const fn from_bits(bits: u8) -> Alu {
        match bits % 8 {
            0 => Alu::Add,
            1 => Alu::Or,
            2 => Alu::Adc,
            3 => Alu::Sbb,
            4 => Alu::And,
            5 => Alu::Sub,
            6 => Alu::Xor,
            _ => Alu::Cmp,
        }
    }
}

/// 単項の演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    /// 1 を足す。
    Inc,
    /// 1 を引く。
    Dec,
    /// ビットを反転する。フラグは変えない。
    Not,
    /// 符号を反転する。
    Neg,
}

/// 累算器を使う掛け算・割り算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MulDiv {
    /// 符号なしの掛け算。
    Mul,
    /// 符号つきの掛け算。
    Imul,
    /// 符号なしの割り算。
    Div,
    /// 符号つきの割り算。
    Idiv,
}

/// シフトの回数の出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// 即値。
    Imm(u8),
    /// CL。
    Cl,
}

/// ビット検査の後の操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitOp {
    /// 検査だけ。
    Test,
    /// 1 にする。
    Set,
    /// 0 にする。
    Reset,
    /// 反転する。
    Complement,
}

/// ビット検査のビット番号の出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BitIndex {
    /// レジスタ。メモリが相手なら、幅を超える番号は隣の語を指す。
    Reg(RegRef),
    /// 即値。幅で割った余りを使う。
    Imm(u8),
}

/// フラグを直接変える命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagOp {
    /// CF = 0
    Clc,
    /// CF = 1
    Stc,
    /// CF を反転
    Cmc,
    /// DF = 0
    Cld,
    /// DF = 1
    Std,
}

/// 分岐先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 命令で決まるアドレス。
    Direct(u32),
    /// 場所の内容。
    Indirect(Place),
}

/// ECX を数える分岐。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopKind {
    /// ECX を減らし、0 でなければ分岐。
    Loop,
    /// ECX を減らし、0 でなく ZF = 1 なら分岐。
    Loope,
    /// ECX を減らし、0 でなく ZF = 0 なら分岐。
    Loopne,
    /// ECX が 0 なら分岐 (ECX は変えない)。
    Jecxz,
}

impl LoopKind {
    /// 命令の前の数 `counter` (番地の幅の CX か ECX) と ZF から、命令の後の数と、分岐するかを決める。
    ///
    /// # 契約
    /// - 後: JCXZ・JECXZ は数を変えず、0 なら分岐。他は 1 減らし (番地の幅で回る)、0 でなく ZF の条件も成り立てば分岐 @test(the_reference_interpreter_matches_the_real_cpu)
    ///
    /// 篩型で絞らない: 数は番地の幅で回る値で、添字・長さには使わない
    #[must_use]
    #[flux_rs::spec(fn(Self, counter: u32, zero: bool, addr: AddrSize) -> (u32, bool))]
    pub const fn count(self, counter: u32, zero: bool, addr: AddrSize) -> (u32, bool) {
        let left = counter.wrapping_sub(1) & addr.mask();
        match self {
            LoopKind::Jecxz => (counter, counter == 0),
            LoopKind::Loop => (left, left != 0),
            LoopKind::Loope => (left, left != 0 && zero),
            LoopKind::Loopne => (left, left != 0 && !zero),
        }
    }
}

/// 文字列命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrOp {
    /// `[EDI] = [ESI]`
    Movs,
    /// `[ESI]` と `[EDI]` を比べる。
    Cmps,
    /// `[EDI] = 累算器`
    Stos,
    /// `累算器 = [ESI]`
    Lods,
    /// 累算器と `[EDI]` を比べる。
    Scas,
}

/// 文字列命令の繰り返し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rep {
    /// 一度だけ。
    None,
    /// ECX が 0 になるまで (比較では ZF = 1 の間)。
    Rep,
    /// ECX が 0 になるまで、ZF = 0 の間 (比較だけ)。
    Repne,
}

impl StrOp {
    /// 回ごとに (ESI, EDI) を進めるか。
    ///
    /// # 契約
    /// - 後: 回ごとに (ESI, EDI) を進めるか (MOVS・CMPS は両方、STOS・SCAS は EDI だけ、LODS は ESI だけ) @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    pub const fn pointers(self) -> (bool, bool) {
        match self {
            StrOp::Movs | StrOp::Cmps => (true, true),
            StrOp::Stos | StrOp::Scas => (false, true),
            StrOp::Lods => (true, false),
        }
    }

    /// 繰り返しを続けるための ZF の値 (ECX が 0 でないことに加えて)。比べる命令の REP なら 1、
    /// REPNE なら 0。それ以外は ZF を見ない。
    ///
    /// # 契約
    /// - 拒む: 比べる命令でないか、繰り返さないなら `None` (ZF を見ない)
    /// - 後: 繰り返しを続けるための ZF の値 (比べる命令の REP なら 1、REPNE なら 0) @test(the_reference_interpreter_matches_the_real_cpu)
    #[must_use]
    pub const fn repeat_while(self, rep: Rep) -> Option<bool> {
        match (self, rep) {
            (StrOp::Cmps | StrOp::Scas, Rep::Rep) => Some(true),
            (StrOp::Cmps | StrOp::Scas, Rep::Repne) => Some(false),
            (StrOp::Cmps | StrOp::Scas, Rep::None) | (StrOp::Movs | StrOp::Stos | StrOp::Lods, _) => None,
        }
    }
}

impl Op {
    /// この命令の実行で起きたメモリアクセスの失敗 `fault` を報せる形。読んで書き戻す命令の読み出しの失敗は、実機と
    /// 同じく書き込みの失敗にする (参照実行器と翻訳した実行の両方がこれを通す)。
    ///
    /// # 契約
    /// - 後: 読んで書き戻す命令で読み出しの失敗なら書き込みの失敗、他はそのまま @test(sake::guests addr16::the_default_host_matches_windows)
    #[must_use]
    pub fn reported(self, fault: MemFault) -> MemFault {
        if self.writes_back_memory() { fault.of_update() } else { fault }
    }

    /// メモリのオペランドを読んで同じ場所へ書き戻す命令 (読み・変え・書く) か。実機はこの命令の読み出しの
    /// 失敗も書き込みの失敗として報せる (guest/addr16.golden の bts.far)。
    ///
    /// # 契約
    /// - 後: 演算の宛先 (CMP を除く)・単項・シフト・二重シフト・BTS・BTR・BTC・XCHG・XADD・CMPXCHG がメモリなら、CMPXCHG8B ならいつも `true` @test(sake::guests addr16::the_default_host_matches_windows)
    #[must_use]
    pub const fn writes_back_memory(self) -> bool {
        let place = match self {
            Op::Alu { op, dst, .. } => match op {
                Alu::Cmp => return false,
                Alu::Add | Alu::Or | Alu::Adc | Alu::Sbb | Alu::And | Alu::Sub | Alu::Xor => dst,
            },
            Op::Unary { dst, .. } | Op::Shift { dst, .. } | Op::DoubleShift { dst, .. } | Op::Xadd { dst, .. } | Op::Cmpxchg { dst, .. } => dst,
            Op::Cmpxchg8b { .. } => return true,
            Op::Xchg { a, .. } => a,
            Op::Bit { op, base, .. } => match op {
                BitOp::Test => return false,
                BitOp::Set | BitOp::Reset | BitOp::Complement => base,
            },
            Op::Test { .. }
            | Op::Mov { .. }
            | Op::MovExtend { .. }
            | Op::Lea { .. }
            | Op::MulDiv { .. }
            | Op::Imul { .. }
            | Op::BitScan { .. }
            | Op::Bswap { .. }
            | Op::Setcc { .. }
            | Op::Cmov { .. }
            | Op::Push { .. }
            | Op::Pop { .. }
            | Op::Pushad { .. }
            | Op::Popad { .. }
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
            | Op::Leave
            | Op::Str { .. }
            | Op::Nop
            | Op::Trap(_)
            | Op::Into
            | Op::X87(_)
            | Op::Sse(_)
            | Op::Mmx(_)
            | Op::Cpuid
            | Op::Rdtsc
            | Op::StoreSegment { .. }
            | Op::LoadSegment { .. } => return false,
        };
        matches!(place, Place::Mem(_))
    }
}

/// CPU の例外と、ソフトウェア割り込み。ゲストへどう渡すかは Personality が決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    /// 0 で割った、または商が収まらない (#DE)。EIP は命令の先頭。
    DivideError(crate::alu::DivideError),
    /// 命令として定義されていない (#UD)。EIP は命令の先頭。
    InvalidOpcode,
    /// 利用者のコードには許されない命令 (#GP)。EIP は命令の先頭。
    Privileged,
    /// 15 バイトを超える命令 (#GP)。EIP は命令の先頭。
    TooLong,
    /// `INT3`。EIP は命令の次。
    Breakpoint,
    /// `INTO` で OF = 1 だった。EIP は命令の次。
    Overflow,
    /// `INT n`。EIP は命令の次。
    Interrupt(u8),
    /// TF = 1 で一命令を実行した (#DB)。EIP は次の命令。
    SingleStep,
    /// 隠していない x87 の例外が待つところで、待つ x87 の命令を始めた (#MF)。EIP は命令の先頭で、
    /// 状態は命令の前のまま。
    FloatError(crate::fpu::FloatPending),
    /// SSE の命令が隠していない例外を起こした (#XM)。値は起きた例外のうち隠していないもの (MXCSR の並び)。
    /// EIP は命令の先頭で、XMM と書き込みは命令の前のまま (MXCSR のフラグだけ立つ)。
    SimdError(crate::f80::Exceptions),
    /// 利用者のコードに許された命令が、揃っていない番地 (揃った番地を求める SSE の命令) か MXCSR の予約のビット
    /// (LDMXCSR・FXRSTOR)、空のセグメントを通したメモリの読み書きで #GP を起こした。EIP は命令の先頭で、状態は命令の前のまま。
    Protection,
}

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
        signed: bool,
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
    /// スタックへ積む。
    Push {
        /// 値。
        src: Value,
    },
    /// スタックから下ろす。
    Pop {
        /// 宛先。
        dst: Place,
    },
    /// 8 つのレジスタ (`narrow` なら下の 16 ビット) を積む。
    Pushad {
        /// 0x66 の接頭辞で 16 ビットになる (PUSHA)。
        narrow: bool,
    },
    /// 8 つのレジスタ (`narrow` なら下の 16 ビット) を下ろす (ESP は捨てる)。
    Popad {
        /// 0x66 の接頭辞で 16 ビットになる (POPA)。
        narrow: bool,
    },
    /// EFLAGS (`narrow` なら下の 16 ビットの FLAGS) を積む。
    Pushf {
        /// 0x66 の接頭辞で 16 ビットになる (PUSHFW)。
        narrow: bool,
    },
    /// EFLAGS (`narrow` なら下の 16 ビットの FLAGS) を下ろす。
    Popf {
        /// 0x66 の接頭辞で 16 ビットになる (POPFW)。
        narrow: bool,
    },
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
    /// MOV r/m, SegReg: セレクタ `src` を書く。宛先がレジスタなら幅 `width` へ 0 で広げ、メモリなら 16 ビットだけ書く。
    StoreSegment {
        /// 書くレジスタの幅 (メモリなら常に 16 ビット)。
        width: Width,
        /// 書く場所。
        dst: Place,
        /// 読むセグメントレジスタ。
        src: SegReg,
    },
    /// MOV SegReg, r/m16: 16 ビットのセレクタを読む。記述子の表は OS が持つので、参照実行器は命令の前の状態のまま
    /// [`crate::exec::Exit::LoadSegment`] で止まり、実行の統括が [`crate::Cpu::load_segment`] で終える。
    LoadSegment {
        /// 書くセグメントレジスタ (CS は書けない)。
        dst: SegReg,
        /// 読む場所。
        src: Place,
    },
}

/// 命令の読み書きが、他の CPU から一つの不可分な操作に見えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Atomicity {
    /// 普通の命令 (読み出しと書き込みの間に他の CPU が書いてよい)。
    Plain,
    /// LOCK の付いた命令か、メモリと交換する XCHG (暗に LOCK)。メモリを読んで書き換える一組が
    /// 不可分で、前後の読み書きとの順序も保つ (完全なバリア)。
    Locked,
}

/// 解読した命令と、その長さ。
#[flux_rs::refined_by(len: int)]
#[flux_rs::invariant(1 <= len && len <= 15)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inst {
    /// 命令のバイト数 (1 から 15)。
    #[flux_rs::field(u8[len])]
    pub len: u8,
    /// 命令。
    pub op: Op,
    /// 不可分か (逐次の実行では意味は変わらない。並べて動かすときに要る)。
    pub atomicity: Atomicity,
    /// セグメントを替える接頭辞 (無ければ平ら)。メモリに触れない命令に付いていても残す。
    pub seg: Seg,
}

impl Inst {
    /// 長さ `len` バイトの命令 `op` (解読し直さずに命令を組み立てる側が使う)。
    ///
    /// # 契約
    /// - 拒む: `len` が 1 から [`crate::decode::MAX_LEN`] でなければ `None`
    /// - 後: 長さ `len`、命令 `op`、不可分さ `atomicity`、セグメントを替える接頭辞の無い命令 @test(sake-cpu::decode an_instruction_is_built_only_with_a_decodable_length)
    ///
    /// 篩型で絞らない: 長さはどの値でも (1 から 15 でなければ拒む)
    #[must_use]
    #[flux_rs::spec(fn(u8, Op, Atomicity) -> Option<Inst>)]
    pub const fn new(len: u8, op: Op, atomicity: Atomicity) -> Option<Inst> {
        if len == 0 || len > crate::decode::MAX_LEN {
            return None;
        }
        Some(Inst { len, op, atomicity, seg: Seg::Flat })
    }
}
