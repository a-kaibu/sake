//! 幅とレジスタの名前。

use crate::bits::{low32, wide};

/// 汎用レジスタの演算の幅。
#[flux_rs::reflect]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// 32 ビット (W レジスタ)。書くと上の 32 ビットは 0 になる。
    W,
    /// 64 ビット (X レジスタ)。
    X,
}

impl Size {
    /// 命令の sf のビットから決める。
    ///
    /// # 契約
    /// - 後: `sf` なら X、でなければ W @flux @test(sizes_cut_values_to_their_bits)
    #[flux_rs::spec(fn(sf: bool) -> Size[if sf { Size::X } else { Size::W }])]
    #[must_use]
    pub const fn from_sf(sf: bool) -> Size {
        if sf { Size::X } else { Size::W }
    }

    /// ビット数。
    ///
    /// # 契約
    /// - 後: W なら 32、X なら 64 @flux @test(sizes_cut_values_to_their_bits)
    #[flux_rs::spec(fn(Self[@s]) -> u32[if s == Size::W { 32 } else { 64 }])]
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Size::W => 32,
            Size::X => 64,
        }
    }

    /// `value` をこの幅に切り詰める。
    ///
    /// # 契約
    /// - 後: W なら下位 32 ビット、X なら `value` のまま @test(sizes_cut_values_to_their_bits) @kani(additions_stay_in_size)
    #[must_use]
    pub const fn cut(self, value: u64) -> u64 {
        match self {
            Size::W => wide(low32(value)),
            Size::X => value,
        }
    }

    /// 最上位のビット。
    ///
    /// # 契約
    /// - 後: この幅の最上位のビットだけが 1 の値 @test(sizes_cut_values_to_their_bits)
    #[must_use]
    pub const fn sign(self) -> u64 {
        match self {
            Size::W => 1 << 31,
            Size::X => 1 << 63,
        }
    }
}

/// X0 から X30 の番号 (0 から 30。範囲は篩型の不変条件が守る)。
#[flux_rs::refined_by(n: int)]
#[flux_rs::invariant(0 <= n && n <= 30)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Index(#[flux_rs::field(u8[n])] u8);

impl Index {
    /// 関数の戻り先のレジスタ (LR)。
    pub const LR: Index = Index(30);
    /// 関数と OS の答えのレジスタ (X0)。
    pub const RESULT: Index = Index(0);

    /// 番号 `n` のレジスタ。31 以上は `None` (31 は命令ごとに SP か 0 を指す)。
    ///
    /// # 契約
    /// - 拒む: 31 以上なら `None` @flux
    /// - 後: 番号 `n` @flux @test(registers_read_back_what_was_written)
    #[flux_rs::sig(fn(n: u8) -> Option<Index[n]>)]
    #[must_use]
    pub const fn new(n: u8) -> Option<Index> {
        if n <= 30 { Some(Index(n)) } else { None }
    }

    /// 番号。
    #[flux_rs::sig(fn(Index[@n]) -> u8[n])]
    #[must_use]
    pub const fn number(self) -> u8 {
        self.0
    }

    /// 配列の位置としての番号。
    ///
    /// # 契約
    /// - 後: 番号 (0 から 30) @test(registers_read_back_what_was_written)
    #[must_use]
    pub const fn get(self) -> usize {
        // u8 から usize への広げ方。const fn では From が呼べないので、バイト列から組む。
        let mut bytes = [0; size_of::<usize>()];
        bytes[0] = self.0;
        usize::from_le_bytes(bytes)
    }
}

/// 命令が指す汎用レジスタ。番号 31 が SP か 0 のどちらを指すかは命令ごとに決まるので、解読器が一度だけ決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gpr {
    /// X0 から X30。
    X(Index),
    /// スタックポインタ。
    Sp,
    /// 読むと 0、書いても捨てるレジスタ (XZR・WZR)。
    Zero,
}

/// SIMD のレジスタ V0 から V31 の番号 (0 から 31。範囲は篩型の不変条件が守る)。
#[flux_rs::refined_by(n: int)]
#[flux_rs::invariant(0 <= n && n <= 31)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Vreg(#[flux_rs::field(u8[n])] u8);

impl Vreg {
    /// 番号 `n` (32 を法とする) のレジスタ。
    ///
    /// # 契約
    /// - 後: 番号 `n % 32` @flux @test(registers_read_back_what_was_written)
    #[flux_rs::sig(fn(n: u8) -> Vreg[n % 32])]
    #[must_use]
    pub const fn new(n: u8) -> Vreg {
        Vreg(n % 32)
    }

    /// 番号。
    ///
    /// # 契約
    /// - 後: 番号 (0 から 31) @test(registers_read_back_what_was_written)
    #[must_use]
    pub fn get(self) -> usize {
        usize::from(self.0)
    }

    /// 番号 (一バイト)。
    ///
    /// # 契約
    /// - 後: 番号 (0 から 31) @flux @test(registers_read_back_what_was_written)
    #[flux_rs::spec(fn(Vreg[@n]) -> u8{v: v == n && v <= 31})]
    #[must_use]
    pub const fn number(self) -> u8 {
        self.0
    }

    /// `distance` だけ後のレジスタ (V31 の次は V0)。
    ///
    /// # 契約
    /// - 後: 番号の和を 32 で割った余りのレジスタ @test(registers_read_back_what_was_written)
    #[must_use]
    pub const fn after(self, distance: u32) -> Vreg {
        Vreg::new(self.0.wrapping_add(distance.to_le_bytes()[0]))
    }
}
