//! FPCR と FPSR と、計算の環境。

use super::*;

/// 丸め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// 最も近い値。中央なら偶数。
    Nearest,
    /// 正の無限大へ。
    Up,
    /// 負の無限大へ。
    Down,
    /// 0 へ。
    Zero,
    /// 最も近い値。中央なら 0 から遠い側 (整数へ丸める命令だけが使う)。
    Away,
    /// 割り切れなければ、0 へ丸めて最下位のビットを 1 にする (FCVTXN だけが使う)。
    Odd,
}

/// 浮動小数点の動きを決めるレジスタ (FPCR)。例外で止める欄はこの CPU に無く、書いても残らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control {
    /// 丸め方。
    pub rounding: Rounding,
    /// 単精度と倍精度の非正規化数を 0 として扱う (FZ)。
    pub flush: bool,
    /// NaN の答えを全て既定の NaN にする (DN)。
    pub default_nan: bool,
    /// 半精度を、無限大と NaN の無い形式で読み書きする (AHP)。
    pub alternative_half: bool,
}

impl Control {
    /// 始めの値 (最も近い値へ丸め、他は全て切ってある)。
    pub const START: Control = Control { rounding: Rounding::Nearest, flush: false, default_nan: false, alternative_half: false };

    /// レジスタへ `value` を書いた後の値。
    ///
    /// # 契約
    /// - 後: AHP (ビット 26)・DN (25)・FZ (24)・RMode (23 と 22) の値 (他のビットは読まない) @test(the_control_register_keeps_only_its_fields)
    #[must_use]
    pub const fn from_register(value: u64) -> Control {
        Control {
            rounding: match value.wrapping_shr(22) % 4 {
                0 => Rounding::Nearest,
                1 => Rounding::Up,
                2 => Rounding::Down,
                _ => Rounding::Zero,
            },
            flush: value.wrapping_shr(24) & 1 == 1,
            default_nan: value.wrapping_shr(25) & 1 == 1,
            alternative_half: value.wrapping_shr(26) & 1 == 1,
        }
    }

    /// レジスタの値。
    ///
    /// # 契約
    /// - 後: 欄を並べた値 (他のビットは 0) @test(the_control_register_keeps_only_its_fields)
    #[must_use]
    pub const fn register(self) -> u64 {
        let rounding = match self.rounding {
            Rounding::Nearest | Rounding::Away | Rounding::Odd => 0,
            Rounding::Up => 1 << 22,
            Rounding::Down => 2 << 22,
            Rounding::Zero => 3 << 22,
        };
        rounding
            | (if self.flush { 1 << 24 } else { 0 })
            | (if self.default_nan { 1 << 25 } else { 0 })
            | (if self.alternative_half { 1 << 26 } else { 0 })
    }
}

/// 起きた例外の積み重ね (FPSR)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status(pub(super) u32);

impl Status {
    /// 何も起きていない。
    pub const CLEAR: Status = Status(0);
    /// 無効な演算 (IOC)。
    pub const INVALID: Status = Status(1);
    /// 0 による除算 (DZC)。
    pub const DIVIDE: Status = Status(1 << 1);
    /// 上位桁あふれ (OFC)。
    pub const OVERFLOW: Status = Status(1 << 2);
    /// 下位桁あふれ (UFC)。
    pub const UNDERFLOW: Status = Status(1 << 3);
    /// 不正確 (IXC)。
    pub const INEXACT: Status = Status(1 << 4);
    /// 非正規化数のオペランドを 0 にした (IDC)。
    pub const DENORMAL: Status = Status(1 << 7);
    /// 整数の飽和 (QC)。
    pub const SATURATED: Status = Status(1 << 27);
    /// 書いて残るビット。
    const KEPT: u64 = 0x0800_009F;

    /// レジスタへ `value` を書いた後の値。
    ///
    /// # 契約
    /// - 後: QC と例外の欄の値 (他のビットは 0) @test(the_status_register_keeps_only_its_fields)
    #[must_use]
    pub const fn from_register(value: u64) -> Status {
        Status(low32(value & Self::KEPT))
    }

    /// レジスタの値。
    ///
    /// # 契約
    /// - 後: 欄を並べた値 @test(the_status_register_keeps_only_its_fields)
    #[must_use]
    pub const fn register(self) -> u64 {
        wide(self.0)
    }

    /// `other` を積む。
    ///
    /// # 契約
    /// - 後: 前から立っていたものと `other` の全て @test(the_status_register_keeps_only_its_fields)
    #[flux_rs::spec(fn(&mut Self, Self))]
    pub const fn raise(&mut self, other: Status) {
        self.0 |= other.0;
    }
}

/// 計算の環境: 動きの決め方と、起きた例外。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Env {
    /// 動きの決め方。
    pub control: Control,
    /// 起きた例外。
    pub status: Status,
}
