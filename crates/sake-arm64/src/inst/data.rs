//! 値を計算する命令 (レジスタとフラグだけを読み書きする)。

use sake_isa::Sign;
use super::{AddSub, Cond, CrcPoly, FieldFill, Logic, MemSize, MoveWide, Operand, SetFlags, Shift};
use crate::state::{Gpr, Nzcv, Size};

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
        sign: Sign,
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
        sign: Sign,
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
        sign: Sign,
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
