//! 命令の意味の型。解読器が作り、参照実行器と翻訳器が読む。
//!
//! 別名 (MOV・CMP・LSL の即値など) は元の命令として表す。即値は解読の時に計算し終えた値で持つので、
//! 読む側は欄の組み立てを知らなくてよい。

use crate::state::{Gpr, Nzcv, Size, Span};

mod float;
mod vector;

pub use self::float::{Float, FloatOp, FloatUnary};
pub use self::vector::{
    Arrange, Lane, LaneOp, LaneUnary, Layout, LongOp, Permute, Saturate, Second, Shape, ShiftOp, Vector, VectorLogic, VectorMemory, ZeroTest,
};

/// シフトの種類 (命令の中の 2 ビットの番号の順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    /// 左。
    Lsl,
    /// 論理右。
    Lsr,
    /// 算術右。
    Asr,
    /// 右回し。
    Ror,
}

/// 拡張レジスタのオペランドの広げ方 (命令の中の 3 ビットの番号の順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extend {
    /// 下位 8 ビットを 0 で広げる。
    Uxtb,
    /// 下位 16 ビットを 0 で広げる。
    Uxth,
    /// 下位 32 ビットを 0 で広げる。
    Uxtw,
    /// 64 ビットのまま。
    Uxtx,
    /// 下位 8 ビットを符号で広げる。
    Sxtb,
    /// 下位 16 ビットを符号で広げる。
    Sxth,
    /// 下位 32 ビットを符号で広げる。
    Sxtw,
    /// 64 ビットのまま。
    Sxtx,
}

/// 条件 (命令の中の 4 ビットの番号の順。14 と 15 はどちらも常に成り立つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cond {
    /// 等しい。
    Eq,
    /// 等しくない。
    Ne,
    /// 符号なしで大きいか等しい (C が 1)。
    Hs,
    /// 符号なしで小さい。
    Lo,
    /// 負。
    Mi,
    /// 負でない。
    Pl,
    /// 桁あふれした。
    Vs,
    /// 桁あふれしない。
    Vc,
    /// 符号なしで大きい。
    Hi,
    /// 符号なしで小さいか等しい。
    Ls,
    /// 符号つきで大きいか等しい。
    Ge,
    /// 符号つきで小さい。
    Lt,
    /// 符号つきで大きい。
    Gt,
    /// 符号つきで小さいか等しい。
    Le,
    /// 常に成り立つ。
    Always,
}

/// メモリか CRC の一つの要素の大きさ (命令の中の 2 ビットの番号の順)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemSize {
    /// 1 バイト。
    B1,
    /// 2 バイト。
    B2,
    /// 4 バイト。
    B4,
    /// 8 バイト。
    B8,
}

impl MemSize {
    /// 触れる大きさ。
    ///
    /// # 契約
    /// - 後: 同じバイト数の [`Span`] @test(sake-arm64::arm64 oracle::every_recorded_case_matches_the_model_of_arm)
    #[flux_rs::spec(fn(Self) -> Span)]
    #[must_use]
    pub const fn span(self) -> Span {
        match self {
            MemSize::B1 => Span::B1,
            MemSize::B2 => Span::B2,
            MemSize::B4 => Span::B4,
            MemSize::B8 => Span::B8,
        }
    }
}

/// CRC-32 の多項式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrcPoly {
    /// CRC32 (0x04C11DB7)。
    Ieee,
    /// CRC32C (0x1EDC6F41)。
    Castagnoli,
}

/// 足し算か引き算か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddSub {
    /// 足す。
    Add,
    /// 引く。
    Sub,
}

/// ビットごとの演算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logic {
    /// 積。
    And,
    /// 和。
    Orr,
    /// 排他的和。
    Eor,
}

/// 条件フラグを書くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetFlags {
    /// 変えない。
    Keep,
    /// 結果のフラグを書く。
    Write,
}

/// 二つ目のオペランド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operand {
    /// 即値 (幅に切り詰めた後の値)。
    Imm(u64),
    /// ずらしたレジスタ。
    Shifted {
        /// レジスタ。
        reg: Gpr,
        /// 種類。
        shift: Shift,
        /// 量 (幅のビット数より小さい)。
        amount: u32,
    },
    /// 広げてずらしたレジスタ。
    Extended {
        /// レジスタ。
        reg: Gpr,
        /// 広げ方。
        extend: Extend,
        /// 左へずらす量 (0 から 4)。
        amount: u32,
    },
}

/// 16 ビットの即値の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveWide {
    /// 残りを 1 で埋め、即値のビットを反転する (MOVN)。
    Not,
    /// 残りを 0 で埋める (MOVZ)。
    Zero,
    /// 残りを元の値のままにする (MOVK)。
    Keep,
}

/// ビット欄の移動の、欄の外の埋め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldFill {
    /// 欄の符号で上を埋め、下は 0 (SBFM)。
    Sign,
    /// 元の書き込み先の値を残す (BFM)。
    Keep,
    /// 0 で埋める (UBFM)。
    Zero,
}

/// 一つのレジスタの並べ替えと数え上げ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    /// ビットを逆の順に並べる (RBIT)。
    ReverseBits,
    /// 16 ビットごとにバイトを逆の順に並べる (REV16)。
    ReverseBytesIn16,
    /// 32 ビットごとにバイトを逆の順に並べる (X の REV32)。
    ReverseBytesIn32,
    /// 全体のバイトを逆の順に並べる (REV)。
    ReverseBytes,
    /// 上から続く 0 の数 (CLZ)。
    LeadingZeros,
    /// 最上位のビットの下に続く、同じビットの数 (CLS)。
    LeadingSigns,
}

/// 条件が成り立たないときに、二つ目のレジスタへ施すこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Otherwise {
    /// そのまま (CSEL)。
    Same,
    /// 1 を足す (CSINC)。
    Increment,
    /// ビットを反転する (CSINV)。
    Invert,
    /// 符号を反転する (CSNEG)。
    Negate,
}

/// 条件つき比較の二つ目のオペランド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareWith {
    /// レジスタ。
    Reg(Gpr),
    /// 即値 (0 から 31)。
    Imm(u64),
}

/// レジスタの値へ飛ぶ命令の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumpKind {
    /// 飛ぶだけ (BR)。
    Jump,
    /// 戻り先を X30 に書く (BLR)。
    Call,
    /// 関数から戻る (RET。動作は飛ぶだけで、分岐の予測への知らせが違う)。
    Return,
}

/// 値を計算する命令 (レジスタとフラグだけを読み書きする)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Data {
    /// PC から `offset` 離れた番地 (ADR)。`page` なら PC の下位 12 ビットを落としてから足す (ADRP)。
    Address {
        /// 書き込み先。
        rd: Gpr,
        /// PC の頁から数えるか。
        page: bool,
        /// 足す量 (2 の補数)。
        offset: u64,
    },
    /// 足し算・引き算。
    AddSub {
        /// 種類。
        op: AddSub,
        /// 幅。
        size: Size,
        /// フラグを書くか。
        flags: SetFlags,
        /// 書き込み先。
        rd: Gpr,
        /// 一つ目。
        rn: Gpr,
        /// 二つ目。
        rhs: Operand,
    },
    /// 桁上がりつきの足し算・引き算 (ADC・SBC)。
    AddSubCarry {
        /// 種類。
        op: AddSub,
        /// 幅。
        size: Size,
        /// フラグを書くか。
        flags: SetFlags,
        /// 書き込み先。
        rd: Gpr,
        /// 一つ目。
        rn: Gpr,
        /// 二つ目。
        rm: Gpr,
    },
    /// ビットごとの演算。
    Logic {
        /// 種類。
        op: Logic,
        /// 幅。
        size: Size,
        /// フラグを書くか。
        flags: SetFlags,
        /// 二つ目を反転してから使うか (BIC・ORN・EON)。
        invert: bool,
        /// 書き込み先。
        rd: Gpr,
        /// 一つ目。
        rn: Gpr,
        /// 二つ目。
        rhs: Operand,
    },
    /// 16 ビットの即値を置く。
    MoveWide {
        /// 置き方。
        op: MoveWide,
        /// 幅。
        size: Size,
        /// 書き込み先。
        rd: Gpr,
        /// 即値 (16 ビット)。
        imm: u64,
        /// 置く位置 (0・16・32・48)。
        shift: u32,
    },
    /// ビット欄の移動。
    Bitfield {
        /// 欄の外の埋め方。
        fill: FieldFill,
        /// 幅。
        size: Size,
        /// 書き込み先。
        rd: Gpr,
        /// 元。
        rn: Gpr,
        /// 右へ回す量。
        immr: u32,
        /// 元の欄の一番上のビット。
        imms: u32,
    },
    /// 二つのレジスタをつないだ値の途中を取る (EXTR)。
    Extract {
        /// 幅。
        size: Size,
        /// 書き込み先。
        rd: Gpr,
        /// 上位。
        rn: Gpr,
        /// 下位。
        rm: Gpr,
        /// 取り始めるビット。
        lsb: u32,
    },
    /// レジスタの量だけずらす。
    ShiftBy {
        /// 種類。
        shift: Shift,
        /// 幅。
        size: Size,
        /// 書き込み先。
        rd: Gpr,
        /// 値。
        rn: Gpr,
        /// 量 (幅のビット数を法とする)。
        rm: Gpr,
    },
    /// 割り算。
    Divide {
        /// 符号つきか。
        signed: bool,
        /// 幅。
        size: Size,
        /// 書き込み先。
        rd: Gpr,
        /// 被除数。
        rn: Gpr,
        /// 除数。
        rm: Gpr,
    },
    /// CRC-32 を進める。
    Crc {
        /// 多項式。
        poly: CrcPoly,
        /// 読む大きさ。
        width: MemSize,
        /// 書き込み先 (W)。
        rd: Gpr,
        /// 今の CRC (W)。
        rn: Gpr,
        /// 値。
        rm: Gpr,
    },
    /// 一つのレジスタの並べ替えと数え上げ。
    Unary {
        /// 種類。
        op: Unary,
        /// 幅。
        size: Size,
        /// 書き込み先。
        rd: Gpr,
        /// 元。
        rn: Gpr,
    },
    /// 積和 `ra ± rn * rm` (MADD・MSUB)。
    MultiplyAdd {
        /// 足すか引くか。
        op: AddSub,
        /// 幅。
        size: Size,
        /// 書き込み先。
        rd: Gpr,
        /// 因数。
        rn: Gpr,
        /// 因数。
        rm: Gpr,
        /// 足される値。
        ra: Gpr,
    },
    /// 32 ビットどうしの積を 64 ビットで足す (SMADDL・UMADDL・SMSUBL・UMSUBL)。
    MultiplyAddLong {
        /// 足すか引くか。
        op: AddSub,
        /// 因数を符号つきで広げるか。
        signed: bool,
        /// 書き込み先 (X)。
        rd: Gpr,
        /// 因数 (W)。
        rn: Gpr,
        /// 因数 (W)。
        rm: Gpr,
        /// 足される値 (X)。
        ra: Gpr,
    },
    /// 64 ビットの積の上位 (SMULH・UMULH)。
    MultiplyHigh {
        /// 符号つきか。
        signed: bool,
        /// 書き込み先 (X)。
        rd: Gpr,
        /// 因数 (X)。
        rn: Gpr,
        /// 因数 (X)。
        rm: Gpr,
    },
    /// 条件で選ぶ。
    Select {
        /// 成り立たないときに `rm` へ施すこと。
        otherwise: Otherwise,
        /// 幅。
        size: Size,
        /// 条件。
        cond: Cond,
        /// 書き込み先。
        rd: Gpr,
        /// 成り立つときの値。
        rn: Gpr,
        /// 成り立たないときの値の元。
        rm: Gpr,
    },
    /// 条件が成り立てば比較のフラグ、でなければ `otherwise` をフラグに書く (CCMP・CCMN)。
    Compare {
        /// 引いて比べるか (CCMP)、足して比べるか (CCMN)。
        op: AddSub,
        /// 幅。
        size: Size,
        /// 条件。
        cond: Cond,
        /// 一つ目。
        rn: Gpr,
        /// 二つ目。
        rhs: CompareWith,
        /// 成り立たないときのフラグ。
        otherwise: Nzcv,
    },
}

/// 次に実行する番地を決める命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    /// PC から `offset` 離れた番地へ飛ぶ (B・BL)。
    Always {
        /// 戻り先を X30 に書くか (BL)。
        link: bool,
        /// 足す量 (2 の補数、4 の倍数)。
        offset: u64,
    },
    /// 条件が成り立てば飛ぶ (B.cond)。
    If {
        /// 条件。
        cond: Cond,
        /// 足す量 (2 の補数、4 の倍数)。
        offset: u64,
    },
    /// レジスタが 0 か (`nonzero` なら 0 でないか) で飛ぶ (CBZ・CBNZ)。
    Compare {
        /// 0 でないときに飛ぶか。
        nonzero: bool,
        /// 幅。
        size: Size,
        /// 調べるレジスタ。
        rt: Gpr,
        /// 足す量 (2 の補数、4 の倍数)。
        offset: u64,
    },
    /// レジスタの一つのビットが 0 か (`nonzero` なら 1 か) で飛ぶ (TBZ・TBNZ)。
    Test {
        /// 1 のときに飛ぶか。
        nonzero: bool,
        /// 調べるレジスタ。
        rt: Gpr,
        /// ビットの位置 (0 から 63)。
        bit: u32,
        /// 足す量 (2 の補数、4 の倍数)。
        offset: u64,
    },
    /// レジスタの値へ飛ぶ。
    Register {
        /// 種類。
        kind: JumpKind,
        /// 飛ぶ先。
        rn: Gpr,
    },
}

/// 読んだ値をレジスタの幅へ広げる仕方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widen {
    /// 0 で 64 ビットへ広げる。
    Zero,
    /// 符号で広げ、レジスタの幅へ切り詰める (W なら上の 32 ビットは 0)。
    Sign(Size),
}

/// 基底のレジスタへの書き戻し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writeback {
    /// 書き戻さない。ずらした番地に触れる。
    None,
    /// ずらした番地に触れ、それを書き戻す。
    Before,
    /// 基底の番地に触れ、ずらした番地を書き戻す。
    After,
}

/// 番地の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    /// 基底と即値。
    Offset {
        /// 基底 (X か SP)。
        rn: Gpr,
        /// 足す量 (2 の補数)。
        offset: u64,
        /// 書き戻し。
        writeback: Writeback,
    },
    /// 基底と、広げてずらしたレジスタ。
    Index {
        /// 基底 (X か SP)。
        rn: Gpr,
        /// 足すレジスタ。
        rm: Gpr,
        /// 広げ方。
        extend: Extend,
        /// 左へずらす量 (0 か、要素の大きさの対数)。
        amount: u32,
    },
    /// 基底の番地に触れ、その後に基底へレジスタを足す (SIMD の構造体の読み書き)。
    AfterIndex {
        /// 基底 (X か SP)。
        rn: Gpr,
        /// 足すレジスタ。
        rm: Gpr,
    },
    /// PC からの距離 (2 の補数、4 の倍数)。
    Literal(u64),
}

/// 他のスレッドから見える順序の約束。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    /// 後の読み書きは、この読み出しより前に見えない。
    pub acquire: bool,
    /// 前の読み書きは、この書き込みより後に見えない。
    pub release: bool,
}

impl Order {
    /// 約束なし。
    pub const RELAXED: Order = Order { acquire: false, release: false };
}

/// メモリの値とレジスタから新しい値を作る演算 (LSE の LD<演算>)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtomicOp {
    /// 足す。
    Add,
    /// レジスタで 1 のビットを落とす。
    Clear,
    /// 排他的和。
    Xor,
    /// 和。
    Set,
    /// 符号つきの大きい方。
    SignedMax,
    /// 符号つきの小さい方。
    SignedMin,
    /// 符号なしの大きい方。
    UnsignedMax,
    /// 符号なしの小さい方。
    UnsignedMin,
    /// レジスタの値に置き換える (SWP)。
    Swap,
}

/// 二つ続きのレジスタ (CASP)。番号の小さい方は偶数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 番地の小さい側。
    pub low: Gpr,
    /// 番地の大きい側。
    pub high: Gpr,
}

/// メモリに触れる命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Memory {
    /// 読む。
    Load {
        /// 読む大きさ。
        size: MemSize,
        /// 広げ方。
        widen: Widen,
        /// 書き込み先。
        rt: Gpr,
        /// 番地。
        at: Address,
    },
    /// 書く。
    Store {
        /// 書く大きさ。
        size: MemSize,
        /// 値。
        rt: Gpr,
        /// 番地。
        at: Address,
    },
    /// 続く二つを読む (LDP・LDNP・LDPSW)。
    LoadPair {
        /// 一つの大きさ。
        size: Size,
        /// 広げ方。
        widen: Widen,
        /// 番地の小さい側の書き込み先。
        rt: Gpr,
        /// 番地の大きい側の書き込み先。
        rt2: Gpr,
        /// 番地。
        at: Address,
    },
    /// 続く二つを書く (STP・STNP)。
    StorePair {
        /// 一つの大きさ。
        size: Size,
        /// 番地の小さい側の値。
        rt: Gpr,
        /// 番地の大きい側の値。
        rt2: Gpr,
        /// 番地。
        at: Address,
    },
    /// 順序つきで読む (LDAR)。
    LoadAcquire {
        /// 読む大きさ。
        size: MemSize,
        /// 書き込み先。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 順序つきで書く (STLR)。
    StoreRelease {
        /// 書く大きさ。
        size: MemSize,
        /// 値。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 読んで、排他の印をつける (LDXR・LDAXR)。
    LoadExclusive {
        /// 読む大きさ。
        size: MemSize,
        /// 順序の約束。
        order: Order,
        /// 書き込み先。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 続く二つを読んで、排他の印をつける (LDXP・LDAXP)。
    LoadExclusivePair {
        /// 一つの大きさ。
        size: Size,
        /// 順序の約束。
        order: Order,
        /// 番地の小さい側の書き込み先。
        rt: Gpr,
        /// 番地の大きい側の書き込み先。
        rt2: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 排他の印が残っていれば書いて `rs` を 0、でなければ `rs` を 1 にする (STXR・STLXR)。
    StoreExclusive {
        /// 書く大きさ。
        size: MemSize,
        /// 順序の約束。
        order: Order,
        /// 成否の書き込み先 (W)。
        rs: Gpr,
        /// 値。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 排他の印が残っていれば続く二つを書く (STXP・STLXP)。
    StoreExclusivePair {
        /// 一つの大きさ。
        size: Size,
        /// 順序の約束。
        order: Order,
        /// 成否の書き込み先 (W)。
        rs: Gpr,
        /// 番地の小さい側の値。
        rt: Gpr,
        /// 番地の大きい側の値。
        rt2: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 一つの単位として読み、演算の結果を書き、元の値を `rt` に置く (LDADD・SWP など)。
    Atomic {
        /// 演算。
        op: AtomicOp,
        /// 大きさ。
        size: MemSize,
        /// 順序の約束。
        order: Order,
        /// 演算の相手。
        rs: Gpr,
        /// 元の値の書き込み先。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// メモリが `rs` と等しければ `rt` を書き、元の値を `rs` に置く (CAS)。
    CompareSwap {
        /// 大きさ。
        size: MemSize,
        /// 順序の約束。
        order: Order,
        /// 比べる値で、元の値の書き込み先。
        rs: Gpr,
        /// 書く値。
        rt: Gpr,
        /// 番地のレジスタ。
        rn: Gpr,
    },
    /// 続く二つについての比べて交換 (CASP)。
    CompareSwapPair {
        /// 一つの大きさ。
        size: Size,
        /// 順序の約束。
        order: Order,
        /// 比べる値で、元の値の書き込み先。
        rs: Pair,
        /// 書く値。
        rt: Pair,
        /// 番地のレジスタ。
        rn: Gpr,
    },
}

/// EL0 で読めるシステムレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemRegister {
    /// 条件フラグ。
    Nzcv,
    /// 浮動小数点の動きの決め方 (FPCR)。
    FloatControl,
    /// 浮動小数点の例外の積み重ね (FPSR)。
    FloatStatus,
    /// 利用者のコードが読み書きするスレッドの基底。
    Tpidr,
    /// OS だけが書くスレッドの基底。
    TpidrRo,
    /// キャッシュの形。
    CacheType,
    /// DC ZVA の大きさ。
    ZeroBlock,
    /// 時計の一秒あたりの刻み。
    CounterFrequency,
    /// 時計の値。
    Counter,
}

/// EL0 で書けるシステムレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WritableRegister {
    /// 条件フラグ。
    Nzcv,
    /// 浮動小数点の動きの決め方 (FPCR)。
    FloatControl,
    /// 浮動小数点の例外の積み重ね (FPSR)。
    FloatStatus,
    /// スレッドの基底。
    Tpidr,
}

/// 順序の壁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barrier {
    /// 前後の読み書きの順序を守る (DMB)。
    Memory,
    /// 前の読み書きの完了を待つ (DSB)。
    Synchronization,
    /// 後の命令を読み直す (ISB)。
    Instruction,
}

/// データのキャッシュの操作。利用者のコードから見える値は変わらず、読めない番地で失敗する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataCache {
    /// 全ての観測者に見える所まで書き戻す (DC CVAC)。
    Clean,
    /// 命令の読み出しに見える所まで書き戻す (DC CVAU)。
    CleanForCode,
    /// 書き戻して捨てる (DC CIVAC)。
    CleanInvalidate,
}

/// システムの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// 状態を変えない知らせ (NOP・YIELD・WFE・先読みなど)。
    Hint(Hint),
    /// 順序の壁。
    Barrier(Barrier),
    /// 排他の印を消す (CLREX)。
    ClearExclusive,
    /// システムレジスタを読む (MRS)。
    Read {
        /// 書き込み先。
        rt: Gpr,
        /// レジスタ。
        reg: SystemRegister,
    },
    /// システムレジスタへ書く (MSR)。
    Write {
        /// 値。
        rt: Gpr,
        /// レジスタ。
        reg: WritableRegister,
    },
    /// `rt` の番地を含む 64 バイトの塊を 0 にする (DC ZVA)。
    ZeroBlock(Gpr),
    /// データのキャッシュの操作。
    DataCache {
        /// 操作。
        op: DataCache,
        /// 番地。
        rt: Gpr,
    },
    /// `rt` の番地を含む行の命令を、次からメモリから読み直す (IC IVAU)。
    InvalidateCode(Gpr),
}

/// 状態を変えない知らせ。実行を譲るかどうかは、実行の統括が決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    /// 何もしない (この CPU に無い機能の知らせも、番号の約束によりこれになる)。
    Nop,
    /// 他のスレッドへ譲ってよい (YIELD)。
    Yield,
    /// 他の CPU からの知らせを待ってよい (WFE)。
    WaitForEvent,
    /// 割り込みを待ってよい (WFI)。
    WaitForInterrupt,
    /// 他の CPU へ知らせる (SEV)。
    SendEvent,
    /// 自分へ知らせる (SEVL)。
    SendEventLocal,
    /// 先に読んでおく (PRFM)。
    Prefetch,
}

/// 命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inst {
    /// 値を計算する。
    Data(Data),
    /// 飛ぶ。
    Branch(Branch),
    /// 汎用レジスタとメモリの間の命令。
    Memory(Memory),
    /// 要素ごとの整数の命令。
    Vector(Vector),
    /// 要素を動かす命令。
    Arrange(Arrange),
    /// 浮動小数点の命令。
    Float(Float),
    /// SIMD のレジスタとメモリの間の命令。
    VectorMemory(VectorMemory),
    /// システムの命令。
    System(System),
    /// OS を呼ぶ (SVC)。番号の意味は OS が決める。
    SupervisorCall(u16),
    /// デバッガーへ知らせる例外 (BRK)。
    Breakpoint(u16),
}
