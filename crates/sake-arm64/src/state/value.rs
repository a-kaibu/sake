//! 条件フラグと、メモリに触れる大きさ。

use crate::bits::low32;

/// 条件フラグ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nzcv {
    /// 負。
    pub n: bool,
    /// ゼロ。
    pub z: bool,
    /// 桁上がり (引き算では、借りが無いとき 1)。
    pub c: bool,
    /// 符号つきの桁あふれ。
    pub v: bool,
}

impl Nzcv {
    /// 全て 0。
    pub const CLEAR: Nzcv = Nzcv { n: false, z: false, c: false, v: false };

    /// 命令の中の 4 ビット (N が 8、Z が 4、C が 2、V が 1) から作る。
    ///
    /// # 契約
    /// - 後: `bits` の下位 4 ビットのフラグ @test(flags_round_trip_through_the_system_register)
    #[must_use]
    pub const fn from_bits(bits: u32) -> Nzcv {
        Nzcv { n: bits & 8 != 0, z: bits & 4 != 0, c: bits & 2 != 0, v: bits & 1 != 0 }
    }

    /// システムレジスタ NZCV の値 (N がビット 31、V がビット 28、他は 0)。
    ///
    /// # 契約
    /// - 後: NZCV の値 @test(flags_round_trip_through_the_system_register)
    #[must_use]
    pub const fn register(self) -> u64 {
        (if self.n { 1 << 31 } else { 0 })
            | (if self.z { 1 << 30 } else { 0 })
            | (if self.c { 1 << 29 } else { 0 })
            | (if self.v { 1 << 28 } else { 0 })
    }

    /// システムレジスタ NZCV へ `value` を書いた後のフラグ。
    ///
    /// # 契約
    /// - 後: `value` のビット 31 から 28 のフラグ (他のビットは読まない) @test(flags_round_trip_through_the_system_register)
    #[must_use]
    pub const fn from_register(value: u64) -> Nzcv {
        Nzcv::from_bits(low32(value) >> 28)
    }
}

/// 一度に触れるメモリの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    /// 1 バイト。
    B1,
    /// 2 バイト。
    B2,
    /// 4 バイト。
    B4,
    /// 8 バイト。
    B8,
    /// 16 バイト (X レジスタ二つ)。
    B16,
}

impl Span {
    /// バイト数。
    ///
    /// # 契約
    /// - 後: 1・2・4・8・16 のどれか @flux @test(spans_are_powers_of_two)
    #[flux_rs::spec(fn(Self) -> u64{v: 1 <= v && v <= 16})]
    #[must_use]
    pub const fn bytes(self) -> u64 {
        match self {
            Span::B1 => 1,
            Span::B2 => 2,
            Span::B4 => 4,
            Span::B8 => 8,
            Span::B16 => 16,
        }
    }

    /// `value` の、この大きさに入る下位のビット。
    ///
    /// # 契約
    /// - 後: 上のビットを 0 にした値 @test(spans_are_powers_of_two)
    #[must_use]
    pub const fn cut(self, value: u128) -> u128 {
        match self {
            Span::B1 => value & 0xFF,
            Span::B2 => value & 0xFFFF,
            Span::B4 => value & 0xFFFF_FFFF,
            Span::B8 => value & 0xFFFF_FFFF_FFFF_FFFF,
            Span::B16 => value,
        }
    }
}
