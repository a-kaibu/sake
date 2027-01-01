//! オペランドと、例外の種類。

use sake_cpu::alu::DivideError;
use sake_cpu::f80::Exceptions;
use sake_cpu::fpu::FloatPending;
use sake_cpu::inst::Seg;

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
    /// INT1 (ICEBP) の #DB。命令は完了している。
    Int1,
}
